import { cp, mkdir, rm } from "node:fs/promises";

await mkdir("public", { recursive: true });
await rm("public/pkg", { recursive: true, force: true });
await cp("pkg", "public/pkg", { recursive: true });

console.log("Copied WASM package to public/pkg");
