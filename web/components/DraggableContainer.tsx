import { FactorioDialogContext } from "@/components/FactorioDialog.tsx";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { createContext, createEffect, createSignal, onSettled, useContext } from "solid-js";

interface DragContextValue {
  onPointerDown: JSX.EventHandler<HTMLElement, PointerEvent>;
  onPointerMove: JSX.EventHandler<HTMLElement, PointerEvent>;
  onPointerUp: JSX.EventHandler<HTMLElement, PointerEvent>;
  onPointerCancel: JSX.EventHandler<HTMLElement, PointerEvent>;
}

const DragContext = createContext<DragContextValue>();

function DragHandle(props: JSX.HTMLAttributes<HTMLDivElement>) {
  const context = useContext(DragContext);
  if (!context) throw new Error("DragHandle must be inside DraggableContainer");
  return <div {...context} {...props} class={["cursor-grab touch-none active:cursor-grabbing", props.class]} />;
}

interface DraggableContainerProps {
  autoCenter?: boolean;
  children: JSX.Element;
  center?: boolean;
  class?: string;
  initialX?: number;
}

export default function DraggableContainer(props: DraggableContainerProps) {
  const dialog = useContext(FactorioDialogContext);
  const [position, setPosition] = createSignal<{ x: number; y: number }>();

  let originalPos: { x: number; y: number } | undefined = undefined;
  let refContainer!: HTMLDivElement;
  let drag: { pointerId: number; startX: number; startY: number; originX: number; originY: number } | undefined;

  function onPointerDown(event: PointerEvent) {
    if (event.button !== 0 || drag) return;

    drag = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: position()!.x,
      originY: position()!.y,
    };
    (event.currentTarget! as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onPointerMove(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    setPosition({
      x: drag.originX + event.clientX - drag.startX,
      y: drag.originY + event.clientY - drag.startY,
    });
  }

  function onPointerUp(event: PointerEvent) {
    if (drag?.pointerId !== event.pointerId) return;
    drag = undefined;
  }

  function centerPosition() {
    const rect = refContainer.getBoundingClientRect();
    setPosition({ x: (window.innerWidth - rect.width) / 2, y: (window.innerHeight - rect.height) / 2 });
  }

  function resetPosition() {
    const rect = refContainer.getBoundingClientRect();
    return setPosition({ x: rect.left, y: rect.top });
  }

  createEffect(
    () => ({ autoCenter: props.autoCenter, isOpen: dialog?.isOpen() }),
    ({ autoCenter, isOpen }) => {
      (autoCenter ?? true) && (isOpen ?? true) && centerPosition();
    },
  );

  onSettled(() => {
    originalPos = resetPosition();
    return () => (drag = undefined);
  });

  return (
    <DragContext value={{ onPointerDown, onPointerMove, onPointerUp, onPointerCancel: onPointerUp }}>
      <div class="flex w-full h-full justify-center">
        <div
          ref={refContainer}
          class={props.class}
          style={{
            position: "fixed",
            left: position() ? `${position()!.x}px` : undefined,
            top: position() ? `${position()!.y}px` : undefined,
          }}
        >
          {props.children}
        </div>
      </div>
    </DragContext>
  );
}
DraggableContainer.DragHandle = DragHandle;
