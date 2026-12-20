import FactorioTooltip from "@/components/FactorioTooltip.tsx";
import type { FormElementValue } from "@/types.ts";
import { maybeToEntries, toAria } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { createEffect, createMemo, createSignal, For, Loading, Show } from "solid-js";

export type SelectOption = { name: string; disabled?: boolean; tooltip?: string };
export interface FactorioSelectProps extends Omit<JSX.SelectHTMLAttributes<HTMLSelectElement>, "onChange"> {
  customTitle?: JSX.Element;
  formArgs?: FormElementValue;
  initialValue?: string;
  key: string;
  name?: string;
  onChange(value: string): void;
  tooltip?: string;
  options: (readonly [string, string | SelectOption])[] | Record<string, string | SelectOption>;
  splash?: JSX.Element;
}
export default function FactorioSelect(props: FactorioSelectProps) {
  let select!: HTMLSelectElement;

  const selectProps = createMemo(() => {
    const { formArgs, key, name, disabled, onChange, options, tooltip, splash, ref, ...rest } = props;
    return rest;
  });
  const currValue = () => (props.customTitle ? null : props.initialValue);
  const [selectTitle, setSelectTitle] = createSignal<string>();

  function handleChange(e: Event & { currentTarget: HTMLSelectElement }) {
    props.onChange(e.currentTarget.value);

    if (props.customTitle) {
      e.currentTarget.value = ""; // Reset to allow clicking on same button
    }
  }

  createEffect(
    () => ({ currValue: currValue(), options: props.options, tooltip: props.tooltip }),
    ({ currValue, options, tooltip }) => {
      const option = maybeToEntries(options).find(([k]) => k === currValue);
      if (!option) return;

      const [, info] = option;

      if (typeof info === "string") {
        setSelectTitle(tooltip);
      } else {
        setSelectTitle(`${tooltip}\n\n${info.name}: ${info.tooltip}`);
      }
    },
  );

  createEffect(
    () => props.customTitle,
    (title) => {
      title && (select.value = ""); // Set to placeholder so it can be used as a context menu
    },
  );

  return (
    <div
      class={["flex items-center justify-between factorio-form-element factorio-select-container", { "mt-1 mb-1": !props.customTitle }]}
      aria-disabled={toAria(props.formArgs?.disabled || props.disabled)}
    >
      <Show when={props.name && !props.customTitle}>
        <label class="block text-white-500" for={props.key}>
          <span class={{ "opacity-50": !!props.disabled }}>{props.name}</span>
          <FactorioTooltip name={props.name!} tooltip={props.tooltip} splash={props.splash} options={maybeToEntries(props.options)} />
        </label>
      </Show>

      <div class="relative overflow-hidden">
        <Show when={props.customTitle}>{(title) => <div>{title()}</div>}</Show>

        <label class="visually-hidden" for={props.key}>
          Options
        </label>

        <select
          {...selectProps()}
          ref={select}
          id={props.key}
          name={props.key}
          onChange={handleChange}
          title={selectTitle()}
          aria-label="More options"
          class={props.customTitle ? "no-icon absolute inset-0 h-8 w-8 p-0 m-0 cursor-pointer opacity-50" : undefined}
        >
          <Loading>
            <Show when={props.customTitle}>
              {/* In context menu mode, we use an empty option as utility to reset the value */}
              <option value="" disabled hidden />
            </Show>
          </Loading>

          <For each={maybeToEntries(props.options)}>
            {([k, v]) => (
              <option
                title={typeof v === "string" ? undefined : v.tooltip}
                value={k}
                disabled={(v as Partial<{ disabled?: boolean }>)?.disabled}
                selected={k === currValue()}
              >
                {typeof v === "string" ? v : v.name}
              </option>
            )}
          </For>
        </select>
      </div>
    </div>
  );
}
