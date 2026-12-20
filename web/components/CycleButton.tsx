import { preventDefault } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { createMemo } from "solid-js";

interface CycleButtonProps<T> {
  getLabel?(value: T): JSX.Element;
  onChange(value: T): void;
  options: readonly T[];
  style?: JSX.ElementAttributes<HTMLButtonElement>["style"];
  value: T;
}
export default function CycleButton<T>(props: CycleButtonProps<T>) {
  const index = createMemo(() => props.options.indexOf(props.value));

  function cycle(increment = 1) {
    const next = (index() + increment + props.options.length) % props.options.length;
    props.onChange(props.options[next]);
  }

  return (
    <button
      type="button"
      class="button icon-button w-8 h-8"
      onClick={() => cycle()}
      onContextMenu={preventDefault(() => cycle(-1))}
      style={props.style}
    >
      {props.getLabel?.(props.value) ?? String(props.value)}
    </button>
  );
}
