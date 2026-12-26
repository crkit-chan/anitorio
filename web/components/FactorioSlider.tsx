import { onRefSettled, toAria } from "@/utils.ts";
import { createMemo, createSignal, For, Show } from "solid-js";

export interface FactorioSliderProps {
  /** When enabled, allows values other than the ones specified in `values` to be used. */
  allowCustomValues?: boolean;
  compact?: boolean;
  disabled?: boolean;
  id?: string;
  includeIndicators?: boolean;
  max?: number;
  min?: number;
  names?: Record<number | `${number}`, string> | Record<string, number | number[]>;
  scale?: "linear" | "ln10";
  step?: number;
  value: number;
  values?: number[];
  /** If enabled (default false), the number input will be wider than normal */
  wide?: boolean;

  onChange(value: number): void;
  onSubmit?(value: number): void;
  ref?(el: HTMLInputElement): void;
}

export default function FactorioSlider(props: FactorioSliderProps) {
  const [isDragging, setIsDragging] = createSignal(false);

  const names = createMemo(() => {
    if (!props.names) return;

    const names: Record<number, string> = {};

    for (const [k, v] of Object.entries(props.names)) {
      if (typeof v === "string" && !Number.isNaN(+k)) {
        names[+k] = v;
        continue;
      }
      for (const value of Array.isArray(v) ? v : [v]) {
        names[+value] = k;
      }
    }

    return names;
  });
  const currValueName = createMemo(() => names()?.[props.value]);
  const min = createMemo(() => props.min ?? 0);
  const max = createMemo(() => props.max ?? Infinity);
  const hasCustomValues = createMemo(() => !!props.values?.length);
  const values = createMemo(() => {
    if (props.values) return props.values;
    if (props.scale !== "ln10" || !Number.isFinite(max())) return undefined;

    const result: number[] = [];

    if (min() === 0) result.push(0);
    if (max() <= 0) return result;

    let magnitude = 1;

    while (magnitude * 10 <= min()) magnitude *= 10;
    while (magnitude > min() && magnitude / 10 >= min()) magnitude /= 10;

    for (let mag = magnitude; mag <= max(); mag *= 10) {
      for (let i = 1; i <= 10; i++) {
        const v = i * mag;
        v >= min() && v <= max() && result.push(v);
      }
    }

    return [...new Set(result)].sort((a, b) => a - b);
  });
  const step = createMemo(() => (values() && !props.allowCustomValues ? 1 : props.step));

  function valueToPosition(value: number) {
    const v = values();

    if (!v?.length) return value;
    if (value <= v[0]) return 0;
    if (value >= v[v.length - 1]) return v.length - 1;

    for (let i = 1; i < v.length; i++) {
      if (value <= v[i]) {
        const a = v[i - 1];
        const b = v[i];
        const t = (value - a) / (b - a);

        return i - 1 + t;
      }
    }

    return 0;
  }

  function positionToValue(position: number) {
    const v = values();

    if (!v?.length) return position;
    if (position <= 0) return v[0];
    if (position >= v.length - 1) return v[v.length - 1];

    const i = Math.floor(position);
    const t = position - i;

    const a = v[i];
    const b = v[i + 1];

    return a + (b - a) * t;
  }

  function getProgress() {
    const v = valueToPosition(props.value);
    const currentValues = values();
    return currentValues?.length ? v / (currentValues.length - 1) : (v - min()) / (max() - min());
  }

  function handleRangeInput(e: InputEvent & { currentTarget: HTMLInputElement }) {
    const value = positionToValue(+e.currentTarget.value);
    props.onChange(value);
  }

  function handleNumberInput(e: InputEvent & { currentTarget: HTMLInputElement }) {
    const input = e.currentTarget;
    const value = +input.value;
    const currentValues = values();

    let errMsg: string | null = null;

    if (currentValues?.length && hasCustomValues() && !props.allowCustomValues) {
      if (!currentValues.includes(value)) {
        errMsg = `Value must be one of: ${currentValues.join(", ")}`;
      }
    } else {
      const currMin = currentValues?.length ? currentValues[0] : min();
      const currMax = currentValues?.length ? currentValues[currentValues.length - 1] : max();

      if (value < currMin || value > currMax) {
        errMsg = `Value (${value}) must be between ${currMin} and ${currMax}`;
      }
    }

    if (errMsg) {
      input.setCustomValidity(errMsg);
      input.setAttribute("aria-invalid", "true");
      input.reportValidity();
      return;
    }

    input.setCustomValidity("");
    input.setAttribute("aria-invalid", "false");

    props.onChange(value);
    props.onSubmit?.(value);
  }

  return (
    <div class="factorio-slider-container flex justify-between items-center gap-3 flex-1 w-full">
      <div
        aria-disabled={toAria(props.disabled)}
        class={["factorio-slider-wrapper flex-1", { "has-multiple-values": hasCustomValues() }]}
        role="slider"
        style={{ "--slider-width": hasCustomValues() ? "calc(var(--spacing) * 3.75)" : "calc(var(--spacing) * 6.25)" }}
      >
        <div
          class={["factorio-slider-thumb", { "has-multiple-values": hasCustomValues() }]}
          aria-disabled={toAria(props.disabled)}
          style={{ "--progress": `${getProgress()}` }}
        />

        <div class="factorio-slider-fill" aria-disabled={toAria(props.disabled)} style={{ width: `${getProgress() * 100}%` }} />

        <div>
          <Show when={props.includeIndicators ?? hasCustomValues()}>
            <div class="indicators">
              <For each={values()}>{() => <div class="indicator" />}</For>
            </div>
          </Show>

          <input
            disabled={props.disabled}
            type="range"
            id={props.id}
            class="factorio-slider"
            onPointerDown={() => setIsDragging(true)}
            onPointerUp={() => setIsDragging(false)}
            value={valueToPosition(props.value)}
            min={values()?.length ? 0 : min()}
            max={values()?.length ? values()!.length - 1 : max()}
            step={values()?.length ? 1 : step()}
            onInput={handleRangeInput}
          />
        </div>
      </div>

      <input
        ref={onRefSettled((ref) => props.ref?.(ref()))}
        disabled={props.disabled}
        type="number"
        class={[
          "bg-gray-100 focus:bg-tan-500 w-16 px-3 py-2 border rounded focus:outline-none focus:ring",
          { "w-24": props.wide },
          { "placeholder:text-current": !!currValueName() },
          { "font-semibold": isDragging() },
        ]}
        value={currValueName() ? undefined : props.value}
        min={values()?.length ? values()![0] : min()}
        max={values()?.length ? values()![values()!.length - 1] : max()}
        step={step()}
        onInput={handleNumberInput}
        placeholder={
          currValueName() ?? `${values()?.length ? values()![0] : min()}-${values()?.length ? values()![values()!.length - 1] : max()}`
        }
      />
    </div>
  );
}
