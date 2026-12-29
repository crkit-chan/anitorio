import DraggableContainer from "@/components/DraggableContainer.tsx";
import type { HTMLProps } from "@/utils.ts";
import { Show } from "solid-js";

interface FactorioDraggableHeaderProps extends HTMLProps<"children"> {
  title?: string;
}
export default function FactorioDraggableHeader(props: FactorioDraggableHeaderProps) {
  return (
    <div class="flex items-center justify-between h-6 mb-4 py-2">
      <div class="flex flex-1 h-full">
        <Show when={props.title}>
          {(title) => (
            <div title={title()} class="text-tan-500 font-semibold text-xl m-0 leading-none h-6 shrink-0">
              {title()}
            </div>
          )}
        </Show>
        <DraggableContainer.DragHandle class="handle cursor-pointer h-6! flex-1 ml-5 mr-4!" />
      </div>
      <div class="h-full">{props.children}</div>
    </div>
  );
}
