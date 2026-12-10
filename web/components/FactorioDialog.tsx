import { createEffect, createSignal } from "solid-js";
import { JSX } from "solid-js/jsx-runtime";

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
  ref: FactorioDialogApi | ((api: FactorioDialogApi) => void);

  autoclose?: boolean;
  children: JSX.Element;
}

export default function FactorioDialog(props: FactorioDialogProps) {
  let dialog!: HTMLDialogElement;
  let [isOpen, setIsOpen] = createSignal(false);

  function show() {
    dialog.showModal();
    setIsOpen(true);
  }
  function hide() {
    props.onClose?.();
    dialog.close();
    setIsOpen(false);
  }

  (props.ref as (api: FactorioDialogApi) => void)?.({ hide, isOpen, setIsOpen, show, toggle: () => setIsOpen((v) => !v) });

  createEffect(() => {
    if (isOpen() !== dialog.open) {
      isOpen() ? show() : hide();
    }
  });

  return (
    <dialog ref={dialog} onClick={(evt) => evt.target === dialog && hide()}>
      {props.children}
    </dialog>
  );
}
export { FactorioDialog };
