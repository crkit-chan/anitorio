import { isInstanceOf, type ArrayBufferCls } from "@/utils.ts";
import type { UVec2 } from "@anitorio_wasm";
import type { InputVideoTrack, VideoSample, VideoSampleSink } from "mediabunny";

export type Transform = {
  flipX: boolean;
  flipY: boolean;
  rotation: 0 | 90 | 180 | 270;
};

const DEFAULT_TRANSFORM: Transform = {
  flipX: false,
  flipY: false,
  rotation: 0,
};

const scope = self as DedicatedWorkerGlobalScope;
const DEFAULT_MAX_BUFFERED_FRAMES = 4;
const RESIZE_WORKER_COUNT = 2;

let hasHevcDecoder = false;
let wasmPort: MessagePort;

const timings: Record<string, Timing> = {};

const resizeSlots: ResizeSlot[] = [];
const resizeQueue: ResizeTask[] = [];
const resizePromises = new Map<number, Promise<ArrayBuffer>>();

let resizeConfig: ResizeConfig | null = null;
let resizeGeneration = 0;

type ResizeConfig = {
  height: number;
  highQuality: boolean;
  transform: Transform;
  width: number;
};

type ResizeTask = {
  frame: VideoFrame;
  generation: number;
  index: number;
  reject(error: Error): void;
  resolve(pixels: ArrayBuffer): void;
};

type ResizeSlot = {
  task: ResizeTask | null;
  worker: Worker;
};

export type VideoWorkerInitRequest = {
  dimensions: UVec2;
  file: Blob;
  maxBufferedFrames?: number;
  /** Maximum output frame rate. Omit to preserve every source frame. */
  targetFps?: number;
};
export type VideoWorkerGetFrameRequest = {
  consumedIndex?: number;
  dimensions: UVec2;
  highQualityResampling?: boolean;
  index: number;
  len: number;
  memory: ArrayBufferCls;
  ptr: number;
  transform?: Transform;
};

type VideoWorkerGetFrameResult = {
  duration?: number;
  index?: number;
  isFinished: boolean;
  timestamp?: number;
  totalFrames?: number;
};

export type VideoWorkerRequest = { id: number; type: string } & (
  | { type: "canvas"; data: { canvas: OffscreenCanvas } }
  | { type: "dispose" }
  | { type: "frame-consumed"; data: { index: number } }
  | { type: "get-frame"; data: VideoWorkerGetFrameRequest }
  | { type: "init"; data: VideoWorkerInitRequest }
  | { type: "reset" }
  | { type: "set-fps"; data: { targetFps: number | null } }
);

export type VideoWorkerResponse<T extends VideoWorkerRequest["type"] = VideoWorkerRequest["type"]> = {
  error?: string;
  id: number;
  result?: unknown;
  transfer?: Transferable[];
} & ({
  "get-frame": VideoWorkerGetFrameResult;
} extends infer Output
  ? T extends keyof Output
    ? Output[T]
    : {}
  : never);

type CachedFrame = {
  duration: number;
  sample: VideoSample;
  timestamp: number;
  timestampUs: number;
};

type VideoState = {
  firstTimestampUs: number | null;
  lastSampleEndUs: number | null;
  lastSelectedTimestampUs: number | null;
  maxBufferedFrames: number;
  pendingFrame: CachedFrame | null;
  samples: AsyncGenerator<VideoSample>;
  targetFrameIndex: number;
  sink: VideoSampleSink;
  targetFps?: number;
  track: InputVideoTrack;
};

type Timing = {
  count: number;
  max: number;
  total: number;
};

function ensureResizeWorkers() {
  while (resizeSlots.length < RESIZE_WORKER_COUNT) {
    const slot: ResizeSlot = {
      worker: new Worker(new URL("./resizeWorker.ts", import.meta.url), { type: "module" }),
      task: null,
    };

    slot.worker.onmessage = ({ data }) => {
      const task = slot.task;
      if (!task) return;

      slot.task = null;

      if (task.generation !== resizeGeneration) {
        pumpResizeQueue();
        return;
      }

      data.error ? task.reject(new Error(data.error)) : task.resolve(data.pixels);
      pumpResizeQueue();
    };

    slot.worker.onerror = (event) => {
      const task = slot.task;
      slot.task = null;

      console.warn(event);

      task?.reject(new Error(event.message || "Resize worker failed"));

      pumpResizeQueue();
    };

    resizeSlots.push(slot);
  }
}

function pumpResizeQueue() {
  for (const slot of resizeSlots) {
    if (slot.task || resizeQueue.length === 0) continue;

    const task = resizeQueue.shift()!;

    if (task.generation !== resizeGeneration) {
      task.frame.close();
      task.reject(new Error("Resize task cancelled"));
      continue;
    }

    const taskConfig = (() => {
      const { frame, generation, index } = task;
      return { frame, generation, index };
    })();

    slot.task = task;
    slot.worker.postMessage({ ...resizeConfig!, ...taskConfig, type: "resize" }, [task.frame]);
  }
}

function enqueueResize(index: number) {
  if (!resizeConfig || resizePromises.has(index)) return;

  const cached = frames.get(index);
  if (!cached) return;

  ensureResizeWorkers();

  const frame = cached.sample.toVideoFrame();

  let resolve!: (pixels: ArrayBuffer) => void;
  let reject!: (error: Error) => void;

  const promise = new Promise<ArrayBuffer>((res, rej) => {
    resolve = res;
    reject = rej;
  });

  // Prefetched jobs can fail before getFrame awaits them.
  void promise.catch(() => {});
  resizePromises.set(index, promise);
  resizeQueue.push({ index, generation: resizeGeneration, frame, resolve, reject });

  pumpResizeQueue();
}

async function getResizedPixels(index: number): Promise<ArrayBuffer> {
  enqueueResize(index);

  const promise = resizePromises.get(index);
  if (!promise) throw new Error(`Could not queue resize for frame ${index}`);
  return promise;
}

function configureResizePool(cfg: ResizeConfig) {
  const prev = resizeConfig;

  if (
    prev?.width === cfg.width &&
    prev?.height === cfg.height &&
    prev?.highQuality === cfg.highQuality &&
    prev?.transform.flipX === cfg.transform.flipX &&
    prev?.transform.flipY === cfg.transform.flipY &&
    prev?.transform.rotation === cfg.transform.rotation
  ) {
    return;
  }

  clearResizeTasks();
  resizeConfig = cfg;

  for (const index of frames.keys()) {
    enqueueResize(index);
  }
}

function clearResizeTasks() {
  resizeGeneration++;

  for (const task of resizeQueue.splice(0)) {
    task.frame.close();
    task.reject(new Error("Resize task cancelled"));
  }

  for (const slot of resizeSlots) {
    // In-flight frames have been transferred. The worker owns them.
    slot.task?.reject(new Error("Resize task cancelled"));
  }
  resizePromises.clear();
}

function disposeResizePool() {
  clearResizeTasks();

  for (const slot of resizeSlots) {
    slot.worker.terminate();
  }

  resizeSlots.length = 0;
  resizeConfig = null;
}

const recordTiming = import.meta.env.DEV
  ? (name: string, start: number) => {
      const elapsed = performance.now() - start;
      const timing = (timings[name] ??= { count: 0, total: 0, max: 0 });

      timing.count++;
      timing.total += elapsed;
      timing.max = Math.max(timing.max, elapsed);
    }
  : () => {};

function logTimings() {
  console.table(
    Object.fromEntries(
      Object.entries(timings).map(([name, t]) => [
        name,
        {
          count: t.count,
          avgMs: +(t.total / t.count).toFixed(2),
          maxMs: +t.max.toFixed(2),
          totalMs: +t.total.toFixed(2),
        },
      ]),
    ),
  );
}

let state: VideoState | null = null;

const frames = new Map<number, CachedFrame>();

let nextFrameIdx = 0;
let consumedFrameIdx = 0;

let producing = false;
let finished = false;
let disposed = false;

let outstandingFrameIdx: number | null = null;
let fatalError: string | null = null;

const waiters = new Set<() => void>();

function notifyWaiters() {
  for (const resolve of waiters) resolve();
  waiters.clear();
}

function waitForChange(): Promise<void> {
  return new Promise((resolve) => waiters.add(resolve));
}

function releaseFrame(frame: CachedFrame) {
  frame.sample.close();
}

async function advanceSample(samples: AsyncGenerator<VideoSample>): Promise<VideoSample | null> {
  const start = performance.now();

  try {
    const result = await samples.next();
    if (result.done) {
      finished = true;
      return null;
    }
    return result.value;
  } finally {
    recordTiming("samples.next()", start);
  }
}

function clearFrames() {
  for (const frame of frames.values()) {
    releaseFrame(frame);
  }
  frames.clear();

  if (state?.pendingFrame) {
    releaseFrame(state.pendingFrame);
    state.pendingFrame = null;
  }
}

function throwIfDisposed() {
  if (disposed) throw new Error("Video worker has been disposed");
}

export async function getVideoTrack(file: Blob): Promise<InputVideoTrack> {
  async function createInput() {
    const { ALL_FORMATS, BlobSource, Input } = await import("mediabunny");
    const input = new Input({ source: new BlobSource(file), formats: ALL_FORMATS });
    const track = await input.getPrimaryVideoTrack();
    if (!track) throw new Error("No video track found");
    return { input, track };
  }

  let { track } = await createInput();

  if (!(await track.canDecode())) {
    const codec = await track.getCodec();

    if (codec === "hevc" && !hasHevcDecoder) {
      const { registerHevcDecoder } = await import("@hevcjs/mediabunny-plugin");
      await registerHevcDecoder({ workerUrl: `${import.meta.env.BASE_URL}hevcjs/decode-worker.js` });

      ({ track } = await createInput());

      if (!(await track.canDecode())) throw new Error("HEVC decoding is unavailable");

      hasHevcDecoder = true;
    } else throw new Error(`This browser cannot decode this video: ${await track.getCodecParameterString()}`);
  }

  return track;
}

async function initialize(data: VideoWorkerInitRequest) {
  if (state) throw new Error("Video worker is already initialized");

  const { file, dimensions } = data;
  if (!(file instanceof Blob)) throw new Error("Invalid video Blob");

  const [width, height] = dimensions;
  if (!Number.isInteger(width) || !Number.isInteger(height) || width <= 0 || height <= 0) throw new Error("Invalid video dimensions");

  const targetFps = data.targetFps;
  if (targetFps !== undefined && (!Number.isFinite(targetFps) || targetFps <= 0)) {
    throw new Error("Invalid target FPS");
  }

  const track = await getVideoTrack(file);
  const duration = await track.computeDuration();
  if (!Number.isFinite(duration) || duration <= 0) throw new Error("Invalid video duration");

  const { VideoSampleSink } = await import("mediabunny");
  const sink = new VideoSampleSink(track, { hardwareAcceleration: "prefer-hardware" });
  const maxBufferedFrames = data.maxBufferedFrames ?? DEFAULT_MAX_BUFFERED_FRAMES;

  state = {
    track,
    sink,
    samples: sink.samples(),
    maxBufferedFrames,
    targetFps,
    firstTimestampUs: null,
    lastSelectedTimestampUs: null,
    targetFrameIndex: 0,
    pendingFrame: null,
    lastSampleEndUs: null,
  };
  if (!Number.isInteger(state.maxBufferedFrames) || state.maxBufferedFrames < 1) throw new Error("Invalid maximum buffered frame count");

  nextFrameIdx = 0;
  consumedFrameIdx = 0;

  producing = false;
  finished = false;
  disposed = false;

  outstandingFrameIdx = null;
  fatalError = null;

  frames.clear();

  // Start decoding immediately, without blocking initialization.
  void produceFrames();

  return { duration, dimensions, maxBufferedFrames: state.maxBufferedFrames, totalFrames: null };
}

/**
 * Adds a selected sample to the output queue and starts its resize immediately.
 */
function bufferFrame(frame: CachedFrame) {
  const index = nextFrameIdx++;
  frames.set(index, frame);
  enqueueResize(index); // Start resizing without waiting for it to finish.
  notifyWaiters();
}

async function produceFrames() {
  if (!state || producing || finished || disposed) return;

  producing = true;
  const videoState = state;

  try {
    const { samples, maxBufferedFrames, targetFps } = videoState;

    // A pending sample is held back until the next selected sample gives it a
    // final duration. It may occupy one extra slot beyond maxBufferedFrames.
    while (frames.size < maxBufferedFrames && !finished && !disposed) {
      const sample = await advanceSample(samples);
      if (!sample) break;
      if (disposed) {
        sample.close();
        break;
      }

      const timestampUs = Math.round(sample.microsecondTimestamp);
      const sampleEndUs = timestampUs + Math.round(sample.microsecondDuration);
      videoState.lastSampleEndUs = Math.max(videoState.lastSampleEndUs ?? sampleEndUs, sampleEndUs);

      if (targetFps !== undefined) {
        const firstTimestampUs = (videoState.firstTimestampUs ??= timestampUs);

        // Calculate each threshold from the absolute origin and target-frame
        // index. Do not repeatedly add a floating-point frame interval.
        const nextTargetTimestampUs = firstTimestampUs + Math.round((videoState.targetFrameIndex * 1_000_000) / targetFps);

        // A source sample that ends before the next target instant cannot
        // represent that output frame, so skip it without cloning or resizing.
        if (sampleEndUs <= nextTargetTimestampUs) {
          sample.close();
          continue;
        }
      }

      let cachedFrame: CachedFrame;
      try {
        const cloneStart = performance.now();
        const cachedSample = sample.clone();
        recordTiming("sample.clone()", cloneStart);

        cachedFrame = {
          sample: cachedSample,
          timestamp: sample.timestamp,
          duration: sample.duration,
          timestampUs,
        };
      } finally {
        sample.close();
      }

      videoState.lastSelectedTimestampUs = timestampUs;

      if (targetFps === undefined) {
        bufferFrame(cachedFrame);
        continue;
      }

      const firstTimestampUs = videoState.firstTimestampUs!;

      // Hold one selected sample back so its duration can be set to the exact
      // interval until the next selected sample, including skipped source frames.
      if (videoState.pendingFrame) {
        videoState.pendingFrame.duration = Math.max(0, timestampUs - videoState.pendingFrame.timestampUs) / 1_000_000;
        bufferFrame(videoState.pendingFrame);
      }

      videoState.pendingFrame = cachedFrame;
      videoState.targetFrameIndex++;

      // If this source frame spans multiple target instants, emit it only once.
      // Jump directly to the first target instant at or after its end.
      while (firstTimestampUs + Math.round((videoState.targetFrameIndex * 1_000_000) / targetFps) < sampleEndUs) {
        videoState.targetFrameIndex++;
      }
    }

    // The final selected frame lasts until the end of the source track. This
    // also handles a final interval shorter than 1 / targetFps.
    if (finished && !fatalError && !disposed && videoState.pendingFrame) {
      const finalFrame = videoState.pendingFrame;
      videoState.pendingFrame = null;
      const endTimestampUs = videoState.lastSampleEndUs ?? finalFrame.timestampUs;
      finalFrame.duration = Math.max(0, endTimestampUs - finalFrame.timestampUs) / 1_000_000;
      bufferFrame(finalFrame);
    }
  } catch (error) {
    if (videoState.pendingFrame) {
      releaseFrame(videoState.pendingFrame);
      videoState.pendingFrame = null;
    }
    fatalError = error instanceof Error ? error.message : String(error);
    finished = true;
  } finally {
    producing = false;
    notifyWaiters();
  }
}

/**
 * Waits until a requested frame is available.
 */
async function waitForFrame(index: number): Promise<CachedFrame | null> {
  while (true) {
    throwIfDisposed();

    if (fatalError) throw new Error(fatalError);

    const frame = frames.get(index);
    if (frame) return frame;
    if (finished && index >= nextFrameIdx) return null;

    if (index < nextFrameIdx) throw new Error(`Frame ${index} is no longer buffered`);
    await waitForChange();
  }
}

/**
 * Copies a cached frame directly into shared WASM memory.
 */
async function getFrame(data: VideoWorkerGetFrameRequest) {
  const transfer: Transferable[] = [];

  async function handle(): Promise<VideoWorkerGetFrameResult> {
    if (!state) throw new Error("Video worker is not initialized");

    if (outstandingFrameIdx !== null) throw new Error(`Frame ${outstandingFrameIdx} has not been consumed`);
    if (data.index !== consumedFrameIdx) throw new Error(`Expected frame ${consumedFrameIdx}, got ${data.index}`);
    if (!(data.memory instanceof ArrayBuffer || data.memory instanceof SharedArrayBuffer))
      throw new TypeError(`Expected ArrayBuffer | SharedArrayBuffer`);

    // Wait until this frame is buffered.
    const waitStart = performance.now();
    const frame = await waitForFrame(data.index);
    recordTiming("waitForFrame()", waitStart);

    if (!frame) return { isFinished: true, totalFrames: nextFrameIdx };

    const [width, height] = data.dimensions;
    const requiredBytes = width * height * 4;
    if (data.len < requiredBytes) throw new RangeError(`Input buffer too small: ${data.len} < ${requiredBytes}`);

    configureResizePool({
      height,
      highQuality: data.highQualityResampling === true,
      transform: data.transform ?? DEFAULT_TRANSFORM,
      width,
    });

    const pixels = await getResizedPixels(data.index);
    new Uint8Array(data.memory, data.ptr, requiredBytes).set(new Uint8Array(pixels));

    resizePromises.delete(data.index);

    if (!isInstanceOf(data.memory, () => SharedArrayBuffer)) {
      transfer.push(data.memory);
    }

    outstandingFrameIdx = data.index;

    const { timestamp, duration } = frame;
    return { isFinished: false, index: data.index, timestamp, duration };
  }

  return [await handle(), transfer] as const;
}

/**
 * Called after WASM has finished processing its input buffer.
 */
function frameConsumed(index: number) {
  if (outstandingFrameIdx !== index) throw new Error(`Unexpected frame acknowledgement: ${index}`);

  const frame = frames.get(index);
  if (frame) {
    releaseFrame(frame);
    frames.delete(index);
  }

  outstandingFrameIdx = null;
  consumedFrameIdx++;

  // Resume prefetching.
  void produceFrames();

  return { consumedFrameIdx, bufferedFrames: frames.size };
}

/**
 * Changes the sampling rate for samples that have not yet been selected.
 * Already-buffered output frames are retained; the last selected frame becomes
 * the origin for the new sampling cadence.
 */
async function setFps(targetFps: number | null) {
  if (!state) throw new Error("Video worker is not initialized");
  if (targetFps !== null && (!Number.isFinite(targetFps) || targetFps <= 0)) {
    throw new Error("Invalid target FPS");
  }

  const videoState = state;
  const nextTargetFps = targetFps ?? undefined;

  if (videoState.targetFps === nextTargetFps) {
    return { targetFps: videoState.targetFps ?? null };
  }

  // Let the active prefetch pass finish before changing its sampling policy.
  // This keeps the already-buffered frames in order and avoids changing the
  // policy halfway through a samples.next() operation.
  while (producing) await waitForChange();
  throwIfDisposed();

  // The pending frame is the last selected frame, but has not yet been queued.
  // If there is no pending frame (source-rate mode), the last queued sample is
  // the cadence origin instead.
  const cadenceOriginUs = videoState.pendingFrame?.timestampUs ?? videoState.lastSelectedTimestampUs;

  videoState.targetFps = nextTargetFps;
  videoState.firstTimestampUs = nextTargetFps === undefined ? null : cadenceOriginUs;
  videoState.targetFrameIndex = nextTargetFps === undefined || cadenceOriginUs === null ? 0 : 1;

  // In source-rate mode there is no next selected frame needed to determine the
  // pending frame's duration, so release it to the output queue now.
  if (nextTargetFps === undefined && videoState.pendingFrame) {
    const pendingFrame = videoState.pendingFrame;
    videoState.pendingFrame = null;
    bufferFrame(pendingFrame);
  }

  // Resume if there is room to prefetch more samples.
  void produceFrames();

  return { targetFps: videoState.targetFps ?? null };
}

async function dispose() {
  disposed = true;
  finished = true;

  notifyWaiters();
  clearFrames();
  disposeResizePool();

  try {
    await state?.samples.return(undefined);
  } catch {}

  state = null;
  outstandingFrameIdx = null;

  return { disposed: true };
}

async function reset() {
  if (!state) throw new Error("Video worker is not initialized");

  // Wait for any active producer to finish.
  while (producing) await waitForChange();

  const { samples, sink } = state;

  // Stop the old generator.
  try {
    await samples.return(undefined);
  } catch {}

  // Release all existing samples.
  clearFrames();
  clearResizeTasks();

  // Reset frame tracking.
  nextFrameIdx = 0;
  consumedFrameIdx = 0;
  outstandingFrameIdx = null;

  // Reset producer state.
  finished = false;
  fatalError = null;
  disposed = false;

  // Create a fresh iterator from the beginning.
  state.samples = sink.samples();
  state.firstTimestampUs = null;
  state.lastSelectedTimestampUs = null;
  state.targetFrameIndex = 0;
  state.lastSampleEndUs = null;
  state.pendingFrame = null;

  notifyWaiters();

  // Start prefetching immediately.
  void produceFrames();

  return { reset: true };
}

async function handleRequest(request: VideoWorkerRequest) {
  const start = performance.now();
  const transfer: Transferable[] = [];

  async function handle() {
    try {
      if (request.type === "get-frame") {
        if (request.data.consumedIndex !== undefined) {
          frameConsumed(request.data.consumedIndex);
        }
        const [result, newTransfer] = await getFrame(request.data);
        transfer.push(...newTransfer);
        return result;
      }
      if (request.type === "dispose") return dispose();
      if (request.type === "frame-consumed") return frameConsumed(request.data.index);
      if (request.type === "init") return initialize(request.data);
      if (request.type === "reset") return reset();
      if (request.type === "set-fps") return setFps(request.data.targetFps);
    } finally {
      if (request.type === "get-frame") {
        recordTiming("get-frame handler", start);

        if (request.data.index % 120 === 119) {
          logTimings();
        }
      }
    }
  }

  return [await handle(), transfer] as const;
}

scope.onmessage = async (evt) => {
  if (evt.data.ports) {
    ({ wasmPort } = evt.data.ports);

    wasmPort.onmessage = async (evt: MessageEvent<VideoWorkerRequest>) => {
      const request = evt.data;
      try {
        const [result, transfer] = await handleRequest(request);
        const response: VideoWorkerResponse = { id: request.id, result, transfer };
        wasmPort.postMessage(response, transfer);
      } catch (error) {
        const response: VideoWorkerResponse = { id: request.id, error: error instanceof Error ? error.message : String(error) };
        wasmPort.postMessage(response);
      }
    };
  }
};
