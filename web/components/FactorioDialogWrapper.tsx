import { createImperative, type HTMLProps, type Props } from "@/utils.ts";
import type { JSX } from "@solidjs/web/jsx-runtime";
import { Show } from "solid-js";
import DraggableContainer from "./DraggableContainer.tsx";
import FactorioDialog, { type FactorioDialogApi } from "./FactorioDialog.tsx";
import FactorioDraggableHeader from "./FactorioDraggableHeader.tsx";

export interface FactorioDialogWrapperApi extends FactorioDialogApi {}
interface FactorioDialogWrapperProps
  extends
    Partial<HTMLProps<"children", FactorioDialogWrapperApi>>,
    Props<typeof FactorioDialog, "onHide" | "open" | "persistent" | "onShow" | "onToggle">,
    Props<typeof FactorioDraggableHeader, "title">,
    Props<typeof DraggableContainer, "autocenter" | "center"> {
  header?: JSX.Element;
}
export default function FactorioDialogWrapper(props: FactorioDialogWrapperProps) {
  return (
    <FactorioDialog
      ref={(ref) => createImperative(props, ref)}
      onHide={props.onHide}
      onShow={props.onShow}
      onToggle={props.onToggle}
      open={props.open}
      persistent={props.persistent}
    >
      <DraggableContainer class="panel-container flex w-100" autocenter={props.autocenter} center={props.center}>
        <div class="panel form flex-shrink-0 w-full">
          <Show when={props.title}>{(title) => <FactorioDraggableHeader title={title()}>{props.header}</FactorioDraggableHeader>}</Show>

          {props.children}
        </div>
      </DraggableContainer>
    </FactorioDialog>
  );
}
export { FactorioDialogWrapper };
