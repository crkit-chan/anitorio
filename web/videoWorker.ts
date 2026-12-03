import type { InputVideoTrack, VideoSample, VideoSampleSink } from "mediabunny";

const scope = self as unknown as DedicatedWorkerGlobalScope;
const DEFAULT_MAX_BUFFERED_FRAMES = 4;

let hasHevcDecoder = false;
let wasmPort: MessagePort;

export type VideoWorkerInitRequest = {
  file: Blob;
  maxBufferedFrames?: number;
  targetFps: number;
};
export type VideoWorkerGetFrameRequest = {
  consumedIndex?: number;
  index: number;
  len: number;
  memory: SharedArrayBuffer;
  ptr: number;
};

export type VideoWorkerRequest =
  | { id: number; type: "init"; data: VideoWorkerInitRequest }
  | { id: number; type: "get-frame"; data: VideoWorkerGetFrameRequest }
  | { id: number; type: "frame-consumed"; data: { index: number } }
  | { id: number; type: "dispose" };

export type VideoWorkerResponse = { id: number; result?: unknown; error?: string };
type CachedFrame = {
  sample: VideoSample;
  timestamp: number;
  duration: number;
};

type VideoState = {
  codedHeight: number;
  codedWidth: number;
  duration: number;
  maxBufferedFrames: number;
  samples: AsyncGenerator<VideoSample>;
  sink: VideoSampleSink;
  targetFps: number;
  track: InputVideoTrack;
};

type Timing = {
  count: number;
  total: number;
  max: number;
};

const timings: Record<string, Timing> = {};

function recordTiming(name: string, start: number) {
  const elapsed = performance.now() - start;
  const timing = (timings[name] ??= { count: 0, total: 0, max: 0 });

  timing.count++;
  timing.total += elapsed;
  timing.max = Math.max(timing.max, elapsed);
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

  const { file, targetFps } = data;
  if (!(file instanceof Blob)) throw new Error("Invalid video Blob");
  if (!Number.isFinite(targetFps) || targetFps <= 0) throw new Error("Invalid target FPS");

  const track = await getVideoTrack(file);
  const duration = await track.computeDuration();
  if (!Number.isFinite(duration) || duration <= 0) throw new Error("Invalid video duration");

  const { VideoSampleSink } = await import("mediabunny");
  const sink = new VideoSampleSink(track, { hardwareAcceleration: "prefer-hardware" });
  const maxBufferedFrames = data.maxBufferedFrames ?? DEFAULT_MAX_BUFFERED_FRAMES;

  const codedWidth = await track.getCodedWidth();
  const codedHeight = await track.getCodedHeight();
  state = {
    track,
    sink,
    samples: sink.samples(),
    duration,
    targetFps,
    maxBufferedFrames,
    codedWidth,
    codedHeight,
  };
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
  return {
    duration,
    dimensions: [codedWidth, codedHeight],
    targetFps,
    maxBufferedFrames: state.maxBufferedFrames,
    totalFrames: Math.ceil(duration * targetFps),
  };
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
    const { samples, duration, targetFps, maxBufferedFrames } = state;
    while (frames.size < maxBufferedFrames && !finished && !disposed) {
      const targetTimestamp = nextFrameIdx / targetFps;
      if (targetTimestamp >= duration) {
        finished = true;
        break;
      }

      // Obtain the first sample lazily.
      if (!currentSample && !(await advanceSample(samples))) {
        break;
      }
      // Advance until we find the source frame covering the
      // requested output timestamp.
      while (currentSample && currentSample.timestamp + currentSample.duration <= targetTimestamp) {
        if (!(await advanceSample(samples))) break;
      }

      if (finished || !currentSample) break;

      const cloneStart = performance.now();

      frames.set(nextFrameIdx, {
        sample: currentSample.clone(),
        timestamp: targetTimestamp,
        duration: Math.min(1 / targetFps, duration - targetTimestamp),
      });

      recordTiming("sample.clone()", cloneStart);

      nextFrameIdx++;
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
  if (!state) throw new Error("Video worker is not initialized");
  if (outstandingFrameIdx !== null) throw new Error(`Frame ${outstandingFrameIdx} has not been consumed`);
  if (data.index !== consumedFrameIdx) throw new Error(`Expected frame ${consumedFrameIdx}, got ${data.index}`);

  const waitStart = performance.now();
  const frame = await waitForFrame(data.index);
  recordTiming("waitForFrame()", waitStart);

  if (!frame) return { isFinished: true };
  if (!(data.memory instanceof SharedArrayBuffer)) throw new Error("Expected SharedArrayBuffer");

  const sample = frame.sample;

  // copyTo() uses the visible rectangle by default.
  const width = sample.visibleRect.width;
  const height = sample.visibleRect.height;
  const requiredBytes = sample.allocationSize({ format: "RGBA" });

  if (data.len < requiredBytes) throw new Error(`Input buffer too small: ${data.len} < ${requiredBytes}`);
  if (data.ptr < 0 || data.ptr + requiredBytes > data.memory.byteLength) throw new Error("Input buffer is outside WASM memory");

  const destination = new Uint8Array(data.memory, data.ptr, requiredBytes);
  const copyStart = performance.now();

  await sample.copyTo(destination, { format: "RGBA" });

  recordTiming("sample.copyTo()", copyStart);

  outstandingFrameIdx = data.index;

  return {
    isFinished: false,
    index: data.index,
    timestamp: frame.timestamp,
    duration: frame.duration,
    dimensions: [width, height],
    rotation: sample.rotation,
    flip: sample.flip,
    pixelAspectRatio: sample.pixelAspectRatio,
  };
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

  try {
    await state?.samples.return(undefined);
  } catch {}

  currentSample?.close();
  currentSample = null;

  state = null;
  outstandingFrameIdx = null;

  return { disposed: true };
}

async function handleRequest(request: VideoWorkerRequest) {
  const start = performance.now();

  try {
    if (request.type === "get-frame") {
      if (request.data.consumedIndex !== undefined) {
        frameConsumed(request.data.consumedIndex);
      }

      return await getFrame(request.data);
    }

    if (request.type === "init") return initialize(request.data);
    if (request.type === "frame-consumed") return frameConsumed(request.data.index);
    if (request.type === "dispose") return dispose();
  } finally {
    if (request.type === "get-frame") {
      recordTiming("get-frame handler", start);

      if (request.data.index % 120 === 119) {
        logTimings();
      }
    }
  }
}

scope.onmessage = async (evt) => {
  if (evt.data.ports) {
    ({ wasmPort } = evt.data.ports);

    wasmPort.onmessage = async (evt: MessageEvent<VideoWorkerRequest>) => {
      const request = evt.data;
      try {
        const result = await handleRequest(request);
        const response: VideoWorkerResponse = { id: request.id, result };
        wasmPort.postMessage(response);
      } catch (error) {
        const response: VideoWorkerResponse = { id: request.id, error: error instanceof Error ? error.message : String(error) };
        wasmPort.postMessage(response);
      }
    };
  }
};
