import CycleButton from "@/components/CycleButton.tsx";
import FactorioQualitySVG, { QUALITY_COLORS } from "@/components/FactorioQualitySVG.tsx";
import FactorioTooltip from "@/components/FactorioTooltip.tsx";
import { keyIn } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { createMemo, Show } from "solid-js";

interface FactorioQualitySelectorProps {
  onChange(value: string): void;
  options: readonly string[];
  tooltip?: JSX.Element;
  value(): string;
}
export default function FactorioQualitySelector(props: FactorioQualitySelectorProps) {
  const color = createMemo(() => {
    const q = props.value();
    if (keyIn(q, QUALITY_COLORS)) return `#${QUALITY_COLORS[q].toString(16)}`;
  });

  return (
    <FactorioTooltip
      name={`Quality: ${props.value()}`}
      tooltip={props.tooltip}
      splash={
        props.value() === "quality-unknown" && (
          <>
            <code>quality-unknown</code> is an internal quality in Factorio (added in v2.0.0). Exists in both Space Age and the base game.
          </>
        )
      }
    >
      <CycleButton
        value={props.value()}
        getLabel={(q) => (
          <div class={["text-3xl font-light bg-gray-100 w-8 h-8"]} style={{ "background": color() }}>
            <Show when={keyIn(q, QUALITY_COLORS) ? q : undefined} fallback="?" keyed>
              {(q) => <FactorioQualitySVG value={q} />}
            </Show>
          </div>
        )}
        onChange={(q) => props.onChange(q)}
        options={props.options}
        style={{ "--hover-color": color() }}
      />
    </FactorioTooltip>
  );
}
