import type { SignalID } from "@anitorio_wasm";
import path from "node:path";
import { defineConfig as viteDefineConfig, type UserConfig, type UserConfigFn } from "vite";

/** Typescript utility that types the return value of defineConfig() */
function defineConfig<T extends UserConfigFn>(config: T): T {
  return viteDefineConfig(config) as T;
}

export default defineConfig(async ({ command }) => {
  const [{ default: solid }, { viteStaticCopy }, { default: tailwindcss }, { pxToSpacing }] = await Promise.all([
    import("@solidjs/vite-plugin"),
    import("vite-plugin-static-copy"),
    import("@tailwindcss/vite"),
    import("./vite.plugins/spacing.ts"),
  ]);

  const excludeList = [
    `**/.rustfmt.toml`,
    `**/Cargo.toml`,
    `${import.meta.dirname}/.cargo/**`,
    `${import.meta.dirname}/scripts/**`,
    `${import.meta.dirname}/src/**`,
    `${import.meta.dirname}/target*/**`,
  ];

  return {
    appType: "mpa",
    assetsInclude: ["**/*.png", "**/*.jpg", "**/*.gif", "**/*.jpeg", "**/*.lua", "**/*.txt"],
    base: "/",
    build: { target: "esnext" },
    define: {
      __BUILD_INFO__: {
        commit: JSON.stringify(process.env.VERCEL_GIT_COMMIT_SHA?.slice(0, 7) ?? ""),
        isLocal: process.env.VERCEL_ENV !== "production",
        timestamp: JSON.stringify(new Date().toISOString()),
      },
    } as const,
    optimizeDeps: {
      holdUntilCrawlEnd: false,
      include: ["fflate"],
    },
    plugins: [
      pxToSpacing(),
      tailwindcss(),
      solid({
        solid: {
          sourceNames: {
            primitives: true,
          },
        },
      }),
      viteStaticCopy({
        targets: [
          { src: "robots.txt", dest: "." },
          { src: "node_modules/@hevcjs/core/dist/transcode-worker.js", dest: "." },
          { src: "node_modules/@hevcjs/core/dist/wasm/hevc-decode.js", dest: "." },
          { src: "node_modules/@hevcjs/core/dist/wasm/hevc-decode.wasm", dest: "." },

          // Format JSON files from public/
          {
            src: "public/**/*.json",
            dest: ".",
            rename: { stripBase: 1 },
            transform(content, filename) {
              const obj = JSON.parse(content);

              // Ensure signal list is ordered as expected
              if (path.matchesGlob(filename, `**/presets/*.json`)) {
                for (const i in obj.signals) {
                  const { type, name }: SignalID = obj.signals[i];
                  obj.signals[i] = { type, name } as unknown as any;
                }
              }

              return JSON.stringify(obj);
            },
          },
        ],
      }),
    ],
    preview: {
      headers: {
        "Cross-Origin-Opener-Policy": "same-origin",
        "Cross-Origin-Embedder-Policy": "require-corp",
      },
    },
    resolve: {
      alias: {
        "@anitorio_wasm": path.join(import.meta.dirname, "pkg", "anitorio_wasm.js"),
        "@": path.join(import.meta.dirname, "web"),
      },
    },
    server: {
      headers: {
        "Cross-Origin-Opener-Policy": "same-origin",
        "Cross-Origin-Embedder-Policy": "require-corp",
      },
      host: "0.0.0.0",
      port: 3000,
      warmup: {
        clientFiles: ["./web/App.tsx"],
      },
      watch: { exclude: excludeList, ignored: excludeList },
    },
    worker: { format: "es" },
  } as const satisfies UserConfig;
});
