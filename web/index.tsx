import App, { AppApi } from "@/App";
import ResetAllDataButton from "@/components/ResetAllDataButton";
import { ChunkWriter, DefaultFileDBChunkStore } from "@/db";
import "@/index.css";
import { nullify } from "@/utils";
import { ErrorBoundary, Show } from "solid-js";
import { render } from "solid-js/web";
import streamSaver from "streamsaver"; // If unsupported, this will fall back to a polyfill that buffers in RAM

streamSaver.mitm = `${import.meta.env.BASE_URL}streamsaver/mitm.html`;

let refApp: AppApi;

const STREAMSAVER_MITM = new URL(streamSaver.mitm, location.href);
const SCOPE = new URL("./", STREAMSAVER_MITM.href);
const ORIGIN = location.origin.replace(/(^\w+:|^)\/\//, "");

const INITIAL_STATE = Object.freeze({
  chunkWriter: nullify<ChunkWriter>(),
  dbStore: nullify<DefaultFileDBChunkStore>(),
  deleteAllChunksPromise: Promise.resolve(),
  dryRun: false,
  lastFlushPromise: Promise.resolve(),
  streamWriter: nullify<WritableStreamDefaultWriter<Uint8Array<ArrayBufferLike>>>(),
});

let state = { ...INITIAL_STATE };
let downloadFrame!: HTMLIFrameElement;
let downloadUrl: string | null = null;

const videoWorker = new Worker(new URL("./videoWorker.js", import.meta.url), { type: "module", name: "anitorio-video" });
const wasmWorker = new Worker(new URL("./wasmWorker.js", import.meta.url), { type: "module", name: "anitorio-wasm" });

const appWorkerChannel = new MessageChannel();
const wasmVideoChannel = new MessageChannel();
const writerWorkerChannel = new MessageChannel();

videoWorker.postMessage({ ports: { wasmPort: wasmVideoChannel.port2 } }, [wasmVideoChannel.port2]);
wasmWorker.postMessage(
  { ports: { appPort: appWorkerChannel.port2, videoPort: wasmVideoChannel.port1, writerPort: writerWorkerChannel.port1 } },
  [appWorkerChannel.port2, wasmVideoChannel.port1, writerWorkerChannel.port1],
);

videoWorker.postMessage("start");
wasmWorker.postMessage("start");

// Workaround for Firefox to force streamsaver to work
const observer = new PerformanceObserver((list) => {
  for (const entry of list.getEntries() as PerformanceResourceTiming[]) {
    if (entry.responseStatus === 404 && entry.name === downloadUrl) {
      openDownloadWindow();
    }
  }
});
observer.observe({ type: "resource" });

writerWorkerChannel.port2.onmessage = async (evt) => {
  const { writerArgs } = evt.data;
  if (!writerArgs) return;

  if (writerArgs.type === "start") {
    const { dryRun, filename, streamingDownload } = writerArgs;
    const pathname = `${Math.random().toString(36).slice(2)}-${Date.now().toString(36).slice(2)}/${filename}`;

    state.dryRun = dryRun;

    downloadUrl = new URL(`${SCOPE.href}${ORIGIN}/${pathname}`).toString();
    refApp.setDownloadUrl(downloadUrl);

    if (!state.dryRun) {
      state.streamWriter = streamSaver.createWriteStream(filename, { pathname }).getWriter();

      if (!streamingDownload) {
        state.dbStore = new DefaultFileDBChunkStore("default");
        state.deleteAllChunksPromise = state.dbStore!.deleteAllChunks();
        state.chunkWriter = new ChunkWriter(async (blob) => {
          await state.deleteAllChunksPromise; // Ensure we finished waiting for the chunks from last generation to be removed
          await state.lastFlushPromise;
          state.lastFlushPromise = state.dbStore!.writeChunk(blob);
        });
      }
    }

    writerWorkerChannel.port2.postMessage({ type: "writerReady" });
  } else if (writerArgs.chunk) {
    const { id, data } = writerArgs.chunk;
    try {
      if (!state.dryRun) {
        await (state.chunkWriter ?? state.streamWriter)!.write(data);
      }
      writerWorkerChannel.port2.postMessage({ type: "chunkWritten", id });
    } catch (e) {
      console.error(e);
      writerWorkerChannel.port2.postMessage({ type: "chunkWritten", id, error: e?.toString() ?? String(e) });
    }
  } else if (writerArgs.type === "done") {
    try {
      if (state.chunkWriter) {
        await state.chunkWriter.flush();
        await state.lastFlushPromise;

        writerWorkerChannel.port2.postMessage({ type: "finished" });

        for await (const chunk of state.dbStore!.readAllChunks()) {
          try {
            !state.dryRun && (await state.streamWriter!.write(chunk)); // Safe to await now
          } catch (e) {
            console.error(e);
            throw e;
          }
        }
      }
    } finally {
      try {
        await state.streamWriter?.close();
      } finally {
        state = { ...INITIAL_STATE };
      }
    }
  }
};

window.addEventListener("beforeunload", () => state.streamWriter?.abort());

function openDownloadWindow() {
  refApp.showOpenStreamingWindowWarning();

  const a = document.createElement("a");
  a.href = downloadUrl!;
  a.target = downloadFrame.name;
  a.click();
}
const root = document.getElementById("root");

render(() => {
  return (
    <ErrorBoundary
      fallback={(err) => {
        console.error(err);
        return (
          <div class="min-w-screen min-h-screen bg-gray-800">
            <pre class="whitespace-pre-wrap text-red-300 p-4 rounded">
              <h2>Error:</h2>
              <div>{String(err)}</div>

              <Show when={err instanceof Error}>
                <hr class="my-5" />
                <h2>Stack Trace:</h2>
                <div>{(err as Error).stack}</div>
              </Show>
            </pre>

            <ResetAllDataButton />
          </div>
        );
      }}
    >
      <iframe ref={downloadFrame} class="hidden" name="anitorio-download" />
      <App ref={(api) => (refApp = api)} workerPort={appWorkerChannel.port1} streamingAvailable={streamSaver.supported} />
    </ErrorBoundary>
  );
}, root!);

// Cleanup on page exit
window.addEventListener("beforeunload", () => {
  observer.disconnect();
  wasmWorker.terminate();

  const activeWriter = state.streamWriter;
  state.streamWriter = null;
  downloadUrl = null;

  void activeWriter?.abort().catch((error) => console.warn("Failed to abort download during page exit:", error));
});

function showCrkit() {
  const cached = localStorage.getItem("crkit-console");

  if (cached) {
    const { parts, styles } = JSON.parse(cached);
    console.log(parts, ...styles);
  } else {
    fetch(`${import.meta.env.BASE_URL}assets/crkit.txt`)
      .then((v) => v.text())
      .then((html) => {
        const doc = new DOMParser().parseFromString(html, "text/html");

        const parts: string[] = [];
        const styles: string[] = [];

        function walk(node: Node, inherited = "") {
          if (node.nodeType === Node.TEXT_NODE) {
            if (node.textContent) {
              parts.push(`%c${node.textContent}`);
              styles.push(`${inherited}font-weight:bold;font-family:monospace;`);
            }
            return;
          } else if (node instanceof HTMLElement) {
            const style = node.style.color ? `color:${node.style.color};` : inherited;

            node.childNodes.forEach((child) => walk(child, style));
          }
        }

        doc.body.childNodes.forEach((node) => walk(node));

        localStorage.setItem("crkit-console", JSON.stringify({ parts: parts.join(""), styles }));

        console.log(parts.join(""), ...styles);
      });
  }
}
showCrkit();

console.log(
  [..."Welcome to Anitorio!\n"].map((c) => "%c" + c).join(""),
  ...[..."Welcome to Anitorio!\n"].map((_, i) => {
    const glow = i >= 11;
    return `color: hsl(${(i * 360) / 19}, 100%, 60%); font-size: 32px; font-weight: 900; ${glow ? "text-shadow: 0 0 8px currentColor;" : ""}`;
  }),
);
