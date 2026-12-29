import type { JSX } from "@solidjs/web/jsx-runtime";
import { createEffect, createSignal, onSettled, type Ref } from "solid-js";

export const ArrayBufferCls = globalThis.crossOriginIsolated && typeof SharedArrayBuffer !== "undefined" ? SharedArrayBuffer : ArrayBuffer;
export type ArrayBufferCls = ArrayBuffer | SharedArrayBuffer;

/** Typed utility function that returns narrows the input key to be a keyof the given object.
 *
 * Use with caution, may not always hold true at runtime.
 */
export function keyIn<T extends object>(key: string | number | symbol, obj: T): key is keyof T {
  return key in obj;
}

/** Performs a shallow check on every item in the array. */
export function arraysEqual<T>(a: readonly T[], b: readonly T[]) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

/** Utility that returns the `buffer`, `byteOffset` and `byteLength` fields of the input object as an array. */
export function spreadArrayView<T extends ArrayBufferView>(x: T): [T["buffer"], T["byteLength"], T["byteOffset"]] {
  return [x.buffer, x.byteOffset, x.byteLength] as const;
}

export function bigintFracToPercentage(current: bigint, total: bigint, { precision = 5n } = {}): number {
  return Number((current * 100n * 10n ** precision) / total) / 10 ** Number(precision);
}

export function createImperative<T>(props: { ref?: Ref<T> }, value: T): T {
  assignRef(props.ref, value);
  return value;
}

export function assignRef<T>(ref: Ref<T>, value: T) {
  if (Array.isArray(ref)) {
    for (const r of ref) assignRef(r, value);
  } else if (typeof ref === "function") {
    (ref as (val: T) => void)(value);
  }
}

type OmitIfEmptyResult<T> = T extends unknown
  ? TEq<IsTruthy<T>, boolean> extends true
    ? T | undefined
    : TEq<T, ""> extends false
      ? T extends { length: infer L }
        ? [T] extends [string]
          ? T
          : TEq<IsTruthy<L>, boolean> extends true
            ? T | undefined
            : IsTruthy<L> extends true
              ? T
              : undefined
        : undefined
      : undefined
  : never;

/** Returns `undefined` if the input's `length` property is falsy, or if the input itself is falsy.
 *
 * Otherwise, returns the input as-is.
 *
 * Example usage:
 *
 * ```ts
 * const TEST_TYPES = [
 *     omitIfEmpty(0), // undefined
 *     omitIfEmpty(""), // "" | undefined
 *     omitIfEmpty([]), // never[] | undefined
 *     omitIfEmpty(null), // undefined
 *     omitIfEmpty(undefined), // undefined
 *     omitIfEmpty("s" as "s" | 2), // "s" | undefined
 *     omitIfEmpty("s" as "s" | ""), // "s" | undefined
 *     omitIfEmpty("s" as "s" | "q"), // "s" | "q"
 *
 *     omitIfEmpty({ length: 0 }), // { length: number } | undefined
 *     omitIfEmpty({ length: "" }), // { length: string } | undefined
 *     omitIfEmpty({ length: [] }), // { length: never[] }
 *     omitIfEmpty({ length: null }), // undefined
 *     omitIfEmpty({ length: undefined }), // undefined
 *     omitIfEmpty({ length: "s" as "s" | 2 }), // { length: "s" | 2 }
 *     omitIfEmpty({ length: "s" as "s" | "" }), // { length: "s" | 2 } | undefined
 *     omitIfEmpty({ length: "s" as "s" | "q" }), // { length: "s" | 2 }
 *     omitIfEmpty({ length: undefined }), // undefined
 *
 *     omitIfEmpty("" as const), // undefined
 *     omitIfEmpty([] as const), // undefined
 *     omitIfEmpty([1] as const), // readonly [1]
 *
 *     omitIfEmpty(["hello"]), // ["hello"]
 *     omitIfEmpty({}), // {}
 * ] as const;
 * ```
 */
export function omitIfEmpty<T>(x: T): OmitIfEmptyResult<T> {
  return ((x as { length?: unknown })?.length ? x : undefined) as OmitIfEmptyResult<T>;
}

type NonNullableTuple<T extends readonly unknown[]> = { [K in keyof T]: NonNullable<T[K]> };

/**
 * Returns `undefined` if any element of the input array is falsy.
 *
 * Otherwise, returns the array as-is.
 */
export function omitIfAnyNull<T extends readonly unknown[]>(arr: T): NonNullableTuple<T> | undefined {
  return arr.every((v) => v != null) ? (arr as NonNullableTuple<T>) : undefined;
}

export type IsFalsy<T> =
  TEq<T, number> extends true ? boolean : TEq<T, string> extends true ? boolean : T extends Falsy ? true : TEq<T, NumberConstants.NAN>;
export type IsTruthy<T> =
  TEq<T, number> extends true
    ? boolean
    : TEq<T, string> extends true
      ? boolean
      : T extends Falsy
        ? false
        : TNe<T, ""> extends true
          ? true
          : TNe<T, NumberConstants.NAN>;

/**
 * Returns a function that calls `preventDefault()` on the given `Event`, then invokes the given function with the event.
 */
export function preventDefault<T extends Event>(fn: (e: T) => void, stopPropagation = false) {
  return (e: T) => {
    e.preventDefault();
    stopPropagation && e.stopPropagation();
    return fn(e);
  };
}

export function isInstanceOf<T extends abstract new (...args: any[]) => any>(
  obj: unknown,
  cls: () => T | undefined,
): obj is InstanceType<T> {
  try {
    const c = cls();
    return typeof c !== "undefined" && obj instanceof c;
  } catch {
    return false;
  }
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

export function formatFileSize(bytes: bigint | number, { resolution = 0 } = {}): string {
  if (bytes === 0 || bytes === 0n) return "0 Bytes";
  if (typeof bytes === "number") {
    if (!Number.isFinite(bytes)) return "0 Bytes";
    bytes = BigInt(Math.trunc(Math.abs(bytes)));
  }

  const UNIT = 1024n;
  const units = ["Bytes", "KB", "MB", "GB", "TB"] as const;

  const sign = bytes < 0n ? "-" : "";
  bytes = bytes < 0n ? -bytes : bytes;

  // Find the largest applicable unit.
  let i = 0;
  let divisor = 1n;

  while (i < units.length - 1 && bytes >= divisor * UNIT) {
    divisor *= UNIT;
    i++;
  }

  const parts = [];
  const SIGNIFICANT_FIGURES = 3;

  for (let j = i; j >= Math.max(0, i - resolution); j--) {
    const value = (bytes * 1_000_000n) / divisor;

    if (value > 0n) {
      const whole = value / 1_000_000n;

      // Number of digits before the decimal point.
      const integerDigits = whole.toString().length;

      // Decimal places required for 3 significant figures.
      const decimals = Math.max(0, SIGNIFICANT_FIGURES - integerDigits);

      const precision = 10n ** BigInt(decimals);
      const rounded = (bytes * precision + divisor / 2n) / divisor;

      const formatted = (Number(rounded) / Number(precision)).toFixed(decimals);

      parts.push(`${formatted} ${units[j]}`);

      bytes %= divisor;
    }

    divisor /= UNIT;
  }

  return sign + parts.join(", ");
}

/**
 * Allows the old functionality of using onMount() inside the ref of an element.
 *
 * This functionality was removed in solid-js 2.0, this function acts as a utility
 * providing the original functionality.
 */
export function onRefSettled<T extends Element>(callback: (element: () => T) => void) {
  let element!: T;
  onSettled(() => callback(() => element));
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

export function createLocalStorageJSON<T>(key: string, initialValue: Exclude<T, Function>) {
  const [value, setValue] = createSignal(() => {
    const item = localStorage.getItem(key);
    return item ? (JSON.parse(item) as T) : initialValue;
  });

  createEffect(
    () => JSON.stringify(value()),
    (json) => {
      localStorage.setItem(key, json);
    },
  );

  return [value, setValue];
}

export function resizeDimensions<T extends number[]>(
  dim: T,
  { allowUpscale = false, maxSize }: { allowUpscale?: boolean; maxSize: number },
) {
  let ratio = Math.min(maxSize, 0xffff_ffff) / Math.max(...dim); // limit to u32

  if (!allowUpscale) ratio = Math.min(1, ratio);

  return dim.map((v) => Math.max(1, Math.round(v * ratio))) as { [K in keyof T]: number };
}

/**
 * A reusable pause controller that allows asynchronous operations to wait
 * until resumed without polling or using timers.
 *
 * Multiple callers can wait concurrently. Calling `resume()` releases all
 * callers waiting at that time.
 */
export class PauseController {
  #paused = false;
  #resume: (() => void) | undefined;
  #wait: Promise<void> = Promise.resolve();

  /** Whether the controller is currently paused. */
  get paused(): boolean {
    return this.#paused;
  }

  /**
   * Pauses the controller.
   *
   * Subsequent calls to `waitWhilePaused()` will wait until `resume()` is called.
   * Has no effect if already paused.
   */
  pause(): void {
    if (this.#paused) return;
    this.#paused = true;
    this.#wait = new Promise<void>((resolve) => (this.#resume = resolve));
  }

  /**
   * Resumes the controller.
   *
   * Resolves all outstanding calls to `waitWhilePaused()`.
   * Has no effect if not currently paused.
   */
  resume(): void {
    if (!this.#paused) return;
    this.#paused = false;
    this.#resume?.();
    this.#resume = undefined;
    this.#wait = Promise.resolve();
  }

  /**
   * Sets the paused state of the controller.
   *
   * Equivalent to calling `pause()` when `paused` is true,
   * or `resume()` when `paused` is false.
   *
   * @param paused Whether the controller should be paused.
   */
  setPaused(paused: boolean): void {
    paused ? this.pause() : this.resume();
  }

  /**
   * Waits until the controller is resumed if currently paused.
   *
   * Resolves immediately if the controller is not paused.
   * Multiple callers can wait concurrently.
   */
  async waitWhilePaused(): Promise<void> {
    if (this.#paused) await this.#wait;
  }
}

/**
 * @summary Representation of all the primitive types.
 *
 * @description
 * - `Primitive` types cannot have intersections with other `Primitive` types..
 *   For example, the expression `string & number` is dissallowed, and results in the type `never`.
 *   Note that this is the same result when trying to combine `void` with another `Primitive` type.
 * - These `Primitive` types can all be used as template literal types (i.e. `${T}` where `T extends Primitive`).
 *   For example, if a type is known to extend `Primitive`, then it can be stringified in template literal types.
 * &nbsp;
 * ---
 * @returns The union type `string | number | bigint | boolean | null | undefined`
 * ---
 * @since v0.0.0
 * @version 1.0.0
 * @see
 * - [Primitive - MDN Web Docs](https://developer.mozilla.org/docs/Glossary/Primitive)
 * - [TypeScript - Primitive Types](https://www.typescriptlang.org/docs/handbook/2/everyday-types.html#primitive-types)
 */
export type Primitive = string | number | bigint | boolean | null | undefined;

/**
 * @summary Accurately represents {@linkcode NumberConstants.NAN NaN}, {@linkcode NumberConstants.INFINITY Infinity},
 * and {@linkcode NumberConstants.NEGATIVE_INFINITY -Infinity} values.
 * @description Note that these are only accessible via a enum, since {@linkcode NaN}
 * and {@linkcode Infinity} are both typed as {@linkcode number}, and so using `typeof NaN` or `typeof Infinity` will return `number`,
 * instead of the actual value as desired.
 * ---
 * ## Motivation
 *
 * The following:
 * ```ts
 * type e = NaN;
 * ```
 *
 * is disallowed in TypeScript, and gives the following error:
 * `'NaN' refers to a value, but is being used as a type here. Did you mean 'typeof NaN'?`
 *
 * ---
 *
 * However, when using
 *
 * ```ts
 * type e = typeof NaN;
 * ```
 *
 * ...the type `e` is actually the type `number`, not `NaN`,
 * since the built-in constant `NaN` is {@link NaN declared as a `number`}!
 *
 * ---
 *
 * Using an enum is the only way to actually obtain the value `NaN` **_as a type_**.
 * The same applies to `Infinity` and `-Infinity`.
 *
 * ---
 *
 * Note that these values are **_not inlined_**, so will show up as `NumberConstants.NAN` instead of `NaN`
 * even though they both represent the same value.
 *
 * ---
 * @since v0.0.0
 * @version 1.0.0
 * @see
 * - [NaN - MDN Web Docs](https://developer.mozilla.org/docs/Glossary/NaN)
 * - [Infinity - MDN Web Docs](https://developer.mozilla.org/docs/Glossary/Infinity)
 * - [Negative Infinity - MDN Web Docs](https://developer.mozilla.org/docs/Glossary/Negative_infinity)
 */
export enum NumberConstants {
  INFINITY = Infinity,
  NAN = NaN,
  NEGATIVE_INFINITY = -Infinity,
}

/**
 * @summary Accurate repesentation of all falsy values.
 * @description
 * __From the MDN Web Docs:__
 * >
 * > The following table provides a complete list of JavaScript falsy values:
 * Value  | Type  | Description
 * -|-|-
 * [`null`](https://developer.mozilla.org/docs/Glossary/Null)                 | `Null`              | The keyword `null` — the absence of any value.
 * [`undefined`](https://developer.mozilla.org/docs/Glossary/Undefined)       | `Undefined`         | {@linkcode undefined} — the primitive value.
 * `false`                                                                    | {@linkcode Boolean} | The keyword [`false`](https://developer.mozilla.org/docs/Web/JavaScript/Reference/Lexical_grammar#reserved_words).
 * [`NaN`](https://developer.mozilla.org/docs/Glossary/NaN)                   | {@linkcode Number}  | [`NaN`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/NaN) — not a number.
 * `0`                                                                        | {@linkcode Number}  | The {@linkcode Number} zero, also including `0.0`, `0x0`, etc.
 * `-0`                                                                       | {@linkcode Number}  | The {@linkcode Number} negative zero, also including `-0.0`, `-0x0`, etc.
 * `0n`                                                                       | {@linkcode BigInt}  | The {@linkcode BigInt} zero, also including `0x0n`, etc. Note that there is no `BigInt` negative zero — the negation of `0n` is `0n`.
 * `""`                                                                       | {@linkcode String}  | Empty string value, also including `''` and ``.
 * [`document.all`](https://developer.mozilla.org/docs/Web/API/Document/all)  | {@linkcode Object}  | The only falsy object in JavaScript is the built-in {@linkcode document.all}.
 *
 * The `Falsy` type is a union of ALL the above falsy values, including `NaN` and `document.all`.
 * ---
 * @since v0.0.0
 * @version 1.0.0
 * @see
 * - [Falsy - MDN Web Docs](https://developer.mozilla.org/docs/Glossary/Falsy)
 * - [Null - MDN Web Docs](https://developer.mozilla.org/docs/Glossary/Null)
 * - [Undefined - MDN Web Docs](https://developer.mozilla.org/docs/Glossary/Undefined)
 * - [`document.all` - MDN Web Docs](https://developer.mozilla.org/docs/Web/API/Document/all)
 * - {@linkcode NumberConstants} - Accurately represents {@linkcode NumberConstants.NAN NaN}, {@linkcode NumberConstants.INFINITY Infinity},
 * and {@linkcode NumberConstants.NEGATIVE_INFINITY -Infinity} values. Note that these are only accessible via a enum, since {@linkcode NaN}
 * and {@linkcode Infinity} are both typed as {@linkcode number}, and so using `typeof NaN` or `typeof Infinity` will return `number`,
 * instead of the actual value as desired.
 */
export type Falsy<IncludeNaN = 0> =
  | null
  | undefined
  | false
  | 0
  | -0
  | 0n
  | ""
  | HTMLAllCollection
  | (IncludeNaN extends true | 1 ? NumberConstants.NAN : never);

/**
 * @summary - A type utility for determining if a value is truthy.
 * This is to be used in place of the {@linkcode Boolean} constructor,
 * or a double negation (`!!v`) operator.
 * @alias {@linkcode Boolean}
 *
 * @description
 * - Returns `true` if the input is truthy, otherwise `false`.
 * - Internally this is an alias for {@linkcode Boolean}, but with better typings.
 * - The typings for this are compeletely accurate with Falsy values.
 * ---
 * ## Typings
 *
 * Falsy values are:
 * - `null`
 * - `undefined`
 * - `false`
 * - {@linkcode NaN} - Repesented using the {@linkcode NumberConstants.NAN} constant,
 * since `NaN` is internally types as a `number`.
 * - `0`
 * - `-0`
 * - `0n` ({@linkcode BigInt} 0)
 * - `""` (Empty string)
 * - `HTMLAllCollection` (return type of {@linkcode document.all}).
 *
 * {@linkcode truthy()} will account for all of these falsy values, both at runtime and also at the type-level.
 * &nbsp;
 * ---
 * ## Examples
 * @example
 * const a = truthy(true); // true
 * const b = truthy(false); // false
 * const c = truthy(0); // false
 * const d = truthy(1); // true
 * const e = truthy(NaN); // true
 * const f = truthy(Infinity); // true
 * const g = truthy(null); // false
 * const h = truthy(undefined); // false
 * const i = truthy(""); // false
 *
 * // Each method will behave roughly the same at runtime.
 * myArray.filter(v => !!v); // Normal predicate
 * myArray.filter(Boolean); // At runtime, this is equivalent, but unfortunately the typings don't work
 * myArray.filter(truthy); // At runtime, this is equivalent AND the typings work
 * @endexample
 * &nbsp;
 * ---
 * @template T - The type to be checked.
 * @param value - The value to be checked.
 * @returns `true` if the input is considered truthy, otherwise `false`.
 * This has the same behaviour as the {@linkcode Boolean} constructor,
 * but with better typings.
 *
 * ---
 * @since 0.0.0
 * @version 1.0.0
 * @see
 * - {@linkcode Boolean} - The underlying constructor for this type utility.
 * - {@linkcode Falsy} - A type representing a falsy value.
 * - {@linkcode NumberConstants} - An enum representing the numeric constants
 *   {@linkcode NumberConstants.NAN NaN},
 *   {@linkcode NumberConstants.INFINITY Infinity}, and
 *   {@linkcode NumberConstants.NEGATIVE_INFINITY -Infinity}. {@linkcode NumberConstants} also represents them at the type-level.
 */
export const truthy = Boolean as unknown as <T>(value: T | Falsy) => value is T;

/** Performs a deep check to check whether the type `X` is EXACTLY equal to the type `Y` */
export type TEq<X, Y> =
  (<T>() => T extends X ? 1 : 2) extends <T>() => T extends Y ? 1 : 2
    ? (<T>() => T extends Y ? 1 : 2) extends <T>() => T extends X ? 1 : 2
      ? true
      : false
    : false;

/** Performs a deep check to check whether the type `X` is not EXACTLY equal to the type `Y` */
export type TNe<X, Y> =
  (<T>() => T extends X ? 1 : 2) extends <T>() => T extends Y ? 1 : 2
    ? (<T>() => T extends Y ? 1 : 2) extends <T>() => T extends X ? 1 : 2
      ? false
      : true
    : true;

/** Utility for doing type assertions */
export type TypeAssert<T extends 1 | true> = T;

/**
 * Utility type for selecting JSX element attributes and optionally adding a
 * typed ref.
 *
 * @typeParam T - Keys of `JSX.ElementAttributes<HTMLElement>` to include.
 * @typeParam TRef - Ref target type. Defaults to `never` (no ref property).
 *   If `undefined` is included, the ref property is optional.
 *
 * @example
 * // Select specific HTML element attributes.
 * type ButtonProps = PropsWith<"class" | "style" | "onClick">;
 *
 * @example
 * // Require a ref to an HTMLDivElement.
 * type DivProps = PropsWith<"class", HTMLDivElement>;
 *
 * @example
 * // Make the ref optional.
 * type OptionalRefProps = PropsWith<"class", HTMLDivElement | undefined>;
 *
 * @example
 * // No ref property is included by default.
 * type BasicProps = PropsWith<"class">;
 */
export type HTMLProps<T extends keyof JSX.ElementAttributes<HTMLElement> = keyof JSX.ElementAttributes<HTMLElement>, TRef = never> = Props<
  (_: JSX.ElementAttributes<HTMLElement>) => JSX.Element,
  T,
  TRef
>;

/**
 * Utility type for selecting component props and optionally adding a
 * strongly typed ref.
 *
 * Extracts the props from a component's parameter type, selects the specified
 * keys, and optionally adds a `ref` property with the specified target type.
 *
 * @typeParam T - Component function type whose first parameter defines its props.
 * @typeParam K - Keys of the component's props to include.
 * @typeParam TRef - Ref target type. Defaults to `never` (no ref property).
 *   If `undefined` is included, the ref property is optional.
 *
 * @example
 * // Select specific component props.
 * type ButtonProps = Props<typeof Button, "class" | "disabled" | "onClick">;
 *
 * @example
 * // Require a ref to an HTMLDivElement.
 * type DivProps = Props<typeof Div, "class", HTMLDivElement>;
 *
 * @example
 * // Make the ref optional.
 * type OptionalRefProps = Props<typeof Div, "class", HTMLDivElement | undefined>;
 *
 * @example
 * // No ref property is included by default.
 * type BasicProps = Props<typeof Div, "class" | "style">;
 */
export type Props<T extends (args: any) => JSX.Element, K extends keyof Parameters<T>[0] = keyof Parameters<T>[0], TRef = never> = Pick<
  Parameters<T>[0],
  K
> &
  (TEq<TRef, never> extends true ? {} : undefined extends TRef ? { ref?: Ref<Exclude<TRef, undefined>> } : { ref: Ref<TRef> });
