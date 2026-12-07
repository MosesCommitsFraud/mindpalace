// Electron main process for Mindpalace.
import { app, BrowserWindow, clipboard, globalShortcut, ipcMain, Menu, nativeImage, nativeTheme, net, screen, session, shell } from "electron";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import type { AiRequest, ChatsFile, CliInstallProgress, MindpalaceData, ProviderId, QuickCapturePayload, Settings, UpdateState } from "../src/shared/api";
import { runAi } from "./ai";
import * as dictation from "./dictation";
import { LocalStt, packagedTranscribePaths } from "./localStt";
import { installVcRuntime, vcRuntimeMissing } from "./vcRuntime";
import { autoUpdateManaged, installCli } from "./cliManager";
import type { CoreContext } from "./context";
import { fetchLocalModels } from "./localModel";
import { configureLocalCaps, localModelCaps } from "./localCaps";
import { allProviderStatus, codexHome, latestVersion, openLogin } from "./providers";
import { getSettings, onSettingsChange, updateSettings } from "./settings";
import * as storage from "./storage";
import { checkForUpdates, downloadUpdate, getUpdateState, initUpdater, installUpdate } from "./updater";
import { allUsage } from "./usage";
import { parseImportFile, parseTextImport } from "./importParse";
import { initReminders, setSchedule as setReminderSchedule, testNotification } from "./reminders";
import { UsageSummaryService, type UsageSourceDir } from "./usageHistory";
import { RatesStore } from "./usagePricing";
import type { UsageSummaryInput } from "../src/shared/api";

const DEV_URL = process.env.MINDPALACE_DEV_URL || "";
const isDev = !app.isPackaged || !!DEV_URL;
const BG = "#fcfcfc";

// The installed app's Start-menu shortcut carries "app.mindpalace.desktop". A dev run is electron.exe,
// so it gets its own id, and every window names its taskbar icon explicitly (setTaskbarIcon below):
// without a shortcut for the id, Windows would otherwise fall back to electron.exe's icon.
const APP_ID = app.isPackaged ? "app.mindpalace.desktop" : "app.mindpalace.desktop.dev";
app.setAppUserModelId(APP_ID);

/** Windows: ties the taskbar button (and its thumbnail) to the Mindpalace icon, also for electron.exe in dev. */
function setTaskbarIcon(win: BrowserWindow): void {
  if (process.platform !== "win32") return;
  // Packaged: the exe carries the icon. Dev: build-electron.mjs writes icon-<hash>.ico next to main.cjs;
  // the hash in the name makes Windows drop its cached taskbar icon when the icon changes.
  const devIco = app.isPackaged ? null : readdirSync(__dirname).find((f) => /^icon-[0-9a-f]+\.ico$/.test(f));
  const ico = app.isPackaged ? process.execPath : path.join(__dirname, devIco ?? "icon.ico");
  if (!existsSync(ico)) return;
  win.setAppDetails({ appId: APP_ID, appIconPath: ico, appIconIndex: 0, relaunchDisplayName: "Mindpalace" });
}

if (!app.requestSingleInstanceLock()) {
  app.quit();
  process.exit(0);
}

let mainWindow: BrowserWindow | null = null;

const ctx: CoreContext = {
  toolsDir: path.join(app.getPath("userData"), "tools"),
  getSettings,
  fetch: (input, init) => net.fetch(input as string, init as RequestInit),
};

/** Keys of the shipped brand icons: dist/model-icons (built), src/renderer/public/model-icons (dev). */
function brandIconKeys(): Set<string> {
  for (const dir of [path.join(app.getAppPath(), "dist", "model-icons"), path.join(app.getAppPath(), "src", "renderer", "public", "model-icons")]) {
    try {
      const keys = (JSON.parse(readFileSync(path.join(dir, "index.json"), "utf8")) as { keys?: unknown }).keys;
      if (Array.isArray(keys) && keys.length) return new Set(keys.filter((k): k is string => typeof k === "string"));
    } catch {
      /* next */
    }
  }
  return new Set();
}
configureLocalCaps({ cacheDir: path.join(app.getPath("userData"), "model-caps"), availableKeys: brandIconKeys() });

/** Token/cost history (DevBench usage.summary): enabled providers' transcript folders. */
const usageSummaryService = new UsageSummaryService({
  sources: () => {
    const s = getSettings();
    const dirs: UsageSourceDir[] = [];
    if (s.providers.claude.enabled) {
      const claudeHome = process.env.CLAUDE_CONFIG_DIR?.trim() || path.join(os.homedir(), ".claude");
      dirs.push({ provider: "claude", dir: path.resolve(claudeHome, "projects") });
    }
    if (s.providers.codex.enabled) dirs.push({ provider: "codex", dir: path.resolve(codexHome(ctx), "sessions") });
    return dirs;
  },
  rates: new RatesStore({ cacheFile: path.join(app.getPath("userData"), "usage-model-rates.json"), fetch: ctx.fetch }),
  cacheFile: path.join(app.getPath("userData"), "usage-cache.json"),
});

/* ------------------------------------------------------------------ */
/* Window                                                              */
/* ------------------------------------------------------------------ */

interface WindowState {
  x?: number;
  y?: number;
  width: number;
  height: number;
  maximized?: boolean;
}

const windowStateFile = () => path.join(app.getPath("userData"), "window.json");

function loadWindowState(): WindowState {
  const fallback: WindowState = { width: 1280, height: 820 };
  try {
    const s = JSON.parse(readFileSync(windowStateFile(), "utf8")) as WindowState;
    if (!(s.width >= 900 && s.height >= 600)) return fallback;
    if (typeof s.x === "number" && typeof s.y === "number") {
      // only restore the position when it is still (mostly) on a connected display
      const visible = screen.getAllDisplays().some((d) => {
        const a = d.workArea;
        return s.x! + 100 < a.x + a.width && s.x! + s.width - 100 > a.x && s.y! >= a.y - 10 && s.y! + 40 < a.y + a.height;
      });
      if (!visible) return { width: s.width, height: s.height, maximized: s.maximized };
    }
    return s;
  } catch {
    return fallback;
  }
}

function saveWindowState(win: BrowserWindow): void {
  try {
    const b = win.getNormalBounds();
    const s: WindowState = { x: b.x, y: b.y, width: b.width, height: b.height, maximized: win.isMaximized() };
    writeFileSync(windowStateFile(), JSON.stringify(s), "utf8");
  } catch {
    /* ignore */
  }
}

function iconPath(): string | undefined {
  const candidates = [path.join(__dirname, "icon.png"), path.join(app.getAppPath(), "build", "icon.png")];
  return candidates.find((p) => existsSync(p));
}

function isHttpUrl(url: string): boolean {
  try {
    const u = new URL(url);
    return u.protocol === "http:" || u.protocol === "https:";
  } catch {
    return false;
  }
}

function isAppUrl(url: string): boolean {
  if (DEV_URL) return url.startsWith(DEV_URL);
  return url.startsWith("file://");
}

function createWindow(): BrowserWindow {
  const state = loadWindowState();
  const win = new BrowserWindow({
    x: state.x,
    y: state.y,
    width: state.width,
    height: state.height,
    minWidth: 480,
    minHeight: 420,
    show: false,
    backgroundColor: BG,
    title: "Mindpalace",
    icon: iconPath(),
    // macOS keeps its traffic lights; on Windows/Linux the page draws its own caption buttons
    // (WindowControls.tsx), like DevBench's frameless window.
    ...(process.platform === "darwin" ? { titleBarStyle: "hidden" as const } : { frame: false }),
    webPreferences: {
      preload: path.join(__dirname, "preload.cjs"),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: false,
      spellcheck: true,
      autoplayPolicy: "no-user-gesture-required",
    },
  });
  setTaskbarIcon(win);
  // Windows shows its system menu (Wiederherstellen, Verschieben, ...) on right-clicks in the drag areas: not wanted here.
  win.on("system-context-menu", (e) => e.preventDefault());
  if (state.maximized) win.maximize();
  win.once("ready-to-show", () => win.show());

  let saveTimer: NodeJS.Timeout | null = null;
  const scheduleSave = () => {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => saveWindowState(win), 500);
  };
  const sendState = () => {
    if (!win.isDestroyed()) win.webContents.send("window:state", { maximized: win.isMaximized(), fullscreen: win.isFullScreen() });
  };
  for (const ev of ["maximize", "unmaximize", "enter-full-screen", "leave-full-screen", "restore"] as const) win.on(ev as "maximize", sendState);
  win.on("resize", scheduleSave);
  win.on("move", scheduleSave);
  win.on("close", () => saveWindowState(win));
  win.on("closed", () => {
    if (mainWindow === win) {
      mainWindow = null;
      captureReady = false;
      // The hidden quick-capture window must not keep the app alive.
      if (quickWindow && !quickWindow.isDestroyed()) quickWindow.destroy();
    }
  });
  win.webContents.on("did-start-loading", () => {
    if (mainWindow === win) captureReady = false;
  });

  win.webContents.setWindowOpenHandler(({ url }) => {
    if (isHttpUrl(url)) void shell.openExternal(url);
    return { action: "deny" };
  });
  win.webContents.on("will-navigate", (e, url) => {
    if (isAppUrl(url)) return;
    e.preventDefault();
    if (isHttpUrl(url)) void shell.openExternal(url);
  });

  if (isDev) {
    win.webContents.on("before-input-event", (e, input) => {
      if (input.type !== "keyDown") return;
      const key = input.key.toLowerCase();
      if (input.control && input.shift && key === "i") {
        win.webContents.toggleDevTools();
        e.preventDefault();
      } else if (key === "f5" || (input.control && !input.shift && key === "r")) {
        win.webContents.reload();
        e.preventDefault();
      }
    });
  }

  if (DEV_URL) void win.loadURL(DEV_URL);
  else void win.loadFile(path.join(app.getAppPath(), "dist", "index.html"));
  return win;
}

function showWindow(): BrowserWindow {
  if (!mainWindow || mainWindow.isDestroyed()) mainWindow = createWindow();
  if (mainWindow.isMinimized()) mainWindow.restore();
  if (!mainWindow.isVisible()) mainWindow.show();
  mainWindow.focus();
  return mainWindow;
}

let dictationCtx: dictation.DictationContext | null = null;

/** Built-in speech engine: models in %LOCALAPPDATA%\Mindpalace\models (large, not roaming). */
let resetRuntimeCheck = () => {};

/** First start (or after a failed attempt): download the configured local speech model once. A model the user deletes stays deleted. */
function autoDownloadDictationModel(): void {
  if (getSettings().dictation.engine !== "local") return;
  const dctx = dictationContext();
  const st = dictation.status(dctx);
  const marker = path.join(dctx.local.modelsDir, ".auto-download");
  if (st.local.installed || existsSync(marker)) return;
  try {
    mkdirSync(dctx.local.modelsDir, { recursive: true });
    writeFileSync(marker, st.local.model);
  } catch {
    return;
  }
  console.log(`[dictation] downloading ${st.local.model} in the background`);
  void dctx.local.download(st.local.model).catch((e) => {
    console.warn("[dictation] model download failed", e);
    try {
      rmSync(marker, { force: true }); // try again next start
    } catch {
      /* ignore */
    }
  });
}

function dictationContext(): dictation.DictationContext {
  if (!dictationCtx) {
    const base = process.env.LOCALAPPDATA ? path.join(process.env.LOCALAPPDATA, "Mindpalace") : app.getPath("userData");
    const local = new LocalStt({
      modelsDir: path.join(base, "models"),
      onProgress: (p) => sendAll("dictation:modelProgress", p),
      ...(app.isPackaged ? packagedTranscribePaths(process.resourcesPath) : {}),
    });
    const libDir = app.isPackaged ? path.dirname(packagedTranscribePaths(process.resourcesPath).libraryPath) : null;
    // Checked once per run; a successful install below flips it back.
    let missing: boolean | null = null;
    dictationCtx = {
      getSettings,
      local,
      runtimeMissing: () => (missing ??= vcRuntimeMissing(libDir)),
    };
    resetRuntimeCheck = () => (missing = null);
  }
  return dictationCtx;
}

function sendAll(channel: string, payload?: unknown): void {
  for (const w of BrowserWindow.getAllWindows()) {
    if (!w.isDestroyed()) w.webContents.send(channel, payload);
  }
}

/* ------------------------------------------------------------------ */
/* Quick capture ("Schnellerfassung"): small always-on-top composer    */
/* ------------------------------------------------------------------ */

const QUICK_WIDTH = 680;
let quickWindow: BrowserWindow | null = null;
/** The main renderer has loaded its data and asked for pending captures. */
let captureReady = false;
const pendingCaptures: QuickCapturePayload[] = [];

function createQuickWindow(): BrowserWindow {
  const win = new BrowserWindow({
    width: QUICK_WIDTH,
    height: 170,
    show: false,
    frame: false,
    transparent: true,
    backgroundColor: "#00000000",
    resizable: false,
    minimizable: false,
    maximizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    alwaysOnTop: true,
    hasShadow: false,
    title: "Mindpalace – Schnellerfassung",
    icon: iconPath(),
    webPreferences: {
      preload: path.join(__dirname, "preload.cjs"),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: false,
      spellcheck: true,
      autoplayPolicy: "no-user-gesture-required",
    },
  });
  win.setAlwaysOnTop(true, "pop-up-menu");
  win.webContents.setWindowOpenHandler(({ url }) => {
    if (isHttpUrl(url)) void shell.openExternal(url);
    return { action: "deny" };
  });
  win.webContents.on("will-navigate", (e) => e.preventDefault());
  if (isDev) {
    win.webContents.on("before-input-event", (e, input) => {
      if (input.type === "keyDown" && input.control && input.shift && input.key.toLowerCase() === "i") {
        win.webContents.openDevTools({ mode: "detach" });
        e.preventDefault();
      }
    });
  }
  win.on("closed", () => {
    if (quickWindow === win) quickWindow = null;
  });
  if (DEV_URL) void win.loadURL(`${DEV_URL}#quick`);
  else void win.loadFile(path.join(app.getAppPath(), "dist", "index.html"), { hash: "quick" });
  return win;
}

function positionQuickWindow(win: BrowserWindow): void {
  const display = screen.getDisplayNearestPoint(screen.getCursorScreenPoint());
  const a = display.workArea;
  const [, h] = win.getSize();
  win.setBounds({ x: Math.round(a.x + (a.width - QUICK_WIDTH) / 2), y: Math.round(a.y + a.height * 0.24), width: QUICK_WIDTH, height: h });
}

function showQuickWindow(): void {
  if (!quickWindow || quickWindow.isDestroyed()) quickWindow = createQuickWindow();
  const win = quickWindow;
  const reveal = () => {
    positionQuickWindow(win);
    win.show();
    win.focus();
    win.webContents.send("quick:show");
  };
  if (win.webContents.isLoading()) win.webContents.once("did-finish-load", reveal);
  else reveal();
}

function toggleQuickWindow(): void {
  if (quickWindow && !quickWindow.isDestroyed() && quickWindow.isVisible() && quickWindow.isFocused()) quickWindow.hide();
  else showQuickWindow();
}

function deliverCapture(p: QuickCapturePayload): void {
  if (mainWindow && !mainWindow.isDestroyed() && captureReady) {
    mainWindow.webContents.send("quick:capture", p);
    return;
  }
  pendingCaptures.push(p);
  if (!mainWindow || mainWindow.isDestroyed()) mainWindow = createWindow();
}

/** Microphone access for dictation: only the app's own pages, audio only. Other permissions keep Electron's defaults for the app. */
function registerPermissions(): void {
  const isAppOrigin = (url: string | undefined) => !!url && isAppUrl(url);
  session.defaultSession.setPermissionRequestHandler((wc, permission, callback, details) => {
    const url = (details as { requestingUrl?: string }).requestingUrl || wc.getURL();
    if (permission === "media") {
      const types = (details as { mediaTypes?: string[] }).mediaTypes ?? [];
      callback(isAppOrigin(url) && types.every((t) => t === "audio"));
      return;
    }
    callback(isAppOrigin(url));
  });
  session.defaultSession.setPermissionCheckHandler((wc, permission, origin) => {
    const url = origin || wc?.getURL() || "";
    if (permission === "media") return isAppOrigin(url);
    return isAppOrigin(url);
  });
}

/* ------------------------------------------------------------------ */
/* Global hotkey / theme                                               */
/* ------------------------------------------------------------------ */

let registeredHotkey = "";

function registerHotkey(accel: string): void {
  if (registeredHotkey) {
    globalShortcut.unregister(registeredHotkey);
    registeredHotkey = "";
  }
  if (!accel) return;
  try {
    const ok = globalShortcut.register(accel, () => toggleQuickWindow());
    if (ok) registeredHotkey = accel;
    else console.warn(`[hotkey] ${accel} is already in use`);
  } catch (e) {
    console.warn(`[hotkey] invalid accelerator ${accel}`, (e as Error).message);
  }
}

function applyTheme(s: Settings): void {
  nativeTheme.themeSource = s.theme;
  updateTitleBarOverlay();
}

/** Keep the window background (shown while resizing) in step with the page (light / dark). */
function updateTitleBarOverlay(): void {
  const dark = nativeTheme.shouldUseDarkColors;
  for (const w of BrowserWindow.getAllWindows()) {
    if (w === quickWindow) continue; // transparent, frameless
    try {
      w.setBackgroundColor(dark ? "#000000" : BG);
    } catch {
      /* ignore */
    }
  }
}
nativeTheme.on("updated", updateTitleBarOverlay);

/* ------------------------------------------------------------------ */
/* IPC                                                                 */
/* ------------------------------------------------------------------ */

const isProvider = (id: unknown): id is ProviderId => id === "claude" || id === "codex";

function broadcastInstall(p: CliInstallProgress): void {
  sendAll("providers:installProgress", p);
}

function registerIpc(): void {
  ipcMain.handle("app:version", () => app.getVersion());

  ipcMain.handle("settings:get", () => getSettings());
  ipcMain.handle("settings:update", (_e, patch: Partial<Settings>) => updateSettings(patch));

  ipcMain.handle("storage:pickFolder", () => storage.pickFolder());
  ipcMain.handle("storage:load", () => storage.load());
  ipcMain.handle("storage:save", (_e, data: MindpalaceData, markdown: Record<string, string>) => storage.save(data, markdown));
  ipcMain.handle("storage:openFolder", () => storage.openFolder());
  ipcMain.handle("storage:exportZip", (_e, fileName: string, bytes: Uint8Array) => storage.exportZip(fileName, bytes));
  ipcMain.handle("storage:saveAs", (_e, fileName: string, json: string) => storage.saveAs(fileName, json));
  ipcMain.handle("storage:importJson", () => storage.importJson());
  ipcMain.handle("storage:loadChats", () => storage.loadChats());
  ipcMain.handle("storage:saveChats", (_e, chats: ChatsFile) => storage.saveChats(chats));

  ipcMain.handle("ai:run", (_e, req: AiRequest) => runAi(ctx, req));

  ipcMain.handle("providers:status", () => allProviderStatus(ctx));
  ipcMain.handle("providers:usage", () => allUsage(ctx));
  ipcMain.handle("providers:login", (_e, id: ProviderId) => {
    if (!isProvider(id)) throw new Error("Unbekannter Anbieter");
    return openLogin(ctx, id);
  });
  ipcMain.handle("providers:latestVersion", (_e, id: ProviderId) => (isProvider(id) ? latestVersion(ctx, id) : null));
  ipcMain.handle("providers:install", (_e, id: ProviderId) => {
    if (!isProvider(id)) return { ok: false, error: "Unbekannter Anbieter" };
    return installCli(ctx, id, broadcastInstall);
  });

  ipcMain.handle("providers:usageSummary", (_e, input: UsageSummaryInput) => usageSummaryService.summary(input));
  ipcMain.handle("providers:localModels", () => fetchLocalModels(ctx, getSettings().providers.local).catch(() => [] as string[]));
  ipcMain.handle("providers:localCaps", (_e, refresh: unknown) => localModelCaps(ctx, refresh === true).catch(() => []));
  ipcMain.handle("providers:pickLocalIcon", () => storage.pickIcon());

  ipcMain.handle("updates:getState", () => getUpdateState());
  ipcMain.handle("updates:check", () => checkForUpdates());
  ipcMain.handle("updates:download", () => downloadUpdate());
  ipcMain.handle("updates:install", () => installUpdate());

  const dctx = dictationContext();
  ipcMain.handle("dictation:status", () => dictation.status(dctx));
  ipcMain.handle("dictation:test", () => dictation.test(dctx));
  ipcMain.handle("dictation:prepare", () => dictation.prepare(dctx));
  ipcMain.handle("dictation:transcribe", (_e, wav: Uint8Array) => dictation.transcribe(dctx, wav));
  ipcMain.handle("dictation:models", () => dictation.models(dctx));
  ipcMain.handle("dictation:downloadModel", async (_e, id: string) => {
    try {
      await dctx.local.download(String(id));
      return { ok: true };
    } catch (e) {
      return { ok: false, error: (e as Error).message };
    }
  });
  ipcMain.handle("dictation:cancelDownload", (_e, id: string) => dctx.local.cancelDownload(String(id)));
  ipcMain.handle("dictation:deleteModel", (_e, id: string) => dctx.local.remove(String(id)));
  ipcMain.handle("dictation:installRuntime", async () => {
    const r = await installVcRuntime({ tempDir: app.getPath("temp"), fetch: net.fetch as unknown as typeof fetch });
    resetRuntimeCheck();
    return r;
  });
  ipcMain.handle("dictation:openModelsFolder", async () => {
    mkdirSync(dctx.local.modelsDir, { recursive: true });
    await shell.openPath(dctx.local.modelsDir);
  });

  ipcMain.handle("quick:submit", (_e, p: QuickCapturePayload) => {
    if (!p || typeof p.text !== "string" || !p.text.trim()) return;
    quickWindow?.hide();
    deliverCapture({ text: p.text.slice(0, 20_000), topicId: typeof p.topicId === "string" ? p.topicId : null, at: Date.now() });
  });
  ipcMain.on("quick:hide", () => quickWindow?.hide());
  ipcMain.on("quick:resize", (e, height: number) => {
    const win = BrowserWindow.fromWebContents(e.sender);
    if (!win || win !== quickWindow || !Number.isFinite(height)) return;
    const h = Math.max(80, Math.min(640, Math.round(height)));
    const b = win.getBounds();
    if (b.height !== h) win.setBounds({ ...b, height: h });
  });
  ipcMain.handle("quick:takePending", (e) => {
    if (mainWindow && e.sender === mainWindow.webContents) captureReady = true;
    return pendingCaptures.splice(0);
  });

  ipcMain.on("window:setBadge", (e, count: number, dataUrl: string | null) => {
    const win = BrowserWindow.fromWebContents(e.sender);
    if (!win || process.platform !== "win32") return;
    if (!count || count <= 0 || !dataUrl) {
      win.setOverlayIcon(null, "");
      return;
    }
    try {
      const img = nativeImage.createFromDataURL(dataUrl);
      win.setOverlayIcon(img.isEmpty() ? null : img, `${count} offene Aufgaben`);
    } catch {
      win.setOverlayIcon(null, "");
    }
  });
  ipcMain.handle("window:control", (e, action: string) => {
    const win = BrowserWindow.fromWebContents(e.sender);
    if (!win) return;
    if (action === "minimize") win.minimize();
    else if (action === "toggle-maximize") {
      if (win.isMaximized()) win.unmaximize();
      else win.maximize();
    } else if (action === "close") win.close();
  });
  ipcMain.handle("window:getState", (e) => {
    const win = BrowserWindow.fromWebContents(e.sender);
    return { maximized: !!win?.isMaximized(), fullscreen: !!win?.isFullScreen() };
  });
  ipcMain.on("window:openExternal", (_e, url: string) => {
    if (typeof url === "string" && isHttpUrl(url)) void shell.openExternal(url);
  });

  // Reminders (schedule pushed by the renderer) and import (Outlook / Teams / clipboard).
  ipcMain.on("reminders:setSchedule", (_e, items: unknown) => setReminderSchedule(items));
  ipcMain.handle("reminders:test", () => testNotification());
  ipcMain.handle("importer:parseFile", (_e, name: string, bytes: Uint8Array) => parseImportFile(String(name ?? ""), bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes ?? [])));
  ipcMain.handle("importer:parseText", (_e, text: string, html?: string) => parseTextImport(String(text ?? ""), typeof html === "string" ? html : undefined));
  ipcMain.handle("importer:fromClipboard", async () => {
    const text = await clipboard.readText().catch(() => "");
    let html: string | undefined;
    try {
      // Electron 44: async clipboard; HTML only to recognize Teams copies (and as text fallback).
      const items = await clipboard.read();
      const item = items.find((i) => i.types.includes("text/html"));
      if (item) html = await ((await item.getType("text/html")) as Blob).text();
    } catch {
      /* no HTML on the clipboard */
    }
    return parseTextImport(text, html);
  });
}

/* ------------------------------------------------------------------ */
/* Lifecycle                                                           */
/* ------------------------------------------------------------------ */

// `Mindpalace.exe --quick-capture` (e.g. from a shortcut or script) opens the quick-capture window.
app.on("second-instance", (_e, argv) => {
  if (argv.includes("--quick-capture")) showQuickWindow();
  else showWindow();
});

app.on("window-all-closed", () => {
  if (process.platform !== "darwin") app.quit();
});

app.on("will-quit", () => {
  globalShortcut.unregisterAll();
  dictationCtx?.local.dispose();
});

void app.whenReady().then(() => {
  Menu.setApplicationMenu(null);
  const settings = getSettings();
  applyTheme(settings);
  registerIpc();
  registerPermissions();

  onSettingsChange((next, prev) => {
    if (next.globalHotkey !== prev.globalHotkey) registerHotkey(next.globalHotkey);
    if (next.theme !== prev.theme) applyTheme(next);
    if (next.dictation.engine !== prev.dictation.engine || next.dictation.localModel !== prev.dictation.localModel) dictation.stopDictation(dictationContext());
  });

  initUpdater((s: UpdateState) => sendAll("updates:state", s));
  initReminders({
    icon: iconPath,
    dispatch: (action, focus) => {
      const win = focus ? showWindow() : mainWindow;
      win?.webContents.send("reminders:action", action);
    },
  });
  mainWindow = createWindow();
  updateTitleBarOverlay();
  registerHotkey(settings.globalHotkey);

  // Dictation works out of the box: the default speech model is fetched once in the background.
  setTimeout(autoDownloadDictationModel, 8_000);

  // Background update of CLIs Mindpalace installed itself: shortly after start, then daily.
  const cliUpdate = () => void autoUpdateManaged(ctx, broadcastInstall).catch((e) => console.warn("[cli] auto update failed", e));
  setTimeout(cliUpdate, 30_000);
  setInterval(cliUpdate, 24 * 60 * 60 * 1000);

  app.on("activate", () => showWindow());
});
