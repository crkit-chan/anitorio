import { createImperative } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { type Ref } from "solid-js";
import FactorioDialog, { type FactorioDialogApi } from "./FactorioDialog.tsx";

export interface FactorioDialogDeleteApi extends FactorioDialogApi {}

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
  let refDialog!: FactorioDialogApi;

  return (
    <FactorioDialog ref={(ref) => createImperative(props, (refDialog = ref))}>
      <div class="flex w-screen h-screen items-center justify-center">
        <div class="panel-container w-100">
          <div class="panel">
            <div class="flex flex-col items-center justify-center">
              {props.children}
              <hr class="my-5" />
              <div class="flex justify-between w-full">
                <button
                  class="button"
                  type="button"
                  onClick={() => {
                    props.onCancel?.();
                    (props.autoclose ?? true) && refDialog.hide();
                  }}
                >
                  {props.cancelTitle ?? "Cancel"}
                </button>
                <button
                  class="button button-red min-w-[128px]"
                  type="button"
                  onClick={() => {
                    props.onConfirm?.();
                    (props.autoclose ?? true) && refDialog.hide();
                  }}
                >
                  {props.deleteTitle ?? "Delete"}
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </FactorioDialog>
  );
}
