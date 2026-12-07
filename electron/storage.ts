// mindpalace.json (atomic writes + daily backups) and the Markdown mirror inside the data folder.
import { app, BrowserWindow, dialog, shell } from "electron";
import { existsSync, promises as fsp } from "node:fs";
import path from "node:path";
import type { ChatsFile, LoadResult, MindpalaceData } from "../src/shared/api";
import { backupsToDelete, isSafeRelativePath, LOCAL_ICON_MAX_BYTES, localDateStamp } from "./helpers";
import { getSettings } from "./settings";
import { backupJsonFromZip } from "./zip";

const DATA_FILE = "mindpalace.json";
const BACKUP_DIR = ".backups";
const MIRROR_DIR = "Themen";

function dataDir(): string | null {
  return getSettings().dataDir;
}

function requireDataDir(): string {
  const d = dataDir();
  if (!d) throw new Error("Es ist noch kein Datenordner gewählt.");
  return d;
}

/** Resolves a relative path inside base; throws if it would escape. */
function inside(base: string, rel: string): string {
  if (!isSafeRelativePath(rel)) throw new Error(`Ungültiger Pfad: ${rel}`);
  const full = path.resolve(base, rel);
  const relCheck = path.relative(path.resolve(base), full);
  if (!relCheck || relCheck.startsWith("..") || path.isAbsolute(relCheck)) throw new Error(`Pfad außerhalb des Datenordners: ${rel}`);
  return full;
}

async function renameWithRetry(from: string, to: string): Promise<void> {
  for (let attempt = 0; ; attempt++) {
    try {
      await fsp.rename(from, to);
      return;
    } catch (e) {
      const code = (e as NodeJS.ErrnoException).code;
      // virus scanners / sync clients briefly lock files on Windows
      if (attempt >= 5 || (code !== "EPERM" && code !== "EBUSY" && code !== "EACCES")) throw e;
      await new Promise((r) => setTimeout(r, 100 * (attempt + 1)));
    }
  }
}

async function writeAtomic(file: string, content: string | Uint8Array): Promise<void> {
  const tmp = `${file}.${process.pid}.tmp`;
  const handle = await fsp.open(tmp, "w");
  try {
    await handle.writeFile(content);
    await handle.sync();
  } finally {
    await handle.close();
  }
  try {
    await renameWithRetry(tmp, file);
  } catch (e) {
    await fsp.rm(tmp, { force: true }).catch(() => undefined);
    throw e;
  }
}

export async function load(): Promise<LoadResult> {
  const dir = dataDir();
  if (!dir) return { data: null, path: "" };
  const file = path.join(dir, DATA_FILE);
  let text: string;
  try {
    text = await fsp.readFile(file, "utf8");
  } catch (e) {
    if ((e as NodeJS.ErrnoException).code === "ENOENT") return { data: null, path: file };
    throw e;
  }
  try {
    return { data: JSON.parse(text.replace(/^﻿/, "")) as MindpalaceData, path: file };
  } catch {
    throw new Error(`${DATA_FILE} ist beschädigt und konnte nicht gelesen werden. Eine Sicherung liegt im Ordner ${BACKUP_DIR}.`);
  }
}

async function dailyBackup(dir: string, file: string): Promise<void> {
  if (!existsSync(file)) return;
  const backups = path.join(dir, BACKUP_DIR);
  const target = path.join(backups, `mindpalace-${localDateStamp()}.json`);
  if (existsSync(target)) return;
  await fsp.mkdir(backups, { recursive: true });
  await fsp.copyFile(file, target);
  const names = await fsp.readdir(backups);
  for (const n of backupsToDelete(names, 14)) await fsp.rm(path.join(backups, n), { force: true }).catch(() => undefined);
}

async function listMarkdown(root: string): Promise<string[]> {
  const out: string[] = [];
  const walk = async (d: string) => {
    let entries: import("node:fs").Dirent[];
    try {
      entries = await fsp.readdir(d, { withFileTypes: true });
    } catch {
      return;
    }
    for (const e of entries) {
      const full = path.join(d, e.name);
      if (e.isDirectory()) await walk(full);
      else if (e.isFile() && e.name.toLowerCase().endsWith(".md")) out.push(full);
    }
  };
  await walk(root);
  return out;
}

async function removeEmptyDirs(d: string, isRoot: boolean): Promise<void> {
  let entries: import("node:fs").Dirent[];
  try {
    entries = await fsp.readdir(d, { withFileTypes: true });
  } catch {
    return;
  }
  for (const e of entries) if (e.isDirectory()) await removeEmptyDirs(path.join(d, e.name), false);
  if (!isRoot && (await fsp.readdir(d).catch(() => ["x"])).length === 0) await fsp.rmdir(d).catch(() => undefined);
}

async function writeMirror(dir: string, markdown: Record<string, string>): Promise<void> {
  const wanted = new Set<string>();
  for (const [rel, content] of Object.entries(markdown ?? {})) {
    if (typeof content !== "string") continue;
    let full: string;
    try {
      full = inside(dir, rel);
    } catch (e) {
      console.warn("[storage] skipped markdown path", (e as Error).message);
      continue;
    }
    wanted.add(full.toLowerCase());
    const existing = await fsp.readFile(full, "utf8").catch(() => null);
    if (existing === content) continue;
    await fsp.mkdir(path.dirname(full), { recursive: true });
    await writeAtomic(full, content);
  }
  // Markdown files under Themen/ that no longer belong to a topic go to the recycle bin.
  const mirrorRoot = path.join(dir, MIRROR_DIR);
  for (const file of await listMarkdown(mirrorRoot)) {
    if (wanted.has(file.toLowerCase())) continue;
    try {
      await shell.trashItem(file);
    } catch (e) {
      console.warn("[storage] could not trash", path.basename(file), (e as Error).message);
    }
  }
  await removeEmptyDirs(mirrorRoot, true);
}

let queue: Promise<unknown> = Promise.resolve();

export function save(data: MindpalaceData, markdown: Record<string, string>): Promise<{ ok: true; savedAt: number } | { ok: false; error: string }> {
  const run = async () => {
    try {
      const dir = requireDataDir();
      if (!data || typeof data !== "object") throw new Error("Ungültige Daten.");
      await fsp.mkdir(dir, { recursive: true });
      const file = path.join(dir, DATA_FILE);
      await dailyBackup(dir, file).catch((e) => console.warn("[storage] backup failed", e));
      await writeAtomic(file, JSON.stringify(data, null, 2));
      if (getSettings().markdownMirror) {
        await writeMirror(dir, markdown).catch((e) => console.warn("[storage] markdown mirror failed", e));
      }
      return { ok: true as const, savedAt: Date.now() };
    } catch (e) {
      return { ok: false as const, error: (e as Error)?.message ?? String(e) };
    }
  };
  // serialize writes so temp files and backups never race
  const p = queue.then(run, run);
  queue = p;
  return p;
}

function parentWindow(): BrowserWindow | undefined {
  return BrowserWindow.getFocusedWindow() ?? BrowserWindow.getAllWindows()[0];
}

export async function pickFolder(): Promise<string | null> {
  const win = parentWindow();
  const opts: Electron.OpenDialogOptions = {
    title: "Datenordner wählen",
    defaultPath: dataDir() ?? app.getPath("documents"),
    properties: ["openDirectory", "createDirectory", "promptToCreate"],
  };
  const r = win ? await dialog.showOpenDialog(win, opts) : await dialog.showOpenDialog(opts);
  return r.canceled || !r.filePaths[0] ? null : r.filePaths[0];
}

export async function openFolder(): Promise<void> {
  const dir = dataDir();
  if (!dir) return;
  const err = await shell.openPath(dir);
  if (err) throw new Error(err);
}

function safeFileName(name: string, fallback: string): string {
  const base = path.basename(String(name || "")).replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_").trim();
  return base || fallback;
}

async function saveDialog(fileName: string, filters: Electron.FileFilter[], content: string | Uint8Array): Promise<string | null> {
  const win = parentWindow();
  const opts: Electron.SaveDialogOptions = { defaultPath: path.join(app.getPath("documents"), fileName), filters };
  const r = win ? await dialog.showSaveDialog(win, opts) : await dialog.showSaveDialog(opts);
  if (r.canceled || !r.filePath) return null;
  await writeAtomic(r.filePath, content);
  return r.filePath;
}

export function exportZip(fileName: string, bytes: Uint8Array): Promise<string | null> {
  return saveDialog(safeFileName(fileName, "mindpalace-backup.zip"), [{ name: "ZIP-Archiv", extensions: ["zip"] }], Buffer.from(bytes));
}

export function saveAs(fileName: string, json: string): Promise<string | null> {
  return saveDialog(safeFileName(fileName, "mindpalace.json"), [{ name: "JSON", extensions: ["json"] }], String(json));
}

export async function importJson(): Promise<string | null> {
  const win = parentWindow();
  const opts: Electron.OpenDialogOptions = {
    title: "Sicherung importieren",
    defaultPath: app.getPath("downloads"),
    properties: ["openFile"],
    filters: [{ name: "Sicherung (ZIP oder JSON)", extensions: ["zip", "json"] }],
  };
  const r = win ? await dialog.showOpenDialog(win, opts) : await dialog.showOpenDialog(opts);
  if (r.canceled || !r.filePaths[0]) return null;
  const file = r.filePaths[0];
  const buf = await fsp.readFile(file);
  // A ZIP backup (Mindpalace or the Gedankenbuch artifact): read the JSON inside.
  if (buf.length >= 4 && buf.readUInt32LE(0) === 0x04034b50) {
    const json = backupJsonFromZip(buf);
    if (json == null) throw new Error("In der ZIP-Datei liegt keine mindpalace.json oder gedankenbuch.json.");
    return json;
  }
  return buf.toString("utf8").replace(/^﻿/, "");
}

const ICON_MIME: Record<string, string> = { ".png": "image/png", ".svg": "image/svg+xml", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".webp": "image/webp" };

/** Open dialog for the local provider's icon; a data URL (≤ LOCAL_ICON_MAX_BYTES), an error, or null when cancelled. */
export async function pickIcon(): Promise<{ ok: true; dataUrl: string } | { ok: false; error: string } | null> {
  const win = parentWindow();
  const opts: Electron.OpenDialogOptions = {
    title: "Icon wählen",
    defaultPath: app.getPath("pictures"),
    properties: ["openFile"],
    filters: [{ name: "Bilder", extensions: ["png", "svg", "jpg", "jpeg", "webp"] }],
  };
  const r = win ? await dialog.showOpenDialog(win, opts) : await dialog.showOpenDialog(opts);
  if (r.canceled || !r.filePaths[0]) return null;
  const file = r.filePaths[0];
  const mime = ICON_MIME[path.extname(file).toLowerCase()];
  if (!mime) return { ok: false, error: "Nur PNG, SVG, JPG oder WebP." };
  const stat = await fsp.stat(file);
  if (stat.size > LOCAL_ICON_MAX_BYTES) return { ok: false, error: `Die Datei ist zu groß (max. ${LOCAL_ICON_MAX_BYTES / 1024} KB).` };
  const bytes = await fsp.readFile(file);
  return { ok: true, dataUrl: `data:${mime};base64,${bytes.toString("base64")}` };
}

/* ---------------- chats.json ("Fragen") ---------------- */

const CHATS_FILE = "chats.json";

export async function loadChats(): Promise<ChatsFile | null> {
  const dir = dataDir();
  if (!dir) return null;
  try {
    const parsed = JSON.parse((await fsp.readFile(path.join(dir, CHATS_FILE), "utf8")).replace(/^﻿/, ""));
    return parsed && typeof parsed === "object" && Array.isArray(parsed.chats) ? (parsed as ChatsFile) : null;
  } catch {
    return null; // missing or unreadable: start with an empty history
  }
}

let chatQueue: Promise<unknown> = Promise.resolve();

export function saveChats(chats: ChatsFile): Promise<{ ok: true } | { ok: false; error: string }> {
  const run = async () => {
    try {
      const dir = requireDataDir();
      if (!chats || !Array.isArray(chats.chats)) throw new Error("Ungültige Chats.");
      await fsp.mkdir(dir, { recursive: true });
      await writeAtomic(path.join(dir, CHATS_FILE), JSON.stringify(chats, null, 1));
      return { ok: true as const };
    } catch (e) {
      return { ok: false as const, error: (e as Error)?.message ?? String(e) };
    }
  };
  const p = chatQueue.then(run, run);
  chatQueue = p;
  return p;
}
