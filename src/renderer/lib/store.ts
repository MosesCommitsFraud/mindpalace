import { useSyncExternalStore } from "react";
import type { MindpalaceData, Settings } from "../../shared/api";
import { DAY, TRASH_DAYS, emptyData, normalizeData, type TaskSort, type ThoughtSort } from "./model";
import { buildMarkdownFiles } from "./markdown";
import { applyAppTheme } from "../theme/themePalette";

/* ------------------------------------------------------------------ */
/* UI preferences (per machine, localStorage)                          */
/* ------------------------------------------------------------------ */

export interface UiPrefs {
  sidebarWidth: number;
  /** Tree nodes that are expanded in the sidebar. */
  treeOpen: Record<string, boolean>;
  /** Folder groups expanded in the main list (drilldown). */
  groupOpen: Record<string, boolean>;
  /** Picked subfolder chip per folder section (section topic id → picked topic id). Optional: older stored prefs lack it. */
  folderPick?: Record<string, string>;
  thoughtSort: ThoughtSort;
  taskSort: TaskSort;
  staleDays: number;
  doneOpen: boolean;
  archiveOpen: boolean;
  /** Interface size: root font size in px. Tailwind sizes are rem, so text and spacing scale together. */
  uiSize?: number;
}

/** Interface sizes offered in Settings > Darstellung (root font size in px). */
export const UI_SIZES = [
  { value: 15, label: "Kompakt" },
  { value: 16, label: "Klein" },
  { value: 17, label: "Standard" },
  { value: 18, label: "Groß" },
  { value: 19, label: "Sehr groß" },
] as const;
export const DEFAULT_UI_SIZE = 17;

export function applyUiSize(px: number | undefined): void {
  const v = UI_SIZES.some((s) => s.value === px) ? px! : DEFAULT_UI_SIZE;
  document.documentElement.style.fontSize = `${v}px`;
}

const UI_KEY = "mindpalace:ui:v1";
const UNDO_KEY = "mindpalace:undo:v1";
export const DEFAULT_SIDEBAR = 264;

function readLs<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? { ...fallback, ...JSON.parse(raw) } : fallback;
  } catch {
    return fallback;
  }
}

/* ------------------------------------------------------------------ */
/* Store                                                               */
/* ------------------------------------------------------------------ */

export interface UndoStep {
  label: string;
  at: number;
  snapshot: MindpalaceData;
}

export interface StoreState {
  ready: boolean;
  data: MindpalaceData;
  settings: Settings | null;
  dataPath: string | null;
  saveState: { status: "idle" | "saving" | "saved" | "error"; at?: number; error?: string };
  undo: UndoStep[];
  /** Steps undone in this session; cleared by any new change. */
  redo: UndoStep[];
  ui: UiPrefs;
  toast: { id: number; text: string; undo?: boolean; redo?: boolean; action?: { label: string; run: () => void } } | null;
}

const listeners = new Set<() => void>();
let state: StoreState = {
  ready: false,
  data: emptyData(),
  settings: null,
  dataPath: null,
  saveState: { status: "idle" },
  undo: [],
  redo: [],
  ui: readLs<UiPrefs>(UI_KEY, {
    sidebarWidth: DEFAULT_SIDEBAR,
    treeOpen: {},
    groupOpen: {},
    thoughtSort: "newest",
    taskSort: "due",
    staleDays: 60,
    doneOpen: false,
    archiveOpen: false,
  }),
  toast: null,
};

function emit() {
  for (const l of listeners) l();
}

export function getState() {
  return state;
}

function setState(patch: Partial<StoreState>) {
  state = { ...state, ...patch };
  emit();
}

export function useStore<T>(sel: (s: StoreState) => T): T {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => sel(state),
  );
}

/* ---------------- persistence ---------------- */

let saveTimer: ReturnType<typeof setTimeout> | null = null;
let pendingSave = false;

function scheduleSave() {
  pendingSave = true;
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = setTimeout(flushSave, 400);
}

export async function flushSave() {
  if (!pendingSave || !state.settings?.dataDir) return;
  pendingSave = false;
  saveTimer = null;
  setState({ saveState: { status: "saving" } });
  const files = state.settings.markdownMirror ? buildMarkdownFiles(state.data) : {};
  const res = await window.mindpalace.storage.save(state.data, files);
  if (res.ok) setState({ saveState: { status: "saved", at: res.savedAt } });
  else setState({ saveState: { status: "error", error: res.error } });
}

window.addEventListener("beforeunload", () => {
  if (pendingSave) void flushSave();
});

function persistUndo(undo: UndoStep[]) {
  try {
    localStorage.setItem(UNDO_KEY, JSON.stringify(undo));
  } catch {
    // Quota: keep only the newest half on disk.
    try {
      localStorage.setItem(UNDO_KEY, JSON.stringify(undo.slice(-Math.ceil(undo.length / 2))));
    } catch {
      /* ignore */
    }
  }
}

export function setUi(patch: Partial<UiPrefs> | ((ui: UiPrefs) => Partial<UiPrefs>)) {
  const p = typeof patch === "function" ? patch(state.ui) : patch;
  const ui = { ...state.ui, ...p };
  setState({ ui });
  if ("uiSize" in p) applyUiSize(ui.uiSize);
  try {
    localStorage.setItem(UI_KEY, JSON.stringify(ui));
  } catch {
    /* ignore */
  }
}

export async function boot() {
  applyUiSize(state.ui.uiSize);
  const settings = await window.mindpalace.settings.get();
  setState({ settings });
  applyTheme(settings);
  if (!settings.dataDir) {
    setState({ ready: true });
    return;
  }
  await loadFromDisk();
}

export async function loadFromDisk() {
  const res = await window.mindpalace.storage.load();
  let data = res.data ? normalizeData(res.data) : emptyData();
  // Purge trash older than 30 days.
  const cutoff = Date.now() - TRASH_DAYS * DAY;
  const before = data.trash.length;
  data = { ...data, trash: data.trash.filter((t) => t.deletedAt >= cutoff) };
  let undo: UndoStep[] = [];
  try {
    undo = JSON.parse(localStorage.getItem(UNDO_KEY) ?? "[]");
  } catch {
    undo = [];
  }
  setState({ ready: true, data, dataPath: res.path, undo, redo: [] });
  if (!res.data || before !== data.trash.length) scheduleSave();
}

/** Quick-capture window: show data (topics) without ever writing it; the main window owns saving. */
export function setDataReadOnly(data: MindpalaceData | null, settings: Settings) {
  setState({ ready: true, settings, data: data ? normalizeData(data) : emptyData() });
  applyTheme(settings);
}

export async function updateSettings(patch: Partial<Settings>) {
  const settings = await window.mindpalace.settings.update(patch);
  setState({ settings });
  if (patch.theme || patch.themeId || patch.themeHalves) applyTheme(settings);
  return settings;
}

/** Applies the appearance mode and the DevBench theme (themeId + per-appearance halves) to <html>. */
export function applyTheme(s: Pick<Settings, "theme" | "themeId" | "themeHalves">) {
  applyAppTheme(s.themeId ?? "default", s.theme, s.themeHalves);
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (state.settings?.theme === "system") applyTheme(state.settings);
});

/* ---------------- mutations with undo ---------------- */

const MAX_UNDO = 40;

/** Apply a change as one undoable step. `mutate` edits a deep copy of the data. */
export function commit(label: string, mutate: (d: MindpalaceData) => void, opts: { toast?: boolean } = {}) {
  const prev = state.data;
  const next = structuredClone(prev);
  mutate(next);
  const undo = [...state.undo, { label, at: Date.now(), snapshot: prev }].slice(-MAX_UNDO);
  setState({ data: next, undo, redo: [] });
  persistUndo(undo);
  scheduleSave();
  if (opts.toast) showToast(label, { undo: true });
}

export function undoLast() {
  const step = state.undo[state.undo.length - 1];
  if (!step) return;
  const undo = state.undo.slice(0, -1);
  const redo = [...state.redo, { label: step.label, at: Date.now(), snapshot: state.data }].slice(-MAX_UNDO);
  setState({ data: step.snapshot, undo, redo });
  persistUndo(undo);
  scheduleSave();
  showToast(`Rückgängig: ${step.label}`, { redo: true });
}

export function redoLast() {
  const step = state.redo[state.redo.length - 1];
  if (!step) return;
  const redo = state.redo.slice(0, -1);
  const undo = [...state.undo, { label: step.label, at: Date.now(), snapshot: state.data }].slice(-MAX_UNDO);
  setState({ data: step.snapshot, undo, redo });
  persistUndo(undo);
  scheduleSave();
  showToast(`Wiederholt: ${step.label}`, { undo: true });
}

/** Replace data wholesale (import). Undoable. */
export function replaceData(label: string, data: MindpalaceData) {
  commit(label, (d) => {
    Object.assign(d, structuredClone(data));
  });
}

/* ---------------- toast ---------------- */

let toastSeq = 0;
let toastTimer: ReturnType<typeof setTimeout> | null = null;
export function showToast(text: string, opts: { undo?: boolean; redo?: boolean; action?: { label: string; run: () => void }; ms?: number } = {}) {
  const id = ++toastSeq;
  setState({ toast: { id, text, undo: opts.undo, redo: opts.redo, action: opts.action } });
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    if (state.toast?.id === id) setState({ toast: null });
  }, opts.ms ?? 6000);
}
export function hideToast() {
  setState({ toast: null });
}
