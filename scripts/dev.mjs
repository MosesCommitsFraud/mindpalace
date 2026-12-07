// Dev loop: Vite dev server (src/renderer, port 5173) + esbuild for electron/ + Electron.
// Changes in electron/ rebuild and restart Electron; the renderer hot-reloads through Vite.
import { spawn } from "node:child_process";
import { watch } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { buildElectron } from "./build-electron.mjs";
import { copyModelIcons } from "./copy-model-icons.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const require = createRequire(import.meta.url);
const DEV_URL = "http://localhost:5173";

// vite/bin/vite.js is not in Vite's "exports", so resolve it through package.json.
const viteBin = path.join(path.dirname(require.resolve("vite/package.json")), "bin", "vite.js");
copyModelIcons();
const vite = spawn(process.execPath, [viteBin], { cwd: root, stdio: "inherit" });

async function waitForServer(url, timeoutMs = 60_000) {
  const until = Date.now() + timeoutMs;
  while (Date.now() < until) {
    try {
      const res = await fetch(url);
      if (res.ok || res.status === 404) return;
    } catch {
      /* not up yet */
    }
    await new Promise((r) => setTimeout(r, 300));
  }
  throw new Error(`Vite did not start on ${url}`);
}

let electron = null;
let quitting = false;

function startElectron() {
  const env = { ...process.env, MINDPALACE_DEV_URL: DEV_URL };
  delete env.ELECTRON_RUN_AS_NODE;
  electron = spawn(require("electron"), ["."], { cwd: root, env, stdio: "inherit" });
  const self = electron;
  self.on("exit", () => {
    if (electron === self && !quitting) shutdown(0); // user closed the app
  });
}

function shutdown(code) {
  quitting = true;
  if (electron && electron.exitCode === null) electron.kill();
  if (vite.exitCode === null) vite.kill();
  process.exit(code);
}

process.on("SIGINT", () => shutdown(0));
process.on("SIGTERM", () => shutdown(0));
vite.on("exit", (code) => {
  if (!quitting) shutdown(code ?? 1);
});

await buildElectron();
await waitForServer(DEV_URL);
startElectron();

let timer = null;
watch(path.join(root, "electron"), { recursive: true }, () => {
  clearTimeout(timer);
  timer = setTimeout(async () => {
    try {
      await buildElectron();
    } catch (e) {
      console.error("[dev] electron build failed", e.message);
      return;
    }
    console.log("[dev] electron/ changed, restarting Electron");
    const old = electron;
    electron = null;
    if (old && old.exitCode === null) {
      await new Promise((r) => {
        old.once("exit", r);
        old.kill();
      });
    }
    startElectron();
  }, 300);
});
