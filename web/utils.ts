import { type ComputeFunction, createEffect, createSignal, type MemoOptions, onSettled, type Signal, type SignalOptions } from "solid-js";

export const ArrayBufferCls = globalThis.crossOriginIsolated && typeof SharedArrayBuffer !== "undefined" ? SharedArrayBuffer : ArrayBuffer;
export type ArrayBufferCls = ArrayBuffer | SharedArrayBuffer;

/** Typed utility function that returns narrows the input key to be a keyof the given object.
 *
 * Use with caution, may not always hold true at runtime.
 */
export function keyIn<T>(key: any, obj: T): key is keyof T {
  return key in (obj as any);
}

export function isInstanceOf<T extends abstract new (...args: any[]) => any>(obj: unknown, cls: T | undefined): obj is InstanceType<T> {
  return typeof cls !== "undefined" && obj instanceof cls;
}
export function formatDuration(totalMs: number, { format = "number" }: { format?: "number" | "hms" } = {}): string {
  const totalSeconds = Math.floor(totalMs / 1000);

  const h = Math.floor(totalSeconds / 3600);
  const m = Math.floor((totalSeconds % 3600) / 60);
  const s = totalSeconds % 60;
  const ms = Math.floor(totalMs % 1000);

  if (format === "hms") {
    return Object.entries(h ? { h, m, s } : m ? { m, s } : { s, ms })
      .map(([k, v]) => v.toString() + k)
      .join(" ");
  }

  return [
    Object.values(h ? { h, m, s } : { m, s })
      .map((v) => v.toString().padStart(2, "0"))
      .join(":"),

    "." + ms.toString().padStart(3, "0"),
  ].join("");
}
export function formatFileSize(bytes: number) {
  if (bytes === 0) return "0 Bytes";

  const UNIT = 1024;
  const sign = bytes < 0 ? "-" : "";
  bytes = Math.abs(bytes);
  const units = ["Bytes", "KB", "MB", "GB", "TB"];
  const i = Math.floor(Math.log(bytes) / Math.log(UNIT));
  const value = bytes / UNIT ** i;

  return `${sign}${+value.toFixed(2)} ${units[i]}`;
}

export function onRef<T extends Element>(callback: (element: () => T) => void) {
  let element!: T;

  callback(() => element);

  return (el: T) => (element = el);
}

/**
 * Allows the old functionality of using onMount() inside the ref of an element.
 *
 * This functionality was removed in solid-js 2.0, this function acts as a utility
 * providing the original functionality.
 */
export function onRefSettled<T extends Element>(callback: (element: () => T) => void) {
  let element!: T;

  onSettled(() => {
    callback(() => element);
  });

  return (el: T) => (element = el);
}

/** Converts from a falsey / truthy input to the string literal "true" or `undefined`,
 * for use with aria fields on HTML.
 */
export function toAria<T>(input: T) {
  return input ? "true" : undefined;
}

export function useErrM(el: HTMLElement) {
  let errMsg: string | null = null;

  const obj = {
    clear() {
      errMsg = null;
    },
    get() {
      return errMsg;
    },
    report(msg: string) {
      errMsg = msg;
      obj.test();
    },
    set(msg: string) {
      errMsg = msg;
    },
    test() {
      const isInput = (el: HTMLElement) =>
        el instanceof HTMLButtonElement ||
        el instanceof HTMLInputElement ||
        el instanceof HTMLObjectElement ||
        el instanceof HTMLSelectElement ||
        el instanceof HTMLTextAreaElement;

      if (errMsg) {
        if (isInput(el)) {
          el.setCustomValidity(errMsg);
          el.reportValidity();
        }
        el.setAttribute("aria-invalid", "true");
        return false;
      }
      if (isInput(el)) {
        el.setCustomValidity("");
        el.reportValidity();
      }
      el.setAttribute("aria-invalid", "false");
      return true;
    },
  };

  return obj;
}

export function binaryInsert<T>(arr: T[], value: T, compare: (a: T, b: T) => number): number {
  let lo = 0;
  let hi = arr.length;

  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (compare(arr[mid], value) < 0) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }

  arr.splice(lo, 0, value);
  return lo;
}
export function binarySearch<T>(arr: T[], value: T, compare: (a: T, b: T) => number): number {
  let lo = 0;
  let hi = arr.length;

  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (compare(arr[mid], value) < 0) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }

  return lo < arr.length && compare(arr[lo], value) === 0 ? lo : -1;
}

export type ValueOf<T> = T[keyof T];

export function pxToRem(px: number): number {
  return px / parseFloat(getComputedStyle(document.documentElement).fontSize);
}

export function kebabCaseToSentenceCase<S extends string>(str: S): SentenceCase<S> {
  return (str && str[0].toUpperCase() + str.slice(1).replaceAll("-", " ")) as SentenceCase<S>;
}

// i was bored
type KebabCaseToSentenceCase<S extends string> = S extends `${infer First}-${infer Rest}` ? `${First} ${KebabCaseToSentenceCase<Rest>}` : S;
type SentenceCase<S extends string> = S extends `${infer First}${infer Rest}` ? `${Uppercase<First>}${KebabCaseToSentenceCase<Rest>}` : S;

export const { BASE_URL } = import.meta.env;
export const nullify = <T>(): T | null => null;

export function maybeToEntries<T>(
  v: T,
): T extends readonly unknown[] ? T : T extends object ? [keyof T, T[keyof T]][] : T extends [keyof (infer K), infer V] ? [K, V][] : never {
  if (Array.isArray(v)) return v as any;
  if (typeof v !== "object" || v === null) return v as any;
  return Object.entries(v) as any;
}

export function useLocalStorageJSON<T>(key: string, initialValue: Exclude<T, Function>) {
  const value = createValue(initialValue);

  onSettled(() => {
    const item = localStorage.getItem(key);
    item && value.set(JSON.parse(item));
  });
  createEffect(
    () => JSON.stringify(value()),
    (json) => {
      localStorage.setItem(key, json);
    },
  );

  return value;
}

type CreateValueResult<T> = Signal<T>[0] & { set: Signal<T>[1] };

export const createValue = ((...args: unknown[]) => {
  const [get, set] = (createSignal as (...args: any[]) => Signal<any>)(...args);
  return Object.assign(get, { set });
}) as {
  <T>(): CreateValueResult<T | undefined>;
  <T>(value: Exclude<T, Function>, options?: SignalOptions<T>): CreateValueResult<T>;
  <T>(fn: ComputeFunction<NoInfer<T>, T>, options: SignalOptions<T> & MemoOptions<T> & { loadingValue: T }): CreateValueResult<T>;
  <T>(fn: ComputeFunction<undefined | NoInfer<T>, T>, options?: SignalOptions<T> & MemoOptions<T>): CreateValueResult<T>;
};

export function resizeDimensions<T extends number[]>(
  dim: T,
  { allowUpscale = false, maxSize }: { allowUpscale?: boolean; maxSize: number },
) {
  let ratio = Math.min(maxSize, 0xffff_ffff) / Math.max(...dim); // limit to u32

  if (!allowUpscale) ratio = Math.min(1, ratio);

  return dim.map((v) => Math.max(1, Math.round(v * ratio))) as { [K in keyof T]: number };
}
