// Bundles the Electron main process and preload script with esbuild.
//   electron/main.ts    -> dist-electron/main.cjs
//   electron/preload.ts -> dist-electron/preload.cjs
import { build } from "esbuild";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const outdir = path.join(root, "dist-electron");

export async function buildElectron({ minify = false } = {}) {
  mkdirSync(outdir, { recursive: true });
  const common = {
    bundle: true,
    platform: "node",
    format: "cjs",
    target: "node20",
    external: ["electron", "electron-updater", "transcribe-cpp"],
    sourcemap: "linked",
    minify,
    logLevel: "warning",
  };
  await Promise.all([
    build({ ...common, entryPoints: [path.join(root, "electron/main.ts")], outfile: path.join(outdir, "main.cjs") }),
    build({ ...common, entryPoints: [path.join(root, "electron/preload.ts")], outfile: path.join(outdir, "preload.cjs") }),
  ]);
  // window icon, loaded from next to main.cjs (build/ is not packaged)
  const icon = path.join(root, "build/icon.png");
  if (existsSync(icon)) copyFileSync(icon, path.join(outdir, "icon.png"));
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const started = Date.now();
  buildElectron()
    .then(() => console.log(`[build-electron] dist-electron/main.cjs + preload.cjs (${Date.now() - started} ms)`))
    .catch((e) => {
      console.error(e);
      process.exit(1);
    });
}
