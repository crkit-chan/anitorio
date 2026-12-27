import App, { type AppApi } from "@/App.tsx";
import ResetAllDataButton from "@/components/ResetAllDataButton.tsx";
import { ChunkWriter, DefaultFileDBChunkStore } from "@/db.ts";
import "@/index.css";
import { nullify } from "@/utils.ts";
import { render } from "@solidjs/web";
import { inject } from "@vercel/analytics";
import { Errored, Show } from "solid-js";

if (import.meta.env.DEV) {
  const { attribution } = await import("solid-js/attribution");
  attribution.enable({
    log: false,
    checks: true,
    stacks: true,

    historyLimit: 10_000,

    hotRuns: {
      count: 10,
      windowMs: 1_000,
    },

    hotTime: {
      budgetMs: 1,
      windowMs: 1_000,
    },

    wideDeps: 50,
    fanOut: 50,

    unstableMemos: 2,
    holds: { infoMs: 10, warnMs: 20 },

    wastedRecompute: {
      minRuns: 3,
      ratio: 0.5,
      budgetMs: 1,
      windowMs: 1_000,
    },

    waterfalls: {
      minFlightMs: 1,
    },
  });
}

inject();

const STREAMSAVER_MITM_SRC = `${import.meta.env.BASE_URL}streamsaver/mitm.html`;

let _streamSaver: (typeof import("@/streamsaver"))["default"] | null = null;

async function streamSaver() {
  if (!_streamSaver) {
    _streamSaver = await import("@/streamsaver").then((v) => v.default);
    _streamSaver!.mitm = STREAMSAVER_MITM_SRC;
  }
  return _streamSaver!;
}

// {
//   const observer = new MutationObserver((records) => {
//     for (const record of records) {
//       const el = record.target instanceof Element ? record.target : record.target.parentElement;

//       if (!el) continue;

//       const media = el.matches("video, audio, source") ? el : el.closest("video, audio, source");

//       if (!media) continue;

//       const src = media.getAttribute("src");

//       if (src === "" || (media.tagName === "SOURCE" && src === null)) {
//         console.group("EMPTY MEDIA URI DETECTED");
//         console.log("Element:", media);
//         console.log("Tag:", media.tagName);
//         console.log("src:", src);
//         console.trace();
//         console.groupEnd();
//       }
//     }
//   });

//   observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ["src"] });
// }

let refApp: AppApi;

const ORIGIN = location.origin.replace(/(^\w+:|^)\/\//, "");
const INITIAL_STATE = Object.freeze({
  chunkWriter: nullify<ChunkWriter>(),
  dbStore: nullify<DefaultFileDBChunkStore>(),
  deleteAllChunksPromise: Promise.resolve(),
  dryRun: false,
  lastFlushPromise: Promise.resolve(),
  streamWriter: nullify<WritableStreamDefaultWriter<Uint8Array<ArrayBufferLike>>>(),
});

let canvas!: HTMLCanvasElement;
let state = { ...INITIAL_STATE };
let downloadFrame!: HTMLIFrameElement;
let downloadUrl: string | null = null;

const videoWorker = new Worker(new URL("./workers/videoWorker.js", import.meta.url), { type: "module", name: "anitorio-video" });
const wasmWorker = new Worker(new URL("./workers/wasmWorker.js", import.meta.url), { type: "module", name: "anitorio-wasm" });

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
    const SCOPE = new URL("./", new URL(STREAMSAVER_MITM_SRC, location.href).href);
    const { dryRun, filename, streamingDownload } = writerArgs;
    const pathname = `${Math.random().toString(36).slice(2)}-${Date.now().toString(36).slice(2)}/${filename}`;

    state.dryRun = dryRun;

    downloadUrl = new URL(`${SCOPE.href}${ORIGIN}/${pathname}`).toString();
    refApp.setDownloadUrl(downloadUrl);

    if (!state.dryRun) {
      state.streamWriter = (await streamSaver()).createWriteStream(filename, { pathname }).getWriter();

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
    <Errored
      fallback={(err) => {
        console.error(err());
        return (
          <div class="flex flex-col w-screen h-screen bg-gray-800">
            <pre class="whitespace-pre-wrap text-red-300 px-6 py-4">
              <div class="text-3xl text-tan-500 font-semibold mb-3">Error:</div>
              <div class="text-xl">{String(err())}</div>

              <Show when={err() instanceof Error}>
                <hr class="my-5" />
                <h2>Stack Trace:</h2>
                <div>{(err() as Error).stack}</div>
              </Show>
            </pre>

            <hr class="flex-1" />

            <div class="p-6">
              <ResetAllDataButton />
            </div>
          </div>
        );
      }}
    >
      <canvas class="hidden" ref={canvas} />
      <iframe ref={downloadFrame} class="hidden" name="anitorio-download" />
      <App
        ref={(api) => (refApp = api)}
        workerPort={appWorkerChannel.port1}
        streamingAvailable={() => streamSaver().then((s) => s.supported)}
      />
    </Errored>
  );
}, root!);

addEventListener("message", console.warn);

// Cleanup on page exit
window.addEventListener("beforeunload", () => {
  observer.disconnect();
  wasmWorker.terminate();

  const activeWriter = state.streamWriter;
  state.streamWriter = null;
  downloadUrl = null;

  void activeWriter?.abort().catch((error) => console.warn("Failed to abort download during page exit:", error));
});

console.log(
  [..."Welcome to Anitorio!\n"].map((c) => "%c" + c).join(""),
  ...[..."Welcome to Anitorio!\n"].map((_, i) => {
    const glow = i >= 11;
    return `color: hsl(${(i * 360) / 19}, 100%, 60%); font-size: 32px; font-weight: 900; ${glow ? "text-shadow: 0 0 8px currentColor;" : ""}`;
  }),
);

if (false) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="160" height="160" viewBox="0 0 160 160">
  <defs>
    <linearGradient id="g">
      <stop offset="0%" stop-color="#00d4ff"/>
      <stop offset="100%" stop-color="#a855f7"/>
    </linearGradient>
  </defs>
  <circle cx="80" cy="80" r="55" fill="none" stroke="#333" stroke-width="10"/>
  <circle cx="80" cy="80" r="55" fill="none" stroke="url(#g)" stroke-width="10"
    stroke-dasharray="100 250" stroke-linecap="round">
    <animateTransform attributeName="transform" type="rotate"
      from="0 80 80" to="360 80 80" dur="2s" repeatCount="indefinite"/>
  </circle>
  <text x="80" y="85" fill="white" text-anchor="middle" font-size="14">ANIMATED</text>
</svg>`;

  const dataUri = `data:image/svg+xml;base64,${btoa(svg)}`;

  console.log(
    "%c ",
    `
  font-size: 160px;
  padding: 80px;
  background: url("${dataUri}") center / contain no-repeat;
`,
  );
}
