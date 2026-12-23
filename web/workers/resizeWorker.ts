/// <reference lib="webworker" />

import type { Transform } from "./videoWorker.ts";

const scope = self as DedicatedWorkerGlobalScope;

type ResizeRequest = {
  frame: VideoFrame;
  generation: number;
  height: number;
  highQuality: boolean;
  index: number;
  transform: Transform;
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

function drawTransformed(
  ctx: OffscreenCanvasRenderingContext2D,
  bitmap: ImageBitmap,
  width: number,
  height: number,
  { flipX, flipY, rotation }: Transform,
) {
  const [outputWidth, outputHeight] = rotation === 90 || rotation === 270 ? [height, width] : [width, height];

  ctx.save();

  ctx.translate(outputWidth / 2, outputHeight / 2);
  ctx.rotate((rotation / 180) * Math.PI);
  ctx.scale(flipX ? -1 : 1, flipY ? -1 : 1);

  ctx.drawImage(bitmap, -width / 2, -height / 2, width, height);

  ctx.restore();
}

scope.onmessage = async ({ data }: MessageEvent<ResizeRequest>) => {
  const { index, generation, frame, width, height, highQuality } = data;

  let bitmap: ImageBitmap | undefined;

  try {
    const rotated = data.transform.rotation === 90 || data.transform.rotation === 270;
    const outputWidth = rotated ? height : width;
    const outputHeight = rotated ? width : height;

    const ctx = configureCanvas(outputWidth, outputHeight);

    bitmap = await createImageBitmap(frame, {
      resizeWidth: width,
      resizeHeight: height,
      resizeQuality: highQuality ? "high" : "pixelated",
    });

    ctx.resetTransform();
    ctx.clearRect(0, 0, outputWidth, outputHeight);

    drawTransformed(ctx, bitmap, width, height, data.transform);

    const pixels = ctx.getImageData(0, 0, outputWidth, outputHeight, { colorSpace: "srgb", pixelFormat: "rgba-unorm8" }).data;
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
