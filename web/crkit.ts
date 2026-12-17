/**
 * Loads an image from a URL and converts it into ImageData.
 *
 * @param {string} url - URL of the image to load. Must support CORS.
 * @param {Object} [options]
 * @param {number} [options.maxWidth=500] - Maximum image width before downsampling.
 * @param {number} [options.scaleFactor=1] - Downsampling factor. Higher values
 *                                            reduce the output resolution.
 * @returns {Promise<ImageData>}
 */
export async function imageDataFromUrl(
  url: string,
  { maxWidth = 500, scaleFactor = 1 }: { maxWidth?: number; scaleFactor?: number } = {},
): Promise<ImageData> {
  if (!Number.isInteger(maxWidth) || maxWidth < 1) {
    throw new RangeError(`Expected maxWidth to be an integer >= 1, got '${maxWidth}'`);
  } else if (!Number.isInteger(scaleFactor) || scaleFactor < 1) {
    throw new RangeError(`Expected scaleFactor to be an integer >= 1, got '${scaleFactor}'`);
  }

  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = url;

  await image.decode();

  return resizeImage(image, ...resizeDimensions([image.naturalWidth, image.naturalHeight], { maxWidth }));
}

export function resizeDimensions(
  [width, height]: [number, number],
  { maxWidth, maxHeight }: { maxWidth?: number; maxHeight?: number } = {},
): [width: number, height: number] {
  let outDim: [number, number] = [NaN, NaN];

  if (maxWidth) {
    outDim[0] = Math.max(1, Math.floor(Math.min(width, maxWidth)));
    outDim[1] = Math.max(1, Math.floor((height * outDim[0]) / width));
  }

  return outDim;
}

/**
 * Resizes an image with anti-aliasing and returns its pixel data.
 *
 * Uses Pica with Lanczos3 when available, falling back to native canvas
 * resizing if Pica is unavailable or fails.
 *
 * @param {CanvasImageSource | ImageData} image - Source image.
 * @param {number} width - Target width in pixels.
 * @param {number} height - Target height in pixels.
 * @returns {Promise<ImageData>}
 */
export async function resizeImage(
  image: HTMLImageElement | HTMLCanvasElement | ImageBitmap | OffscreenCanvas | ImageData,
  width: number,
  height: number,
): Promise<ImageData> {
  const canvas = document.createElement("canvas");
  Object.assign(canvas, { width, height });

  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (ctx === null) throw new Error("Failed to create 2D canvas context");

  try {
    if (image instanceof ImageData) throw null;
    const { default: pica } = await import("pica");
    await pica().resize(image, canvas, { filter: "lanczos3" });
  } catch (e) {
    if (image instanceof ImageData) {
      const bitmap = await createImageBitmap(image);

      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(bitmap, 0, 0, width, height);

      bitmap.close();
    } else {
      ctx.drawImage(image, 0, 0, width, height);
    }
  }

  return ctx.getImageData(0, 0, width, height, { colorSpace: "srgb" });
}

export function printImageData(
  imageData: ImageData,
  { scaleFactor = 1, batchPixels = 5000, maxStyleLength = 9999, bufferType = "image/png", includeAlpha = false } = {},
) {
  if ("screenshot" in console && typeof console.screenshot === "function") {
    try {
      console.screenshot(imageData);
      return;
    } catch {}
  }

  const DEFAULT_CHAR_WIDTH = 1.8;

  if (!Number.isInteger(scaleFactor) || scaleFactor < 1) throw new RangeError(`Expected scaleFactor >= 1, got '${scaleFactor}'`);
  if (!Number.isInteger(batchPixels) || batchPixels < 1) throw new RangeError(`Expected batchPixels >= 1, got '${batchPixels}'`);
  if (!Number.isInteger(maxStyleLength) || maxStyleLength < 1)
    throw new RangeError(`Expected maxStyleLength >= 1, got '${maxStyleLength}'`);

  const { width, height } = imageData;
  const styles = [];
  const format = [];

  const batchWidth = Math.max(1, Math.floor(batchPixels / height));
  const canvas = document.createElement("canvas");
  canvas.height = height;

  const ctx = canvas.getContext("2d")!;
  const prefix =
    `display:inline-block;` +
    `font-size:${DEFAULT_CHAR_WIDTH * scaleFactor}px;` +
    `line-height:${height * scaleFactor}px;` +
    `background-image:url("`;

  const suffix = `");`;
  const overhead = prefix.length + suffix.length;

  let totalTime = 0;
  let x = 0;
  let nextWidth = batchWidth;

  while (x < width) {
    let currentWidth = Math.min(nextWidth, width - x);
    let style;

    while (true) {
      canvas.width = currentWidth;

      // Directly copy the relevant region, clipping everything else.
      ctx.putImageData(imageData, -x, 0);

      const t1 = performance.now();
      const dataUrl = canvas.toDataURL(bufferType);
      totalTime += performance.now() - t1;
      style = prefix + dataUrl + suffix;

      if (style.length <= maxStyleLength) break;
      if (currentWidth === 1) {
        throw new RangeError(`A single column exceeds maxStyleLength (${style.length} > ${maxStyleLength})`);
      }

      currentWidth = Math.max(1, Math.floor(currentWidth / 2));
    }

    styles.push(style);
    format.push(`%c${" ".repeat(currentWidth)}`);

    x += currentWidth;

    // Estimate the next batch size from the previous encoding.
    nextWidth = Math.max(
      1,
      Math.min(batchWidth, Math.floor(((currentWidth * (maxStyleLength - overhead)) / (style.length - overhead)) * 0.95)),
    );
  }

  // console.log(totalTime);
  console.log(format.join(""), ...styles);
}

export async function showCrkit() {
  // Setup the image data
  const URL = `${import.meta.env.BASE_URL}assets/crkit.jpg`;
  const imageData = await imageDataFromUrl(URL, { maxWidth: 300 });

  // Actually print the image data
  printImageData(imageData, { scaleFactor: 1 });
}
