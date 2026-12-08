import type { BlueprintArgs, InitOutput } from "@/../pkg/anitorio_wasm";
import { WASM_BUILD_ARGS } from "@/../pkg/build-info";
import { BASE_URL, nullify } from "@/utils";

const scope = self as unknown as DedicatedWorkerGlobalScope;

const FILE_PREFIX_MAP = { blueprint: "txt", json: "json", rawCompressed: "zlib" } as const;
let wasm: InitOutput | null = null;
let WasmTracingAllocator: (typeof import("@/wasm-tracing-allocator/hooks"))["WasmTracingAllocator"] | null = null;

let appPort: MessagePort;
let videoPort: MessagePort;
let writerPort: MessagePort;

type VideoWorkerResponse<T = unknown> = { id: number; result?: T; error?: string };

let nextRequestId = 0;
const pending = new Map<number, { resolve(value: any): void; reject(error: Error): void }>();

function videoRequest<T>(type: string, data?: unknown): Promise<T> {
  const id = nextRequestId++;
  return new Promise<T>((resolve, reject) => {
    pending.set(id, { resolve, reject });
    videoPort.postMessage({ id, type, data });
  });
}

scope.onmessage = (evt) => {
  if (evt.data.ports) ({ appPort, videoPort, writerPort } = evt.data.ports);
  else if (evt.data === "start") main();
};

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
    if (WASM_BUILD_ARGS.includes("--profiling")) {
      ({ WasmTracingAllocator } = await import("@/wasm-tracing-allocator/hooks"));

      if (false) {
        const u = new URL(import.meta.url);
        const BASE_PATH = [u.origin, u.pathname.split("/").filter((v) => !!v)[0], "pkg"].join("/");

        function cleanWasmStack(stack?: string): string {
          if (!stack) return "";
          return (
            stack
              .split("\n")
              .map((line) => line.trim())
              .filter(Boolean)
              // Remove generated runtime frames
              .filter((line) => !/wasm_bindgen|js_sys::futures|externref shim/.test(line))
              // Remove WASM module paths and function indexes
              .map((line) => line.replace(/^.*?\.wasm\./, "").replace(/@.*$/, ""))
              // Remove Rust crate disambiguator hashes
              .map((line) => line.replace(/\[[0-9a-f]{16}\]/g, ""))
              .filter((line) => !/wasm_tracing_allocator::hooks::on_(?:alloc|dealloc|realloc)/.test(line))
              .filter((line) => !/<js_sys::futures::queue::QueueState>::run_all/.test(line))
              .filter((line) => !/<js_sys::futures::queue::Queue>::new()/.test(line))
              .join("\n")
              .replaceAll("::{closure#0}", "()")
          );
        }

        WasmTracingAllocator?.addListener("alloc", ({ size, getStack }) => {
          // if (size > 100000) {
          //   const stack = getStack()
          //     ?.replaceAll(BASE_PATH, "")
          //     .split("\n")
          //     .filter((v) => /anitorio_wasm/.test(v) && !/anitorio_wasm.js/.test(v))
          //     .join("\n");
          //   console.log(formatFileSize(+size), cleanWasmStack(stack));
          // }
          const wasmMemoryUsage = {
            bytes: wasm?.memory.buffer.byteLength ?? 0,
            commited: WasmTracingAllocator?.getTotalAllocated(),
          };
          appPort.postMessage({ wasmMemoryUsage });
        });
        WasmTracingAllocator?.addListener("dealloc", ({ size, getStack }) => {
          // if (size > 100000) {
          //   const stack = getStack()
          //     ?.replaceAll(BASE_PATH, "")
          //     .split("\n")
          //     .filter((v) => /anitorio_wasm/.test(v) && !/anitorio_wasm.js/.test(v))
          //     .join("\n");
          //   console.log(formatFileSize(-size), cleanWasmStack(stack));
          // }
          const wasmMemoryUsage = {
            bytes: wasm?.memory.buffer.byteLength ?? 0,
            commited: WasmTracingAllocator?.getTotalAllocated(),
          };
          appPort.postMessage({ wasmMemoryUsage });
        });
      }
    }

    setInterval(() => {
      const bytes = wasm?.memory.buffer.byteLength ?? 0;
      const wasmMemoryUsage = { bytes, commited: WasmTracingAllocator?.getTotalAllocated() };
      if (!WasmTracingAllocator && bytes === prevMemoryUsage) return;

      prevMemoryUsage = bytes;
      appPort.postMessage({ wasmMemoryUsage });
    }, 50);

    const { default: init, init: prepare_wasm, set_callbacks, set_comb_pos_data } = await import("@/../pkg/anitorio_wasm.js");
    wasm = await init();

    prepare_wasm();
    set_callbacks({
      onProgress: (percentage: number, status: string) => appPort.postMessage({ progress: { percentage, status } }),
      onLampGroup: (percentage) => appPort.postMessage({ lampProgress: { percentage } }),
      setIsPreview: (isPreview) => appPort.postMessage({ isPreview: { isPreview } }),
      setDownloadSize: (size) => appPort.postMessage({ downloadSize: { bytes: size } }),
      setColorCounts: (colorCounts) => appPort.postMessage({ colorCounts }),
    });

    wasmReadyPromises.setCombPosData = (async () => {
      const data = await fetch(`${BASE_URL}assets/data/combinator-positions.json`).then((v) => v.arrayBuffer());
      set_comb_pos_data(new Uint8Array(data));
    })();
  })();

  function logWasmAllocationInfo() {
    WasmTracingAllocator?.dumpLiveAllocations({
      keyLabel: "Allocation function",
      valueLabel: "Memory (MiB)",
      // getKey(allocation: { stack: string }) {
      //   const frame = allocation.stack.split("\n").find((line) => line.includes("anitorio_wasm.wasm."));
      //   const first = frame?.split("@")[0];
      //   return first?.replace("anitorio_wasm.wasm.", "").replace(/\[[a-f0-9]{16}\]/g, "") ?? "Unknown";
      // },
      getValue: (allocation: { size: number }) => allocation.size / 1024 / 1024,
    });
  }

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
      request.resolve(data.result);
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

    const { run_blueprint, set_signal_data } = await import("@/../pkg/anitorio_wasm");

    if (evt.data.nThreads) {
      wasmReadyPromises.initThreads ??= (async () => {
        const { nThreads } = evt.data;
        const { init_rayon } = await import("@/../pkg/anitorio_wasm");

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
      console.log("STARTING", performance.now());

      currFrameIdx = 0;

      let currFps = NaN;

      const { args: blueprintArgs, imageData }: { args: BlueprintArgs; imageData: Uint8Array | SharedArrayBuffer | File } =
        evt.data.generate;
      const { imageArgs, outputFormat } = blueprintArgs;
      const useJsDecodedVideo = imageArgs.mimeType.startsWith("video/");
      const useSparseDecoding = imageArgs.targetFps <= 10;

      let videoInit = Promise.resolve();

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
            : imageData instanceof SharedArrayBuffer
              ? new Uint8Array(imageData)
              : null;

        const { imageArgs } = blueprintArgs;

        if (imageArgs.mimeType.startsWith("video/")) {
          videoInit = videoRequest("init", {
            file: new Blob([imageData as File]),
            dimensions: imageArgs.dimensions!,
            targetFps: imageArgs.targetFps,
            maxBufferedFrames: 4,
          });
        }

        await wasmReadyPromises.initThreads;
        await wasmReadyPromises.setCombPosData;

        console.log("HERE", performance.now());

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
                throw e;
              }
            });
          },
          async onFrame({ frame, dimensions }) {
            if (__ABORT__) throw "Aborted";

            try {
              const { canvas, ctx, sourceCanvas, sourceCtx } = state;
              if (!canvas || !ctx || !sourceCanvas || !sourceCtx) return;

              const [width, height] = dimensions;
              if (sourceCanvas.width !== width || sourceCanvas.height !== height) {
                Object.assign(sourceCanvas, { width, height });
              }

              const imageData = new ImageData(new Uint8ClampedArray(frame), width, height);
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

            await videoInit;

            if (targetFps !== currFps) {
              await videoRequest("set-fps", { targetFps });
              targetFps = currFps;
            }

            const result = await videoRequest<{ isFinished: boolean; timestamp?: number; duration?: number }>("get-frame", {
              index: currFrameIdx,
              consumedIndex: currFrameIdx > 0 ? currFrameIdx - 1 : undefined,
              highQualityResampling,
              memory: inBuffer.memory.buffer as SharedArrayBuffer,
              ptr: inBuffer.ptr,
              len: inBuffer.len,
              dimensions,
            });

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
          jsYield: () => new Promise((resolve) => (syncQ.push(resolve), syncChannel.port2.postMessage(null))),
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
    } else if (evt.data.signalPresetRaw) {
      set_signal_data(evt.data.signalPresetRaw);
    } else if (evt.data === "app-reload") {
      __ABORT__ = true;
    } else {
      console.error("Worker: Unhandled message", evt.data);
    }
  };
}
