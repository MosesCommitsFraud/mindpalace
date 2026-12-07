// Bundles the Electron main process and preload script with esbuild.
//   electron/main.ts    -> dist-electron/main.cjs
//   electron/preload.ts -> dist-electron/preload.cjs
import { build } from "esbuild";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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
  if (existsSync(icon)) {
    copyFileSync(icon, path.join(outdir, "icon.png"));
    // npm run icon writes a multi-size build/icon.ico; fall back to wrapping the PNG. The content
    // hash in the file name busts Windows' taskbar icon cache when the icon changes.
    const icoSrc = path.join(root, "build/icon.ico");
    const ico = existsSync(icoSrc) ? readFileSync(icoSrc) : pngToIco(readFileSync(icon));
    const hash = createHash("sha1").update(ico).digest("hex").slice(0, 8);
    for (const f of readdirSync(outdir)) if (/^icon(-[0-9a-f]+)?\.ico$/.test(f)) rmSync(path.join(outdir, f));
    writeFileSync(path.join(outdir, `icon-${hash}.ico`), ico);
  }
}

/** A Windows .ico holding the PNG as is (Vista+ reads PNG entries); the dev taskbar icon needs an .ico. */
function pngToIco(png) {
  const width = png.readUInt32BE(16);
  const height = png.readUInt32BE(20);
  const header = Buffer.alloc(6 + 16);
  header.writeUInt16LE(0, 0); // reserved
  header.writeUInt16LE(1, 2); // type: icon
  header.writeUInt16LE(1, 4); // one image
  header.writeUInt8(width >= 256 ? 0 : width, 6); // 0 = 256
  header.writeUInt8(height >= 256 ? 0 : height, 7);
  header.writeUInt8(0, 8); // no palette
  header.writeUInt8(0, 9);
  header.writeUInt16LE(1, 10); // planes
  header.writeUInt16LE(32, 12); // bits per pixel
  header.writeUInt32LE(png.length, 14);
  header.writeUInt32LE(header.length, 18); // data offset
  return Buffer.concat([header, png]);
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
