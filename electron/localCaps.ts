// What the local model server tells about each model, measured instead of hard-coded (port of Talos
// src/model_capabilities.py probe_efforts and src/model_icons.py):
// - reasoning-effort levels: which `reasoning_effort` values change the rendered prompt (vLLM /tokenize),
// - the brand icon: model name / vLLM root first (src/shared/modelIcons.ts), else the Hugging Face organisation
//   behind it and, without an icon for that, its profile picture.
// No Electron imports, so tests can run it with a fake CoreContext.
import { mkdirSync, readFileSync, writeFileSync, existsSync, readdirSync } from "node:fs";
import path from "node:path";
import type { LocalModelCaps, LocalProviderSettings } from "../src/shared/api";
import { localIconKey, orgKeys, pickIconKey } from "../src/shared/modelIcons";
import type { CoreContext } from "./context";
import { normalizeBaseUrl } from "./localModel";

/** Names effort levels go by, faster → more thorough. Which ones a model honours is measured. */
export const EFFORT_VOCABULARY = ["minimal", "low", "medium", "high", "xhigh", "max"] as const;
/** A value no template knows: a validating template rejects it, a lenient one renders it like its default. */
export const EFFORT_SENTINEL = "talos-probe-no-such-level";

const CONCLUSIVE_TTL = 3600_000;
const RETRY_TTL = 60_000;
const HF_MISS_TTL = 86_400_000;
const HF = "https://huggingface.co";
const MAX_IMAGE_BYTES = 256 * 1024;

export interface EffortProbe {
  efforts: string[];
  default: string | null;
  conclusive: boolean;
}

export interface LocalCapsConfig {
  /** <userData>/model-caps: HF org cache, avatars, measured efforts. */
  cacheDir: string;
  /** Keys of the shipped brand icons (dist/model-icons/index.json). */
  availableKeys: ReadonlySet<string>;
}

let config: LocalCapsConfig | null = null;
export function configureLocalCaps(c: LocalCapsConfig): void {
  config = c;
  effortCache = null;
  orgCache = null;
}

/* ------------------------------------------------------------------ */
/* Small helpers                                                       */
/* ------------------------------------------------------------------ */

/** "http://h:8000/v1" → "http://h:8000"; vLLM serves /tokenize there. */
export function apiRoot(base: string): string {
  return base.replace(/\/+$/, "").replace(/\/v1$/, "");
}

function authHeaders(p: LocalProviderSettings): Record<string, string> {
  const h: Record<string, string> = { "Content-Type": "application/json", Accept: "application/json" };
  if (p.apiKey) h.Authorization = `Bearer ${p.apiKey}`;
  return h;
}

function readJson<T>(file: string, fallback: T): T {
  try {
    return JSON.parse(readFileSync(file, "utf8")) as T;
  } catch {
    return fallback;
  }
}

function writeJson(file: string, value: unknown): void {
  try {
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, JSON.stringify(value, null, 1));
  } catch {
    /* cache only */
  }
}

/* ------------------------------------------------------------------ */
/* Served models                                                       */
/* ------------------------------------------------------------------ */

export interface ServedModel {
  id: string;
  root: string | null;
  ownedBy: string | null;
}

export async function servedModels(ctx: CoreContext, p: LocalProviderSettings, timeoutMs = 5_000): Promise<ServedModel[]> {
  const base = normalizeBaseUrl(p.baseUrl);
  if (!base) return [];
  const res = await ctx.fetch(`${base}/models`, { headers: authHeaders(p), signal: AbortSignal.timeout(timeoutMs) });
  if (!res.ok) return [];
  const body = (await res.json().catch(() => null)) as { data?: unknown; models?: unknown } | null;
  const list = Array.isArray(body?.data) ? body.data : Array.isArray(body?.models) ? body.models : [];
  const out: ServedModel[] = [];
  for (const m of list as unknown[]) {
    const o = (typeof m === "string" ? { id: m } : m) as { id?: unknown; name?: unknown; root?: unknown; owned_by?: unknown };
    const id = typeof o?.id === "string" ? o.id : typeof o?.name === "string" ? o.name : "";
    if (!id.trim() || out.some((x) => x.id === id)) continue;
    out.push({ id, root: typeof o.root === "string" && o.root ? o.root : null, ownedBy: typeof o.owned_by === "string" ? o.owned_by : null });
  }
  return out;
}

/* ------------------------------------------------------------------ */
/* Effort probe                                                        */
/* ------------------------------------------------------------------ */

type Rendered = ["ok", string] | ["rejected", null] | ["error", null];

async function render(
  ctx: CoreContext,
  p: LocalProviderSettings,
  base: string,
  model: string,
  kwargs: Record<string, unknown>,
  useTokenize: boolean,
  timeoutMs: number,
): Promise<Rendered> {
  const messages = [{ role: "user", content: "hi" }];
  const url = useTokenize ? `${apiRoot(base)}/tokenize` : `${base}/chat/completions`;
  const payload = useTokenize
    ? { model, messages, add_generation_prompt: true, chat_template_kwargs: kwargs }
    : { model, messages, max_tokens: 1, chat_template_kwargs: kwargs };
  let res: Response;
  try {
    res = await ctx.fetch(url, { method: "POST", headers: authHeaders(p), body: JSON.stringify(payload), signal: AbortSignal.timeout(timeoutMs) });
  } catch {
    return ["error", null];
  }
  if (res.status === 400 || res.status === 422) return ["rejected", null];
  if (!res.ok) return ["error", null];
  const body = (await res.json().catch(() => null)) as { tokens?: unknown; usage?: { prompt_tokens?: unknown } } | null;
  if (useTokenize) return Array.isArray(body?.tokens) ? ["ok", JSON.stringify(body.tokens)] : ["error", null];
  const n = body?.usage?.prompt_tokens;
  return typeof n === "number" ? ["ok", String(n)] : ["error", null];
}

/**
 * Which `reasoning_effort` values change the rendered prompt (Talos probe_efforts).
 * The template rejects the sentinel → every accepted level is real; it renders the sentinel → a level is real
 * when it renders differently. The level rendering exactly like "no value" is the default. Fewer than two
 * levels → none (no effort column).
 */
export async function probeEfforts(
  ctx: CoreContext,
  p: LocalProviderSettings,
  model: string,
  opts: { useTokenize?: boolean; timeoutMs?: number } = {},
): Promise<EffortProbe> {
  const base = normalizeBaseUrl(p.baseUrl);
  const empty: EffortProbe = { efforts: [], default: null, conclusive: false };
  if (!base) return empty;
  const useTokenize = opts.useTokenize ?? true;
  const timeoutMs = opts.timeoutMs ?? 15_000;
  const r = (kwargs: Record<string, unknown>) => render(ctx, p, base, model, kwargs, useTokenize, timeoutMs);

  const [baseState, baseline] = await r({});
  if (baseState !== "ok") {
    // /tokenize can be missing (not vLLM, or behind a proxy): try the completion path once.
    return useTokenize ? probeEfforts(ctx, p, model, { ...opts, useTokenize: false }) : empty;
  }
  const [sentinelState, sentinel] = await r({ reasoning_effort: EFFORT_SENTINEL });
  if (sentinelState === "error") return empty;
  const rendered = new Map<string, Rendered>();
  for (const level of EFFORT_VOCABULARY) rendered.set(level, await r({ reasoning_effort: level }));
  const conclusive = [...rendered.values()].every(([s]) => s !== "error");

  let valid = EFFORT_VOCABULARY.filter((lv) => {
    const [state, value] = rendered.get(lv)!;
    return state === "ok" && (sentinelState === "rejected" || value !== sentinel);
  }) as string[];
  if (useTokenize) {
    // Two names with the same token ids are one level; keep the later name.
    const lastName = new Map<string, string>();
    for (const lv of valid) lastName.set(rendered.get(lv)![1]!, lv);
    valid = valid.filter((lv) => lastName.get(rendered.get(lv)![1]!) === lv);
  }
  let def = valid.find((lv) => rendered.get(lv)![1] === baseline) ?? null;
  if (valid.length < 2) {
    valid = [];
    def = null;
  }
  return { efforts: valid, default: def, conclusive };
}

/* Measured efforts per (server, model), kept in memory and on disk. */

interface EffortEntry extends EffortProbe {
  at: number;
}
let effortCache: Map<string, EffortEntry> | null = null;
const pendingProbes = new Map<string, Promise<EffortProbe>>();

function effortFile(): string | null {
  return config ? path.join(config.cacheDir, "efforts.json") : null;
}

function efforts(): Map<string, EffortEntry> {
  if (!effortCache) {
    const file = effortFile();
    effortCache = new Map(file ? Object.entries(readJson<Record<string, EffortEntry>>(file, {})) : []);
  }
  return effortCache;
}

const effortKey = (base: string, model: string) => `${base}|${model}`;

function fresh(e: EffortEntry | undefined): e is EffortEntry {
  return !!e && Date.now() - e.at < (e.conclusive ? CONCLUSIVE_TTL : RETRY_TTL);
}

/** Measures (or returns the cached measurement of) one model's effort levels. Concurrent calls share one probe. */
export function measuredEfforts(ctx: CoreContext, p: LocalProviderSettings, model: string, refresh = false, useTokenize?: boolean): Promise<EffortProbe> {
  const base = normalizeBaseUrl(p.baseUrl);
  const key = effortKey(base, model);
  const hit = efforts().get(key);
  if (!refresh && fresh(hit)) return Promise.resolve(hit);
  const running = pendingProbes.get(key);
  if (running) return running;
  const job = probeEfforts(ctx, p, model, useTokenize === undefined ? {} : { useTokenize })
    .then((res) => {
      efforts().set(key, { ...res, at: Date.now() });
      const file = effortFile();
      if (file) writeJson(file, Object.fromEntries([...efforts()].filter(([, v]) => v.conclusive)));
      console.log(`[local-caps] efforts ${model} @ ${base} → ${res.efforts.join(",") || "none"} (default ${res.default})`);
      return res;
    })
    .finally(() => pendingProbes.delete(key));
  pendingProbes.set(key, job);
  return job;
}

/**
 * Levels for the request path without waiting on the server: the last measurement (even a stale one),
 * and a background measurement when there is none or it is old.
 */
export function knownEfforts(ctx: CoreContext, p: LocalProviderSettings, model: string): EffortProbe | null {
  const base = normalizeBaseUrl(p.baseUrl);
  if (!base || !model) return null;
  const hit = efforts().get(effortKey(base, model));
  if (!fresh(hit)) void measuredEfforts(ctx, p, model).catch(() => undefined);
  return hit ?? null;
}

/** The chat_template_kwargs a request carries for `level`: only a level measured for this model. */
export function effortKwargs(probe: EffortProbe | null, level: string): Record<string, unknown> | null {
  if (!probe || !level || !probe.efforts.includes(level)) return null;
  return { reasoning_effort: level };
}

/* ------------------------------------------------------------------ */
/* Hugging Face organisation and avatar                                */
/* ------------------------------------------------------------------ */

const ORG_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,95}$/;
let orgCache: Record<string, { org: string | null; checked: number }> | null = null;

function orgFile(): string | null {
  return config ? path.join(config.cacheDir, "hf-orgs.json") : null;
}

function orgs(): Record<string, { org: string | null; checked: number }> {
  if (!orgCache) {
    const file = orgFile();
    orgCache = file ? readJson(file, {}) : {};
  }
  return orgCache!;
}

async function hfJson(ctx: CoreContext, pathAndQuery: string): Promise<unknown> {
  const res = await ctx.fetch(HF + pathAndQuery, { headers: { Accept: "application/json" }, signal: AbortSignal.timeout(8_000) });
  return res.ok ? res.json() : null;
}

async function baseModelOrg(ctx: CoreContext, repo: string): Promise<string | null> {
  try {
    const info = (await hfJson(ctx, `/api/models/${repo.split("/").map(encodeURIComponent).join("/")}`)) as {
      cardData?: { base_model?: unknown };
      author?: unknown;
    } | null;
    let b = info?.cardData?.base_model;
    if (Array.isArray(b)) b = b[0];
    if (typeof b === "string" && b.includes("/")) return b.split("/")[0];
    return typeof info?.author === "string" ? info.author : null;
  } catch {
    return null;
  }
}

/** The Hugging Face organisation for a model name or path: "Qwen/Qwen4" directly, otherwise one search (cached). */
export async function lookupHfOrg(ctx: CoreContext, name: string): Promise<string | null> {
  const clean = (name ?? "").trim().replace(/\/+$/, "");
  const parts = clean.split("/");
  if (parts.length === 2 && !clean.startsWith("/") && parts.every((x) => ORG_RE.test(x))) return parts[0];
  const term = parts[parts.length - 1];
  if (!term) return null;
  const cache = orgs();
  const hit = cache[term.toLowerCase()];
  if (hit && (hit.org || Date.now() - hit.checked < HF_MISS_TTL)) return hit.org;
  let org: string | null = null;
  try {
    const results = (await hfJson(ctx, `/api/models?search=${encodeURIComponent(term)}&sort=downloads&direction=-1&limit=1`)) as unknown[] | null;
    const first = Array.isArray(results) ? (results[0] as { id?: unknown; modelId?: unknown } | undefined) : undefined;
    const repo = typeof first?.id === "string" ? first.id : typeof first?.modelId === "string" ? first.modelId : null;
    if (repo && repo.includes("/")) org = (await baseModelOrg(ctx, repo)) ?? repo.split("/")[0];
  } catch {
    /* offline: retried after a day */
  }
  cache[term.toLowerCase()] = { org, checked: Date.now() };
  const file = orgFile();
  if (file) writeJson(file, cache);
  return org;
}

const IMAGE_EXT: Record<string, string> = { "image/png": "png", "image/jpeg": "jpg", "image/webp": "webp", "image/svg+xml": "svg" };
const EXT_TYPE = Object.fromEntries(Object.entries(IMAGE_EXT).map(([t, e]) => [e, t]));

/** The organisation's Hugging Face profile picture as a data URL, downloaded once. */
export async function hfAvatar(ctx: CoreContext, org: string): Promise<string | null> {
  if (!ORG_RE.test(org) || !config) return null;
  const dir = path.join(config.cacheDir, "avatars");
  const existing = existsSync(dir) ? readdirSync(dir).find((f) => f.startsWith(`${org}.`)) : undefined;
  if (existing) {
    const type = EXT_TYPE[existing.slice(org.length + 1)];
    if (type) return `data:${type};base64,${readFileSync(path.join(dir, existing)).toString("base64")}`;
  }
  for (const kind of ["organizations", "users"]) {
    try {
      const info = (await hfJson(ctx, `/api/${kind}/${encodeURIComponent(org)}/avatar`)) as { avatarUrl?: unknown } | null;
      const url = typeof info?.avatarUrl === "string" ? info.avatarUrl : "";
      let host = "";
      try {
        host = new URL(url).hostname.toLowerCase();
      } catch {
        continue;
      }
      if (!url.startsWith("https://") || !host.endsWith("huggingface.co")) continue;
      const img = await ctx.fetch(url, { signal: AbortSignal.timeout(8_000) });
      const type = (img.headers.get("content-type") ?? "").split(";")[0].trim();
      const ext = IMAGE_EXT[type];
      if (!img.ok || !ext) continue;
      const bytes = Buffer.from(await img.arrayBuffer());
      if (!bytes.length || bytes.length > MAX_IMAGE_BYTES) continue;
      if (ext === "svg" && /<script|javascript:|\son[a-z]+\s*=/i.test(bytes.toString("utf8"))) continue;
      mkdirSync(dir, { recursive: true });
      writeFileSync(path.join(dir, `${org}.${ext}`), bytes);
      return `data:${type};base64,${bytes.toString("base64")}`;
    } catch {
      /* next kind */
    }
  }
  return null;
}

/* ------------------------------------------------------------------ */
/* Everything per model                                                */
/* ------------------------------------------------------------------ */

async function iconInfo(ctx: CoreContext, m: ServedModel): Promise<{ org: string | null; avatarDataUrl: string | null }> {
  const available = config?.availableKeys ?? new Set<string>();
  if (localIconKey(available, { model: m.id, root: m.root })) return { org: null, avatarDataUrl: null };
  for (const name of [m.root, m.id].filter((x): x is string => !!x)) {
    const org = await lookupHfOrg(ctx, name);
    if (!org) continue;
    if (orgKeys(org).some((k) => available.has(k))) return { org, avatarDataUrl: null };
    const avatar = await hfAvatar(ctx, org);
    if (avatar) return { org, avatarDataUrl: avatar };
  }
  return { org: null, avatarDataUrl: null };
}

/** Icon and effort levels of every model the server lists. */
export async function localModelCaps(ctx: CoreContext, refresh = false): Promise<LocalModelCaps[]> {
  const p = ctx.getSettings().providers.local;
  if (!normalizeBaseUrl(p.baseUrl)) return [];
  let models: ServedModel[];
  try {
    models = await servedModels(ctx, p);
  } catch {
    return [];
  }
  if (p.model && !models.some((m) => m.id === p.model)) models.unshift({ id: p.model, root: null, ownedBy: null });
  const vllm = models.some((m) => (m.ownedBy ?? "").toLowerCase() === "vllm");
  return Promise.all(
    models.map(async (m) => {
      const [icon, eff] = await Promise.all([
        iconInfo(ctx, m).catch(() => ({ org: null, avatarDataUrl: null })),
        measuredEfforts(ctx, p, m.id, refresh, vllm ? true : undefined).catch(() => ({ efforts: [], default: null, conclusive: false })),
      ]);
      const iconKey = pickIconKey(config?.availableKeys ?? new Set(), { model: m.id, root: m.root, org: icon.org, baseUrl: p.baseUrl });
      return { id: m.id, root: m.root, org: icon.org, iconKey, avatarDataUrl: iconKey ? null : icon.avatarDataUrl, efforts: eff.efforts, effortDefault: eff.default };
    }),
  );
}
