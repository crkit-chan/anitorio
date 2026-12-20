import DraggableContainer from "@/components/DraggableContainer.tsx";
import type { JSX } from "@solidjs/web/jsx-runtime";

interface FactorioDraggableHeaderProps {
  children?: JSX.Element;
  title: string;
}
export default function FactorioDraggableHeader(props: FactorioDraggableHeaderProps) {
  return (
    <div class="flex items-center justify-between h-6 mb-4 py-2">
      <div class="flex flex-1 h-full">
        <div title={props.title} class="text-tan-500 font-semibold text-xl m-0 leading-none h-6 shrink-0">
          {props.title}
        </div>
        <DraggableContainer.DragHandle class="handle cursor-pointer h-6! flex-1 ml-5 mr-4!" />
      </div>
      <div class="h-full">{props.children}</div>
    </div>
  );
}
