import { createImperative, type HTMLProps } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import clsx from "clsx";
import { createContext, createEffect, createSignal, useContext, type Setter, type SourceAccessor } from "solid-js";

export const FactorioDialogContext = createContext<FactorioDialogApi | null>(null);

export interface FactorioDialogApi {
  hide(): void;
  show(): void;
  toggle(): void;

  isOpen: SourceAccessor<boolean>;
  setOpen: Setter<boolean>;
}

interface FactorioDialogProps extends HTMLProps<"children", FactorioDialogApi | undefined> {
  onHide?(): void;
  onShow?(): void;
  onToggle?(isOpen: boolean): void;

  /** Utility that can be used to control whether the dialog is open when this signal updates. */
  open?: boolean;

  /** If enabled (disabled by default), the dialog will not auto-close when it loses focus. */
  persistent?: boolean;
}

export default function FactorioDialog(props: FactorioDialogProps) {
  const [isOpen, setIsOpen] = createSignal(() => props.open ?? false);

  let dialog!: HTMLDialogElement;

  function handleIsOpen(isOpen: boolean) {
    isOpen ? props.onShow?.() : props.onHide?.();
    props.onToggle?.(isOpen);
    setIsOpen(isOpen);
  }

  const handle = createImperative(props, {
    hide() {
      if (dialog.open) {
        dialog.close();
        handleIsOpen(false);
      }
    },
    isOpen,
    setOpen(target) {
      const value = typeof target === "function" ? target(dialog.open) : target;
      value ? this.show() : this.hide();
    },
    show() {
      if (!dialog.open) {
        dialog.showModal();
        window.dispatchEvent(new Event("factorio-dialog-open"));
        handleIsOpen(true);
      }
    },
    toggle() {
      this.setOpen(!dialog.open);
    },
  });

  createEffect(
    () => props.open,
    (open) => {
      open !== null && open !== undefined && handle.setOpen(open);
    },
  );

  return (
    <dialog
      ref={dialog}
      class="fixed inset-0 m-0 w-screen h-screen max-w-none max-h-none border-0 bg-transparent p-0"
      onClose={() => handle.hide()}
      onClick={(evt) => !props.persistent && evt.target === dialog && handle.hide()}
    >
      <div class="fixed inset-0 w-screen h-screen m-auto bg-transparent pointer-events-none">
        <div class="pointer-events-auto">
          <FactorioDialogContext value={handle}>{props.children}</FactorioDialogContext>
        </div>
      </div>
    </dialog>
  );
}

interface BackButtonProps extends JSX.ButtonHTMLAttributes<HTMLButtonElement> {}
function BackButton(props: BackButtonProps) {
  const dialog = useContext(FactorioDialogContext)!;

  return (
    <button
      {...props}
      type={props.type ?? "button"}
      class={clsx("button", props.class)}
      onClick={(e) => {
        dialog.hide();
        (props.onClick as Function)?.(e);
      }}
    />
  );
}

FactorioDialog.BackButton = BackButton;
