import { createLocalStorageJSON } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { omit, onSettled } from "solid-js";

interface PersistentScrollProps extends JSX.ElementAttributes<HTMLDivElement> {
  disabled?: boolean;

  /** The name of the key to use for storing the scroll amount */
  staticStorageKey?: string;
}

/** Uses `localStorage` to persist the scroll info of the wrapped element. */
export default function PersistentScroll(props: PersistentScrollProps) {
  const [scroll, setScroll] = props.staticStorageKey ? createLocalStorageJSON(props.staticStorageKey, { x: 0, y: 0 }) : [];

  let element!: HTMLDivElement;

  onSettled(() => {
    if (!scroll) return;

    // Restore the previous scroll position.
    element.scrollLeft = scroll().x;
    element.scrollTop = scroll().y;

    let timeout: ReturnType<typeof setTimeout> | undefined;

    function storeScrollPosition() {
      !props.disabled && setScroll({ x: element.scrollLeft, y: element.scrollTop });
    }
    function save() {
      if (timeout !== undefined) clearTimeout(timeout);

      timeout = setTimeout(() => {
        storeScrollPosition();
        timeout = undefined;
      }, 150);
    }

    element.addEventListener("scroll", save, { passive: true });

    return () => {
      element.removeEventListener("scroll", save);

      if (timeout !== undefined) clearTimeout(timeout);

      // Save the final position when the component unmounts.
      storeScrollPosition();
    };
  });

  return <div ref={element} {...omit(props, "staticStorageKey")} />;
}
export { PersistentScroll };
