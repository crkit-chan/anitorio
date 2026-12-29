import type { HTMLProps } from "@/utils.ts";
import clsx from "clsx";

interface FactorioPanelInsetLightProps extends HTMLProps<"children" | "class"> {}
export default function FactorioPanelInsetLight(props: FactorioPanelInsetLightProps) {
  return (
    <div class={clsx("panel-inset-light px-3 pt-2 py-1 shadow-md w-full max-w-md overflow-y-auto", props.class)}>{props.children}</div>
  );
}
export { FactorioPanelInsetLight };
