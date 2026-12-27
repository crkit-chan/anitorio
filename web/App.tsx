import getAnimationInfo, { AnimationInfo, AnimationInfoError, getRawImageData } from "@/animationInfo.ts";
import AnimationInfoDisplay from "@/components/AnimationInfoDisplay.tsx";
import Background, { type BackgroundApi } from "@/components/Background.tsx";
import DraggableContainer from "@/components/DraggableContainer.tsx";
import FactorioDialog, { type FactorioDialogApi } from "@/components/FactorioDialog.tsx";
import FactorioDialogDelete, { type FactorioDialogDeleteApi } from "@/components/FactorioDialogDelete.tsx";
import FactorioDraggableHeader from "@/components/FactorioDraggableHeader.tsx";
import FactorioQualitySelector from "@/components/FactorioQualitySelector.tsx";
import FactorioQualitySVG from "@/components/FactorioQualitySVG.tsx";
import FactorioSelect from "@/components/FactorioSelect.tsx";
import FactorioToasts, { type FactorioToastsApi } from "@/components/FactorioToasts.tsx";
import FormElement from "@/components/FormElement.tsx";
import FormElementsDisplay, { FormDataContext } from "@/components/FormElementsDisplay.tsx";
import KeyboardListener from "@/components/KeyboardListener.tsx";
import ResetAllDataButton from "@/components/ResetAllDataButton.tsx";
import SignalPresetSelect from "@/components/signal/SignalPresetSelect.tsx";
import SignalSelectors, { type TimingSignals } from "@/components/signal/SignalSelectors.tsx";
import { printImageData, resizeImage, showCrkit } from "@/crkit.ts";
import {
  FORM_ELEMENTS,
  getInitialValues,
  LAST_FILE_KEY,
  setInitialValues,
  SHOW_ADVANCED_KEY,
  type FormArgs,
  type SignalPresetBundle,
} from "@/data.ts";
import { loadFileDB, saveFileDB } from "@/db.ts";
import {
  ArrayBufferCls,
  arraysEqual,
  bigintFracToPercentage,
  createLocalStorageJSON,
  formatDuration,
  formatFileSize,
  kebabCaseToSentenceCase,
  onRefSettled,
  resizeDimensions,
  useErrM,
} from "@/utils.ts";
import type { ColorCounts } from "@/workers/wasmWorker";
import type {
  BlueprintArgs,
  Callback,
  ImageArgs,
  ImageFlip,
  ImageRotate,
  ResamplingFilter,
  SignalDataCacheArgs,
  SignalSorting,
} from "@anitorio_wasm";
import { createEffect, createMemo, createSignal, createStore, deep, For, Loading, onSettled, Show, untrack } from "solid-js";
import FactorioTooltip from "./components/FactorioTooltip.tsx";

const DEFAULT_TIMING_SIGNALS = Object.freeze({
  f: { type: "virtual", name: "signal-F", quality: "normal" },
  p: { type: "virtual", name: "signal-P", quality: "normal" },
  s: { type: "virtual", name: "signal-S", quality: "normal" },
  t: { type: "virtual", name: "signal-T", quality: "normal" },
});

export interface AppApi {
  setDownloadUrl(url: string): void;
  showOpenStreamingWindowWarning(): void;
}
export interface AppProps {
  ref(api: AppApi): void;
  streamingAvailable(): Promise<boolean>;
  workerPort: MessagePort;
}
export default function App({ ref, workerPort, ...props }: AppProps) {
  const autoGenerate = new URLSearchParams(window.location.search).get("auto-generate");

  // State
  const [animationInfo, setAnimationInfo] = createSignal<Partial<AnimationInfo>>();
  const [blueprintDownloadStartTime, setBlueprintDownloadStartTime] = createSignal(performance.now());
  const [blueprintMetadata, setBlueprintMetadata] = createSignal<object>();
  const [colorCounts, setColorCounts] = createSignal<ColorCounts>();
  const [currFile, setCurrFile] = createSignal<File>();
  const [dimensions, setDimensions] = createSignal<[number, number]>([0, 0], { equals: arraysEqual });
  const [disableDialogLargeFile, setDisableDialogLargeFile] = createLocalStorageJSON("anitorio-noshow-large-file-warning", false);
  const [downloadStats, setDownloadStats] = createSignal({ inBytes: 0n, outBytes: 0n });
  const [downloadUrl, setDownloadUrl] = createSignal<string>();
  const [formData, setFormData] = createStore(getInitialValues());
  const [imageData, setImageData] = createSignal<ImageData>();
  const [initialThreadCount, setInitialThreadCount] = createSignal<number>();
  const [isGenerating, setIsGenerating] = createSignal(false);
  const [isGifOrWebp, setIsGifOrWebp] = createSignal(false); // used to help track incorrect MIME types
  const [isMobile, setIsMobile] = createSignal(false);
  const [isPreviewPhase, setIsPreviewPhase] = createSignal(false);
  const [isStaticImage, setIsStaticImage] = createSignal(false);
  const [lampProgressPercentage, setLampProgressPercentage] = createSignal(0);
  const [paused, setPaused] = createSignal(false);
  const [showStreamingWindowWarning, setShowStreamingWindowWarning] = createSignal(false);
  const [signalPreset, setSignalPreset] = createSignal<SignalPresetBundle>();
  const [supportsThreads, setSupportsThreads] = createSignal(false);
  const [timingSignals, setTimingSignals] = createSignal<TimingSignals>(() => ({ ...DEFAULT_TIMING_SIGNALS }));
  const [useVideoPreview, setUseVideoPreview] = createSignal(false);
  const [wasmMemoryUsage, setWasmMemoryUsage] = createSignal({ bytes: 0, commited: 0 });
  const [wasPreviewPhase, setWasPreviewPhase] = createSignal(false);
  const [workerReady, setWorkerReady] = createSignal(false);
  const [workerShouldShowPreview, setWorkerShouldShowPreview] = createSignal(false);

  const [showPreview, setShowPreview] = createLocalStorageJSON("anitorio-show-preview", true);
  const streamingAvailable = createMemo(props.streamingAvailable);

  const outDim = createMemo(() => {
    const { width, height } = animationInfo() ?? {};
    const maxSize = formData.maxSize;

    if (width && height) {
      return resizeDimensions([width, height] as const, { maxSize });
    }
  });
  const signalSorting = createMemo(() => {
    const { signalSorting, outputFormat } = formData;
    return signalSorting === "auto" ? (outputFormat === "json" ? "json" : "compression") : (signalSorting as SignalSorting);
  });

  workerPort.postMessage("app-reload");

  if (autoGenerate !== "always") {
    const url = new URL(window.location.href);
    url.searchParams.delete("auto-generate");
    history.replaceState(null, "", url);
  }

  createEffect(
    () => autoGenerate && currFile() && signalPreset() && animationInfo() && workerReady() && timingSignals(),
    (autoGenerate) => {
      autoGenerate && queueMicrotask(() => (document.querySelector("#submit") as HTMLButtonElement | null)?.click());
    },
  );

  function showOpenStreamingWindowWarning() {
    setShowStreamingWindowWarning(true);
    setTimeout(() => setShowStreamingWindowWarning(false), 10000);
  }
  ref({ showOpenStreamingWindowWarning, setDownloadUrl } satisfies AppApi);

  // Refs
  const formDataRefs: Record<keyof FormArgs, Element> = {} as any;
  const refs: {
    background: BackgroundApi;
    blueprintStatus: HTMLDivElement;
    dialogAdvanced: FactorioDialogApi;
    dialogLargeFile: FactorioDialogDeleteApi;
    fileInput: HTMLInputElement;
    maxsize: HTMLInputElement;
    progressBar: HTMLDivElement;
    progressContainer: HTMLDivElement;
    progressCurrent: HTMLSpanElement;
    progressStatus: HTMLDivElement;
    progressTotal: HTMLSpanElement;
    responseText: HTMLDivElement;
    submitButton: HTMLButtonElement;
    toasts: FactorioToastsApi;
    video: HTMLVideoElement;
  } = {} as any;

  // Worker message handler
  workerPort.onmessage = async ({ data }) => {
    if (data.callback) {
      const { callback } = data as { callback: Callback };

      if (callback.type === "progress") {
        const { status, current, total } = callback;
        const pct = bigintFracToPercentage(current, total);

        refs.progressBar.style.setProperty("--progress", `${pct}%`);
        refs.progressStatus.textContent = `(${pct.toFixed(0)}%)  ${status}`;
        refs.progressCurrent.textContent = current.toLocaleString();
        refs.progressTotal.textContent = total.toLocaleString();

        setWasPreviewPhase(isPreviewPhase());
      } else if (callback.type === "lampGroup") {
        const { current, total } = callback;
        setLampProgressPercentage(bigintFracToPercentage(current, total));
      } else if (callback.type === "colorCounts") {
        setColorCounts(callback as Callback & ColorCounts);
      } else if (callback.type === "isPreview") {
        const { isPreview } = callback;
        setIsPreviewPhase(isPreview);
      } else if (callback.type === "downloadSize") {
        setDownloadStats(callback);
      }
    } else if (data.downloadSize) {
      const { bytes } = data.downloadSize;
      setDownloadStats((prev) => ({ ...prev, outBytes: bytes }));
    } else if (data.dimensions) {
      const { dimensions } = data.dimensions;
      setDimensions(dimensions);
    } else if (data.wasmMemoryUsage) {
      const { bytes, commited } = data.wasmMemoryUsage;
      setWasmMemoryUsage((prev) => (bytes === prev.bytes && commited === prev.commited ? prev : { bytes, commited }));
    } else if (data.shouldShowPreview) {
      const { showPreview } = data.shouldShowPreview;
      setWorkerShouldShowPreview(showPreview);
    } else if (data.blueprintMetadata) {
      const stopTime = performance.now();
      const { blueprintMetadata } = data;
      const msg = formData.dryRun ? "Dry run complete!" : formData.streamingDownload ? "Blueprint downloaded!" : "Downloading blueprint...";

      console.log(blueprintMetadata);

      setBlueprintMetadata(blueprintMetadata);
      showToast(msg);

      if (imageData()) {
        const { width, height } = imageData()!;
        const resized = await resizeImage(imageData()!, ...resizeDimensions([width, height] as const, { maxSize: 300 }));
        printImageData(resized, {});
      }

      refs.progressContainer.classList.add("hidden");
      refs.responseText.innerHTML = `${msg} (Done in ${formatDuration(stopTime - blueprintDownloadStartTime())}).\n\nFinal size: ${formatFileSize(Number(blueprintMetadata.downloadSize), { resolution: 2 })}`;
      refs.submitButton.disabled = false;
    } else if (data.supportsThreads) {
      const { supportsThreads } = data.supportsThreads;
      setSupportsThreads(supportsThreads);
    } else if (data.setUseVideoPreview) {
      const { useVideoPreview } = data.setUseVideoPreview;
      setUseVideoPreview(useVideoPreview);
    } else if (data === "worker-init") {
      showCrkit();
    } else if (data === "worker-ready") {
      setWorkerReady(true);
    } else if (data.error) {
      showToast(data.error, { isError: true });
      setIsGenerating(false);
      refs.submitButton.disabled = false;
    }
  };
  function showToast(...args: Parameters<FactorioToastsApi["showToast"]>) {
    refs.toasts.showToast(...args);
  }

  async function setInputFile(file: File | null) {
    if (!file) {
      setCurrFile();
      saveFileDB(null, LAST_FILE_KEY);
      refs.background.setImageURL(null);
      return;
    }

    let isStaticImage: boolean | null = null;
    let data: ImageData | undefined = undefined;

    if (file.type.startsWith("image/")) {
      let animationInfo;

      try {
        const info = getAnimationInfo(await file.bytes());
        if (info.frames === 0) throw new AnimationInfoError("No frames!");

        animationInfo = info;
        isStaticImage = false;
        setIsGifOrWebp(true);
      } catch (e: any) {
        if (!(e instanceof AnimationInfoError)) throw e;

        setIsGifOrWebp(false);
        data = await getRawImageData(file);
        isStaticImage = true;

        // Parse the image directly in JS for more compatibility (we decode using the browser and
        // send the image buffer directly to Rust instead of relying on support from Rust crates).
        animationInfo = new AnimationInfo(1, 0, data.width, data.height);
      }

      refs.video.pause();
      refs.video.removeAttribute("src");
      refs.video.load();

      setAnimationInfo(animationInfo);
    } else if (file.type.startsWith("video/")) {
      const src = URL.createObjectURL(file);
      refs.video.src = src;
      isStaticImage = false;

      async function estimateFrameRate(file: File) {
        const { ALL_FORMATS, BlobSource, Input } = await import("mediabunny");

        const input = new Input({ source: new BlobSource(file), formats: ALL_FORMATS });
        const track = await input.getPrimaryVideoTrack();
        if (!track) throw new Error("No video track found");
        track.computePacketStats().then(console.log);

        return await track.computePacketStats();
      }

      estimateFrameRate(file).then(({ packetCount }) => {
        if (file === currFile() && !animationInfo()?.frames) {
          setAnimationInfo((prev) => ({ ...prev, frames: packetCount }));
        }
      });

      function cleanup() {
        refs.video.removeEventListener("loadedmetadata", onLoad);
        refs.video.removeEventListener("error", onError);
      }
      function onLoad() {
        cleanup();

        if (refs.video.src === src) {
          setAnimationInfo(new AnimationInfo(0, refs.video.duration * 1000, refs.video.videoWidth, refs.video.videoHeight));
        }
      }
      async function onError(e: ErrorEvent) {
        cleanup();

        console.log(e);

        // const { videoInput, videoTrack } = await getVideoTrack(file!);
        // console.log(videoInput, videoTrack);
      }
      const onFrame: VideoFrameRequestCallback = (now, metadata) => {
        if (refs.video.src !== src) {
          console.log("src changed");
          return;
        }

        // console.log(now, metadata);
        refs.video.requestVideoFrameCallback(onFrame);
      };

      // refs.video.playbackRate = 5;
      refs.video.requestVideoFrameCallback(onFrame);
      refs.video.addEventListener("loadedmetadata", onLoad, { once: true });
      refs.video.addEventListener("error", onError, { once: true });
    } else throw new Error(`Unsupported MIME type "${file.type}"`);

    setIsStaticImage(isStaticImage);
    setImageData(data);
    setCurrFile(file);
    saveFileDB(file, LAST_FILE_KEY);

    refs.background.setImageURL(URL.createObjectURL(file));
  }

  async function handleSubmit(evt: SubmitEvent) {
    evt.preventDefault();

    // Validate ALL inputs (instead of only showing errors for the first invalid input)
    let isValid = true;
    for (const e of [evt.target, ...Object.values(refs)]) {
      if ((e instanceof HTMLFormElement || e instanceof HTMLInputElement) && e.checkValidity() === false) {
        e.reportValidity();
        isValid = false;
      }
    }
    if (!isValid) {
      showToast("Please fix all errors", { isError: true });
      return;
    }

    if (formData.nThreads > initialThreadCount()!) {
      if (!autoGenerate) {
        const url = new URL(window.location.href);
        if (url.searchParams.get("auto-generate") !== "always") {
          url.searchParams.append("auto-generate", "1");
          history.pushState(null, "", url);
        }
      }
      window.location.reload();
    }
    if (!formData.streamingDownload) {
      async function requestPersistentStorage(): Promise<boolean> {
        const alreadyPersistent = await navigator.storage.persisted();
        if (alreadyPersistent) return true;
        return await navigator.storage.persist();
      }
      await requestPersistentStorage();
    }

    if (import.meta.env.DEV) {
      console.log({ ...formData });
    }

    setDownloadStats({ inBytes: 0n, outBytes: 0n });
    setIsGenerating(true);
    setBlueprintDownloadStartTime(performance.now());
    setLampProgressPercentage(100);

    refs.submitButton.disabled = true;

    // Reset UI state
    refs.blueprintStatus.classList.remove("hidden");
    refs.progressContainer.classList.remove("hidden");

    // Reset progress bar and status text explicitly
    refs.progressBar.style.setProperty("--progress", "0%");
    refs.progressStatus.textContent = "Starting...";

    if (formData.mode === "full" && !currFile()) {
      showToast("Please select a file", { isError: true });
      setIsGenerating(false);
      refs.submitButton.disabled = false;
      return;
    }

    let data: Uint8Array | ArrayBufferCls | File;

    if (!currFile()) {
      data = new Uint8Array();
    } else if (imageData()) {
      data = new ArrayBufferCls(imageData()!.data.byteLength);
      new Uint8Array(data).set(imageData()!.data);
    } else {
      data = currFile()!;
    }

    const inputArgs = (() => {
      const {
        colorFormat,
        connectionDirection,
        customHeight,
        customWidth,
        flippedAxes,
        fullQualityScan,
        imageFilters,
        imageRotation,
        maxGroupSize,
        maxSize,
        mode,
        powerPoleQuality,
        resamplingFilter,
        shadingSpeed,
        signalCompressionType,
        signalSorting,
        useSpatialPalette,
        staticImageMode,
        targetFps,
        temporalCompressionWindow,
        wireColor,
        ...inputArgs
      } = { ...formData };
      return inputArgs;
    })();

    const args = {
      ...inputArgs,
      customDim: [+formData.customWidth, +formData.customHeight],
      imageArgs: {
        allowJsResize: !!formData.allowJsResize,
        duration: currFile()!.type.startsWith("video")
          ? refs.video.duration
          : animationInfo()
            ? animationInfo()!.duration! / 1000
            : undefined,
        filters: [{ type: "brightness", value: -20 }],
        flip: `${formData.flippedAxes}` as ImageArgs["flip"],
        fullQualityScan: !!formData.fullQualityScan,
        grayscaleBits: +(formData.colorFormat.match(/gray-(\d+)/)?.[1] ?? 0),
        inDim: [animationInfo()!.width!, animationInfo()!.height!],
        maxSize: +formData.maxSize,
        // Handle incorrect MIME type to fallback to browser-based decoding
        mimeType: !isGifOrWebp() && ["image/gif", "image/webp"].includes(currFile()!.type) ? "image/*" : currFile()!.type,
        mode: ((!currFile() || !isStaticImage()) && formData.mode) || {
          staticImage: {
            useConstantCombinators: formData.staticImageMode === "constant",
            useCombinators: formData.staticImageMode !== "lamps",
            useTimer: formData.staticImageMode === "video",
          },
        },
        nFrames: animationInfo()?.frames || undefined,
        outDim: outDim(),
        paletteSize: isStaticImage() ? 0 : +(formData.colorFormat.match(/color-(\d+)/)?.[1] ?? 0),
        resamplingFilter: `${formData.resamplingFilter}` as ResamplingFilter,
        rotate: `${formData.imageRotation}` as ImageArgs["rotate"],
        shadingSpeed: +formData.shadingSpeed,
        useSpatialPalette: !!formData.useSpatialPalette,
        targetFps: true ? +formData.targetFps : Math.min(+formData.targetFps, animationInfo()?.minimumFps ?? Infinity),
      },
      maxGroupSize: formData.maxGroupSize || undefined,
      name: currFile()!.name,
      powerPoleQuality: formData.powerPoleQuality === "<default>" ? undefined : (formData.powerPoleQuality ?? undefined),
      preferGreenWires: !!(formData.wireColor === "green"),
      preferHorizontalWires: !!(formData.connectionDirection === "horizontal"),
      signalCompression:
        (formData.signalCompressionType === "delta" && "delta") ||
        (formData.signalCompressionType === "temporal" ? { temporal: { window: +formData.temporalCompressionWindow } } : undefined),
      signalSorting: signalSorting(),
      timingSignals: timingSignals()!,
    } satisfies BlueprintArgs;

    try {
      workerPort.postMessage({ generate: { imageData: data, args: args } });
    } catch (err: any) {
      console.error("Failed to process file:", err);
      showToast(`Failed to process file: ${err}`, { isError: true });
      setIsGenerating(false);
      refs.submitButton.disabled = false;
    }
  }

  onSettled(() => {
    // Check if device is mobile
    const IS_MOBILE_WIDTH_THRESHOLD = 768;
    setIsMobile(window.innerWidth <= IS_MOBILE_WIDTH_THRESHOLD);
    window.addEventListener("resize", () => setIsMobile(window.innerWidth <= IS_MOBILE_WIDTH_THRESHOLD));

    loadFileDB(LAST_FILE_KEY)
      .then((file) => {
        if (!file) return;
        const dataTransfer = new DataTransfer();
        dataTransfer.items.add(file);
        refs.fileInput.files = dataTransfer.files; // Pre-populate form with file
        setInputFile(file);
      })
      .catch((err) => {
        console.error("Failed to load file:", err);
        showToast(`Failed to load file: ${err}`, { isError: true });
      });
  });

  createEffect(
    () => deep(formData),
    (formData) => {
      if (formData.mode !== "full") {
        refs.fileInput.setAttribute("aria-disabled", "true");
      } else {
        refs.fileInput.removeAttribute("aria-disabled");
      }

      setInitialValues(formData);
    },
  );

  onSettled(() => {
    if (!initialThreadCount()) {
      const { nThreads } = formData;
      setInitialThreadCount(nThreads);
      workerPort.postMessage({ nThreads });
    }

    if (localStorage.getItem(SHOW_ADVANCED_KEY) === "true") {
      refs.dialogAdvanced.show(); // Show advanced after first render to preserver original centering
    }
  });

  createEffect(paused, (pause) => {
    workerPort.postMessage({ pause: { pause } });
  });
  createEffect(
    () => refs.dialogAdvanced?.isOpen(),
    (isOpen) => {
      isOpen === !!isOpen && localStorage.setItem(SHOW_ADVANCED_KEY, isOpen.toString());
    },
  );
  createEffect(signalPreset, (signalPreset) => {
    const { raw } = signalPreset ?? {};
    if (!raw) return;

    // We don't want to force signalPreset reinit on every user change
    const args: SignalDataCacheArgs = untrack(() => ({
      mode: formData.mode,
      signalSorting: signalSorting(),
      timingSignals: timingSignals(),
    }));

    workerPort.postMessage({ signalPreset: { args, raw } }, [raw.buffer]);
  });
  createEffect(showPreview, (showPreview) => {
    workerPort.postMessage({ showPreview: { showPreview } });
  });
  createEffect(wasPreviewPhase, (wasPreviewPhase) => {
    refs.progressBar.style.setProperty("--progress-color", `var(--preview-${wasPreviewPhase}-color)`);
  });

  createEffect(isGenerating, (isGenerating) => {
    if (isGenerating) {
      setDownloadStats({ inBytes: 0n, outBytes: 0n });
    } else {
      setBlueprintMetadata();
    }
  });

  createEffect(
    () => (isGenerating() ? currFile()! : null),
    (currFile) => {
      if (currFile) {
        if (!disableDialogLargeFile() && currFile.size > 1024 * 1024 * 10) refs.dialogLargeFile.show();
        if (currFile.type.startsWith("video/")) setWorkerShouldShowPreview(true);
      } else {
        refs.dialogLargeFile.hide();
      }
    },
  );

  return (
    <FormDataContext value={{ formData, formRefs: formDataRefs, setFormData: setFormData as any }}>
      <div class="hidden">
        {/* This canvas is utility buffer canvas for generation */}
        <canvas
          ref={onRefSettled((ref) => {
            let canvas = ref().transferControlToOffscreen();
            workerPort.postMessage({ sourceCanvas: { canvas } }, [canvas]);
          })}
        />
        {/* This canvas is used for resizing by the video worker */}
        <canvas
          ref={onRefSettled((ref) => {
            let canvas = ref().transferControlToOffscreen();
            workerPort.postMessage({ resizeCanvas: { canvas } }, [canvas]);
          })}
        />
      </div>

      <FactorioDialog open={paused()}>
        <div class="fixed inset-0 flex w-screen h-screen bg-black/50 justify-center items-center" onClick={() => setPaused(false)}>
          <div>
            <div class="font-bold text-4xl text-tan-500">Paused</div>
            <div class="font-bold text-2xl text-tan-500">
              Click anywhere or press <code>[P]</code> to unpause
            </div>
          </div>
        </div>
      </FactorioDialog>

      <FactorioDialogDelete
        ref={refs.dialogLargeFile}
        cancelTitle="Cancel"
        deleteTitle="Continue Anyway"
        onCancel={() => window.location.reload()}
      >
        <Show when={currFile()}>
          {(currFile) => (
            <>
              <h2>Large file warning ({formatFileSize(currFile().size)})!</h2>
              <div class="text-white-500">
                <div class="text-start">
                  <div>Importing large compressed blueprint strings into Factorio is buggy.</div>
                  <div>If the blueprint errors whilst importing, try using the "Raw JSON" format instead.</div>
                </div>
              </div>
              <hr class="h-5" />
              <div class="flex factorio-form-element justify-start">
                <label class="checkbox-label">
                  <input
                    type="checkbox"
                    class="sr-only"
                    checked={disableDialogLargeFile()}
                    onChange={(e) => setDisableDialogLargeFile(e.currentTarget.checked)}
                  />
                  <div class="checkbox"></div>
                  <div class="ml-3 text-white-500">
                    Don't show this again
                    <FactorioTooltip name="Show Large File Dialog" splash="You can re-enable showing this be resetting all data." />
                  </div>
                </label>
              </div>
            </>
          )}
        </Show>
      </FactorioDialogDelete>

      <KeyboardListener keys={["e", "E"]} onKeyDown={() => refs.submitButton.click()} />
      <KeyboardListener keys={["p"]} onKeyDown={() => setPaused((prev) => !prev)} />
      <Background ref={refs.background} />

      <div class={{ hidden: !isGenerating() || !showPreview() }}>
        <div class="fixed inset-0 bg-black w-full h-full" />

        {/* This canvas renders the preview */}
        <div class="pixel-preview" style={`--columns: ${dimensions()[0]}; --rows: ${dimensions()[1]};`}>
          <canvas
            ref={onRefSettled((ref) => {
              let canvas = ref().transferControlToOffscreen();
              workerPort.postMessage({ canvas: { canvas } }, [canvas]);
            })}
            class="fixed inset-0 w-full h-full object-contain [image-rendering:pixelated]"
            style={{
              // Make the lamp generation preview update according to rotaton and flip
              "clip-path": (() => {
                const flip = formData.flippedAxes as ImageFlip;
                const rotate = formData.imageRotation as ImageRotate;
                const progress = 100 - lampProgressPercentage();
                let pos = (["deg90", "none", "deg270", "deg180"] as const).indexOf(rotate);

                if (pos % 2 !== 0 && (flip === "x" || flip === "both")) pos += 2;
                if (pos % 2 === 0 && (flip === "y" || flip === "both")) pos += 2;
                pos %= 4;

                return `inset(${"0 ".repeat(pos)}${progress}% ${" 0".repeat(3 - pos)})`;
              })(),
            }}
          />
          {/* <div class="pixel-grid"></div> */}
        </div>

        <Show
          when={workerShouldShowPreview()}
          fallback={[
            <div class="fixed inset-0 bg-black w-full h-full opacity-50" />,
            <h2 class="fixed inset-0 grid place-items-center [text-shadow:1px_1px_2px_black]">Requesting preview...</h2>,
          ]}
        >
          <h2 class="fixed bottom-[20%] left-1/2 -translate-x-1/2 [text-shadow:1px_1px_2px_black]">Live Preview</h2>
        </Show>
      </div>
      <div class="fixed inset-0 w-full h-full opacity-30 pointer-events-none" inert>
        <video
          ref={refs.video}
          aria-label="Video preview"
          class={["w-full h-full object-contain", { "opacity-0": isGenerating() && showPreview() }]}
          autoplay
          muted
          loop
          playsinline
        />
      </div>
      <div class="fixed top-0 left-0 right-0 font-semibold">
        <Show when={isMobile()}>
          <div class="anitorio-warning">
            <div>⚠️ Anitorio works best on desktop devices.</div>
            <div>Features may be limited on mobile.</div>
          </div>
        </Show>

        <Loading>
          <Show when={!streamingAvailable()}>
            <div class="anitorio-warning">
              <div>⚠️ Streaming unavailable in this browser.</div>
              <div>This may cause issues with larger files.</div>
            </div>
          </Show>
        </Loading>

        <Show when={showStreamingWindowWarning()}>
          <div class="anitorio-warning">
            <div>⚠️ Opened a new window to download the file as the download stream appeared to be stuck.</div>
            <div>If you're on Firefox, try soft refreshing the page (Ctrl + R).</div>
          </div>
        </Show>

        <div class={["pointer-events-none text-center shadow-2xl h-22 transition-opacity duration-300", { "opacity-0": isGenerating() }]}>
          <div class="text-center mt-5 text-6xl font-black text-orange-500 [-webkit-text-stroke:2px_black]">ANITORIO</div>
          <div class="text-center mt-1 text-gray-400 shadow-2xl text-xs text-shadow-black/50 whitespace-nowrap">
            <div>Convert GIFs / video to a Factorio Blueprint using lamp displays.</div>
            <div>Supports static images, and most video formats.</div>
          </div>
        </div>
      </div>
      <div class="flex flex-col items-center justify-start min-h-screen">
        <Show when={!isMobile() && colorCounts()}>
          <div
            class="left-0 top-1/2 -translate-y-1/2 fixed w-120 h-100 bg-gray-600/50 p-5 z-100"
            style={{ "backdrop-filter": "blur(7px)" }}
          >
            <Show when={colorCounts()!.isFinal} fallback={<h2>Color Counts</h2>}>
              <h2>Final Palette</h2>
            </Show>

            <div class="grid grid-cols-2 gap-x-2">
              {(() => {
                const totalCount = BigInt(colorCounts()!.totalCount);

                return (
                  <For each={colorCounts()?.colorCounts}>
                    {({ color, count }, i) => {
                      const isFullOpacity = (color & 255) === 255;
                      const rgba = [(color >>> 24) & 0xff, (color >>> 16) & 0xff, (color >>> 8) & 0xff, color & 0xff];
                      const hexStr = "#" + (isFullOpacity ? color >>> 8 : color).toString(16).padStart(isFullOpacity ? 6 : 8, "0");

                      const pct = Number((count * 10000n) / totalCount) / 100;

                      if (pct < 0.01) return;

                      return (
                        <div class="flex gap-2 items-center">
                          <div class="w-5 h-full shrink-0 text-center text-white">
                            <span class="font-bold">{i() + 1}.</span>
                          </div>
                          <div class="group relative">
                            <div class="w-5 h-5 aspect-square border border-black" style={{ background: hexStr }}></div>
                            <div class="font-mono hidden group-hover:block absolute left-full top-0 ml-2 z-10 bg-gray-800 text-white p-2 rounded whitespace-nowrap">
                              rgb({rgba.join(", ")}); appears <span class="font-bold text-tan-500">{count.toLocaleString()}</span> times
                            </div>
                          </div>
                          <div class="font-mono text-white text-sm">{hexStr}</div>
                          <div class="w-13 shrink-0 text-right font-semibold text-sm font-mono text-tan-500">{pct.toFixed(2)}%</div>
                        </div>
                      );
                    }}
                  </For>
                );
              })()}
            </div>
          </div>
        </Show>

        <FactorioDialog ref={refs.dialogAdvanced}>
          <DraggableContainer class="panel-container flex w-100">
            <div class="panel form flex-shrink-0 w-full">
              <FactorioDraggableHeader title="Advanced Options">
                {/* <button class="button button-red icon-button w-8 h-8 self-start" type="button">
                  ↻
                </button> */}
              </FactorioDraggableHeader>

              <div class="panel-inset-light px-3 pt-2 py-1 shadow-md w-full max-w-md overflow-y-auto" style={{ "max-height": "50vh" }}>
                <Loading>
                  <FormElement key="includePowerPoles" value={FORM_ELEMENTS.includePowerPoles} />
                </Loading>

                <Loading>
                  <Show when={signalPreset()?.preset.electric_poles}>
                    {(poles) => (
                      <div class="flex justify-between items-center gap-1">
                        <div class="w-full">
                          <FactorioSelect
                            name="Pole"
                            key="powerPoleName"
                            disabled={!formData.includePowerPoles}
                            options={poles().map(({ name, supply_area_distances: dists, ...p }) => {
                              const targetQual = formData.powerPoleQuality;
                              const dist = (dists.find((d) => !targetQual || d.quality === targetQual) ?? dists[0])?.supply_area_distance;
                              const tooltip = `${dist * 2}x${dist * 2} Supply area, ${p.tile_width}x${p.tile_height} Footprint`;
                              return [name, { name: kebabCaseToSentenceCase(name), tooltip }] as const;
                            })}
                            tooltip="The name of the electric pole entity to use to power the blueprint."
                            splash={
                              <Show when={poles().length} fallback="Irrelevant for current signal preset.">
                                <Show when={formData.powerPoleQuality} keyed>
                                  {(q) => (
                                    <>
                                      Above values are for the <FactorioQualitySVG inline class="w-5" value={q} />"<code>{q}</code>"
                                      quality.
                                    </>
                                  )}
                                </Show>
                              </Show>
                            }
                            initialValue={formData.powerPoleName}
                            onChange={(v) => setFormData((s) => Object.assign(s, { powerPoleName: v }))}
                          />
                        </div>

                        <div class="flex-shrink-0">
                          <FactorioQualitySelector
                            onChange={(v) => setFormData((s) => Object.assign(s, { powerPoleQuality: v }))}
                            options={signalPreset()!.preset.qualities}
                            tooltip={(() => {
                              const name = formData.powerPoleName;
                              const q = formData.powerPoleQuality;
                              const { supply_area_distances: dists, ...p } = poles().find((v) => v.name === name)!;
                              const dist = (dists.find((d) => !q || d.quality === q) ?? dists[0])?.supply_area_distance;

                              return (
                                <div>
                                  Stats for <code>{name}</code> of quality <FactorioQualitySVG inline class="w-5" value={q ?? ""} />
                                  <code>{q}</code>:
                                  <br />
                                  <br />
                                  <div>
                                    <span class="h5">Footprint:</span> {p.tile_width}x{p.tile_height} tiles
                                  </div>
                                  <div>
                                    <span class="h5">Supply Area:</span> {dist * 2}x{dist * 2} tiles
                                  </div>
                                </div>
                              );
                            })()}
                            value={() => formData.powerPoleQuality ?? poles()[0].supply_area_distances[0].quality}
                          />
                        </div>
                      </div>
                    )}
                  </Show>
                </Loading>

                <Loading fallback="">
                  <FormElementsDisplay isStaticImage={isStaticImage()} supportsThreads={supportsThreads()} />
                </Loading>

                <hr class="my-2" />
                <h2>Advanced</h2>

                <Loading>
                  <Show when={signalPreset()?.preset}>
                    {(preset) => <SignalSelectors value={timingSignals()} signalData={preset()} onChange={setTimingSignals} />}
                  </Show>
                </Loading>

                <hr class="my-2" />
                <h2>Data</h2>

                <ResetAllDataButton />
              </div>
            </div>
          </DraggableContainer>
        </FactorioDialog>

        <hr class="h-[20vh]" />

        <DraggableContainer class="panel-container flex" center={!!refs.dialogAdvanced.isOpen()}>
          <div class={["panel form flex-shrink-0", { hidden: refs.dialogAdvanced.isOpen() || isGenerating() }]}>
            <FactorioDraggableHeader title="GIF / video to blueprint">
              <div
                class={[
                  "w-6 h-6",
                  {
                    "panel-inset-orange": refs.dialogAdvanced.isOpen(),
                    "text-black": refs.dialogAdvanced.isOpen(),
                    "panel-inset-light": !refs.dialogAdvanced.isOpen(),
                    "text-white": !refs.dialogAdvanced.isOpen(),
                  },
                ]}
                onClick={() => refs.dialogAdvanced.toggle()}
              >
                <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor">
                  <path
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    d="M9.594 3.94c.09-.542.56-.94 1.11-.94h2.593c.55 0 1.02.398 1.11.94l.213 1.281c.063.374.313.686.645.87.074.04.147.083.22.127.325.196.72.257 1.075.124l1.217-.456a1.125 1.125 0 0 1 1.37.49l1.296 2.247a1.125 1.125 0 0 1-.26 1.431l-1.003.827c-.293.241-.438.613-.43.992a7.723 7.723 0 0 1 0 .255c-.008.378.137.75.43.991l1.004.827c.424.35.534.955.26 1.43l-1.298 2.247a1.125 1.125 0 0 1-1.369.491l-1.217-.456c-.355-.133-.75-.072-1.076.124a6.47 6.47 0 0 1-.22.128c-.331.183-.581.495-.644.869l-.213 1.281c-.09.543-.56.94-1.11.94h-2.594c-.55 0-1.019-.398-1.11-.94l-.213-1.281c-.062-.374-.312-.686-.644-.87a6.52 6.52 0 0 1-.22-.127c-.325-.196-.72-.257-1.076-.124l-1.217.456a1.125 1.125 0 0 1-1.369-.49l-1.297-2.247a1.125 1.125 0 0 1 .26-1.431l1.004-.827c.292-.24.437-.613.43-.991a6.932 6.932 0 0 1 0-.255c.007-.38-.138-.751-.43-.992l-1.004-.827a1.125 1.125 0 0 1-.26-1.43l1.297-2.247a1.125 1.125 0 0 1 1.37-.491l1.216.456c.356.133.751.072 1.076-.124.072-.044.146-.086.22-.128.332-.183.582-.495.644-.869l.214-1.28Z"
                  />
                  <path stroke-linecap="round" stroke-linejoin="round" d="M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z" />
                </svg>
              </div>
            </FactorioDraggableHeader>

            <form onSubmit={handleSubmit} id="main" class="panel-inset-light p-2 rounded shadow-md w-full max-w-md">
              <div class="mb-4 flex items-center justify-between w-full">
                {/* File Input */}
                <div class="factorio-form-element w-full">
                  <input
                    ref={refs.fileInput}
                    class="hidden"
                    type="file"
                    id="gifInput"
                    required={formData.mode === "full"}
                    onChange={(el) => {
                      const errM = useErrM(el.currentTarget);
                      setInputFile(el.target.files![0])
                        .catch((e) => {
                          errM.report(e.toString());
                          el.target.value = "";
                          showToast(e.toString(), { isError: true });
                        })
                        .finally(() => errM.test());
                    }}
                    accept="image/*,video/*"
                  />

                  <label
                    for="gifInput"
                    tabindex={0}
                    class={[
                      "inline-flex items-center justify-center button w-full cursor-pointer h-12! px-2",
                      { "button-green": !currFile() },
                    ]}
                  >
                    {currFile() ? "Change File" : "Choose file"}

                    {/* Filename */}
                    <span class="mr-2" />
                    <span class="text-black font-medium text-sm truncate mt-0.5 [-webkit-text-stroke:0.1px_currentColor]">
                      {currFile()?.name ?? "No file selected."}
                    </span>
                  </label>
                </div>
              </div>

              <Show when={currFile()} fallback={<div class="text-gray-300">Please select a file.</div>}>
                {(currFile) => (
                  <Show when={animationInfo()} fallback="Loading...">
                    {(animationInfo) => <AnimationInfoDisplay {...animationInfo()} file={currFile()} outDim={outDim()!} />}
                  </Show>
                )}
              </Show>

              {/* Max Size Input */}
              <FormElement key="maxSize" value={FORM_ELEMENTS.maxSize} />

              <Show when={formData.mode === "lamps" || formData.mode === "lampGrid"}>
                <FormElement key="customHeight" value={FORM_ELEMENTS.customHeight} />
                <FormElement key="customWidth" value={FORM_ELEMENTS.customWidth} />
              </Show>

              <Loading>
                <SignalPresetSelect onSignalPresetChange={setSignalPreset} showToast={showToast} />
              </Loading>

              <For each={["outputFormat"] as const}>{(k) => <FormElement key={k} value={FORM_ELEMENTS[k]} />}</For>

              <Show when={isStaticImage()} fallback={<FormElement key="colorFormat" value={FORM_ELEMENTS["colorFormat"]} />}>
                {(() => {
                  const target = FORM_ELEMENTS["colorFormat"];
                  const value = { ...target, options: Object.entries(target.options).filter(([k]) => !k.includes("color")) };
                  return <FormElement key="colorFormat" value={value} />;
                })()}
              </Show>

              <div class="mb-4" />

              {/* Advanced Settings and Submit Buttons */}
              <div>
                <div class="flex items-center justify-between">
                  <button class="button bg-gray-100 px-4 w-full h-12!" type="button" onClick={() => refs.dialogAdvanced.toggle()}>
                    Settings
                  </button>
                </div>
              </div>

              <hr class="mb-1" />

              <button
                class={["button button-green w-full h-12!", { disabled: !currFile() }]}
                ref={refs.submitButton}
                id="submit"
                title={currFile() ? "Start blueprint generation" : "Please select a file first."}
                type="submit"
              >
                Generate
              </button>
            </form>

            <button
              class="button w-full hidden"
              type="button"
              onClick={async () => {
                const data = currFile()
                  ? imageData()
                    ? new Uint8Array(imageData()!.data.buffer, imageData()!.data.byteOffset, imageData()!.data.byteLength)
                    : new Uint8Array(await currFile()!.arrayBuffer())
                  : new Uint8Array();

                setIsGenerating(true);
                workerPort.postMessage({ encodeToGif: { imageData: data } });
              }}
            >
              Encode to GIF
            </button>
          </div>

          {/* Blueprint Status Section */}
          <div ref={refs.blueprintStatus} class={["panel-container", { hidden: !isGenerating() }]}>
            <div class="panel">
              <div class="panel-inset-light min-w-96 bg-gray-500/50!">
                <div ref={refs.progressContainer} class="progress-container">
                  <p ref={refs.progressStatus} class="progress-status text-tan-500">
                    Starting...
                  </p>
                  <div class="progress-bar-container">
                    <div class="progress-bar-wrapper">
                      <div ref={refs.progressBar} class="progress-bar">
                        <div class="h-full flex items-center justify-between mx-3 font-semibold text-white shadowed">
                          <div>
                            <span ref={refs.progressCurrent} class="text-shadow-lg text-shadow-black/50" /> /{" "}
                            <span ref={refs.progressTotal} />
                          </div>
                          <div>
                            <Show when={downloadStats().inBytes || downloadStats().outBytes}>
                              {formatFileSize(downloadStats().outBytes)}
                            </Show>
                          </div>
                        </div>
                      </div>
                    </div>
                  </div>

                  <div class="my-5" />
                  <button type="button" class="button w-full mb-3" onClick={() => setShowPreview((v) => !v)}>
                    Click to {showPreview() ? "hide" : "show"} preview
                  </button>
                </div>
              </div>
            </div>
          </div>
        </DraggableContainer>

        <FactorioDialog open={!!blueprintMetadata()} onClose={() => setIsGenerating(false)}>
          <DraggableContainer class="panel-container flex" center={!!blueprintMetadata()}>
            <div id="blueprintResult" class="p-3 mb-3 panel bg-black/70">
              <FactorioDraggableHeader title="Blueprint Download" />

              <div
                ref={refs.responseText}
                id="responseText"
                class="panel-inset-light text-white-500 p-3 border rounded mb-6 overflow-y-auto overflow-x-hidden whitespace-pre-wrap break-all h-32"
              ></div>

              <div class="flex items-center justify-between">
                <button onClick={() => setIsGenerating(false)} id="backButton" class="button">
                  Back
                </button>
              </div>
              <div class="mt-6 text-center text-white-500">
                <p>
                  Liking Anitorio? Consider{" "}
                  <a
                    href="https://www.buymeacoffee.com/colinchilds"
                    target="_blank"
                    rel="noopener noreferrer"
                    class="text-bright-green-500 hover:text-tan-500"
                  >
                    supporting the original creator
                  </a>
                  !
                </p>
              </div>
            </div>
          </DraggableContainer>
        </FactorioDialog>

        <footer class="fixed bottom-8 w-full gap-8 text-center text-gray-300 -z-20">
          <a href="https://github.com/crkit-chan/anitorio" class="pr-8" target="_blank" rel="noopener noreferrer">
            <svg
              xmlns="http://www.w3.org/2000/svg"
              viewBox="0 0 30 30"
              width="1em"
              height="1em"
              fill="currentColor"
              class="inline-block align-middle mr-1.5"
            >
              <path d="M15 3C8.373 3 3 8.373 3 15c0 5.623 3.872 10.328 9.092 11.63a1.8 1.8 0 0 1-.092-.583v-2.051h-1.508c-.821 0-1.551-.353-1.905-1.009-.393-.729-.461-1.844-1.435-2.526-.289-.227-.069-.486.264-.451.615.174 1.125.596 1.605 1.222.478.627.703.769 1.596.769.433 0 1.081-.025 1.691-.121.328-.833.895-1.6 1.588-1.962-3.996-.411-5.903-2.399-5.903-5.098 0-1.162.495-2.286 1.336-3.233-.276-.94-.623-2.857.106-3.587 1.798 0 2.885 1.166 3.146 1.481A9 9 0 0 1 15.495 9c1.036 0 2.024.174 2.922.483C18.675 9.17 19.763 8 21.565 8c.732.731.381 2.656.102 3.594.836.945 1.328 2.066 1.328 3.226 0 2.697-1.904 4.684-5.894 5.097C18.199 20.49 19 22.1 19 23.313v2.734c0 .104-.023.179-.035.268C23.641 24.676 27 20.236 27 15c0-6.627-5.373-12-12-12"></path>
            </svg>
            <span class="align-middle">Contribute or report an issue</span>
          </a>
          <a href="https://www.buymeacoffee.com/colinchilds" target="_blank" rel="noopener noreferrer">
            <svg
              xmlns="http://www.w3.org/2000/svg"
              viewBox="0 0 24 24"
              width="1em"
              height="1em"
              fill="currentColor"
              class="inline-block align-middle mr-1.5"
            >
              <path d="M23.881 8.948c-.773-4.085-4.859-4.593-4.859-4.593H.723c-.604 0-.679.798-.679.798s-.082 7.324-.022 11.822c.164 2.424 2.586 2.672 2.586 2.672s8.267-.023 11.966-.049c2.438-.426 2.683-2.566 2.658-3.734 4.352.24 7.422-2.831 6.649-6.916m-11.062 3.511c-1.246 1.453-4.011 3.976-4.011 3.976s-.121.119-.31.023c-.076-.057-.108-.09-.108-.09-.443-.441-3.368-3.049-4.034-3.954-.709-.965-1.041-2.7-.091-3.71.951-1.01 3.005-1.086 4.363.407 0 0 1.565-1.782 3.468-.963s1.832 3.011.723 4.311m6.173.478c-.928.116-1.682.028-1.682.028V7.284h1.77s1.971.551 1.971 2.638c0 1.913-.985 2.667-2.059 3.015"></path>
            </svg>
            <span class="align-middle">Support</span>
          </a>

          <div class="fixed bottom-0 left-0 text-tan-500 m-1 text-xs opacity-20">
            <Show when={__BUILD_INFO__.commit} fallback="Local build">
              Build {__BUILD_INFO__.commit.slice(0, 7)}
            </Show>
          </div>

          <Show when={wasmMemoryUsage()}>
            {(wasmMemoryUsage) => (
              <div class="z-50000 fixed bottom-0 right-0 text-tan-500 m-1 text-xs opacity-40">
                <Show when={wasmMemoryUsage().bytes}>
                  WASM memory: Reserved: {formatFileSize(wasmMemoryUsage().bytes)}
                  <Show when={wasmMemoryUsage().commited}> | Used: {formatFileSize(wasmMemoryUsage().commited)}</Show>
                </Show>
              </div>
            )}
          </Show>
        </footer>

        <FactorioToasts ref={refs.toasts} />
      </div>
    </FormDataContext>
  );
}
