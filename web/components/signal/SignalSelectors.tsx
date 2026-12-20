import FactorioTooltip from "@/components/FactorioTooltip.tsx";
import type { SignalData } from "@/data.ts";
import { formatJson } from "@/jsonUtil.ts";
import type { SignalID } from "@anitorio_wasm";
import { createMemo, For, Show, type Signal } from "solid-js";
import { SignalSelector } from "./SignalSelector.tsx";

export const SIGNAL_SELECTOR_KEYS = Object.freeze(["f", "p", "s", "t"] as const);
export type TimingSignals = Record<(typeof SIGNAL_SELECTOR_KEYS)[number], SignalID>;

export interface SignalSelectorsProps {
  onChange: Signal<TimingSignals>[1];
  signalData: SignalData;
  value: TimingSignals;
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
    return !!Object.entries(props.value).find(([k, v]) => k !== key && v.type === type && v.name === name && v.quality === quality);
  }

  return (
    <Show when={allowedTypeMap()}>
      {(allowedTypeMap) => (
        <div class="w-full space-evenly flex flex-col gap-1">
          <datalist id="signals">
            <For each={Array.from(allowedTypeMap().entries())}>
              {([k, v]) => <For each={v}>{(v) => <option value={`${k}.${v}`} />}</For>}
            </For>
          </datalist>

          <For each={SIGNAL_SELECTOR_KEYS}>
            {(key) => (
              <div class="flex factorio-form-element h-8 p-0 m-0 justify-between w-full">
                <div class="flex h-full justify-between items-center shrink-0">
                  <label class="h-full flex justify-between items-center text-white-500" for="maxsize">
                    Signal {key.toUpperCase()}
                  </label>
                  <div>
                    <FactorioTooltip
                      name={`Signal ${key.toUpperCase()}`}
                      tooltip={
                        <div>
                          Used to internally time the blueprint. All timing signals must be unique.
                          <br />
                          <code>{formatJson(JSON.stringify(props.value[key]))}</code>
                        </div>
                      }
                      splash="Reserved for timing wires; data combinators will not use these signals."
                    />
                  </div>
                </div>

                <SignalSelector
                  hasSignal={(signal) => hasSignal(key, signal)}
                  onChange={(v) => props.onChange((prev) => ({ ...prev, [key]: v }))}
                  value={() => props.value[key]}
                  signalData={props.signalData}
                  allowedTypeMap={allowedTypeMap()}
                />
              </div>
            )}
          </For>
        </div>
      )}
    </Show>
  );
}
