import { createImperative } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { type Ref } from "solid-js";

export interface FactorioDialogDeleteApi {
  show(): void;
  hide(): void;
}

export interface FactorioDialogDeleteProps {
  onCancel?(): void;
  onConfirm?(): void;
  ref: Ref<FactorioDialogDeleteApi>;

  autoclose?: boolean;
  cancelTitle?: string;
  deleteTitle?: string;

  children: JSX.Element;
}

export default function FactorioDialogDelete(props: FactorioDialogDeleteProps) {
  let refDialog!: HTMLDialogElement;

  function show() {
    refDialog.showModal();
  }
  function hide() {
    refDialog.close();
  }

  createImperative(props, { show, hide });

  return (
    <dialog class="panel fixed max-w-100 left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 backdrop:bg-black/60" ref={refDialog}>
      <div class="flex flex-col items-center justify-center">
        {props.children}
        <hr class="my-5" />
        <div class="flex justify-between w-full">
          <button
            class="button"
            type="button"
            onClick={() => {
              props.onCancel?.();
              (props.autoclose ?? true) && hide();
            }}
          >
            {props.cancelTitle ?? "Cancel"}
          </button>
          <button
            class="button button-red min-w-[128px]"
            type="button"
            onClick={() => {
              props.onConfirm?.();
              (props.autoclose ?? true) && hide();
            }}
          >
            {props.deleteTitle ?? "Delete"}
          </button>
        </div>
      </div>
    </dialog>
  );
}
