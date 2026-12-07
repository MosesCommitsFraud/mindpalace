// Pure helpers without Electron imports, so tests (tests/*.test.mjs) and smoke scripts can load them.
import { findCatalogModel } from "../src/shared/modelCatalog";
import type { AiRequest, AiTask, DictationSettings, LocalProviderSettings, ProviderId, ProviderSettings, Settings, UsageWindow } from "../src/shared/api";

/* ------------------------------------------------------------------ */
/* Settings                                                            */
/* ------------------------------------------------------------------ */

export const DEFAULT_SETTINGS: Settings = {
  dataDir: null,
  theme: "light",
  themeId: "default",
  themeHalves: {},
  activeProvider: "claude",
  fallbackProvider: null,
  fallbackModel: "",
  providers: {
    claude: {
      enabled: true,
      binaryPath: "",
      modelQuick: "haiku",
      modelDefault: "sonnet",
      effortQuick: "",
      effortDefault: "",
      homePath: "",
    },
    codex: {
      enabled: true,
      binaryPath: "",
      modelQuick: "",
      modelDefault: "",
      effortQuick: "low",
      effortDefault: "medium",
      homePath: "",
    },
    local: {
      enabled: false,
      binaryPath: "",
      modelQuick: "",
      modelDefault: "",
      effortQuick: "",
      effortDefault: "",
      homePath: "",
      baseUrl: "",
      displayName: "Talos",
      model: "",
      apiKey: "",
      iconDataUrl: "",
    },
  },
  markdownMirror: true,
  globalHotkey: "Alt+Shift+N",
  autoCheckUpdates: true,
  updateChannel: "latest",
  dictation: {
    // Built in (transcribe.cpp); the default model downloads on first start.
    engine: "local",
    language: "de",
    serverUrl: "",
    serverModel: "cohere-transcribe",
    serverApiKey: "",
    localModel: "parakeet_v3",
    holdKey: "Ctrl+Space",
    autoFormulate: false,
  },
  notifications: { enabled: true, defaultReminderTime: "09:00" },
};

function isObject(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

function mergeProvider(base: ProviderSettings, patch: unknown): ProviderSettings {
  if (!isObject(patch)) return { ...base };
  const out: ProviderSettings = { ...base };
  if (typeof patch.enabled === "boolean") out.enabled = patch.enabled;
  for (const key of ["binaryPath", "modelQuick", "modelDefault", "effortQuick", "effortDefault", "homePath"] as const) {
    const v = patch[key];
    if (typeof v === "string") out[key] = v.trim();
  }
  return out;
}

/** Max size of the local provider's custom icon file (the data URL is ~4/3 of that). */
export const LOCAL_ICON_MAX_BYTES = 256 * 1024;

function mergeLocalProvider(base: LocalProviderSettings, patch: unknown): LocalProviderSettings {
  const out: LocalProviderSettings = { ...base, ...mergeProvider(base, patch) };
  if (!isObject(patch)) return out;
  for (const key of ["baseUrl", "model", "apiKey"] as const) {
    const v = patch[key];
    if (typeof v === "string") out[key] = v.trim();
  }
  if (typeof patch.displayName === "string") out.displayName = patch.displayName.trim() || DEFAULT_SETTINGS.providers.local.displayName;
  const icon = patch.iconDataUrl;
  if (icon === null || icon === "") out.iconDataUrl = "";
  else if (typeof icon === "string" && /^data:image\/(png|jpeg|webp|svg\+xml);base64,/.test(icon) && icon.length <= LOCAL_ICON_MAX_BYTES * 1.4) {
    out.iconDataUrl = icon;
  }
  return out;
}

function mergeDictation(base: DictationSettings, patch: unknown): DictationSettings {
  const out: DictationSettings = { ...base };
  if (!isObject(patch)) return out;
  if (patch.engine === "off" || patch.engine === "server" || patch.engine === "local") out.engine = patch.engine;
  else if (patch.engine === "hex") out.engine = "local"; // 0.2 betas drove an installed Hex; same models now built in
  if (typeof patch.hexModel === "string" && patch.hexModel.trim() && typeof patch.localModel !== "string") out.localModel = patch.hexModel.trim();
  for (const key of ["language", "serverUrl", "serverModel", "serverApiKey", "localModel", "holdKey"] as const) {
    const v = patch[key];
    if (typeof v === "string") out[key] = v.trim();
  }
  if (typeof patch.autoFormulate === "boolean") out.autoFormulate = patch.autoFormulate;
  return out;
}

/** Merges a (possibly partial / untrusted) patch onto settings. Providers are deep-merged; unknown keys are dropped. */
export function mergeSettings(base: Settings, patch: unknown): Settings {
  const out: Settings = {
    ...base,
    providers: {
      claude: { ...base.providers.claude },
      codex: { ...base.providers.codex },
      // Older settings.json files have no "local" entry: start from the defaults.
      local: { ...DEFAULT_SETTINGS.providers.local, ...base.providers.local },
    },
    dictation: mergeDictation(base.dictation ?? DEFAULT_SETTINGS.dictation, null),
  };
  if (!isObject(patch)) return out;
  if (patch.dataDir === null || typeof patch.dataDir === "string") out.dataDir = patch.dataDir || null;
  if (patch.theme === "light" || patch.theme === "dark" || patch.theme === "system") out.theme = patch.theme;
  if (typeof patch.themeId === "string" && patch.themeId) out.themeId = patch.themeId;
  if (isObject(patch.themeHalves)) {
    const h = patch.themeHalves;
    out.themeHalves = {
      ...(typeof h.light === "string" && h.light ? { light: h.light } : {}),
      ...(typeof h.dark === "string" && h.dark ? { dark: h.dark } : {}),
    };
  }
  if (patch.activeProvider === "claude" || patch.activeProvider === "codex" || patch.activeProvider === "local") out.activeProvider = patch.activeProvider;
  if (patch.fallbackProvider === null || patch.fallbackProvider === "claude" || patch.fallbackProvider === "codex" || patch.fallbackProvider === "local")
    out.fallbackProvider = patch.fallbackProvider;
  if (typeof patch.fallbackModel === "string") out.fallbackModel = patch.fallbackModel.trim().slice(0, 120);
  // A model belongs to its provider: switching the fallback provider drops it unless the patch sets a new one.
  else if ("fallbackProvider" in patch && out.fallbackProvider !== base.fallbackProvider) out.fallbackModel = "";
  if (isObject(patch.providers)) {
    out.providers.claude = mergeProvider(out.providers.claude, patch.providers.claude);
    out.providers.codex = mergeProvider(out.providers.codex, patch.providers.codex);
    out.providers.local = mergeLocalProvider(out.providers.local, patch.providers.local);
  }
  if (typeof patch.markdownMirror === "boolean") out.markdownMirror = patch.markdownMirror;
  if (typeof patch.globalHotkey === "string") out.globalHotkey = patch.globalHotkey.trim();
  if (typeof patch.autoCheckUpdates === "boolean") out.autoCheckUpdates = patch.autoCheckUpdates;
  if (patch.updateChannel === "latest" || patch.updateChannel === "beta") out.updateChannel = patch.updateChannel;
  if (isObject(patch.dictation)) out.dictation = mergeDictation(out.dictation, patch.dictation);
  out.notifications = { ...base.notifications };
  if (isObject(patch.notifications)) {
    const n = patch.notifications;
    if (typeof n.enabled === "boolean") out.notifications.enabled = n.enabled;
    if (typeof n.defaultReminderTime === "string" && (n.defaultReminderTime === "" || /^\d{2}:\d{2}$/.test(n.defaultReminderTime)))
      out.notifications.defaultReminderTime = n.defaultReminderTime;
  }
  return out;
}

/** formulate + steps run on the quick model, summarize + structure on the default model. */
/** Maps a composer thinking level to the CLI's value; "" when unknown or not set. */
export function effortFor(provider: ProviderId, level: unknown): string {
  if (level !== "low" && level !== "medium" && level !== "high" && level !== "xhigh" && level !== "max") return "";
  if (level === "max") return provider === "codex" ? "xhigh" : "max";
  return level;
}

export interface ClaudeInvocation {
  model: string;
  effort: string;
  /** JSON for --settings ("" = none). */
  settings: string;
  /** Prepended to the prompt (Ultrathink). */
  promptPrefix: string;
}

/** Resolves the chat picker's choice for Claude like DevBench's compileClaudeModelSelection. */
export function claudeInvocation(req: Pick<AiRequest, "effort" | "fastMode" | "contextWindow" | "thinking">, model: string, fallbackEffort: string): ClaudeInvocation {
  const cat = findCatalogModel("claude", model);
  const level = typeof req.effort === "string" ? req.effort : "";
  const known = cat ? cat.efforts.some((e) => e.id === level) : !!effortFor("claude", level);
  let effort = fallbackEffort;
  let promptPrefix = "";
  const settings: Record<string, boolean> = {};
  if (level && known) {
    const option = cat?.efforts.find((e) => e.id === level);
    const mapped = cat?.effortMap && level in cat.effortMap ? cat.effortMap[level] : level;
    effort = mapped ?? "";
    if (option?.promptInjected) promptPrefix = `${level}\n\n`;
    if (level === "ultracode") settings.ultracode = true;
  }
  if (req.fastMode && (cat?.fastMode ?? true)) settings.fastMode = true;
  if (typeof req.thinking === "boolean" && cat?.thinking !== undefined) settings.alwaysThinkingEnabled = req.thinking;
  let id = model;
  if (cat && req.contextWindow && cat.contextSuffix?.[req.contextWindow]) id = `${cat.slug}${cat.contextSuffix[req.contextWindow]}`;
  return { model: id, effort: effort.replace(/[^a-z_-]/gi, ""), settings: Object.keys(settings).length ? JSON.stringify(settings) : "", promptPrefix };
}

export function pickModel(task: AiTask, p: ProviderSettings): { model: string; effort: string } {
  // chat: interactive answers over a capped context; merge: small rewrite of two entries.
  const quick = task === "formulate" || task === "steps" || task === "chat" || task === "merge";
  return quick ? { model: p.modelQuick, effort: p.effortQuick } : { model: p.modelDefault, effort: p.effortDefault };
}

/* ------------------------------------------------------------------ */
/* Versions                                                            */
/* ------------------------------------------------------------------ */

export function parseVersion(text: string | null | undefined): string | null {
  if (!text) return null;
  const m = /(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)/.exec(text);
  return m ? m[1] : null;
}

/** Semver comparison (major.minor.patch, prerelease lower than release). Returns -1, 0 or 1. */
export function compareVersions(a: string, b: string): number {
  const pa = parseVersion(a);
  const pb = parseVersion(b);
  if (!pa || !pb) return pa === pb ? 0 : pa ? 1 : -1;
  const [ca, prea] = splitPre(pa);
  const [cb, preb] = splitPre(pb);
  for (let i = 0; i < 3; i++) {
    const d = (ca[i] ?? 0) - (cb[i] ?? 0);
    if (d !== 0) return d > 0 ? 1 : -1;
  }
  if (!prea && !preb) return 0;
  if (!prea) return 1;
  if (!preb) return -1;
  const xa = prea.split(".");
  const xb = preb.split(".");
  for (let i = 0; i < Math.max(xa.length, xb.length); i++) {
    const sa = xa[i];
    const sb = xb[i];
    if (sa === undefined) return -1;
    if (sb === undefined) return 1;
    const na = /^\d+$/.test(sa) ? Number(sa) : NaN;
    const nb = /^\d+$/.test(sb) ? Number(sb) : NaN;
    if (!Number.isNaN(na) && !Number.isNaN(nb)) {
      if (na !== nb) return na > nb ? 1 : -1;
    } else if (!Number.isNaN(na)) return -1;
    else if (!Number.isNaN(nb)) return 1;
    else if (sa !== sb) return sa > sb ? 1 : -1;
  }
  return 0;
}

function splitPre(v: string): [number[], string | null] {
  const i = v.indexOf("-");
  const core = (i === -1 ? v : v.slice(0, i)).split(".").map(Number);
  return [core, i === -1 ? null : v.slice(i + 1)];
}

/* ------------------------------------------------------------------ */
/* JSON extraction from CLI output                                     */
/* ------------------------------------------------------------------ */

/** Parses text as JSON, or extracts the first fenced ```json block / first balanced JSON object or array. */
export function extractJson(text: string): unknown {
  const trimmed = text.trim();
  if (!trimmed) throw new Error("Leere Antwort");
  try {
    return JSON.parse(trimmed);
  } catch {
    /* fall through */
  }
  const fence = /```(?:json|JSON)?\s*\n?([\s\S]*?)```/g;
  for (let m = fence.exec(trimmed); m; m = fence.exec(trimmed)) {
    try {
      return JSON.parse(m[1].trim());
    } catch {
      /* next */
    }
  }
  for (let start = 0; start < trimmed.length; start++) {
    const ch = trimmed[start];
    if (ch !== "{" && ch !== "[") continue;
    const end = findBalancedEnd(trimmed, start);
    if (end === -1) continue;
    try {
      return JSON.parse(trimmed.slice(start, end + 1));
    } catch {
      /* keep scanning */
    }
  }
  throw new Error("Keine JSON-Antwort gefunden");
}

function findBalancedEnd(s: string, start: number): number {
  const stack: string[] = [];
  let inString = false;
  let escaped = false;
  for (let i = start; i < s.length; i++) {
    const c = s[i];
    if (inString) {
      if (escaped) escaped = false;
      else if (c === "\\") escaped = true;
      else if (c === '"') inString = false;
      continue;
    }
    if (c === '"') inString = true;
    else if (c === "{") stack.push("}");
    else if (c === "[") stack.push("]");
    else if (c === "}" || c === "]") {
      if (stack.pop() !== c) return -1;
      if (stack.length === 0) return i;
    }
  }
  return -1;
}

export type ParsedCliResult =
  | { ok: true; data: unknown; model: string | null; costUsd?: number }
  | { ok: false; error: string };

/** Parses `claude -p --output-format json` stdout. */
export function parseClaudeOutput(stdout: string): ParsedCliResult {
  let envelope: Record<string, unknown> | null = null;
  try {
    const parsed = extractJson(stdout);
    if (isObject(parsed)) envelope = parsed;
  } catch {
    /* handled below */
  }
  if (!envelope) {
    // stream may contain several JSON lines; take the last "result" object
    for (const line of stdout.split(/\r?\n/).reverse()) {
      try {
        const v = JSON.parse(line);
        if (isObject(v) && v.type === "result") {
          envelope = v;
          break;
        }
      } catch {
        /* ignore */
      }
    }
  }
  if (!envelope) return { ok: false, error: "Claude Code lieferte keine auswertbare Antwort." };

  const model = modelFromUsage(envelope.modelUsage);
  const costUsd = typeof envelope.total_cost_usd === "number" ? envelope.total_cost_usd : undefined;
  if (envelope.is_error === true || (typeof envelope.subtype === "string" && envelope.subtype.startsWith("error"))) {
    const msg = typeof envelope.result === "string" && envelope.result.trim() ? envelope.result.trim() : String(envelope.subtype ?? "Fehler");
    return { ok: false, error: `Claude Code: ${msg}` };
  }
  if (envelope.structured_output !== undefined && envelope.structured_output !== null) {
    return { ok: true, data: envelope.structured_output, model, costUsd };
  }
  if (typeof envelope.result === "string") {
    try {
      return { ok: true, data: extractJson(envelope.result), model, costUsd };
    } catch {
      return { ok: false, error: "Claude Code lieferte kein gültiges JSON." };
    }
  }
  return { ok: false, error: "Claude Code lieferte kein Ergebnis." };
}

function modelFromUsage(usage: unknown): string | null {
  if (!isObject(usage)) return null;
  let best: string | null = null;
  let bestTokens = -1;
  for (const [name, v] of Object.entries(usage)) {
    const tokens = isObject(v) && typeof v.outputTokens === "number" ? v.outputTokens : 0;
    if (tokens > bestTokens) {
      best = name;
      bestTokens = tokens;
    }
  }
  return best;
}

/** Finds "model: xyz" in codex exec's header output. */
export function codexModelFromOutput(text: string): string | null {
  const m = /^\s*model:\s*([^\s]+)\s*$/im.exec(text);
  return m ? m[1] : null;
}

/** Last meaningful lines of stderr for error messages (no huge dumps). */
export function tailText(text: string, maxLines = 6, maxChars = 600): string {
  const lines = text
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l, i, all) => l && all.indexOf(l) === i)
    .filter((l) => !/^ERROR: Reconnecting\.\.\./.test(l));
  const out = lines.slice(-maxLines).join("\n");
  return out.length > maxChars ? out.slice(out.length - maxChars) : out;
}

/* ------------------------------------------------------------------ */
/* Paths                                                               */
/* ------------------------------------------------------------------ */

/** Relative path inside the data folder: no absolute paths, drive letters, "..", or reserved characters. */
export function isSafeRelativePath(p: string): boolean {
  if (typeof p !== "string" || !p || p.length > 400) return false;
  if (/^[\\/]/.test(p) || /^[a-zA-Z]:/.test(p)) return false;
  // eslint-disable-next-line no-control-regex
  if (/[<>:"|?*\u0000-\u001f]/.test(p)) return false;
  const parts = p.split(/[\\/]/);
  for (const part of parts) {
    if (!part || part === "." || part === "..") return false;
    if (/[. ]$/.test(part)) return false; // Windows strips trailing dots/spaces
    if (/^(con|prn|aux|nul|com\d|lpt\d)(\..*)?$/i.test(part)) return false;
  }
  return true;
}

/** Local calendar date as YYYY-MM-DD. */
export function localDateStamp(d: Date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Given backup file names, returns those to delete so that `keep` newest daily backups remain. */
export function backupsToDelete(names: string[], keep = 14): string[] {
  const backups = names.filter((n) => /^mindpalace-\d{4}-\d{2}-\d{2}\.json$/.test(n)).sort();
  return backups.slice(0, Math.max(0, backups.length - keep));
}

/* ------------------------------------------------------------------ */
/* Windows command lines                                               */
/* ------------------------------------------------------------------ */

const CMD_META = /([()\][%!^"`<>&|;, *?])/g;

/** Escapes one argument for `cmd.exe /d /s /c "..."` (same approach as cross-spawn). */
export function cmdEscapeArg(arg: string, doubleEscape: boolean): string {
  let a = `${arg}`;
  a = a.replace(/(\\*)"/g, '$1$1\\"');
  a = a.replace(/(\\*)$/, "$1$1");
  a = `"${a}"`;
  a = a.replace(CMD_META, "^$1");
  if (doubleEscape) a = a.replace(CMD_META, "^$1");
  return a;
}

/** For npm-style .cmd shims: finds the target ("%dp0%\...\cli.js" or ".exe"), relative to the shim folder. */
export function parseCmdShimTarget(content: string): string | null {
  const m = /"%~?dp0%?\\?([^"%]+\.(?:exe|js|cjs|mjs))"/i.exec(content);
  return m ? m[1] : null;
}

/* ------------------------------------------------------------------ */
/* Auth / usage                                                        */
/* ------------------------------------------------------------------ */

export function decodeJwtPayload(token: string | undefined | null): Record<string, unknown> | null {
  if (!token || typeof token !== "string") return null;
  const parts = token.split(".");
  if (parts.length < 2) return null;
  try {
    const b64 = parts[1].replace(/-/g, "+").replace(/_/g, "/");
    const json = Buffer.from(b64 + "=".repeat((4 - (b64.length % 4)) % 4), "base64").toString("utf8");
    const v = JSON.parse(json);
    return isObject(v) ? v : null;
  } catch {
    return null;
  }
}

function titleCase(s: string): string {
  return s
    .split(/[_\s-]+/)
    .filter(Boolean)
    .map((w) => w[0].toUpperCase() + w.slice(1).toLowerCase())
    .join(" ");
}

export function claudePlanLabel(subscriptionType: unknown): string | undefined {
  if (typeof subscriptionType !== "string" || !subscriptionType.trim()) return undefined;
  return `Claude ${titleCase(subscriptionType)}`;
}

export function codexPlanLabel(planType: unknown): string | undefined {
  if (typeof planType !== "string" || !planType.trim()) return undefined;
  return `ChatGPT ${titleCase(planType)}`;
}

function clampPercent(n: unknown): number {
  const v = typeof n === "number" && Number.isFinite(n) ? n : 0;
  return Math.max(0, Math.min(100, Math.round(v * 10) / 10));
}

function toIso(v: unknown): string | null {
  if (typeof v === "number" && Number.isFinite(v)) {
    const ms = v < 1e12 ? v * 1000 : v;
    return new Date(ms).toISOString();
  }
  if (typeof v === "string" && v.trim()) {
    const t = Date.parse(v);
    return Number.isNaN(t) ? null : new Date(t).toISOString();
  }
  return null;
}

/** Maps https://api.anthropic.com/api/oauth/usage to usage windows. */
export function mapClaudeUsage(json: unknown): UsageWindow[] {
  if (!isObject(json)) return [];
  const windows: UsageWindow[] = [];
  const add = (label: string, w: unknown, minutes?: number) => {
    if (!isObject(w) || typeof w.utilization !== "number") return;
    windows.push({ label, usedPercent: clampPercent(w.utilization), resetsAt: toIso(w.resets_at), ...(minutes ? { windowMinutes: minutes } : {}) });
  };
  add("Session (5 Std.)", json.five_hour, 300);
  add("Woche", json.seven_day, 10080);
  const scoped = new Set<string>();
  if (Array.isArray(json.limits)) {
    for (const l of json.limits) {
      if (!isObject(l) || l.kind !== "weekly_scoped" || typeof l.percent !== "number") continue;
      const scope = isObject(l.scope) ? l.scope : null;
      const model = scope && isObject(scope.model) && typeof scope.model.display_name === "string" ? scope.model.display_name : null;
      if (!model) continue;
      scoped.add(model.toLowerCase());
      windows.push({ label: `Woche · ${model}`, usedPercent: clampPercent(l.percent), resetsAt: toIso(l.resets_at), windowMinutes: 10080 });
    }
  }
  for (const [key, name] of [
    ["seven_day_opus", "Opus"],
    ["seven_day_sonnet", "Sonnet"],
  ] as const) {
    if (!scoped.has(name.toLowerCase())) add(`Woche · ${name}`, json[key], 10080);
  }
  return windows;
}

export function codexWindowLabel(seconds: number | undefined): string {
  if (!seconds || !Number.isFinite(seconds)) return "Limit";
  if (seconds <= 5 * 3600) return "Session (5 Std.)";
  if (Math.abs(seconds - 7 * 86400) <= 12 * 3600) return "Woche";
  return `${Math.round(seconds / 3600)} Std.`;
}

/** Maps https://chatgpt.com/backend-api/wham/usage to usage windows + plan type. */
export function mapCodexUsage(json: unknown): { windows: UsageWindow[]; planType: string | null } {
  if (!isObject(json)) return { windows: [], planType: null };
  const rl = isObject(json.rate_limit) ? json.rate_limit : null;
  const windows: UsageWindow[] = [];
  for (const w of [rl?.primary_window, rl?.secondary_window]) {
    if (!isObject(w) || typeof w.used_percent !== "number") continue;
    const secs = typeof w.limit_window_seconds === "number" ? w.limit_window_seconds : undefined;
    windows.push({
      label: codexWindowLabel(secs),
      usedPercent: clampPercent(w.used_percent),
      resetsAt: toIso(w.reset_at),
      ...(secs ? { windowMinutes: Math.round(secs / 60) } : {}),
    });
  }
  return { windows, planType: typeof json.plan_type === "string" ? json.plan_type : null };
}

/* ------------------------------------------------------------------ */
/* Release notes                                                       */
/* ------------------------------------------------------------------ */

export function htmlToText(html: string): string {
  return html
    .replace(/<\s*br\s*\/?>/gi, "\n")
    .replace(/<\s*li[^>]*>/gi, "• ")
    .replace(/<\/\s*(p|div|li|h[1-6]|ul|ol|pre)\s*>/gi, "\n")
    .replace(/<[^>]+>/g, "")
    .replace(/&nbsp;/g, " ")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;|&apos;/g, "'")
    .replace(/&amp;/g, "&")
    .replace(/[ \t]+\n/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

export function releaseNotesToText(notes: unknown): string | null {
  if (!notes) return null;
  if (typeof notes === "string") return htmlToText(notes) || null;
  if (Array.isArray(notes)) {
    const parts = notes
      .map((n) => {
        if (!isObject(n)) return "";
        const body = typeof n.note === "string" ? htmlToText(n.note) : "";
        return body ? (typeof n.version === "string" ? `${n.version}\n${body}` : body) : "";
      })
      .filter(Boolean);
    return parts.length ? parts.join("\n\n") : null;
  }
  return null;
}

export const PROVIDER_LABELS: Record<ProviderId, string> = { claude: "Claude Code", codex: "Codex", local: "Lokales Modell" };

/** Label for messages: the local provider's display name, otherwise the fixed CLI label. */
export function providerLabel(settings: Settings, id: ProviderId): string {
  return id === "local" ? settings.providers.local.displayName || PROVIDER_LABELS.local : PROVIDER_LABELS[id];
}

/* ------------------------------------------------------------------ */
/* Fallback provider                                                   */
/* ------------------------------------------------------------------ */

/**
 * The fallback runs with the model chosen for it (settings.fallbackModel) or its own configured models:
 * model, effort and mode choices of the request belong to the standard provider.
 */
export function fallbackRequest(req: AiRequest, provider: ProviderId, model = ""): AiRequest {
  const { model: _m, effort: _e, fastMode: _f, contextWindow: _c, thinking: _t, ...rest } = req;
  return { ...rest, provider, ...(model ? { model } : {}) };
}

/** Which provider to try when `provider` failed; null = none. Only the standard provider falls back. */
export function fallbackFor(settings: Settings, provider: ProviderId): ProviderId | null {
  const fb = settings.fallbackProvider;
  if (!fb || fb === provider || provider !== settings.activeProvider) return null;
  return settings.providers[fb]?.enabled ? fb : null;
}
