import type { CanvasSink, InputVideoTrack, WrappedCanvas } from "mediabunny";

const scope = self as unknown as DedicatedWorkerGlobalScope;
const DEFAULT_MAX_BUFFERED_FRAMES = 4;

let hasHevcDecoder = false;
let wasmPort: MessagePort;

export type VideoWorkerInitRequest = {
  dimensions: [number, number];
  file: Blob;
  maxBufferedFrames?: number;
  targetFps: number;
};
export type VideoWorkerGetFrameRequest = {
  dimensions: [width: number, height: number];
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
type CachedFrame = { pixels: Uint8ClampedArray<ArrayBufferLike>; timestamp: number; duration: number };

type VideoState = {
  duration: number;
  height: number;
  maxBufferedFrames: number;
  samples: AsyncGenerator<WrappedCanvas>;
  sink: CanvasSink;
  targetFps: number;
  track: InputVideoTrack;
  width: number;
};

let state: VideoState | null = null;

const frames = new Map<number, CachedFrame>();

let nextFrameIdx = 0;
let consumedFrameIdx = 0;

let producing = false;
let finished = false;
let disposed = false;

let outstandingFrameIdx: number | null = null;
let fatalError: string | null = null;

let currentSample: WrappedCanvas | null = null;

const waiters = new Set<() => void>();

function notifyWaiters() {
  for (const resolve of waiters) resolve();
  waiters.clear();
}

function waitForChange(): Promise<void> {
  return new Promise((resolve) => waiters.add(resolve));
}

function releaseFrame(frame: CachedFrame) {
  // Release the canvas backing resource.
  // frame.canvas.width = 0;
  // frame.canvas.height = 0;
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

  const { CanvasSink } = await import("mediabunny");
  const sink = new CanvasSink(track, {
    fit: "contain",
    width,
    height,

    // The source canvas is copied into our own cache before
    // requesting another sample, so a small pool is sufficient.
    poolSize: 2,

    decoderOptions: { hardwareAcceleration: "prefer-hardware" },
  });

  state = {
    ...(state ?? {}),
    track,
    sink,
    samples: sink.canvases(),
    duration,
    width,
    height,
    targetFps,
    maxBufferedFrames: data.maxBufferedFrames ?? DEFAULT_MAX_BUFFERED_FRAMES,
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
  return { duration, dimensions, targetFps, maxBufferedFrames: state.maxBufferedFrames, totalFrames: Math.ceil(duration * targetFps) };
}

function readFrame(sample: WrappedCanvas): Uint8ClampedArray {
  const { width, height } = state!;

  const ctx = sample.canvas.getContext("2d", {
    willReadFrequently: true,
  });

  if (!ctx) throw new Error("Failed to get frame canvas context");

  return ctx.getImageData(0, 0, width, height).data;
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
      if (!currentSample) {
        const result = await samples.next();
        if (result.done || !result.value) {
          finished = true;
          break;
        }
        currentSample = result.value;
      }

      // Advance until we find the source frame covering the
      // requested output timestamp.
      while (currentSample && currentSample.timestamp + currentSample.duration <= targetTimestamp) {
        const result = await samples.next();
        if (result.done || !result.value) {
          currentSample = null;
          finished = true;
          break;
        }
        currentSample = result.value;
      }

      if (finished || !currentSample) break;

      // Snapshot BEFORE advancing the generator again.
      const pixels = readFrame(currentSample);
      frames.set(nextFrameIdx, {
        pixels,
        timestamp: currentSample.timestamp,
        duration: 1 / targetFps,
      });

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

  // A new request implicitly acknowledges that WASM has finished
  // consuming the previous frame.
  if (outstandingFrameIdx !== null) {
    const previousIndex = outstandingFrameIdx;
    const previous = frames.get(previousIndex);

    if (previous) {
      releaseFrame(previous);
      frames.delete(previousIndex);
    }

    outstandingFrameIdx = null;
    consumedFrameIdx = previousIndex + 1;

    // Make room for another buffered frame.
    void produceFrames();
  }

  // Validate against the consumer's counter, NOT the producer's.
  if (data.index !== consumedFrameIdx) throw new Error(`Expected frame ${consumedFrameIdx}, got ${data.index}`);

  // Wait until this frame is buffered.
  const frame = await waitForFrame(data.index);
  if (!frame) return { isFinished: true };

  const [width, height] = data.dimensions ?? [state.width, state.height];
  const requiredBytes = width * height * 4;

  console.log(width, height);

  if (!(data.memory instanceof SharedArrayBuffer)) throw new Error("Expected SharedArrayBuffer");
  if (data.len < requiredBytes) throw new Error(`Input buffer too small: ${data.len} < ${requiredBytes}`);
  if (data.ptr < 0 || data.len < 0 || data.ptr + requiredBytes > data.memory.byteLength)
    throw new Error("Input buffer is outside WASM memory");

  const destination = new Uint8Array(data.memory, data.ptr, requiredBytes);

  if (frame.pixels.length !== destination.length) {
    throw new Error(
      `Frame size mismatch: source=${frame.pixels.length} bytes, ` +
        `destination=${destination.length} bytes, ` +
        `source dimensions=${state.width}x${state.height}, ` +
        `destination dimensions=${width}x${height}`,
    );
  }

  destination.set(frame.pixels);

  outstandingFrameIdx = data.index;

  const { timestamp, duration } = frame;
  return { isFinished: false, index: data.index, timestamp, duration };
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
  } catch {} // Ignore errors while closing an iterator.

  state = null;
  currentSample = null;

  producing = false;
  outstandingFrameIdx = null;

  return { disposed: true };
}

async function handleRequest(request: VideoWorkerRequest) {
  if (request.type === "init") return initialize(request.data);
  if (request.type === "get-frame") return getFrame(request.data);
  if (request.type === "frame-consumed") return frameConsumed(request.data.index);
  if (request.type === "dispose") return dispose();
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
