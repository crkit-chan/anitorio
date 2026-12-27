import { ArrayBufferCls, BASE_URL, isInstanceOf, nullify, PauseController } from "@/utils.ts";
import type { VideoWorkerRequest, VideoWorkerResponse } from "@/workers/videoWorker";
import type { BlueprintArgs, InitOutput, SetColorCountsArgs } from "@anitorio_wasm";

const scope = self as unknown as DedicatedWorkerGlobalScope;
const FILE_PREFIX_MAP = { blueprint: "txt", json: "json", rawCompressed: "zlib" } as const;

const __state = { pause: new PauseController() };

let wasm: InitOutput | null = null;

let appPort: MessagePort;
let videoPort: MessagePort;
let writerPort: MessagePort;

export interface ColorCounts extends Omit<SetColorCountsArgs, "colors" | "counts"> {
  colorCounts: { color: number; count: bigint }[];
}

/**
 * Deserializes binary color count data from Rust.
 */
function restoreColorCounts({ colors, counts, ...rest }: SetColorCountsArgs): ColorCounts {
  if (colors.byteLength / 4 !== counts.byteLength / 16) throw new RangeError("Mismatched color and count lengths");

  const colorCounts: ColorCounts["colorCounts"] = [];

  for (let i = 0; i < colors.byteLength / 4; i++) {
    const colorOffset = i * 4;
    const countOffset = i * 16;

    colorCounts.push({
      color: colors.getUint32(colorOffset), // u32
      count: (counts.getBigUint64(countOffset + 8, true) << 64n) | counts.getBigUint64(countOffset, true), // u128
    });
  }

  return { colorCounts, ...rest };
}

let nextRequestId = 0;
const pending = new Map<number, { resolve(value: any): void; reject(error: Error): void }>();

/** Utility function for communicating with the video worker */
function videoRequest<T extends VideoWorkerRequest["type"]>(
  type: T,
  ...args: Extract<VideoWorkerRequest, { type: T }> extends { data: infer D }
    ? [data: D, transfer?: Transferable[]]
    : [data?: never, transfer?: Transferable[]]
): Promise<[VideoWorkerResponse<T>, Transferable[]]> {
  const id = nextRequestId++;
  const [data, transfer = []] = args;

  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    videoPort.postMessage({ id, type, data }, transfer);
  });
}

// Initialise listners
scope.onmessage = (evt) => {
  if (evt.data.ports) ({ appPort, videoPort, writerPort } = evt.data.ports);
  else if (evt.data === "start") main();
};

/** Dev-mode Abort flag that stops the previous generation request on a HMR (hot module reload) code change */
let __ABORT__: any = null;

async function main() {
  let prevMemoryUsage = 0;

  const wasmReadyPromises = {
    init: Promise.resolve(),
    initThreads: nullify<Promise<void>>(),
    setCombPosData: Promise.resolve(),
  };

  wasmReadyPromises.init = (async () => {
    if (wasm) return;

    // Update the WASM memory usage
    requestAnimationFrame(() => {
      const bytes = wasm?.memory.buffer.byteLength ?? 0;
      prevMemoryUsage !== bytes && appPort.postMessage({ wasmMemoryUsage: { bytes } });
      prevMemoryUsage = bytes;
    });

    const { default: init, init: prepare_wasm, set_callbacks, set_comb_pos_data } = await import("@anitorio_wasm");

    wasm = await init();

    prepare_wasm();
    set_callbacks({
      onProgress: (...args) => appPort.postMessage({ progress: args }),
      onLampGroup: (percentage) => appPort.postMessage({ lampProgress: { percentage } }),
      setIsPreview: (isPreview) => appPort.postMessage({ isPreview: { isPreview } }),
      setDownloadSize: (size) => appPort.postMessage({ downloadSize: { bytes: size } }),
      setColorCounts: (colorCounts) => {
        appPort.postMessage({ colorCounts: restoreColorCounts(colorCounts) });
      },
    });

    wasmReadyPromises.setCombPosData = (async () => {
      const data = await fetch(`${BASE_URL}assets/data/combinator-positions.json`).then((v) => v.arrayBuffer());
      set_comb_pos_data(new Uint8Array(data));
    })();

    appPort.postMessage("worker-init");
  })();

  // For preview of the rendered GIF
  let writerReadyResolve: (() => void) | null = null;
  let writerReady: Promise<void> = Promise.resolve();
  let currFrameIdx = 0;

  const state = {
    canvas: nullify<OffscreenCanvas>(),
    ctx: nullify<OffscreenCanvasRenderingContext2D>(),
    sourceCanvas: nullify<OffscreenCanvas>(),
    sourceCtx: nullify<OffscreenCanvasRenderingContext2D>(),
    shouldShowPreview: false,
  };
  const waitForWriterReady = () => new Promise<void>((resolve) => (writerReadyResolve = resolve));

  const pendingWrites = new Map();
  let nextWriteId = 0;

  // Used to allow rust to yield to JS at regular intervals
  const syncChannel = new MessageChannel();
  const syncQ: ((...args: readonly any[]) => any)[] = [];

  syncChannel.port1.onmessage = () => syncQ.shift()?.();

  videoPort.onmessage = ({ data }: MessageEvent<VideoWorkerResponse>) => {
    const request = pending.get(data.id);
    if (!request) return;

    pending.delete(data.id);

    if (data.error) {
      request.reject(new Error(data.error));
    } else {
      request.resolve([data.result, data.transfer]);
    }
  };

  videoPort.onmessageerror = (evt) => {
    for (const request of pending.values()) {
      request.reject(new Error(evt.data.message));
    }
    pending.clear();
  };

  writerPort.onmessage = (evt) => {
    if (evt.data.type === "chunkWritten") {
      const pending = pendingWrites.get(evt.data.id);
      if (!pending) return;

      pendingWrites.delete(evt.data.id);
      evt.data.error ? pending.reject(new Error(evt.data.error)) : pending.resolve();
    } else if (evt.data.type === "writerReady") {
      writerReadyResolve?.();
      writerReadyResolve = null;
    }
  };

  // Immediately add event listeners
  appPort.onmessage = async (evt) => {
    await wasmReadyPromises.init;

    const { init_rayon, run_blueprint, set_signal_data, set_signal_data_args } = await import("@anitorio_wasm");

    if (evt.data.nThreads) {
      wasmReadyPromises.initThreads ??= (async () => {
        const { nThreads } = evt.data;

        try {
          const supportsThreads = await init_rayon(nThreads);
          appPort.postMessage({ supportsThreads: { supportsThreads } });
        } catch (error) {
          console.warn("Rayon unavailable:", error);
        }

        appPort.postMessage("worker-ready");
      })();
    } else if (evt.data.canvas) {
      const { canvas } = evt.data.canvas;
      state.canvas = canvas;
      state.ctx = state.canvas!.getContext("2d", { willReadFrequently: true });
    } else if (evt.data.sourceCanvas) {
      const { canvas } = evt.data.sourceCanvas;
      state.sourceCanvas = canvas;
      state.sourceCtx = state.sourceCanvas!.getContext("2d", { willReadFrequently: true });
    } else if (evt.data.resizeCanvas) {
      const { canvas } = evt.data.resizeCanvas;
      videoPort.postMessage({ id: -1, type: "canvas", data: { canvas } }, [canvas]);
    } else if (evt.data.showPreview) {
      const { showPreview } = evt.data.showPreview;
      state.shouldShowPreview = showPreview;
    } else if (evt.data.generate) {
      import.meta.env.DEV && console.log("STARTING", performance.now(), evt.data.generate);

      currFrameIdx = 0;

      let currFps = NaN;

      const { args: blueprintArgs, imageData }: { args: BlueprintArgs; imageData: Uint8Array | ArrayBufferCls | File } = evt.data.generate;
      const { imageArgs, outputFormat } = blueprintArgs;
      const useJsDecodedVideo = imageArgs.mimeType.startsWith("video/");
      const useSparseDecoding = imageArgs.targetFps <= 10;

      let videoInit: Promise<unknown> = Promise.resolve();

      try {
        if (blueprintArgs.streamingDownload) {
          waitForWriterReady();
        }

        const prefix = FILE_PREFIX_MAP[outputFormat as keyof typeof FILE_PREFIX_MAP];
        if (!prefix) throw new Error(`Unknown output format: ${outputFormat}`);

        const filename = `blueprint.${prefix}`;

        writerPort.postMessage({
          writerArgs: {
            type: "start",
            filename,
            streamingDownload: blueprintArgs.streamingDownload,
            dryRun: blueprintArgs.dryRun,
          },
        });

        await writerReady;

        const inputData =
          imageData instanceof File && !useJsDecodedVideo
            ? { byteLength: imageData.size }
            : imageData instanceof ArrayBufferCls
              ? new Uint8Array(imageData)
              : null;

        const { imageArgs } = blueprintArgs;

        if (imageArgs.mimeType.startsWith("video/")) {
          videoInit = videoRequest("init", {
            file: new Blob([imageData as File]),
            dimensions: imageArgs.outDim!,
            targetFps: imageArgs.targetFps,
            maxBufferedFrames: 4,
          });
        }

        await wasmReadyPromises.initThreads;
        await wasmReadyPromises.setCombPosData;

        import.meta.env.DEV && console.log("HERE", performance.now());

        __ABORT__ = null;

        const reader = new FileReaderSync();
        const blueprintMetadata = await run_blueprint(blueprintArgs, {
          getDataLen: () => inputData?.byteLength ?? 0,
          getData(from, to) {
            if (__ABORT__) throw "Aborted";

            if (useJsDecodedVideo) throw new Error("No data to pass through when using JS decoding");
            if (imageData instanceof File) return new Uint8Array(reader.readAsArrayBuffer(imageData.slice(from, to)));
            if (!(inputData instanceof Uint8Array)) throw new Error("Expected inputData to be instanceof Uint8Array");
            return inputData.slice(from, to);
          },
          onChunk(data) {
            if (__ABORT__) throw "Aborted";

            return new Promise((resolve, reject) => {
              try {
                const id = nextWriteId++;
                pendingWrites.set(id, { resolve, reject });
                writerPort.postMessage({ writerArgs: { chunk: { id, data } } }, [data.buffer]);
              } catch (e) {
                console.error(e);
                reject(e);
              }
            });
          },
          async onFrame({ frame, dimensions }) {
            if (__ABORT__) throw "Aborted";

            await __state.pause.waitWhilePaused();

            try {
              const { canvas, ctx, sourceCanvas, sourceCtx } = state;
              if (!canvas || !ctx || !sourceCanvas || !sourceCtx) return;

              const [width, height] = dimensions;
              if (sourceCanvas.width !== width || sourceCanvas.height !== height) {
                Object.assign(sourceCanvas, { width, height });
              }

              const imageData = (() => {
                let imageData;

                if (isInstanceOf(frame.buffer, () => SharedArrayBuffer)) {
                  const buffer = new Uint8ClampedArray(frame.buffer, frame.byteOffset, frame.byteLength);
                  imageData = new ImageData(width, height);
                  imageData.data.set(buffer);
                } else {
                  const buffer = new Uint8ClampedArray(frame.buffer, frame.byteOffset, frame.byteLength);
                  imageData = new ImageData(buffer, width, height);
                }
                return imageData;
              })();

              sourceCtx.putImageData(imageData, 0, 0);

              const rotation = imageArgs.rotate === "none" ? 0 : 360 - parseInt(imageArgs.rotate.match(/\d+/)![0]);
              const swap = rotation === 90 || rotation === 270;
              const outWidth = swap ? height : width;
              const outHeight = swap ? width : height;

              if (canvas.width !== outWidth || canvas.height !== outHeight) {
                canvas.width = outWidth;
                canvas.height = outHeight;
              }

              ctx.setTransform(1, 0, 0, 1, 0, 0);
              ctx.clearRect(0, 0, outWidth, outHeight);
              ctx.translate(outWidth / 2, outHeight / 2);

              appPort.postMessage({ dimensions: { dimensions: [outWidth, outHeight] } });

              if (imageArgs.flip !== "none") {
                const flipMap: Record<string, [number, number]> = { both: [-1, -1], x: [-1, 1], y: [1, -1] };
                ctx.scale(...flipMap[imageArgs.flip]);
              }
              if (rotation % 360 !== 0) {
                ctx.rotate((rotation * Math.PI) / 180);
              }

              ctx.drawImage(sourceCanvas, -width / 2, -height / 2);
            } catch (e) {
              console.error(e);
              throw e;
            }
          },
          async getNextFrame({ inBuffer, dimensions, highQualityResampling, targetFps, useSparseDecoding: useSparse = useSparseDecoding }) {
            if (__ABORT__) throw "Aborted";

            await __state.pause.waitWhilePaused();

            if (!targetFps) throw RangeError(`Invalid targetFps: ${targetFps}`);
            if (!dimensions) throw TypeError(`Invalid dimensions: ${dimensions}`);

            await videoInit;

            if (targetFps !== currFps) {
              await videoRequest("set-fps", { targetFps });
              targetFps = currFps;
            }

            // If the WASM memory is not a SharedArrayBuffer, we will need a temporary intermediate buffer
            // We'll send that buffer to the video worker, and then we'll write from that buffer into WASM memory.
            // Otherwise the video worker can directly write into the SharedArrayBuffer
            const useProxyBuf = !isInstanceOf(inBuffer.buffer, () => SharedArrayBuffer);
            const buf = useProxyBuf ? new Uint8Array(inBuffer.byteLength) : inBuffer;

            // Request the next frame from the video worker.
            const [result, transfer] = await videoRequest(
              "get-frame",
              {
                consumedIndex: currFrameIdx > 0 ? currFrameIdx - 1 : undefined,
                dimensions,
                highQualityResampling,
                index: currFrameIdx,
                len: buf.byteLength,
                memory: buf.buffer,
                ptr: buf.byteOffset,
                transform: false
                  ? undefined
                  : {
                      flipX: imageArgs.flip === "x" || imageArgs.flip === "both",
                      flipY: imageArgs.flip === "y" || imageArgs.flip === "both",
                      rotation: +imageArgs.rotate.match(/\d+$/)! as 0 | 90 | 180 | 270,
                    },
              },
              useProxyBuf ? [buf.buffer] : [],
            );

            if (useProxyBuf && transfer[0] instanceof ArrayBuffer) {
              // Set the target slice of WASM linear memory to the image data buffer
              new Uint8Array(inBuffer.buffer, inBuffer.byteOffset, inBuffer.byteLength).set(new Uint8Array(transfer[0]));
            }

            if (result.isFinished) return { isFinished: true };

            currFrameIdx++;

            return { isFinished: false, timestamp: result.timestamp!, duration: result.duration! };
          },
          shouldPreview() {
            if (__ABORT__) throw "Aborted";

            try {
              appPort.postMessage({ shouldShowPreview: { showPreview: state.shouldShowPreview } });
              return state.shouldShowPreview;
            } catch (e) {
              console.error(e);
              throw e;
            }
          },
          async resetGenerator() {
            if (useJsDecodedVideo) {
              currFrameIdx = 0;
              await videoRequest("reset");
            }
          },
          async finish() {
            console.log(pendingWrites);
          },
        });

        appPort.postMessage({ blueprintMetadata });
        writerPort.postMessage({ writerArgs: { type: "done" } });
        await videoRequest("dispose");
      } catch (e) {
        console.error(e);
        appPort.postMessage({ error: e?.toString() ?? String(e) });
        writerPort.postMessage({ error: e?.toString() ?? String(e) });
      } finally {
        await videoRequest("dispose");
      }
    } else if (evt.data.signalPreset) {
      const { args, raw } = evt.data.signalPreset;
      raw && set_signal_data(raw);
      args && set_signal_data_args(args);
    } else if (evt.data === "app-reload") {
      __ABORT__ = true;
    } else if (evt.data.pause) {
      const { pause } = evt.data.pause;
      __state.pause.setPaused(pause);
    } else {
      console.error("Worker: Unhandled message", evt.data);
    }
  };
}
