import FactorioTooltip from "@/components/FactorioTooltip.tsx";
import type { SignalData } from "@/data.ts";
import type { SignalID } from "@anitorio_wasm";
import { createMemo, For, Show, type Signal } from "solid-js";
import { SignalSelector } from "./SignalSelector.tsx";

export const SIGNAL_SELECTOR_KEYS = Object.freeze(["f", "p", "s", "t"] as const);
export type TimingSignals = Record<(typeof SIGNAL_SELECTOR_KEYS)[number], SignalID>;

export interface SignalSelectorsProps {
  setValues: Signal<TimingSignals>[1];
  signalData: SignalData;
  values: TimingSignals;
}
export default function SignalSelectors(props: SignalSelectorsProps) {
  const allowedTypeMap = createMemo(() => {
    const sigs = props.signalData.signals;
    const typeMap = new Map<string, string[]>();
    for (const s of sigs) {
      typeMap.set(s.type, typeMap.get(s.type) ?? []);
      typeMap.get(s.type)!.push(s.name);
    }
    return typeMap;
  });

  function hasSignal(key: string, signal: SignalID) {
    const { type, name, quality } = signal;
    return !!Object.entries(props.values).find(([k, v]) => k !== key && v.type === type && v.name === name && v.quality === quality);
  }

  return (
    <div class="w-full space-evenly flex flex-col gap-5">
      <Show when={allowedTypeMap()}>
        <datalist id="signals">
          <For each={Array.from(allowedTypeMap()!.entries())}>
            {([k, v]) => <For each={v}>{(v) => <option value={`${k}.${v}`} />}</For>}
          </For>
        </datalist>

        <For each={SIGNAL_SELECTOR_KEYS}>
          {(key) => (
            <div class="flex flex-col factorio-form-element justify-between w-full">
              <label class="flex items-center text-white-500" for="maxsize">
                <div class="text-tan-500 font-semibold">Signal {key.toUpperCase()}</div>
                <FactorioTooltip
                  name={`Signal ${key.toUpperCase()}`}
                  tooltip="Used to internally time the blueprint. All timing signals must be unique."
                  splash="Reserved for timing wires; data combinators will not use these signals."
                />
              </label>

              <SignalSelector
                hasSignal={(signal) => hasSignal(key, signal)}
                setValue={(v) => props.setValues((prev) => ({ ...prev, [key]: v }))}
                value={() => props.values[key]}
                signalData={props.signalData}
                allowedTypeMap={allowedTypeMap()!}
              />
            </div>
          )}
        </For>
      </Show>
    </div>
  );
}
