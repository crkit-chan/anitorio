import FactorioQualitySelector from "@/components/FactorioQualitySelector.tsx";
import { SignalData } from "@/data.ts";
import { useErrM } from "@/utils.ts";
import type { SignalID } from "@anitorio_wasm";

export interface SignalSelectorProps {
  allowedTypeMap: Map<string, string[]>;
  hasSignal(s: SignalID): boolean;
  onChange(v: SignalID): void;
  signalData: SignalData;
  value(): SignalID;
}
export function SignalSelector(props: SignalSelectorProps) {
  const setValue = (update: (prev: SignalID) => SignalID) => {
    props.onChange(update(props.value()));
  };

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
          onInput={(evt) => {
            evt.preventDefault();

            const el = evt.currentTarget;
            const errM = useErrM(el);
            const parts = el.value.split(".");

            if (parts.length !== 2) {
              errM.report("Invalid format, expected: <type>,<name>");
              return;
            }
            const [type, name] = parts.map((v) => v.trim());

            if (!props.allowedTypeMap.has(type)) {
              errM.report(
                `Signal type "${type}" not found.\n\nAvailable types: ` +
                  [...new Set([...props.allowedTypeMap.keys()].map((t) => `"${t}"`))].join(", "),
              );
            } else if (!props.allowedTypeMap.get(type)!.includes(name)) {
              errM.report(`Signal "${type}.${name}" does not exist.`);
            } else if (props.hasSignal({ ...props.value(), type, name })) {
              errM.report(`Duplicate signal "${type}.${name} with quality ${props.value().quality}"`);
            }
            if (!errM.test()) return;

            setValue((prev) => ({ ...prev, name, type }));
          }}
        />
      </div>

      <FactorioQualitySelector
        options={props.signalData.qualities}
        value={() => props.value().quality}
        onChange={(quality) => setValue((prev) => ({ ...prev, quality }))}
        tooltip={
          <span>
            Maps to the quality <code>{props.value().quality}</code>.
          </span>
        }
      />
    </div>
  );
}
