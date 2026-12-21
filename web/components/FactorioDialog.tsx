import { createImperative } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { createContext, createEffect, createSignal } from "solid-js";

interface FactorioDialogContextValue {
  isOpen(): boolean;
}

export const FactorioDialogContext = createContext<FactorioDialogContextValue | null>(null);

export interface FactorioDialogApi {
  hide(): void;
  show(): void;
  toggle(): void;

  isOpen(): boolean;
  setIsOpen(value: boolean): void;
}

interface FactorioDialogProps {
  onClose?(): void;
  onConfirm?(): void;
  ref?: FactorioDialogApi | ((api: FactorioDialogApi) => void);

  autoclose?: boolean;
  children: JSX.Element;
  open?: boolean;
}

export default function FactorioDialog(props: FactorioDialogProps) {
  let dialog!: HTMLDialogElement;

  const [isOpen, setIsOpen] = createSignal(false);

  function show() {
    setIsOpen(true);
  }
  function hide() {
    setIsOpen(false);
  }
  function toggle() {
    setIsOpen((v) => !v);
  }
  function handleClose() {
    setIsOpen(false);
    props.onClose?.();
  }

  createImperative(props, { hide, isOpen, setIsOpen, show, toggle });

  createEffect(isOpen, (open) => {
    if (open) {
      if (!dialog.open) dialog.showModal();
      window.dispatchEvent(new Event("factorio-dialog-open"));
    } else if (dialog.open) {
      dialog.close();
    }
  });

  createEffect(
    () => props.open,
    (open) => {
      open !== undefined && setIsOpen(open);
    },
  );

  return (
    <dialog
      ref={dialog}
      class="fixed inset-0 m-0 w-screen h-screen max-w-none max-h-none border-0 bg-transparent p-0"
      onClose={handleClose}
      onClick={(evt) => evt.target === dialog && hide()}
    >
      <div class="fixed inset-0 w-screen h-screen m-auto bg-transparent pointer-events-none">
        <div class="pointer-events-auto">
          <FactorioDialogContext value={{ isOpen }}>{props.children}</FactorioDialogContext>
        </div>
      </div>
    </dialog>
  );
}
