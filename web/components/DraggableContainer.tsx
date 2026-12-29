import { FactorioDialogContext } from "@/components/FactorioDialog.tsx";
import type { HTMLProps } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { createContext, createEffect, createMemo, onSettled, useContext } from "solid-js";

interface DragContextValue extends Required<HTMLProps<"onPointerCancel" | "onPointerDown" | "onPointerMove" | "onPointerUp">> {}

const DragContext = createContext<DragContextValue>();

function DragHandle(props: JSX.HTMLAttributes<HTMLDivElement>) {
  const context = useContext(DragContext);
  if (!context) throw new Error("DragHandle must be inside DraggableContainer");
  return <div {...context} {...props} class={["cursor-grab touch-none active:cursor-grabbing", props.class]} />;
}

interface DraggableContainerProps extends HTMLProps<"children">, Partial<HTMLProps<"class">> {
  autocenter?: boolean;
  center?: boolean;
  startx?: number;
  starty?: number;
}
export default function DraggableContainer(props: DraggableContainerProps) {
  const position = { x: props.startx ?? 0.5, y: props.starty ?? 0.5 };

  const autocenter = createMemo(() => props.autocenter ?? true);
  const dialog = useContext(FactorioDialogContext);

  let refContainer!: HTMLDivElement;
  let drag: { pointerId: number; startX: number; startY: number; originX: number; originY: number } | undefined;

  function onPointerDown(event: PointerEvent) {
    if (event.button !== 0 || drag) return;

    drag = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: position.x * window.innerWidth,
      originY: position.y * window.innerHeight,
    };
    (event.currentTarget! as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onPointerMove(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointerId) return;

    position.x = (drag.originX + event.clientX - drag.startX) / window.innerWidth;
    position.y = (drag.originY + event.clientY - drag.startY) / window.innerHeight;

    updatePosition();
  }

  function onPointerUp(event: PointerEvent) {
    if (drag?.pointerId !== event.pointerId) return;
    drag = undefined;
  }

  function updatePosition() {
    refContainer.style.left = `${position.x * 100}vw`;
    refContainer.style.top = `${position.y * 100}vh`;
  }

  createEffect(
    () => ({ autocenter: autocenter(), isOpen: dialog?.isOpen() }),
    ({ autocenter, isOpen }) => {
      autocenter && isOpen && ((position.x = 0.5), (position.y = 0.5));
    },
  );

  onSettled(() => {
    function update() {
      updatePosition();
      requestAnimationFrame(update);
    }
    requestAnimationFrame(update);

    return () => (drag = undefined);
  });

  return (
    <DragContext value={{ onPointerDown, onPointerMove, onPointerUp, onPointerCancel: onPointerUp }}>
      <div class="flex w-screen h-full justify-center">
        <div ref={refContainer} class={props.class} style={{ position: "fixed", transform: "translate(-50%, -50%)" }}>
          {props.children}
        </div>
      </div>
    </DragContext>
  );
}
DraggableContainer.DragHandle = DragHandle;
