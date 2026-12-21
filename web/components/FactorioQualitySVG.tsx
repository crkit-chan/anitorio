import { keyIn } from "@/utils.ts";
import { type JSX } from "@solidjs/web";
import clsx from "clsx";
import { createMemo, For, Show } from "solid-js";

const LEGENDARY_QUALITY_DOTS = [
  [0.0, 0.0],
  [0.0, 1.0],
  [1.0, 0.0],
  [1.0, 1.0],
  [0.5, 0.5],
] as const;

const QUALITY_DOTS = Object.freeze({
  normal: LEGENDARY_QUALITY_DOTS.slice(0, 1),
  uncommon: LEGENDARY_QUALITY_DOTS.slice(0, 2),
  rare: LEGENDARY_QUALITY_DOTS.slice(0, 3),
  epic: LEGENDARY_QUALITY_DOTS.slice(0, 4),
  legendary: LEGENDARY_QUALITY_DOTS.slice(0, 5),
});
export const QUALITY_COLORS = Object.freeze({
  normal: 0xbcbcbc,
  uncommon: 0x3eec57,
  rare: 0x2495ff,
  epic: 0xc400ff,
  legendary: 0xff9500,
});

interface FactorioQualitySVGProps {
  class?: JSX.ElementAttributes<HTMLElement>["class"];
  inline?: boolean;
  strokeWidth?: number;
  value: keyof typeof QUALITY_DOTS | string;
}
export default function FactorioQualitySVG(props: FactorioQualitySVGProps) {
  return (
    <Show when={keyIn(props.value, QUALITY_DOTS) ? props.value : null}>
      {(value) => (
        <Show when={props.inline} fallback={<QualitySVG {...props} value={value()} />}>
          <span class={clsx("inline-flex align-middle", props.class)}>
            <QualitySVG {...props} value={value()} />
          </span>
        </Show>
      )}
    </Show>
  );
}

interface QualitySVGProps {
  strokeWidth?: number;
  value: keyof typeof QUALITY_DOTS;
}
function QualitySVG(props: QualitySVGProps) {
  const size = 100;
  const strokeWidth = createMemo(() => props.strokeWidth ?? 10);
  const padding = createMemo(() => strokeWidth() / 2);
  const radius = createMemo(() => size / 4);

  return (
    <svg viewBox={`${-padding()} ${-padding()} ${size + strokeWidth()} ${size + strokeWidth()}`} class="w-full h-full p-1">
      <For each={QUALITY_DOTS[props.value]}>
        {([x, y]) => <circle cx={x * (size / 2) + size / 4} cy={(1 - y) * (size / 2) + size / 4} r={radius()} />}
      </For>
      <For each={QUALITY_DOTS[props.value]}>
        {([x, y]) => (
          <circle
            cx={x * (size / 2) + size / 4}
            cy={(1 - y) * (size / 2) + size / 4}
            r={radius()}
            fill={`#${QUALITY_COLORS[props.value].toString(16)}`}
            stroke="black"
            stroke-width={strokeWidth()}
          />
        )}
      </For>
    </svg>
  );
}
