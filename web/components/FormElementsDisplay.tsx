import { FORM_ELEMENTS, type FormArgs } from "@/data.ts";
import { createContext, createMemo, For, useContext, type StoreSetter } from "solid-js";
import FormElement from "./FormElement.tsx";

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
  const ctx = useContext(FormDataContext)!;

  const disallowedKeys = ["includePowerPoles", "colorFormat", "outputFormat"];
  const visibleFormElements = createMemo(() =>
    Object.entries(FORM_ELEMENTS).map(([key, value]) => {
      if (disallowedKeys.includes(key)) return null;
      else if (key === "useThreads" && !props.supportsThreads) return null;
      else if (["mode", "customWidth", "customHeight"].includes(key)) return null;
      else if (key === "staticImageMode" && !props.isStaticImage) return null;
      else if (key === "shadingSpeed" && !ctx.formData.colorFormat.includes("color")) return null;
      else if (key === "temporalCompressionWindow" && ctx.formData.signalCompressionType !== "temporal") return null;
      else if (ctx.formData.mode === "full" && (key === "customWidth" || key === "customHeight")) return null;
      else if (ctx.formData.mode !== "full") {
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
        const { staticImageMode: mode } = ctx.formData;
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
      return [key as keyof typeof FORM_ELEMENTS, value] as const;
    }),
  );
  return <For each={visibleFormElements().filter((v) => !!v)}>{([key, value]) => <FormElement {...{ key, value }} />}</For>;
}
export { FormElementsDisplay };
