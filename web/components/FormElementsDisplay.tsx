import FormElement from "@/components/FormElement.tsx";
import { FORM_ELEMENTS, type FormArgs } from "@/data.ts";
import { keyIn } from "@/utils.ts";
import { createContext, createMemo, For, useContext, type StoreSetter } from "solid-js";

interface FormDataContextValue {
  formData: FormArgs;
  formRefs: Record<keyof FormArgs, Element>;
  setFormData: StoreSetter<FormArgs>;
}
export const FormDataContext = createContext<FormDataContextValue | null>(null);

interface FormElementsDisplayProps {
  isStaticImage: boolean;
  supportsThreads: boolean;
}
export default function FormElementsDisplay(props: FormElementsDisplayProps) {
  type FormElementKey = keyof typeof FORM_ELEMENTS;

  const ALWAYS_DISALLOWED_KEYS: readonly FormElementKey[] = Object.freeze([
    "colorFormat",
    "customHeight",
    "customWidth",
    "includePowerPoles",
    "maxSize",
    "mode",
    "outputFormat",
  ]);
  const LAMP_MODE_DISABLED_KEYS: readonly FormElementKey[] = Object.freeze([
    "colorFormat",
    "connectionDirection",
    "maxGroupSize",
    "signalSorting",
    "wireColor",
  ]);
  const NON_FULL_MODE_ALLOWED_KEYS: readonly FormElementKey[] = Object.freeze([
    "colorFormat",
    "connectionDirection",
    "flip",
    "maxGroupSize",
    "outputFormat",
    "rotate",
    "signalSorting",
    "wireColor",
  ]);
  const STATIC_IMAGE_DISALLOWED_KEYS: readonly FormElementKey[] = Object.freeze([
    "mode",
    "signalCompressionType",
    "targetFps",
    "temporalCompressionWindow",
  ]);

  const ctx = useContext(FormDataContext)!;
  const visibleFormElements = createMemo(() => {
    return Object.entries(FORM_ELEMENTS).map(([key, value]) => {
      if (!keyIn(key, FORM_ELEMENTS)) return;
      else if (ALWAYS_DISALLOWED_KEYS.includes(key)) return null;
      else if (key === "nThreads") value = { ...value, max: navigator.hardwareConcurrency } as any;
      else if (key === "shadingSpeed" && !ctx.formData.colorFormat.includes("color")) return null;
      else if (key === "staticImageMode" && !props.isStaticImage) return null;
      else if (key === "temporalCompressionWindow" && ctx.formData.signalCompressionType !== "temporal") return null;
      else if (props.isStaticImage && STATIC_IMAGE_DISALLOWED_KEYS.includes(key)) return null;

      if (
        (ctx.formData.staticImageMode === "lamps" && LAMP_MODE_DISABLED_KEYS.includes(key)) ||
        (ctx.formData.mode !== "full" && !NON_FULL_MODE_ALLOWED_KEYS.includes(key))
      ) {
        value = { ...value, disabled: true } as any;
      }

      return [key, value] as const;
    });
  });

  return (
    <div class="flex flex-col">
      <For each={visibleFormElements().filter((v) => !!v)}>{([key, value]) => <FormElement {...{ key, value }} />}</For>
    </div>
  );
}
export { FormElementsDisplay };
