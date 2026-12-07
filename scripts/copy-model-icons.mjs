// Copies the one-colour brand icons of @lobehub/icons-static-svg (MIT, https://github.com/lobehub/lobe-icons)
// into src/renderer/public/model-icons/ and writes index.json with the available keys (port of Talos'
// web/scripts/copy-model-icons.mjs). src/shared/modelIcons.ts picks a key per local model; the UI tints the
// SVG with the text colour through a CSS mask. Runs before `vite build` and the dev server.
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const source = join(root, "node_modules", "@lobehub", "icons-static-svg", "icons");
const target = join(root, "src", "renderer", "public", "model-icons");

// Variants such as qwen-color.svg or claude-text.svg carry fixed colours or a wordmark.
const VARIANT = /-(color|text|brand|brand-color|text-cn|cn)\.svg$/;

export function copyModelIcons() {
  rmSync(target, { recursive: true, force: true });
  mkdirSync(target, { recursive: true });
  const keys = [];
  if (existsSync(source)) {
    for (const file of readdirSync(source)) {
      if (!file.endsWith(".svg") || VARIANT.test(file)) continue;
      copyFileSync(join(source, file), join(target, file));
      keys.push(file.slice(0, -4));
    }
    keys.sort();
  } else {
    console.warn("copy-model-icons: @lobehub/icons-static-svg not installed, no brand icons");
  }
  writeFileSync(join(target, "index.json"), JSON.stringify({ keys }));
  console.log(`copy-model-icons: ${keys.length} icons`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) copyModelIcons();
