/// <reference lib="webworker" />
const scope = self as DedicatedWorkerGlobalScope;

type ResizeRequest = {
  frame: VideoFrame;
  generation: number;
  height: number;
  highQuality: boolean;
  index: number;
  type: "resize";
  width: number;
};

let canvas: OffscreenCanvas | null = null;
let context: OffscreenCanvasRenderingContext2D | null = null;

function configureCanvas(width: number, height: number) {
  if (!canvas) {
    canvas = new OffscreenCanvas(width, height);
    context = canvas.getContext("2d", { colorSpace: "srgb", willReadFrequently: true });
    if (!context) throw new Error("Failed to create resize context");
  } else if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }

  return context!;
}

scope.onmessage = async ({ data }: MessageEvent<ResizeRequest>) => {
  const { index, generation, frame, width, height, highQuality } = data;

  let bitmap: ImageBitmap | undefined;

  try {
    const ctx = configureCanvas(width, height);

    bitmap = await createImageBitmap(frame, {
      resizeWidth: width,
      resizeHeight: height,
      resizeQuality: highQuality ? "high" : "pixelated",
    });
    ctx.drawImage(bitmap, 0, 0);

    const pixels = ctx.getImageData(0, 0, width, height, { colorSpace: "srgb", pixelFormat: "rgba-unorm8" }).data;
    const buffer = new Uint8Array(pixels).buffer; // Make an independently transferable buffer.
    scope.postMessage({ index, generation, pixels: buffer }, [buffer]);
  } catch (error) {
    scope.postMessage({ index, generation, error: error instanceof Error ? error.message : String(error) });
  } finally {
    bitmap?.close();
    frame.close();
  }
};

export {};
