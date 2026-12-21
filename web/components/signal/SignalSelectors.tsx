import FactorioTooltip from "@/components/FactorioTooltip.tsx";
import type { SignalData } from "@/data.ts";
import type { SignalID } from "@anitorio_wasm";
import { createMemo, createSignal, For, Show } from "solid-js";
import { SignalSelector } from "./SignalSelector.tsx";

export const SIGNAL_SELECTOR_KEYS = Object.freeze(["f", "p", "s", "t"] as const);
export type TimingSignals = Record<(typeof SIGNAL_SELECTOR_KEYS)[number], SignalID>;

export interface SignalSelectorsProps {
  onChange(value: TimingSignals): void;
  signalData: SignalData;
  value: TimingSignals;
}
export default function SignalSelectors(props: SignalSelectorsProps) {
  const [showDatalist, setShowDatalist] = createSignal(false);

  const allowedTypeMap = createMemo(() => {
    const typeMap: Record<string, string[]> = Object.create(null);
    for (const { type, name } of props.signalData.signals) {
      (typeMap[type] ??= []).push(name);
    }
    return Object.freeze(typeMap);
  });

  function hasSignal(key: string, signal: SignalID) {
    const { type, name, quality } = signal;
    return !!Object.entries(props.value).find(([k, v]) => k !== key && v.type === type && v.name === name && v.quality === quality);
  }

  return (
    <Show when={allowedTypeMap()}>
      {(allowedTypeMap) => (
        <div class="w-full space-evenly flex flex-col gap-1" onFocusIn={() => setShowDatalist(true)}>
          <Show when={showDatalist()}>
            <datalist id="signals">
              <For each={Object.entries(allowedTypeMap())}>{([k, v]) => <For each={v}>{(v) => <option value={`${k}.${v}`} />}</For>}</For>
            </datalist>
          </Show>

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
                          <code>{JSON.stringify(props.value[key])}</code>
                        </div>
                      }
                      splash="Reserved for timing wires; data combinators will not use these signals."
                    />
                  </div>
                </div>

                <SignalSelector
                  hasSignal={(signal) => hasSignal(key, signal)}
                  onChange={(v) => props.onChange({ ...props.value, [key]: v })}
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
