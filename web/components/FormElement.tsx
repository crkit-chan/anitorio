import type { FormArgs } from "@/data.ts";
import type { FormElementValue } from "@/types.ts";
import { toAria } from "@/utils.ts";
import { useContext } from "solid-js";
import FactorioSelect, { type SelectOption } from "./FactorioSelect.tsx";
import FactorioSlider, { type FactorioSliderProps } from "./FactorioSlider.tsx";
import FactorioTooltip from "./FactorioTooltip.tsx";
import { FormDataContext } from "./FormElementsDisplay.tsx";

interface FormElementProps {
  key: keyof FormArgs;
  value: FormElementValue;
}
export default function FormElement(props: FormElementProps) {
  const ctx = useContext(FormDataContext)!;
  const { disabled = false, name, tooltip, splash, type } = props.value;
  const tooltipProps = { name, tooltip, splash };

  if (type === "checkbox") {
    return (
      <div class="mb-1 flex factorio-form-element" aria-disabled={toAria(props.value.disabled)}>
        <label class="checkbox-label">
          <input
            type="checkbox"
            class="sr-only"
            checked={!!ctx.formData[props.key]}
            onChange={(e) => ctx.setFormData((s) => Object.assign(s, { [props.key]: e.currentTarget.checked as any }))}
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
        initialValue={ctx.formData[props.key] as string}
        key={props.key}
        onChange={(v) => ctx.setFormData((s) => Object.assign(s, { [props.key]: v }))}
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
            ref={ctx.formRefs[props.key] as any}
            id={props.key}
            disabled={disabled}
            value={+ctx.formData[props.key]!}
            setValue={(v) => ctx.setFormData((s) => Object.assign(s, { [props.key]: v }))}
            onSubmit={(v) => ctx.setFormData((s) => Object.assign(s, { [props.key]: v }))}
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
export { FormElement };
