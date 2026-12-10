import { UserConfig } from "vite";

declare const __BUILD_INFO__: ReturnType<(typeof import("@/../vite.config"))["default"]> extends Promise<infer T extends UserConfig>
  ? T["define"]["__BUILD_INFO__"]
  : never;
