import { createSignal, For, onSettled, type Ref } from "solid-js";

export interface FactorioToastArgs {
  isError?: boolean;
}
export interface FactorioToastsApi {
  showToast(msg: string, args?: FactorioToastArgs): void;
}
export interface FactorioToastsProps {
  ref: Ref<FactorioToastsApi>;
}
export default function FactorioToasts(props: FactorioToastsProps) {
  const [toasts, setToasts] = createSignal<Record<number, FactorioToastArgs & { msg: string } & { x: number; y: number }>>({});

  let container!: HTMLDivElement;
  let nextToastId = 0;
  let mousePos = { x: 0, y: 0 };

  function showToast(msg: string, args?: FactorioToastArgs) {
    const id = nextToastId++;
    setToasts((prev) => ({ ...prev, [id]: { msg, ...args, ...mousePos } }));
    setTimeout(() => {
      setToasts((prev) => {
        const { [id]: _, ...rest } = prev;
        return rest;
      });
    }, 3000);
  }

  function onMouseMove(e: MouseEvent) {
    const { x, y } = e;
    mousePos = { x, y };
  }

  function bringToFront() {
    container.hidePopover();
    container.showPopover();
  }

  onSettled(() => {
    container.showPopover();

    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("factorio-dialog-open", bringToFront);

    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("factorio-dialog-open", bringToFront);
    };
  });

  (props.ref as Function)?.({ showToast });

  return (
    <div ref={container} popover="manual" class="fixed select-none">
      <For each={Object.values(toasts())}>
        {(t) => {
          let el!: HTMLDivElement;

          onSettled(() => {
            // el.showPopover(); // Show above e.g. other dialogs

            const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);

            const MARGIN = 1.5 * rem;
            const SPEED = 2.5 * rem;

            // Horizontal
            const halfW = el.offsetWidth / 2;
            const x = Math.min(Math.max(t.x, halfW + MARGIN), window.innerWidth - halfW - MARGIN);

            // Vertical
            const desiredY = t.y - MARGIN - el.offsetHeight;
            const startY = Math.max(MARGIN, desiredY);
            const distance = startY - MARGIN;

            if (distance > 0) {
              el.style.setProperty("--duration", `${distance / SPEED}s`);
            } else {
              el.style.animation = "none";
            }

            el.style.left = `${x}px`;
            el.style.overflowWrap = "break-word";
            el.style.top = `${startY}px`;
          });

          return (
            <div ref={el} class="fixed toast">
              {t.msg}
            </div>
          );
        }}
      </For>
    </div>
  );
}
