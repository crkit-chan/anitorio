import infoIcon from "@/assets/img/info.png";
import { SelectOption } from "@/components/FactorioSelect.tsx";
import type { HTMLProps } from "@/utils.ts";
import { Portal } from "@solidjs/web";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { createSignal, For, Show } from "solid-js";

export interface FactorioTooltipProps extends HTMLProps<"children"> {
  name: string;
  options?: (readonly [string, string | SelectOption])[];
  splash?: JSX.Element;
  tooltip?: JSX.Element;
}

export default function FactorioTooltip(props: FactorioTooltipProps) {
  const [isTouch, setIsTouch] = createSignal(false);
  const [open, setOpen] = createSignal(false);

  const refs = {} as { body: HTMLDivElement; tooltip: HTMLDivElement };

  function handleMouseMove(e: MouseEvent) {
    const { tooltip } = refs;
    const rect = tooltip.getBoundingClientRect();

    let [x, y] = [e.clientX + 20, e.clientY + 20];

    if (x + rect.width > window.innerWidth) x = e.clientX - rect.width - 10;
    if (y + rect.height > window.innerHeight) y = e.clientY - rect.height - 10;

    tooltip.style.transform = `translate3d(${x}px, ${y}px, 0)`;
  }

  return (
    <>
      <div
        class="tooltip-trigger inline-flex"
        onPointerEnter={(e) => e.pointerType === "mouse" && refs.tooltip.showPopover()}
        onPointerLeave={(e) => e.pointerType === "mouse" && refs.tooltip.hidePopover()}
        onPointerMove={(e) => e.pointerType === "mouse" && handleMouseMove(e)}
        onPointerUp={(e) => {
          if (e.pointerType !== "touch") return;

          setIsTouch(true);

          if (open()) {
            refs.tooltip.hidePopover();
            setOpen(false);
          } else {
            handleMouseMove(e);
            refs.tooltip.showPopover();
            setOpen(true);
          }
        }}
        onWheel={(e) => {
          if (!e.shiftKey) return;

          const body = refs.body;
          const maxScroll = body.scrollHeight - body.clientHeight;

          if (maxScroll <= 1) return;

          e.preventDefault();
          body.scrollTop += e.deltaY || e.deltaX;
        }}
      >
        <Show when={!props.children} fallback={props.children}>
          <img role="note" src={infoIcon} class="inline-block ml-1 mb-0.5 w-4 h-4" alt="Info" />
        </Show>
      </div>

      <Portal>
        <div ref={refs.tooltip} class="tooltip fixed pointer-events-auto" role="tooltip" popover="manual">
          <div class="tooltip-header">{props.name}</div>
          <div ref={refs.body} class={["overflow-y-auto", { "max-h-50": !isTouch() }]}>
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
                            <span class="font-semibold text-cyan-500">{v.name}:</span>{" "}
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
        </div>
      </Portal>
    </>
  );
}
