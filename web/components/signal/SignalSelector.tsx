import FactorioQualitySelector from "@/components/FactorioQualitySelector.tsx";
import { SignalData } from "@/data.ts";
import { preventDefault, useErrM } from "@/utils.ts";
import type { SignalID } from "@anitorio_wasm";
import type { Accessor } from "solid-js";

export interface SignalSelectorProps {
  allowedTypeMap: Readonly<Record<string, string[]>>;
  hasSignal(s: SignalID): boolean;
  onChange(value: SignalID): void;
  signalData: SignalData;
  value: Accessor<SignalID>;
}
export function SignalSelector(props: SignalSelectorProps) {
  return (
    <div class="flex gap-1 items-center">
      <div class="factorio-form-element">
        <input
          class="py-1 flex-1"
          list="signals"
          type="text"
          aria-label="name"
          placeholder="<type>.<name>"
          value={`${props.value().type}.${props.value().name}`}
          onInput={preventDefault((evt) => {
            const el = evt.currentTarget;
            const errM = useErrM(el);
            const parts = el.value.split(".");

            if (parts.length !== 2) {
              errM.report("Invalid format, expected: <type>,<name>");
              return;
            }
            const [type, name] = parts.map((v) => v.trim());

            if (!(type in props.allowedTypeMap)) {
              errM.report(
                `Signal type "${type}" not found.\n\nAvailable types: ` +
                  [...new Set([...Object.keys(props.allowedTypeMap)].map((t) => `"${t}"`))].join(", "),
              );
            } else if (!props.allowedTypeMap[type]!.includes(name)) {
              errM.report(`Signal "${type}.${name}" does not exist.`);
            } else if (props.hasSignal({ ...props.value(), type, name })) {
              errM.report(`Duplicate signal "${type}.${name} with quality ${props.value().quality}"`);
            }
            if (!errM.test()) return;

            props.onChange({ ...props.value(), name, type });
          })}
        />
      </div>

      <FactorioQualitySelector
        options={props.signalData.qualities}
        value={() => props.value().quality}
        onChange={(quality) => props.onChange({ ...props.value(), quality })}
        tooltip={
          <span>
            Maps to the quality <code>{props.value().quality}</code>.
          </span>
        }
      />
    </div>
  );
}
