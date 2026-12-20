import { SelectOption } from "@/components/FactorioSelect.tsx";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { createMemo, For, Loading, Show } from "solid-js";

export interface FactorioTooltipProps {
  children?: JSX.Element;
  name: string;
  options?: (readonly [string, string | SelectOption])[];
  splash?: JSX.Element;
  tooltip?: JSX.Element;
}
export default function FactorioTooltip(props: FactorioTooltipProps) {
  const infoIcon = createMemo(() => import("@/assets/img/info.png").then((m) => m.default));

  function handleMouseMove(e: MouseEvent & { currentTarget: Element }) {
    const trigger = e.currentTarget;
    const tooltip = trigger.nextElementSibling! as HTMLElement;
    const rect = trigger.getBoundingClientRect();

    const vpWidth = window.innerWidth;
    const vpHeight = window.innerHeight;
    const tooltipRect = tooltip.getBoundingClientRect();

    let x = e.clientX + 20;
    let y = e.clientY + 20;

    // Check if tooltip would go off-screen to the right
    if (x + tooltipRect.width > vpWidth) {
      x = e.clientX - tooltipRect.width - 10;
    }

    // Check if tooltip would go off-screen at the bottom
    if (y + tooltipRect.height > vpHeight) {
      y = e.clientY - tooltipRect.height - 10;
    }

    tooltip.style.left = `${x}px`;
    tooltip.style.top = `${y}px`;
  }

  return (
    <>
      <div class="tooltip-trigger inline-flex" onMouseMove={handleMouseMove}>
        <Show when={!props.children} fallback={props.children}>
          <Loading>
            <Show when={infoIcon()}>
              {(infoIcon) => <img role="note" src={infoIcon()} class="inline-block ml-1 mb-0.5 w-4 h-4 tooltip-trigger" alt="Info" />}
            </Show>
          </Loading>
        </Show>
      </div>

      <div class="tooltip" role="tooltip">
        <div class="tooltip-header">{props.name}</div>
        <Show when={props.tooltip}>{(tooltip) => <div class="text-white font-light">{tooltip()}</div>}</Show>
        <Show when={props.options}>
          {(options) => (
            <div class="mt-2">
              <ul class="list-none pl-2">
                <For each={options()}>
                  {([_, v]) => {
                    if (typeof v === "string") return;
                    return (
                      <li class="before:mr-3 before:content-['•'] text-tan-500">
                        <span class="font-semibold  text-cyan-500">{v.name}:</span>{" "}
                        <span class="text-tan-500 font-semibold">{v.tooltip}</span>
                      </li>
                    );
                  }}
                </For>
              </ul>
            </div>
          )}
        </Show>
        <Show when={props.splash}>{(splash) => <div class="text-tan-500 mt-5 opacity-60">{splash()}</div>}</Show>
      </div>
    </>
  );
}
