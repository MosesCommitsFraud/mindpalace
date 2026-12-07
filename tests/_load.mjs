// Compiles an electron/*.ts module (no Electron imports) with esbuild so node --test can import it.
import { buildSync } from "esbuild";
import { mkdtempSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const outDir = mkdtempSync(path.join(os.tmpdir(), "mindpalace-test-"));

export async function loadModule(rel) {
  const outfile = path.join(outDir, rel.replace(/[\\/]/g, "_").replace(/\.ts$/, ".mjs"));
  buildSync({
    entryPoints: [path.join(root, rel)],
    outfile,
    bundle: true,
    platform: "node",
    format: "esm",
    target: "node20",
    external: ["electron", "electron-updater"],
    logLevel: "error",
  });
  return import(pathToFileURL(outfile).href);
}
