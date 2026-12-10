import path from "node:path";
import { defineConfig as viteDefineConfig, type UserConfig, type UserConfigFn } from "vite";
import solidPlugin from "vite-plugin-solid";
import { viteStaticCopy } from "vite-plugin-static-copy";

/** Typescript utility that types the return value of defineConfig() */
function defineConfig<T extends UserConfigFn>(config: T): T {
  return viteDefineConfig(config) as T;
}

export default defineConfig(async ({}) => {
  const root = path.resolve();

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
    optimizeDeps: { entries: ["web/index.html"], include: ["mediabunny", "@hevcjs/mediabunny-plugin"] },
    plugins: [
      solidPlugin(),
      viteStaticCopy({ targets: [{ src: "robots.txt", dest: "." }] }),
      viteStaticCopy({
        targets: [
          { src: "node_modules/@hevcjs/core/dist/transcode-worker.js", dest: "." },
          { src: "node_modules/@hevcjs/core/dist/wasm/hevc-decode.js", dest: "." },
          { src: "node_modules/@hevcjs/core/dist/wasm/hevc-decode.wasm", dest: "." },
        ],
      }),
    ],
    preview: { headers: { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" } },
    resolve: { alias: { "@": path.resolve(import.meta.dirname, "web") } },
    server: {
      fs: {
        allow: ["./web", "./pkg", "./node_modules"],
      },
      headers: { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" },
      host: "0.0.0.0",
      port: 3000,
      watch: (() => {
        const excludeList = [`${root}/scripts/**`, `${root}/src/**`, `${root}/target*/**`];
        return { exclude: excludeList, ignored: excludeList };
      })(),
    },
    worker: { format: "es" },
  } as const satisfies UserConfig;
});
