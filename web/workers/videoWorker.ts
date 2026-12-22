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
  targetFps: number;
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
};

export type VideoWorkerRequest = { id: number; type: string } & (
  | { type: "canvas"; data: { canvas: OffscreenCanvas } }
  | { type: "dispose" }
  | { type: "frame-consumed"; data: { index: number } }
  | { type: "get-frame"; data: VideoWorkerGetFrameRequest }
  | { type: "init"; data: VideoWorkerInitRequest }
  | { type: "reset" }
  | { type: "set-fps"; data: { targetFps: number } }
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
};

type VideoState = {
  duration: number;
  maxBufferedFrames: number;
  samples: AsyncGenerator<VideoSample>;
  sink: VideoSampleSink;
  targetFps: number;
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

function setTargetFps(targetFps: number) {
  if (!state) throw new Error("Video worker is not initialized");
  if (!Number.isFinite(targetFps) || targetFps <= 0) throw new Error("Invalid target FPS");
  state.targetFps = targetFps;
  return { targetFps };
}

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

let currentSample: VideoSample | null = null;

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

async function advanceSample(samples: AsyncGenerator<VideoSample>): Promise<boolean> {
  const previous = currentSample;
  const start = performance.now();

  try {
    const result = await samples.next();
    currentSample = result.done ? null : (result.value ?? null);

    if (!currentSample) {
      finished = true;
      return false;
    }
    return true;
  } finally {
    recordTiming("samples.next()", start);
    previous?.close();
  }
}

function clearFrames() {
  for (const frame of frames.values()) {
    releaseFrame(frame);
  }
  frames.clear();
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

  const { file, dimensions, targetFps } = data;
  if (!(file instanceof Blob)) throw new Error("Invalid video Blob");
  if (!Number.isFinite(targetFps) || targetFps <= 0) throw new Error("Invalid target FPS");

  const [width, height] = dimensions;
  if (!Number.isInteger(width) || !Number.isInteger(height) || width <= 0 || height <= 0) throw new Error("Invalid video dimensions");

  const track = await getVideoTrack(file);
  const duration = await track.computeDuration();
  if (!Number.isFinite(duration) || duration <= 0) throw new Error("Invalid video duration");

  const { VideoSampleSink } = await import("mediabunny");
  const sink = new VideoSampleSink(track, { hardwareAcceleration: "prefer-hardware" });
  const maxBufferedFrames = data.maxBufferedFrames ?? DEFAULT_MAX_BUFFERED_FRAMES;

  state = { track, sink, samples: sink.samples(), duration, targetFps, maxBufferedFrames };
  if (!Number.isInteger(state.maxBufferedFrames) || state.maxBufferedFrames < 1) throw new Error("Invalid maximum buffered frame count");

  nextFrameIdx = 0;
  consumedFrameIdx = 0;

  producing = false;
  finished = false;
  disposed = false;

  outstandingFrameIdx = null;
  fatalError = null;
  currentSample = null;

  frames.clear();

  // Start decoding immediately, without blocking initialization.
  void produceFrames();

  const totalFrames = Math.ceil(duration * targetFps);
  return { duration, dimensions, targetFps, maxBufferedFrames: state.maxBufferedFrames, totalFrames };
}

/**
 * Produces frames in target-FPS order and stores them in memory.
 *
 * Each output index represents timestamp index / targetFps.
 */
async function produceFrames() {
  if (!state || producing || finished || disposed) return;

  producing = true;

  try {
    const { samples, duration, maxBufferedFrames } = state;

    while (frames.size < maxBufferedFrames && !finished && !disposed) {
      if (!currentSample && !(await advanceSample(samples))) break;

      const targetTimestamp = nextFrameIdx / state.targetFps;

      // Skip decoded samples that occur before the next output timestamp.
      while (currentSample && currentSample.timestamp + currentSample.duration <= targetTimestamp) {
        if (!(await advanceSample(samples))) break;
      }

      if (finished || !currentSample) break;

      const index = nextFrameIdx;
      const cloneStart = performance.now();

      frames.set(index, {
        sample: currentSample.clone(),
        timestamp: targetTimestamp,
        duration: Math.min(1 / state.targetFps, duration - targetTimestamp),
      });

      recordTiming("sample.clone()", cloneStart);

      nextFrameIdx++;

      enqueueResize(index); // Start resizing without waiting for it to finish.
      notifyWaiters();
    }
  } catch (error) {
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

    if (!frame) return { isFinished: true };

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

async function dispose() {
  disposed = true;
  finished = true;

  notifyWaiters();
  clearFrames();
  disposeResizePool();

  try {
    await state?.samples.return(undefined);
  } catch {}

  currentSample?.close();
  currentSample = null;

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

  currentSample?.close();
  currentSample = null;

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
      if (request.type === "set-fps") return setTargetFps(request.data.targetFps);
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
