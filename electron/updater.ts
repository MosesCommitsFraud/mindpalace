// App updates from GitHub Releases via electron-updater: check -> download -> "restart to install".
import { app } from "electron";
import type { UpdateState } from "../src/shared/api";
import { releaseNotesToText } from "./helpers";
import { getSettings } from "./settings";

type AutoUpdater = typeof import("electron-updater").autoUpdater;

const CHECK_DELAY_MS = 10_000;
const CHECK_INTERVAL_MS = 4 * 60 * 60 * 1000;

let state: UpdateState = { status: "idle", checkedAt: null };
let updater: AutoUpdater | null = null;
let broadcast: (s: UpdateState) => void = () => undefined;
let lastCheckedAt: number | null = null;

function setState(s: UpdateState): void {
  state = s;
  broadcast(s);
}

export function getUpdateState(): UpdateState {
  return state;
}

export function applyUpdateChannel(): void {
  if (updater) updater.allowPrerelease = getSettings().updateChannel === "beta";
}

export function initUpdater(onState: (s: UpdateState) => void): void {
  broadcast = onState;
  if (!app.isPackaged) {
    state = { status: "disabled", reason: "Automatische Updates sind in Entwicklungs-Builds nicht verfügbar." };
    return;
  }
  // eslint-disable-next-line @typescript-eslint/no-require-imports
  const { autoUpdater } = require("electron-updater") as typeof import("electron-updater");
  updater = autoUpdater;
  autoUpdater.autoDownload = false;
  autoUpdater.autoInstallOnAppQuit = true;
  autoUpdater.logger = null;
  applyUpdateChannel();

  let pendingVersion = "";
  let pendingNotes: string | null = null;

  autoUpdater.on("checking-for-update", () => setState({ status: "checking" }));
  autoUpdater.on("update-available", (info) => {
    lastCheckedAt = Date.now();
    pendingVersion = info.version;
    pendingNotes = releaseNotesToText(info.releaseNotes);
    setState({ status: "available", version: info.version, releaseNotes: pendingNotes, releaseDate: info.releaseDate ?? null });
  });
  autoUpdater.on("update-not-available", () => {
    lastCheckedAt = Date.now();
    setState({ status: "upToDate", checkedAt: lastCheckedAt });
  });
  autoUpdater.on("download-progress", (p) => {
    setState({ status: "downloading", version: pendingVersion, percent: Math.round(p.percent), bytesPerSecond: Math.round(p.bytesPerSecond) });
  });
  autoUpdater.on("update-downloaded", (info) => {
    setState({ status: "ready", version: info.version, releaseNotes: releaseNotesToText(info.releaseNotes) ?? pendingNotes });
  });
  autoUpdater.on("error", (err) => {
    setState({ status: "error", message: friendlyError(err) });
  });

  setTimeout(() => void autoCheck(), CHECK_DELAY_MS);
  setInterval(() => void autoCheck(), CHECK_INTERVAL_MS);
}

function friendlyError(err: unknown): string {
  const msg = (err as Error)?.message ?? String(err);
  if (/ENOTFOUND|ECONNREFUSED|ETIMEDOUT|net::ERR_/i.test(msg)) return "Keine Verbindung zum Update-Server.";
  if (/404/.test(msg)) return "Kein veröffentlichtes Update gefunden.";
  return msg.split("\n")[0].slice(0, 300);
}

async function autoCheck(): Promise<void> {
  if (!getSettings().autoCheckUpdates) return;
  await checkForUpdates();
}

function busy(): boolean {
  return state.status === "checking" || state.status === "downloading" || state.status === "ready";
}

export async function checkForUpdates(): Promise<UpdateState> {
  if (!updater || busy()) return state;
  try {
    applyUpdateChannel();
    await updater.checkForUpdates();
  } catch (e) {
    setState({ status: "error", message: friendlyError(e) });
  }
  return state;
}

export async function downloadUpdate(): Promise<void> {
  if (!updater) return;
  if (state.status !== "available") return;
  setState({ status: "downloading", version: state.version, percent: 0, bytesPerSecond: 0 });
  try {
    await updater.downloadUpdate();
  } catch (e) {
    setState({ status: "error", message: friendlyError(e) });
  }
}

export function installUpdate(): void {
  if (!updater || state.status !== "ready") return;
  setImmediate(() => updater?.quitAndInstall(true, true));
}
