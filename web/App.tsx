import getAnimationInfo, { AnimationInfo, getRawImageData, UnsupportedAnimationError } from "@/animationInfo.ts";
import AnimationInfoDisplay from "@/components/AnimationInfoDisplay.tsx";
import Background, { type BackgroundApi } from "@/components/Background.tsx";
import DraggableContainer from "@/components/DraggableContainer.tsx";
import FactorioDialog, { type FactorioDialogApi } from "@/components/FactorioDialog.tsx";
import FactorioDialogDelete, { type FactorioDialogDeleteApi } from "@/components/FactorioDialogDelete.tsx";
import FactorioDraggableHeader from "@/components/FactorioDraggableHeader.tsx";
import FactorioSelect, { type SelectOption } from "@/components/FactorioSelect.tsx";
import FactorioSlider, { type FactorioSliderProps } from "@/components/FactorioSlider.tsx";
import FactorioToasts, { type FactorioToastsApi } from "@/components/FactorioToasts.tsx";
import FactorioTooltip from "@/components/FactorioTooltip.tsx";
import KeyboardListener from "@/components/KeyboardListener.tsx";
import ResetAllDataButton from "@/components/ResetAllDataButton.tsx";
import SignalPresetSelect from "@/components/signal/SignalPresetSelect.tsx";
import SignalSelectors, { type TimingSignals } from "@/components/signal/SignalSelectors.tsx";
import { printImageData, resizeDimensions, resizeImage, showCrkit } from "@/crkit.ts";
import { FORM_ELEMENTS, getInitialValues, LAST_FILE_KEY, setInitialValues, SHOW_ADVANCED_KEY, type SignalPreset } from "@/data.ts";
import { loadFileDB, saveFileDB } from "@/db.ts";
import type { FormElementValue } from "@/types.ts";
import { formatDuration, formatFileSize, kebabCaseToSentenceCase, onRefSettled, toAria, useErrM, useLocalStorageJSON } from "@/utils.ts";
import type { BlueprintArgs, ImageArgs, ImageFlip, ImageRotate } from "@anitorio_wasm";
import { createEffect, createMemo, createSignal, createStore, deep, For, Loading, onSettled, Show } from "solid-js";
import type { ColorCounts } from "./wasmWorker.ts";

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
  const [dialogAdvanced, setDialogAdvanced] = createSignal<FactorioDialogApi | null>(null, { ownedWrite: true });
  const [dimensions, setDimensions] = createSignal([0, 0]);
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
  const [showStreamingWindowWarning, setShowStreamingWindowWarning] = createSignal(false);
  const [signalPreset, setSignalPreset] = createSignal<SignalPreset>();
  const [signalPresetRaw, setSignalPresetRaw] = createSignal<Uint8Array>();
  const [supportsThreads, setSupportsThreads] = createSignal(false);
  const [timingSignals, setTimingSignals] = createSignal<TimingSignals>({
    f: { type: "virtual", name: "signal-F", quality: "normal" },
    p: { type: "virtual", name: "signal-P", quality: "normal" },
    s: { type: "virtual", name: "signal-S", quality: "normal" },
    t: { type: "virtual", name: "signal-T", quality: "normal" },
  });
  const [useVideoPreview, setUseVideoPreview] = createSignal(false);
  const [wasmMemoryUsage, setWasmMemoryUsage] = createSignal({ bytes: 0, commited: 0 });
  const [wasPreviewPhase, setWasPreviewPhase] = createSignal(false);
  const [workerReady, setWorkerReady] = createSignal(false);
  const [workerShouldShowPreview, setWorkerShouldShowPreview] = createSignal(false);

  const showPreview = useLocalStorageJSON("anitorio-show-preview", true);
  const streamingAvailable = createMemo(props.streamingAvailable);

  workerPort.postMessage("app-reload");

  if (autoGenerate !== "always") {
    const url = new URL(window.location.href);
    url.searchParams.delete("auto-generate");
    history.replaceState(null, "", url);
  }

  createEffect(
    () => autoGenerate && currFile() && signalPresetRaw() && animationInfo() && workerReady() && timingSignals(),
    (autoGenerate) => {
      autoGenerate && queueMicrotask(() => (document.querySelector("#submit") as HTMLButtonElement | null)?.click());
    },
  );

  let refBackground!: BackgroundApi;
  let refDialogLargeFile!: FactorioDialogDeleteApi;
  let refToasts!: FactorioToastsApi;
  let refVideo!: HTMLVideoElement;

  function showOpenStreamingWindowWarning() {
    setShowStreamingWindowWarning(true);
    setTimeout(() => setShowStreamingWindowWarning(false), 10000);
  }
  ref({ showOpenStreamingWindowWarning, setDownloadUrl } satisfies AppApi);

  // Refs
  const formRefs: {
    blueprintStatus: HTMLDivElement;
    fileInput: HTMLInputElement;
    progressBar: HTMLDivElement;
    progressContainer: HTMLDivElement;
    progressStatus: HTMLDivElement;
    maxsize: HTMLInputElement;
    responseText: HTMLDivElement;
    submitButton: HTMLButtonElement;
  } = {} as any;

  // Worker message handler
  workerPort.onmessage = async ({ data }) => {
    if (data.progress) {
      const { percentage, status } = data.progress;
      formRefs.progressBar.style.setProperty("--progress", `${percentage}%`);
      formRefs.progressStatus.textContent = `(${percentage.toFixed(0)}%)  ${status}`;

      setWasPreviewPhase(isPreviewPhase());
    } else if (data.downloadSize) {
      const { bytes } = data.downloadSize;
      console.log(formatFileSize(bytes));
    } else if (data.dimensions) {
      const { dimensions } = data.dimensions;
      setDimensions(dimensions);
    } else if (data.wasmMemoryUsage) {
      const { bytes, commited } = data.wasmMemoryUsage;
      setWasmMemoryUsage((prev) => (bytes === prev.bytes && commited === prev.commited ? prev : { bytes, commited }));
    } else if (data.shouldShowPreview) {
      const { showPreview } = data.shouldShowPreview;
      setWorkerShouldShowPreview(showPreview);
    } else if (data.colorCounts) {
      const { colorCounts } = data;
      setColorCounts(colorCounts);
    } else if (data.blueprintMetadata) {
      const stopTime = performance.now();
      const { blueprintMetadata } = data;
      const msg = formData.dryRun ? "Dry run complete!" : formData.streamingDownload ? "Blueprint downloaded!" : "Downloading blueprint...";

      console.log(blueprintMetadata);

      setBlueprintMetadata(blueprintMetadata);
      showToast(msg);

      if (imageData()) {
        const { width, height } = imageData()!;
        const resized = await resizeImage(imageData()!, ...resizeDimensions([width, height], { maxWidth: 300 }));
        printImageData(resized, {});
      }

      formRefs.progressContainer.classList.add("hidden");
      formRefs.responseText.innerHTML = `${msg} (Done in ${formatDuration(stopTime - blueprintDownloadStartTime())})`;
      formRefs.submitButton.disabled = false;
    } else if (data.lampProgress) {
      const { percentage } = data.lampProgress;
      setLampProgressPercentage(percentage);
    } else if (data.supportsThreads) {
      const { supportsThreads } = data.supportsThreads;
      setSupportsThreads(supportsThreads);
    } else if (data.isPreview) {
      const { isPreview } = data.isPreview;
      setIsPreviewPhase(isPreview);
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
      formRefs.submitButton.disabled = false;
    }
  };
  function showToast(...args: Parameters<FactorioToastsApi["showToast"]>) {
    refToasts.showToast(...args);
  }

  function FormElement(props: { key: string; value: FormElementValue }) {
    const { disabled = false, name, tooltip, splash, type } = props.value;
    const tooltipProps = { name, tooltip, splash };

    if (type === "checkbox") {
      return (
        <div class="mb-1 flex factorio-form-element" aria-disabled={toAria(props.value.disabled)}>
          <label class="checkbox-label">
            <input
              type="checkbox"
              class="sr-only"
              checked={!!formData[props.key as keyof typeof formData]}
              onChange={(e) => setFormData((s) => Object.assign(s, { [props.key]: e.currentTarget.checked as any }))}
            />
            <div class="checkbox"></div>
            <div class="ml-3 text-white-500">
              {name}
              <FactorioTooltip {...tooltipProps} />
            </div>
          </label>
        </div>
      );
    } else if (type === "select") {
      return (
        <FactorioSelect
          formArgs={props.value}
          initialValue={formData[props.key as keyof typeof formData] as string}
          key={props.key}
          onChange={(v) => setFormData((s) => Object.assign(s, { [props.key]: v }))}
          options={(props.value as unknown as { options: [string, SelectOption][] | Record<string, SelectOption> }).options}
          {...tooltipProps}
        />
      );
    } else if (type === "number") {
      let sliderProps = props as { key: string; value: Partial<FactorioSliderProps> };

      return (
        <div
          class={["mb-1 factorio-form-element", { flex: sliderProps.value.compact ?? false }]}
          aria-disabled={toAria(sliderProps.value.disabled)}
        >
          <label class="block text-white-500 mb-0 w-full">
            {name}
            <FactorioTooltip {...tooltipProps} />
          </label>
          <div class="items-center gap-3 w-full">
            <FactorioSlider
              compact={sliderProps.value.compact}
              ref={formRefs[props.key as keyof typeof formRefs] as any}
              id={props.key}
              disabled={disabled}
              value={+formData[props.key as keyof typeof formData]!}
              onSubmit={(rawValue) => setFormData((s) => Object.assign(s, { [props.key]: rawValue }))}
              values={sliderProps.value.values}
              step={sliderProps.value.step}
              max={sliderProps.value.max}
              min={sliderProps.value.min}
              scale={sliderProps.value.scale}
            />
          </div>
        </div>
      );
    }
  }

  async function setInputFile(file: File | null) {
    if (!file) {
      setCurrFile();
      saveFileDB(null, LAST_FILE_KEY);
      refBackground.setImageURL(null);
      return;
    }

    let isStaticImage: boolean | null = null;
    let data: ImageData | undefined = undefined;

    if (file.type.startsWith("image/")) {
      try {
        const info = getAnimationInfo(new Uint8Array(await file.arrayBuffer()));
        if (info.frames === 0) throw new UnsupportedAnimationError("No frames!");

        setAnimationInfo(info);
        isStaticImage = false;
        setIsGifOrWebp(true);
      } catch (e: any) {
        if (!(e instanceof UnsupportedAnimationError)) throw e;

        setIsGifOrWebp(false);
        data = await getRawImageData(file);
        isStaticImage = true;

        // Parse the image directly in JS for more compatibility (we decode using the browser and
        // send the image buffer directly to Rust instead of relying on support from Rust crates).
        setAnimationInfo(new AnimationInfo(1, 0, data.width, data.height));
      }

      refVideo.pause();
      refVideo.removeAttribute("src");
      refVideo.load();
    } else if (file.type.startsWith("video/")) {
      const src = URL.createObjectURL(file);
      refVideo.src = src;
      isStaticImage = false;

      function cleanup() {
        refVideo.removeEventListener("loadedmetadata", onLoad);
        refVideo.removeEventListener("error", onError);
      }
      function onLoad() {
        cleanup();

        if (refVideo.src === src) {
          setAnimationInfo(new AnimationInfo(0, refVideo.duration * 1000, refVideo.videoWidth, refVideo.videoHeight));
        }
      }
      async function onError(e: ErrorEvent) {
        cleanup();

        console.log(e);

        // const { videoInput, videoTrack } = await getVideoTrack(file!);
        // console.log(videoInput, videoTrack);
      }
      const onFrame: VideoFrameRequestCallback = (now, metadata) => {
        if (refVideo.src !== src) {
          console.log("src changed");
          return;
        }

        // console.log(now, metadata);
        refVideo.requestVideoFrameCallback(onFrame);
      };

      // refVideo.playbackRate = 5;
      refVideo.requestVideoFrameCallback(onFrame);
      refVideo.addEventListener("loadedmetadata", onLoad, { once: true });
      refVideo.addEventListener("error", onError, { once: true });
    } else throw new Error(`Unsupported MIME type "${file.type}"`);

    setIsStaticImage(isStaticImage);
    setImageData(data);
    setCurrFile(file);
    saveFileDB(file, LAST_FILE_KEY);

    refBackground.setImageURL(URL.createObjectURL(file));
  }

  async function handleSubmit(evt: SubmitEvent) {
    evt.preventDefault();

    // Validate ALL inputs (instead of only showing errors for the first invalid input)
    let isValid = true;
    for (const e of [evt.target, ...Object.values(formRefs)]) {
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

    setIsGenerating(true);
    setBlueprintDownloadStartTime(performance.now());
    setLampProgressPercentage(100);

    formRefs.submitButton.disabled = true;

    // Reset UI state
    formRefs.blueprintStatus.classList.remove("hidden");
    formRefs.progressContainer.classList.remove("hidden");

    // Reset progress bar and status text explicitly
    formRefs.progressBar.style.setProperty("--progress", "0%");
    formRefs.progressStatus.textContent = "Starting...";

    if (formData.mode === "full" && !currFile()) {
      showToast("Please select a file", { isError: true });
      setIsGenerating(false);
      formRefs.submitButton.disabled = false;
      return;
    }

    let data: Uint8Array | SharedArrayBuffer | File;

    if (!currFile()) {
      data = new Uint8Array();
    } else if (imageData()) {
      data = new SharedArrayBuffer(imageData()!.data.byteLength);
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
        fullQualityScanning,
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
        spatialPalette,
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
        colorPaletteSize: isStaticImage() ? 0 : +(formData.colorFormat.match(/color-(\d+)/)?.[1] ?? 0),
        dimensions: [animationInfo()!.width!, animationInfo()!.height!],
        duration: currFile()!.type.startsWith("video")
          ? refVideo.duration
          : animationInfo()
            ? animationInfo()!.duration! / 1000
            : undefined,
        filters: [],
        flip: `${formData.flippedAxes}` as ImageArgs["flip"],
        fullQualityScanning: !!formData.fullQualityScanning,
        grayscaleBits: +(formData.colorFormat.match(/gray-(\d+)/)?.[1] ?? 0),
        maxSize: +formData.maxSize,
        // Handle incorrect MIME type to fallback to browser-based decoding
        mimeType: !isGifOrWebp() && ["image/gif", "image/webp"].includes(currFile()!.type) ? "image/x-unknown" : currFile()!.type,
        mode: ((!currFile() || !isStaticImage()) && formData.mode) || {
          staticImage: {
            useConstantCombinators: formData.staticImageMode === "constant",
            useCombinators: formData.staticImageMode !== "lamps",
            useTimer: formData.staticImageMode === "video",
          },
        },
        nFrames: animationInfo()?.frames,
        resamplingFilter: `${formData.resamplingFilter}`,
        rotate: `${formData.imageRotation}` as ImageArgs["rotate"],
        shadingSpeed: +formData.shadingSpeed,
        spatialPalette: !!formData.spatialPalette,
        targetFps: true ? +formData.targetFps : Math.min(+formData.targetFps, animationInfo()?.minimumFps ?? Infinity),
      },
      maxGroupSize: +formData.maxGroupSize! || undefined,
      name: currFile()!.name,
      powerPoleQuality: formData.powerPoleQuality === "<default>" ? undefined : (formData.powerPoleQuality ?? undefined),
      preferGreenWires: !!(formData.wireColor === "green"),
      preferHorizontalWires: !!(formData.connectionDirection === "horizontal"),
      signalCompression:
        (formData.signalCompressionType === "delta" && "delta") ||
        (formData.signalCompressionType === "temporal" ? { temporal: { window: +formData.temporalCompressionWindow } } : undefined),
      signalSorting:
        formData.signalSorting === "auto" ? (formData.outputFormat === "json" ? "json" : "compression") : `${formData.signalSorting}`,
      timingSignals: timingSignals()!,
    } satisfies BlueprintArgs;

    try {
      workerPort.postMessage({ generate: { imageData: data, args: args } });
    } catch (err: any) {
      console.error("Failed to process file:", err);
      showToast(`Failed to process file: ${err}`, { isError: true });
      setIsGenerating(false);
      formRefs.submitButton.disabled = false;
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
        formRefs.fileInput.files = dataTransfer.files; // Pre-populate form with file
        setInputFile(file);
      })
      .catch((err) => {
        console.error("Failed to load file:", err);
        showToast(`Failed to load file: ${err}`, { isError: true });
      });

    return () => {};
  });

  createEffect(
    () => deep(formData),
    (formData) => {
      if (formData.mode !== "full") {
        formRefs.fileInput.setAttribute("aria-disabled", "true");
      } else {
        formRefs.fileInput.removeAttribute("aria-disabled");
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
  });

  createEffect(dialogAdvanced, (dialog) => {
    // Show advanced after first render to preserver original centering
    if (localStorage.getItem(SHOW_ADVANCED_KEY) === "true") {
      dialogAdvanced()?.show();
    }
  });
  createEffect(
    () => dialogAdvanced()?.isOpen(),
    (isOpen) => {
      isOpen !== undefined && localStorage.setItem(SHOW_ADVANCED_KEY, isOpen.toString());
    },
  );
  createEffect(signalPresetRaw, (signalPresetRaw) => {
    signalPresetRaw && workerPort.postMessage({ signalPresetRaw }, [signalPresetRaw.buffer]);
  });
  createEffect(showPreview, (showPreview) => {
    workerPort.postMessage({ showPreview: { showPreview } });
  });
  createEffect(wasPreviewPhase, (wasPreviewPhase) => {
    formRefs.progressBar.style.setProperty("--progress-color", `var(--preview-${wasPreviewPhase}-color)`);
  });

  createEffect(isGenerating, (isGenerating) => {
    if (!isGenerating) setBlueprintMetadata();
  });

  createEffect(
    () => (isGenerating() ? currFile()! : null),
    (currFile) => {
      if (currFile) {
        if (currFile.size > 1024 * 1024 * 10) refDialogLargeFile.show();
        if (currFile.type.startsWith("video/")) setWorkerShouldShowPreview(true);
      } else {
        refDialogLargeFile.hide();
      }
    },
  );

  function FormElementsDisplay(props: { isStaticImage: boolean }) {
    const disallowedKeys = ["includePowerPoles", "colorFormat", "outputFormat"];
    const visibleFormElements = createMemo(() =>
      Object.entries(FORM_ELEMENTS).map(([key, value]) => {
        if (disallowedKeys.includes(key)) return null;
        else if (key === "useThreads" && !supportsThreads()) return null;
        else if (["mode", "customWidth", "customHeight"].includes(key)) return null;
        else if (key === "staticImageMode" && !props.isStaticImage) return null;
        else if (key === "shadingSpeed" && !formData.colorFormat.includes("color")) return null;
        else if (key === "temporalCompressionWindow" && formData.signalCompressionType !== "temporal") return null;
        else if (formData.mode === "full" && (key === "customWidth" || key === "customHeight")) return null;
        else if (formData.mode !== "full") {
          const allowed = [
            "connectionDirection",
            "flippedAxes",
            "colorFormat",
            "imageRotation",
            "maxGroupSize",
            "outputFormat",
            "signalSorting",
            "substationQuality",
            "useDLC",
            "wireColor",
          ];
          if (!allowed.includes(key)) {
            value = { ...value, disabled: true } as any;
          }
        } else if (props.isStaticImage) {
          const { staticImageMode: mode } = formData;
          const disallowedKeys = [
            //
            "includeLastFrame",
            "mode",
            "signalCompressionType",
            "temporalCompressionWindow",
            "targetFps",
          ]; // Remove booleans / falsey values
          const disabledKeys = [
            mode === "lamps" && "colorFormat",
            mode === "lamps" && "connectionDirection",
            mode === "lamps" && "maxGroupSize",
            mode === "lamps" && "signalSorting",
            mode === "lamps" && "wireColor",
          ].map((k) => (k === !!k || !k ? null : k)); // Remove booleans / falsey values

          if (disallowedKeys.includes(key)) {
            return null;
          } else if (disabledKeys.includes(key)) {
            value = { ...value, disabled: true } as any;
          }
        }
        return [key, value] as const;
      }),
    );
    return <For each={visibleFormElements().filter((v) => !!v)}>{([key, value]) => <FormElement {...{ key, value }} />}</For>;
  }

  return [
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
    </div>,

    <KeyboardListener keys={["Enter", "e", "E"]} onKeyDown={() => formRefs.submitButton.click()} />,

    <Background ref={refBackground} />,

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

              if (pos === 0) return `inset(${progress}% 0 0 0)`;
              if (pos === 1) return `inset(0 ${progress}% 0 0)`;
              if (pos === 2) return `inset(0 0 ${progress}% 0)`;
              if (pos === 3) return `inset(0 0 0 ${progress}%)`;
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
    </div>,

    <div class="fixed inset-0 w-full h-full opacity-30 pointer-events-none" inert>
      <video
        ref={refVideo}
        aria-label="Video preview"
        class={["w-full h-full object-contain", { "opacity-0": isGenerating() && showPreview() }]}
        autoplay
        muted
        loop
        playsinline
      />
    </div>,

    <div class="fixed top-0 left-0 right-0 font-semibold">
      <Show when={isMobile()}>
        <div class="mobile-warning">⚠️ Anitorio works best on desktop devices. Features may be limited on mobile.</div>
      </Show>

      <Loading>
        <Show when={!streamingAvailable()}>
          <div class="streaming-unavailable-warning">
            ⚠️ Streaming unavailable in this browser. This may cause issues with larger files.
          </div>
        </Show>
      </Loading>

      <div class={["pointer-events-none text-center shadow-2xl h-22 transition-opacity duration-300", { "opacity-0": isGenerating() }]}>
        <div class="text-center mt-5 text-6xl font-black text-orange-500 [-webkit-text-stroke:2px_black]">Anitorio</div>
        {/* <div class="text-center mt-1 font-semibold text-gray-400 shadow-2xl text-shadow-black/50">
          An insanely optimised spin-off project from <a href="https://giftor.io">GIFtorio</a>
        </div> */}
      </div>

      <FactorioDialogDelete
        ref={refDialogLargeFile}
        cancelTitle="Cancel"
        deleteTitle="Continue Anyway"
        onCancel={() => window.location.reload()}
      >
        <Show when={currFile()}>
          <h2>Large file warning ({formatFileSize(currFile()!.size)})!</h2>
          <div class="text-white-500">
            <div class="text-start">
              <div>Importing large compressed blueprint strings into Factorio is buggy.</div>
              <div>If the blueprint errors whilst importing, try using the "Raw JSON" format instead.</div>
            </div>
          </div>
        </Show>
      </FactorioDialogDelete>

      <div
        class={[
          "streaming-unavailable-warning transition-opacity duration-300",
          { "opacity-0": !showStreamingWindowWarning(), "opacity-100": showStreamingWindowWarning() },
        ]}
      >
        ⚠️ Opened a new window to download the file as the download stream appeared to be stuck. If you're on Firefox, try soft refreshing
        the page (Ctrl + R).
      </div>
    </div>,

    <div class="flex flex-col items-center justify-start min-h-screen">
      <Show when={!isMobile() && colorCounts()}>
        <div class="left-0 top-1/2 -translate-y-1/2 fixed w-120 h-100 bg-gray-600/50 p-5 z-100" style={{ "backdrop-filter": "blur(7px)" }}>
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

                    const pct = Number((count * BigInt(10000)) / totalCount) / 100;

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

      <FactorioDialog ref={setDialogAdvanced}>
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
                <Show when={signalPreset()}>
                  <FactorioSelect
                    name="Pole Quality"
                    key="powerPoleQuality"
                    title="The quality level of the power poles."
                    disabled={!formData.includePowerPoles}
                    options={
                      (signalPreset()!.qualities.length && [
                        ["<default>", { name: "(Default)", tooltip: `Alias for "${signalPreset()!.qualities[0]}"` }],
                        ...signalPreset()!.qualities.map((q) => {
                          const poleData = signalPreset()!.electric_poles;
                          const targetName = formData.powerPoleName;
                          const { supply_area_distance: dist } = (
                            poleData.find((d) => d.name === targetName) ?? poleData[0]!
                          ).supply_area_distances.find((v) => v.quality === q)!;

                          const tooltip = `${dist * 2}x${dist * 2} Supply area`;
                          return [q, { name: kebabCaseToSentenceCase(q), tooltip }] as const;
                        }),
                      ]) ||
                      []
                    }
                    tooltip="The quality level of the power poles."
                    splash={
                      signalPreset()!.qualities.length === 0
                        ? "Irrelevant for the current signal preset."
                        : `Above values are for the ${kebabCaseToSentenceCase(formData.powerPoleName)}.`
                    }
                    initialValue={formData.powerPoleQuality ?? "<default>"}
                    onChange={(v) => setFormData((s) => Object.assign(s, { powerPoleQuality: v }))}
                  />
                  <FactorioSelect
                    name="Pole Type"
                    key="powerPoleName"
                    disabled={!formData.includePowerPoles}
                    options={signalPreset()!.electric_poles.map(({ name, supply_area_distances: dists, ...p }) => {
                      const targetQual = formData.powerPoleQuality;
                      const dist = (dists.find((d) => !targetQual || d.quality === targetQual) ?? dists[0])?.supply_area_distance;
                      const tooltip = `${dist * 2}x${dist * 2} Supply area, ${p.tile_width}x${p.tile_height} Footprint`;
                      return [name, { name: kebabCaseToSentenceCase(name), tooltip }] as const;
                    })}
                    tooltip="The name of the electric pole entity to use to power the blueprint."
                    splash={
                      signalPreset()!.electric_poles.length === 0
                        ? "Irrelevant for current signal preset."
                        : `Above values are for the "${kebabCaseToSentenceCase(formData.powerPoleQuality!)}" quality.`
                    }
                    initialValue={formData.powerPoleName}
                    onChange={(v) => setFormData((s) => Object.assign(s, { powerPoleName: v }))}
                  />
                </Show>
              </Loading>

              <Loading fallback="">
                <FormElementsDisplay isStaticImage={isStaticImage()} />
              </Loading>

              <hr class="my-2" />
              <h2>Advanced</h2>

              <Loading>
                <Show when={signalPreset()}>
                  <SignalSelectors values={timingSignals()} signalData={signalPreset()!} setValues={setTimingSignals} />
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

      <DraggableContainer class="panel-container flex" center={!!dialogAdvanced()?.isOpen()}>
        <div class={["panel form flex-shrink-0", { hidden: dialogAdvanced()?.isOpen() || isGenerating() }]}>
          <FactorioDraggableHeader title="GIF / video to blueprint">
            <div
              class={[
                "w-6 h-6",
                {
                  "panel-inset-orange": dialogAdvanced()?.isOpen(),
                  "text-black": dialogAdvanced()?.isOpen(),
                  "panel-inset-light": !dialogAdvanced()?.isOpen(),
                  "text-white": !dialogAdvanced()?.isOpen(),
                },
              ]}
              onClick={() => dialogAdvanced()?.toggle()}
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

          <form onSubmit={handleSubmit} id="main" class="panel-inset-light p-2 rounded shadow-md w-full min-w-100 max-w-md">
            <div class="mb-4 flex items-center justify-between w-full">
              {/* File Input */}
              <div class="factorio-form-element w-full">
                <input
                  ref={formRefs.fileInput}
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
              <Show when={animationInfo()} fallback={"Loading..."}>
                <AnimationInfoDisplay {...animationInfo()!} file={currFile()} />
              </Show>
            </Show>

            {/* Max Size Input */}
            <div class="mt-5 flex items-center justify-between factorio-form-element" aria-disabled={toAria(formData.mode !== "full")}>
              <label class="text-white-500" for="maxsize">
                Max Size
                <FactorioTooltip
                  tooltip="Maximum size of the longest side (length or width) of the output image in tiles. Larger values create higher resolution blueprints but take longer to generate and import, and can negatively impact on game performance."
                  name="Max Size"
                  splash="Blueprint size increases x4 for a x2 increase in max size."
                />
              </label>

              <input
                ref={formRefs.maxsize}
                class="bg-gray-100 focus:bg-tan-500 w-24 px-3 py-2 border rounded focus:outline-none focus:ring"
                type="number"
                id="maxsize"
                onInput={(e) => setFormData((s) => Object.assign(s, { maxSize: +e.target.value }))}
                value={formData.maxSize}
                min="2"
                max="7680"
              />
            </div>

            <Show when={formData.mode === "lamps" || formData.mode === "lampGrid"}>
              <FormElement key="customHeight" value={FORM_ELEMENTS.customHeight} />
              <FormElement key="customWidth" value={FORM_ELEMENTS.customWidth} />
            </Show>

            <Loading>
              <SignalPresetSelect setSignalPreset={setSignalPreset} setSignalPresetRaw={setSignalPresetRaw} showToast={showToast} />
            </Loading>

            <For each={["outputFormat"]}>{(k) => <FormElement key={k} value={FORM_ELEMENTS[k as keyof typeof FORM_ELEMENTS]} />}</For>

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
                <button class="button bg-gray-100 px-4 w-full h-12!" type="button" onClick={() => dialogAdvanced()?.toggle()}>
                  Settings
                </button>
              </div>
            </div>

            <hr class="mb-1" />

            <button
              class={["button button-green w-full h-12!", { disabled: !currFile() }]}
              ref={formRefs.submitButton}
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
        <div ref={formRefs.blueprintStatus} class={["panel-container", { hidden: !isGenerating() }]}>
          <div class="panel">
            <div class="panel-inset-light min-w-[384px] bg-gray-500/50!">
              <div class="progress-container" ref={formRefs.progressContainer} id="progressContainer">
                <p ref={formRefs.progressStatus} id="progressStatus" class="progress-status text-tan-500">
                  Starting...
                </p>
                <div class="progress-bar-container">
                  <div class="progress-bar-wrapper">
                    <div ref={formRefs.progressBar} id="progressBar" class="progress-bar"></div>
                  </div>
                </div>

                <div class="my-5" />
                <button type="button" class="button w-full mb-3" onClick={() => showPreview.set((v) => !v)}>
                  Click to {showPreview() ? "hide" : "show"} preview
                </button>
              </div>
            </div>
          </div>
        </div>
      </DraggableContainer>

      <FactorioDialog open={!!blueprintMetadata()} onClose={() => setIsGenerating(false)}>
        <DraggableContainer class="panel-container flex" center={!!blueprintMetadata()}>
          <div id="blueprintResult" class="p-3 mb-3 panel">
            <FactorioDraggableHeader title="Blueprint Download" />

            <div
              ref={formRefs.responseText}
              id="responseText"
              class="panel-inset-light text-gray-100 p-3 border rounded mb-6 overflow-y-auto overflow-x-hidden whitespace-pre-wrap break-all h-32"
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

      <footer class="fixed bottom-8 w-full gap-8 text-center text-gray-300">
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
        <Show when={wasmMemoryUsage()} keyed>
          <div class="z-50000 fixed bottom-0 right-0 text-tan-500 m-1 text-xs opacity-40">
            <Show when={wasmMemoryUsage().bytes}>
              WASM memory: Reserved: {formatFileSize(wasmMemoryUsage().bytes)}
              <Show when={wasmMemoryUsage().commited}> | Used: {formatFileSize(wasmMemoryUsage().commited)}</Show>
            </Show>
          </div>
        </Show>
      </footer>

      <FactorioToasts ref={refToasts} />
    </div>,
  ];
}
