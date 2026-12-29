import FORM_ELEMENTS from "@/formElements.json";
import INITIAL_VALUES from "@/initialValues.json";
import type { BlueprintArgs, Callback, ImageArgs } from "@anitorio_wasm";
import type { JSONSchemaType, ValidateFunction } from "ajv";

export { INITIAL_VALUES };

export type FormArgs = typeof INITIAL_VALUES;

// Constants
export const DEFAULT_SIGNAL_PRESET = "base-2.0.77";
export const LAST_FILE_KEY = "last-file-user-uploaded";
export const FORM_DATA_KEY = "anitorio-form-data";
export const SHOW_ADVANCED_KEY = "anitorio-form-data-show-advanced";
export const CURR_SIGNAL_PRESET_KEY = "anitorio-curr-signal-preset-key";

export interface SignalData {
  signals: { type: string; name: string }[];
  qualities: string[];
  electric_poles: {
    name: string;
    supply_area_distances: { quality: string; supply_area_distance: number }[];
    tile_width: number;
    tile_height: number;
  }[];
}
export interface SignalPreset extends SignalData {
  description: string;
}

export interface SignalPresetBundle {
  preset: SignalPreset;
  raw: Uint8Array;
}

const SIGNAL_DATA_SCHEMA = Object.freeze({
  type: "object",
  properties: {
    signals: {
      type: "array",
      items: {
        type: "object",
        properties: {
          type: { type: "string" },
          name: { type: "string" },
        },
        required: ["type", "name"],
      },
    },
    qualities: {
      type: "array",
      items: { type: "string" },
    },
    electric_poles: {
      type: "array",
      items: {
        type: "object",
        properties: {
          name: { type: "string" },
          supply_area_distances: {
            type: "array",
            items: {
              type: "object",
              properties: {
                quality: { type: "string" },
                supply_area_distance: { type: "number" },
              },
              required: ["quality", "supply_area_distance"],
            },
          },
          tile_width: { type: "number" },
          tile_height: { type: "number" },
        },
        required: ["name", "supply_area_distances", "tile_width", "tile_height"],
      },
    },
  },
  required: ["signals", "qualities", "electric_poles"],
} satisfies JSONSchemaType<SignalData>);

export function setInitialValues(values: object) {
  setInitialValuesJSON(JSON.stringify(values));
}
export function setInitialValuesJSON(json: string) {
  localStorage.setItem(FORM_DATA_KEY, json);
}

type InitialValues = typeof INITIAL_VALUES &
  (Pick<BlueprintArgs, "signalSorting"> | { signalSorting: "auto" }) &
  Pick<BlueprintArgs, "outputFormat"> &
  Pick<ImageArgs, "flip" | "resamplingFilter" | "rotate"> & { mode: ImageArgs["mode"]["type"] };

export function getInitialValues(): InitialValues {
  const prev = localStorage.getItem(FORM_DATA_KEY);

  if (prev) {
    const cached = JSON.parse(prev);
    let changed = false;

    for (const k of Object.keys(cached)) {
      if (!(k in INITIAL_VALUES)) {
        delete cached[k];
        changed = true;
      }
    }
    for (const [k, v] of Object.entries(INITIAL_VALUES)) {
      if (!(k in cached)) {
        cached[k] = v;
        changed = true;
      }
    }

    if (changed) {
      setInitialValues(cached);
    }
    return cached;
  }

  setInitialValues(INITIAL_VALUES);
  return { ...(INITIAL_VALUES as any) };
}

let validateSignalDataPromise: Promise<ValidateFunction<SignalData>> | undefined;

export class CustomAjvError<T> extends Error {
  constructor(public validate: ValidateFunction<T>) {
    super(validate.errors?.map((e) => `${e.instancePath || "/"}: ${e.message}`).join("\n"));
    this.name = "CustomAjvError";
  }
}

export async function validateSignalData(data: unknown): Promise<SignalData> {
  const validate = await (validateSignalDataPromise ??= (async () => {
    const { default: Ajv } = await import("ajv");
    const ajv = new Ajv();
    return ajv.compile(SIGNAL_DATA_SCHEMA);
  })());

  if (!validate(data)) throw new CustomAjvError(validate);
  return data;
}

export type ColorCount = {
  /** Packed RRGGBBAA */
  color: number;
  /** Number of occurences of this color */
  count: bigint;
};
export type ColorCounts<T = Extract<Callback, { type: "color-counts" }>> = Omit<T, "colors" | "counts"> & {
  colorCounts: ColorCount[];
};

/** Deserializes binary color count data from Rust. */
export function restoreColorCounts<T extends { colors: Uint8Array; counts: Uint8Array }>({
  colors: colorsBuffer,
  counts: countsBuffer,
  ...rest
}: T): ColorCounts<T> {
  const colors = new DataView(colorsBuffer.buffer, colorsBuffer.byteOffset, colorsBuffer.byteLength);
  const counts = new DataView(countsBuffer.buffer, countsBuffer.byteOffset, countsBuffer.byteLength);

  if (colors.byteLength / 4 !== counts.byteLength / 16) throw new RangeError("Mismatched color and count lengths");

  const colorCounts: ColorCount[] = [];

  for (let i = 0; i < colors.byteLength / 4; i++) {
    const colorOffset = i * 4;
    const countOffset = i * 16;

    colorCounts.push({
      color: colors.getUint32(colorOffset), // u32
      count: (counts.getBigUint64(countOffset + 8, true) << 64n) | counts.getBigUint64(countOffset, true), // u128
    });
  }

  return { colorCounts, ...rest };
}

export { FORM_ELEMENTS };
