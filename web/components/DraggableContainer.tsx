import { type JSX, createContext, createSignal, onCleanup, onMount, useContext } from "solid-js";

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

  return (
    <div
      {...context}
      {...props}
      classList={{
        "cursor-grab": true,
        "touch-none": true,
        "active:cursor-grabbing": true,
      }}
      class={props.class}
    />
  );
}

interface DraggableContainerProps {
  children: JSX.Element;
  class?: string;
  initialX?: number;
  initialY?: number;
}

export default function DraggableContainer(props: DraggableContainerProps) {
  const [position, setPosition] = createSignal<{ x: number; y: number }>();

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

  onMount(() => {
    if (!position()) {
      const rect = refContainer.getBoundingClientRect();
      setPosition({ x: rect.left, y: rect.top });
    }
  });
  onCleanup(() => (drag = undefined));

  return (
    <DragContext.Provider value={{ onPointerDown, onPointerMove, onPointerUp, onPointerCancel: onPointerUp }}>
      <div
        ref={refContainer}
        class={props.class}
        style={{
          // position: "absolute",
          left: position() ? `${position()!.x}px` : undefined,
          top: position() ? `${position()!.y}px` : undefined,
          translate: position() ? "none" : undefined, // Fixes issues when using translate
        }}
      >
        {props.children}
      </div>
    </DragContext.Provider>
  );
}
DraggableContainer.DragHandle = DragHandle;
