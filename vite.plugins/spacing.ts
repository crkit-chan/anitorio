import postcss from "postcss";
import valueParser from "postcss-value-parser";
import type { Plugin } from "vite";

const PX_REGEX = /^([+-]?(?:\d+(?:\.\d*)?|\.\d+))px$/i;

export function pxToSpacing(): Plugin {
  return {
    name: "px-to-tailwind-spacing",
    enforce: "pre",

    transform(code, id) {
      if (!id.endsWith(".css")) return;

      const root = postcss.parse(code, { from: id });
      let changed = false;

      root.walkDecls((decl) => {
        const parsed = valueParser(decl.value);

        parsed.walk((node) => {
          if (node.type !== "word") return;

          const match = PX_REGEX.exec(node.value);
          if (!match) return;

          const multiplier = Number(match[1]) / 4;

          node.value = `--spacing(${multiplier})`;
          changed = true;
        });

        if (changed) {
          decl.value = parsed.toString();
        }
      });

      if (!changed) return;

      return { code: root.toString(), map: null };
    },
  };
}
