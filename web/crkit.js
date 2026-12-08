export const DEFAULT_CHAR_WIDTH = 1.8;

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
export async function imageDataFromUrl(url, { maxWidth = 500, scaleFactor = 1 } = {}) {
  if (!Number.isInteger(maxWidth) || maxWidth < 1) {
    throw new RangeError(`Expected maxWidth to be an integer >= 1, got '${maxWidth}'`);
  } else if (!Number.isInteger(scaleFactor) || scaleFactor < 1) {
    throw new RangeError(`Expected scaleFactor to be an integer >= 1, got '${scaleFactor}'`);
  }

  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = url;

  await image.decode();

  const width = Math.max(1, Math.floor(Math.min(image.naturalWidth, maxWidth) / scaleFactor));
  const height = Math.max(1, Math.floor((image.naturalHeight * width) / image.naturalWidth));

  return resizeImage(image, width, height);
}

/**
 * Resizes an image with anti-aliasing and returns its pixel data.
 *
 * Uses Pica with Lanczos3 when available, falling back to native canvas
 * resizing if Pica is unavailable or fails.
 *
 * @param {CanvasImageSource} image - Source image.
 * @param {number} width - Target width in pixels.
 * @param {number} height - Target height in pixels.
 * @returns {Promise<ImageData>}
 */
export async function resizeImage(image, width, height) {
  const canvas = document.createElement("canvas");
  Object.assign(canvas, { width, height });

  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (ctx === null) throw new Error("Failed to create 2D canvas context");

  try {
    const { default: pica } = await import("pica");
    await pica().resize(image, canvas, { filter: "lanczos3" });
  } catch (e) {
    console.warn(`Pica resizing failed: '${e}'\nUsing native canvas resizing. Expect differences in resampling quality.`);

    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(image, 0, 0, width, height);
  }

  return ctx.getImageData(0, 0, width, height, { colorSpace: "srgb" });
}

/**
 * Prints ImageData to the console using CSS linear gradients.
 *
 * Each character represents one vertical pixel column. Its background
 * is a vertical gradient containing the colours of that column.
 *
 * @param {ImageData} imageData - Image pixel data to print.
 * @param {Object} [options]
 * @param {boolean} [options.includeAlpha=false] - Whether to preserve transparency.
 * @param {number} [options.scaleFactor=1] - Display scaling factor.
 */
export function printImageData(imageData, { includeAlpha = false, scaleFactor = 1 } = {}) {
  if (!Number.isInteger(scaleFactor) || scaleFactor < 1) {
    throw new RangeError(`Expected scaleFactor to be an integer >= 1, got '${scaleFactor}'`);
  }

  const { data, width, height } = imageData;
  const styles = [];

  // We use CSS hexadecimal colours for brevity
  for (let x = 0; x < width; x++) {
    const stops = [];

    if (includeAlpha) {
      for (let y = 0; y < height; y++) {
        const i = (y * width + x) * 4;
        const hex = ((data[i] << 24) | (data[i + 1] << 16) | (data[i + 2] << 8) | data[i + 3]) >>> 0;

        stops.push(`#${hex.toString(16).padStart(8, "0")}`);
      }
    } else {
      for (let y = 0; y < height; y++) {
        const i = (y * width + x) * 4;
        const hex = (data[i] << 16) | (data[i + 1] << 8) | data[i + 2];

        stops.push(`#${hex.toString(16).padStart(6, "0")}`);
      }
    }

    styles.push(
      `display:inline-block;` +
        `font-size:${DEFAULT_CHAR_WIDTH * scaleFactor}px;` +
        `line-height:${scaleFactor * height}px;` +
        `background:linear-gradient(to bottom,${stops.join(",")});`,
    );
  }

  console.log("%c ".repeat(width), ...styles);
}

export async function showCrkitImage() {
  // Setup the image data
  const URL = "https://raw.githubusercontent.com/crkit-chan/anime-bgs/refs/heads/main/Clean/bg%20-%20Copy.jpg";
  const imageData = await imageDataFromUrl(URL, { maxWidth: 300 });

  // Actually print the image data
  printImageData(imageData, { scaleFactor: 1 });
}
