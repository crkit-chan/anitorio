/*! streamsaver. MIT License. Jimmy Wärting <https://jimmy.warting.se/opensource> */

/* global chrome location ReadableStream define MessageChannel TransformStream */

const global = window;
if (!global.HTMLElement) console.warn("streamsaver is meant to run on browsers main thread");

interface CustomPopupElement extends EventTarget, Pick<Window, "postMessage"> {
  frame: Window | null;
  loaded: boolean;
  isIframe: boolean;
  isPopup: boolean;
  remove(): void;
}
interface CustomIFrameElement extends HTMLIFrameElement, Pick<Window, "postMessage"> {
  loaded: boolean;
  isIframe: true;
}

let mitmTransporter: CustomIFrameElement | CustomPopupElement | null = null;
let supportsTransferable = false;

const ponyfill = (global as unknown as any).WebStreamsPolyfill || {};
const isSecureContext = global.isSecureContext;
// TODO: Must come up with a real detection test (#69)
let useBlobFallback =
  /constructor/i.test(global.HTMLElement?.toString() ?? "") ||
  ("safari" in global && !!global.safari) ||
  ("WebKitPoint" in global && !!global.WebKitPoint);
const downloadStrategy = isSecureContext || "MozAppearance" in document.documentElement.style ? "iframe" : "navigate";

type StreamSaver = {
  createWriteStream: typeof createWriteStream;
  WritableStream: typeof WritableStream;
  supported: boolean;
  version: { full: string; major: number; minor: number; dot: number };
  mitm: string;
  readonly TransformStream?: typeof TransformStream;
};

const streamSaver: StreamSaver = {
  createWriteStream,
  mitm: "https://jimmywarting.github.io/StreamSaver.js/mitm.html?version=2.0.0",
  supported: true,
  version: { full: "2.0.5", major: 2, minor: 0, dot: 5 },
  WritableStream: global.WritableStream || ponyfill.WritableStream,
};

/**
 * create a hidden iframe and append it to the DOM (body)
 *
 * @param  {string} src page to load
 * @return {HTMLIFrameElement} page to load
 */
function makeIframe(src: string): CustomIFrameElement {
  if (!src) throw new Error("meh");
  const iframe = document.createElement("iframe") as CustomIFrameElement;
  iframe.hidden = true;
  iframe.src = src;
  iframe.loaded = false;
  iframe.name = "iframe";
  iframe.isIframe = true;
  iframe.postMessage = (...args) => (iframe.contentWindow!.postMessage as unknown as any)(...args);
  iframe.addEventListener("load", () => (iframe.loaded = true), { once: true });
  document.body.appendChild(iframe);
  return iframe;
}

/**
 * create a popup that simulates the basic things
 * of what a iframe can do
 *
 * @param  {string} src page to load
 * @return {object}     iframe like object
 */
function makePopup(src: string): CustomPopupElement {
  const options = "width=200,height=100";
  const delegate = document.createDocumentFragment();
  const popup: CustomPopupElement = {
    frame: global.open(src, "popup", options),
    loaded: false,
    isIframe: false,
    isPopup: true,
    remove() {
      popup.frame?.close();
    },
    addEventListener(...args) {
      return delegate.addEventListener(...args);
    },
    dispatchEvent(...args) {
      return delegate.dispatchEvent(...args);
    },
    removeEventListener(...args) {
      return delegate.removeEventListener(...args);
    },
    postMessage(...args) {
      return (popup.frame!.postMessage as unknown as any)(...args);
    },
  };

  function onReady(evt: WindowEventMap["message"]) {
    if (evt.source === popup.frame) {
      popup.loaded = true;
      global.removeEventListener("message", onReady);
      popup.dispatchEvent(new Event("load"));
    }
  }

  global.addEventListener("message", onReady);

  return popup;
}

try {
  // We can't look for service worker since it may still work on http
  new Response(new ReadableStream());
  if (isSecureContext && !("serviceWorker" in navigator)) {
    useBlobFallback = true;
  }
} catch (err) {
  useBlobFallback = true;
}

useBlobFallback && console.warn("Using blob fallback");

try {
  // Transferable stream was first enabled in chrome v73 behind a flag
  const { readable } = new TransformStream();
  const mc = new MessageChannel();
  mc.port1.postMessage(readable, [readable]);
  mc.port1.close();
  mc.port2.close();
  supportsTransferable = true;
  // Freeze TransformStream object (can only work with native)
  Object.defineProperty(streamSaver, "TransformStream", { configurable: false, writable: false, value: TransformStream });
} catch {}

function loadTransporter() {
  mitmTransporter ??= isSecureContext ? makeIframe(streamSaver.mitm) : makePopup(streamSaver.mitm);
}

interface CreateWriteStreamOptions extends Pick<QueuingStrategy, "highWaterMark"> {
  pathname?: string | null;
  size?: number;
  readableStrategy?: QueuingStrategy;
  writableStrategy?: QueuingStrategy;
}

function createWriteStream(filename: string, size: number, options: CreateWriteStreamOptions): WritableStream<Uint8Array>;
function createWriteStream(filename: string, options: CreateWriteStreamOptions, size: number): WritableStream<Uint8Array>;
function createWriteStream(filename: string, options: CreateWriteStreamOptions): WritableStream<Uint8Array>;

/**
 * @param  {string} filename filename that should be used
 * @param  {object} options  [description]
 * @param  {number} size     deprecated
 * @return {WritableStream<Uint8Array>}
 */
function createWriteStream(
  filename: string,
  options: CreateWriteStreamOptions | number,
  size?: number | CreateWriteStreamOptions,
): WritableStream<Uint8Array> {
  let opts: CreateWriteStreamOptions = {
    pathname: null,
    writableStrategy: undefined,
    readableStrategy: undefined,
  };

  let bytesWritten = 0; // by StreamSaver.js (not the service worker)
  let downloadUrl: string | null = null;
  let channel: MessageChannel | null = null;
  let ts = null;

  // normalize arguments
  if (Number.isFinite(options)) {
    [size, options] = [options as number, size as CreateWriteStreamOptions];

    console.warn("[StreamSaver] Deprecated pass an object as 2nd argument when creating a write stream");
    opts.size = size;
    opts.writableStrategy = options as QueuingStrategy;
  } else if (options && !(typeof options === "number") && options.highWaterMark) {
    console.warn("[StreamSaver] Deprecated pass an object as 2nd argument when creating a write stream");
    opts.size = size as number;
    opts.writableStrategy = options as QueuingStrategy;
  } else {
    opts = (options as CreateWriteStreamOptions) || {};
  }
  if (!useBlobFallback) {
    loadTransporter();

    channel = new MessageChannel();

    // Make filename RFC5987 compatible
    filename = encodeURIComponent(filename.replace(/\//g, ":")).replace(
      /[!'()*]/g,
      (char) => `%${char.charCodeAt(0).toString(16).toUpperCase()}`,
    );

    const response = {
      transferringReadable: supportsTransferable,
      pathname: opts.pathname || Math.random().toString().slice(-6) + "/" + filename,
      headers: {
        "Content-Type": "application/octet-stream; charset=utf-8",
        "Content-Disposition": "attachment; filename*=UTF-8''" + filename,
        ...(opts.size && { "Content-Length": opts.size }),
      },
    };

    const args: [unknown, string, Transferable[]?] = [response, "*", [channel.port2]];

    if (supportsTransferable) {
      ts = new streamSaver.TransformStream!(
        (downloadStrategy !== "iframe" && {
          // This transformer & flush method is only used by insecure context.
          transform(chunk, controller) {
            if (!(chunk instanceof Uint8Array)) throw new TypeError("Can only write Uint8Arrays");

            bytesWritten += chunk.length;
            controller.enqueue(chunk);

            if (downloadUrl) {
              location.href = downloadUrl;
              downloadUrl = null;
            }
          },
          flush() {
            downloadUrl && (location.href = downloadUrl);
          },
        }) ||
          undefined,
        opts.writableStrategy,
        opts.readableStrategy,
      );
      const readableStream = ts.readable;

      channel.port1.postMessage({ readableStream }, [readableStream]);
    }

    channel.port1.onmessage = (evt) => {
      // Service worker sent us a link that we should open.
      if (evt.data.download) {
        // Special treatment for popup...
        if (downloadStrategy === "navigate") {
          mitmTransporter!.remove();
          mitmTransporter = null;
          if (bytesWritten) {
            location.href = evt.data.download;
          } else {
            downloadUrl = evt.data.download;
          }
        } else {
          if ("isPopup" in mitmTransporter! && mitmTransporter!.isPopup) {
            mitmTransporter!.remove();
            mitmTransporter = null;
            // Special case for firefox, they can keep sw alive with fetch
            if (downloadStrategy === "iframe") {
              makeIframe(streamSaver.mitm);
            }
          }

          // We never remove this iframes b/c it can interrupt saving
          makeIframe(evt.data.download);
        }
      } else if (evt.data.abort) {
        chunks = [];
        channel!.port1.postMessage("abort"); //send back so controller is aborted
        channel!.port1.onmessage = null;
        channel!.port1.close();
        channel!.port2.close();
        channel = null;
      }
    };

    if (mitmTransporter!.loaded) {
      mitmTransporter!.postMessage(...args);
    } else {
      mitmTransporter!.addEventListener("load", () => mitmTransporter!.postMessage(...args), { once: true });
    }
  }

  let chunks: Uint8Array[] = [];

  return (
    (!useBlobFallback && ts && ts.writable) ||
    new streamSaver.WritableStream(
      {
        write(chunk) {
          if (!(chunk instanceof Uint8Array)) throw new TypeError("Can only write Uint8Arrays");
          if (useBlobFallback) {
            // Safari... The new IE6
            // https://github.com/jimmywarting/StreamSaver.js/issues/69
            //
            // even though it has everything it fails to download anything
            // that comes from the service worker..!
            chunks.push(chunk);
            return;
          }

          // is called when a new chunk of data is ready to be written
          // to the underlying sink. It can return a promise to signal
          // success or failure of the write operation. The stream
          // implementation guarantees that this method will be called
          // only after previous writes have succeeded, and never after
          // close or abort is called.

          // TODO: Kind of important that service worker respond back when
          // it has been written. Otherwise we can't handle backpressure
          // EDIT: Transferable streams solves this...
          channel!.port1.postMessage(chunk);
          bytesWritten += chunk.length;

          if (downloadUrl) {
            location.href = downloadUrl;
            downloadUrl = null;
          }
        },
        close() {
          if (useBlobFallback) {
            const blob = new Blob(
              chunks.map((chunk) => new Uint8Array(chunk.buffer as ArrayBuffer, chunk.byteOffset, chunk.byteLength)),
              { type: "application/octet-stream; charset=utf-8" },
            );
            const link = document.createElement("a");
            link.href = URL.createObjectURL(blob);
            link.download = filename;
            link.click();
          } else {
            channel!.port1.postMessage("end");
          }
        },
        abort() {
          chunks = [];
          channel!.port1.postMessage("abort");
          channel!.port1.onmessage = null;
          channel!.port1.close();
          channel!.port2.close();
          channel = null;
        },
      },
      opts.writableStrategy,
    )
  );
}

export default streamSaver;
