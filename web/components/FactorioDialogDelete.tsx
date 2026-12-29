import { createImperative, type HTMLProps } from "@/utils.ts";
import { type FactorioDialogApi } from "./FactorioDialog.tsx";
import FactorioDialogWrapper from "./FactorioDialogWrapper.tsx";

export interface FactorioDialogDeleteApi extends FactorioDialogApi {}
interface FactorioDialogDeleteProps extends HTMLProps<"children", FactorioDialogDeleteApi> {
  onCancel?(): void;
  onConfirm?(): void;

  autoclose?: boolean;
  cancelTitle?: string;
  deleteTitle?: string;
}
export default function FactorioDialogDelete(props: FactorioDialogDeleteProps) {
  let refDialog!: FactorioDialogApi;

  return (
    <FactorioDialogWrapper title="" ref={(ref) => createImperative(props, (refDialog = ref))}>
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
    </FactorioDialogWrapper>
  );
}
