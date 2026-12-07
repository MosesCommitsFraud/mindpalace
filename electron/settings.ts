// userData/settings.json with defaults, deep-merged provider settings and change listeners.
import { app } from "electron";
import { readFileSync, renameSync, writeFileSync } from "node:fs";
import path from "node:path";
import type { Settings } from "../src/shared/api";
import { DEFAULT_SETTINGS, mergeSettings } from "./helpers";

type Listener = (next: Settings, prev: Settings) => void;

let cache: Settings | null = null;
const listeners: Listener[] = [];

function file(): string {
  return path.join(app.getPath("userData"), "settings.json");
}

export function getSettings(): Settings {
  if (cache) return cache;
  let stored: unknown = null;
  try {
    stored = JSON.parse(readFileSync(file(), "utf8"));
  } catch {
    /* first start or unreadable: defaults */
  }
  cache = mergeSettings(DEFAULT_SETTINGS, stored);
  return cache;
}

function persist(s: Settings): void {
  const tmp = `${file()}.tmp`;
  writeFileSync(tmp, JSON.stringify(s, null, 2), "utf8");
  renameSync(tmp, file());
}

export function updateSettings(patch: Partial<Settings>): Settings {
  const prev = getSettings();
  const next = mergeSettings(prev, patch);
  persist(next);
  cache = next;
  for (const l of listeners) {
    try {
      l(next, prev);
    } catch (e) {
      console.error("[settings] listener failed", e);
    }
  }
  return next;
}

export function onSettingsChange(l: Listener): void {
  listeners.push(l);
}
