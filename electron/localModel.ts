// "Lokales Modell": an OpenAI-compatible server (the team's vLLM "Talos", Ollama, LM Studio …).
// No Electron imports, so tests can load it with a fake CoreContext and a local HTTP server.
import type { AiRequest, AiResult, LocalProviderSettings, ProviderStatus } from "../src/shared/api";
import type { CoreContext } from "./context";
import { extractJson, pickModel, providerLabel } from "./helpers";
import { effortKwargs, knownEfforts } from "./localCaps";

export const LOCAL_AI_TIMEOUT_MS = 120_000;
export const LOCAL_STATUS_TIMEOUT_MS = 5_000;

/** Trims, adds http:// when the scheme is missing and "/v1" when the URL has no path. "" when unusable. */
export function normalizeBaseUrl(raw: string): string {
  let s = (raw ?? "").trim();
  if (!s) return "";
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) s = `http://${s}`;
  let u: URL;
  try {
    u = new URL(s);
  } catch {
    return "";
  }
  if (u.protocol !== "http:" && u.protocol !== "https:") return "";
  let p = u.pathname.replace(/\/+$/, "");
  if (!p) p = "/v1";
  return `${u.origin}${p}`;
}

function headers(p: LocalProviderSettings, json: boolean): Record<string, string> {
  const h: Record<string, string> = { Accept: "application/json" };
  if (json) h["Content-Type"] = "application/json";
  if (p.apiKey) h.Authorization = `Bearer ${p.apiKey}`;
  return h;
}

function isTimeout(e: unknown): boolean {
  const name = (e as Error)?.name;
  return name === "TimeoutError" || name === "AbortError";
}

function causeText(e: unknown): string {
  const err = e as Error & { cause?: { code?: string; message?: string } };
  return err?.cause?.code || err?.cause?.message || err?.message || String(e);
}

/** Model ids from GET {baseUrl}/models. Throws with a German message on failure. */
export async function fetchLocalModels(ctx: CoreContext, p: LocalProviderSettings, timeoutMs = LOCAL_STATUS_TIMEOUT_MS): Promise<string[]> {
  const base = normalizeBaseUrl(p.baseUrl);
  if (!base) throw new Error("Keine Server-URL eingestellt.");
  let res: Response;
  try {
    res = await ctx.fetch(`${base}/models`, { headers: headers(p, false), signal: AbortSignal.timeout(timeoutMs) });
  } catch (e) {
    if (isTimeout(e)) throw new Error(`Keine Antwort von ${base} innerhalb von ${Math.round(timeoutMs / 1000)} Sekunden.`);
    throw new Error(`${base} ist nicht erreichbar (${causeText(e)}).`);
  }
  if (res.status === 401 || res.status === 403) throw new Error(`API-Schlüssel abgelehnt (HTTP ${res.status}).`);
  if (!res.ok) throw new Error(`${base}/models antwortet mit HTTP ${res.status}.`);
  let body: unknown;
  try {
    body = await res.json();
  } catch {
    throw new Error(`${base}/models liefert kein JSON – ist das ein OpenAI-kompatibler Server?`);
  }
  const list = Array.isArray((body as { data?: unknown })?.data)
    ? ((body as { data: unknown[] }).data)
    : Array.isArray((body as { models?: unknown })?.models)
      ? ((body as { models: unknown[] }).models)
      : null;
  if (!list) throw new Error(`${base}/models liefert keine Modellliste.`);
  const ids = list
    .map((m) => (typeof m === "string" ? m : typeof (m as { id?: unknown })?.id === "string" ? (m as { id: string }).id : (m as { name?: unknown })?.name))
    .filter((id): id is string => typeof id === "string" && !!id.trim());
  return [...new Set(ids)];
}

export async function localStatus(ctx: CoreContext): Promise<ProviderStatus> {
  const settings = ctx.getSettings();
  const p = settings.providers.local;
  const base = normalizeBaseUrl(p.baseUrl);
  const status: ProviderStatus = {
    id: "local",
    label: providerLabel(settings, "local"),
    enabled: p.enabled,
    installed: false,
    binaryPath: base || null,
    source: null,
    version: null,
    latestVersion: null,
    updateAvailable: false,
    auth: { status: "unknown" },
    checkedAt: Date.now(),
  };
  if (!base) return { ...status, message: p.baseUrl.trim() ? "Ungültige Server-URL." : "Keine Server-URL eingestellt." };
  try {
    const models = await fetchLocalModels(ctx, p);
    const n = models.length;
    let message: string | undefined;
    if (n === 0) message = "Der Server meldet keine Modelle.";
    else if (p.model && !models.includes(p.model)) message = `Das eingestellte Modell „${p.model}“ ist auf dem Server nicht verfügbar.`;
    return { ...status, installed: true, version: `${n} ${n === 1 ? "Modell" : "Modelle"}`, ...(message ? { message } : {}) };
  } catch (e) {
    return { ...status, message: (e as Error).message };
  }
}

/* ------------------------------------------------------------------ */
/* Chat completions with structured output                             */
/* ------------------------------------------------------------------ */

export const LOCAL_SYSTEM_RULES =
  "Du bist ein Assistent in der Notiz-App Mindpalace. Antworte ausschließlich mit einem einzigen JSON-Objekt, " +
  "das exakt dem vorgegebenen JSON-Schema entspricht. Kein Text davor oder danach, keine Markdown-Codeblöcke.";

export type ResponseFormatMode = "json_schema" | "json_object" | "none";

/** Request body for one attempt. json_schema asks for strict structured output; the fallbacks put the schema into the prompt. */
export function buildChatBody(
  model: string,
  req: Pick<AiRequest, "prompt" | "schema" | "task">,
  mode: ResponseFormatMode,
  templateKwargs?: Record<string, unknown> | null,
): Record<string, unknown> {
  const schemaText = JSON.stringify(req.schema);
  const system = mode === "json_schema" ? LOCAL_SYSTEM_RULES : `${LOCAL_SYSTEM_RULES}\n\nJSON-Schema:\n${schemaText}`;
  const body: Record<string, unknown> = {
    model,
    messages: [
      { role: "system", content: system },
      { role: "user", content: req.prompt },
    ],
    temperature: 0.2,
    stream: false,
  };
  // e.g. { reasoning_effort: "high" }: only levels measured for this model (localCaps.ts).
  if (templateKwargs && Object.keys(templateKwargs).length) body.chat_template_kwargs = templateKwargs;
  if (mode === "json_schema") {
    body.response_format = { type: "json_schema", json_schema: { name: `mindpalace_${req.task || "answer"}`, schema: req.schema, strict: true } };
  } else if (mode === "json_object") {
    body.response_format = { type: "json_object" };
  }
  return body;
}

/** Drops reasoning blocks (<think>…</think>) some local models put before the answer. */
export function stripReasoning(text: string): string {
  return text.replace(/<think>[\s\S]*?<\/think>/gi, "").replace(/^[\s\S]*?<\/think>/i, "").trim();
}

/** The assistant text of a chat completion response (string or content-part array). */
export function completionText(body: unknown): string | null {
  const choice = (body as { choices?: { message?: { content?: unknown } }[] })?.choices?.[0];
  const content = choice?.message?.content;
  if (typeof content === "string") return content;
  if (Array.isArray(content)) {
    const parts = content.map((c) => (typeof c === "string" ? c : typeof (c as { text?: unknown })?.text === "string" ? (c as { text: string }).text : "")).join("");
    return parts || null;
  }
  return null;
}

/** Parses the answer: plain JSON, fenced or the first balanced JSON object in surrounding text. */
export function parseLocalAnswer(text: string): unknown {
  return extractJson(stripReasoning(text));
}

function errorDetail(text: string): string {
  try {
    const j = JSON.parse(text) as { error?: { message?: string } | string; message?: string; detail?: unknown };
    const m = typeof j.error === "string" ? j.error : j.error?.message ?? j.message ?? (typeof j.detail === "string" ? j.detail : null);
    if (m) return String(m).slice(0, 400);
  } catch {
    /* not JSON */
  }
  return text.trim().slice(0, 400);
}

export interface LocalRunOptions {
  timeoutMs?: number;
  /** Aborts the whole run (all fallback attempts). */
  signal?: AbortSignal;
}

export async function runLocal(ctx: CoreContext, req: AiRequest, opts: LocalRunOptions = {}): Promise<AiResult> {
  const settings = ctx.getSettings();
  const p = settings.providers.local;
  const label = providerLabel(settings, "local");
  const fail = (error: string): AiResult => ({ ok: false, provider: "local", error });
  const base = normalizeBaseUrl(p.baseUrl);
  if (!base) return fail(`${label}: Keine gültige Server-URL eingestellt.`);
  const timeoutMs = opts.timeoutMs ?? LOCAL_AI_TIMEOUT_MS;
  const signal = opts.signal ? AbortSignal.any([opts.signal, AbortSignal.timeout(timeoutMs)]) : AbortSignal.timeout(timeoutMs);
  const started = Date.now();

  let model = typeof req.model === "string" && req.model ? req.model : p.model;
  if (!model) {
    try {
      model = (await fetchLocalModels(ctx, p))[0] ?? "";
    } catch (e) {
      return fail(`${label}: ${(e as Error).message}`);
    }
    if (!model) return fail(`${label}: Der Server meldet keine Modelle.`);
  }

  // Reasoning effort: the chat's choice, else the configured level, sent only when the model measurably has it.
  const level = (typeof req.effort === "string" && req.effort) || pickModel(req.task, p).effort;
  const kwargs = level ? effortKwargs(knownEfforts(ctx, p, model), level) : null;

  try {
    let lastError = "";
    for (const mode of ["json_schema", "json_object", "none"] as const) {
      const res = await ctx.fetch(`${base}/chat/completions`, {
        method: "POST",
        headers: headers(p, true),
        body: JSON.stringify(buildChatBody(model, req, mode, kwargs)),
        signal,
      });
      const text = await res.text();
      if (res.status === 400 || res.status === 422) {
        // The server does not support this response_format: try the next, simpler one.
        lastError = `HTTP ${res.status}: ${errorDetail(text)}`;
        continue;
      }
      if (res.status === 401 || res.status === 403) return fail(`${label}: API-Schlüssel abgelehnt (HTTP ${res.status}).`);
      if (res.status === 404) return fail(`${label}: ${base}/chat/completions nicht gefunden (HTTP 404) – stimmt die Server-URL bzw. das Modell „${model}“?`);
      if (!res.ok) return fail(`${label} ist fehlgeschlagen (HTTP ${res.status})${text.trim() ? `: ${errorDetail(text)}` : "."}`);
      let body: unknown;
      try {
        body = JSON.parse(text);
      } catch {
        return fail(`${label} lieferte keine gültige Antwort.`);
      }
      const content = completionText(body);
      if (!content || !content.trim()) return fail(`${label} lieferte eine leere Antwort.`);
      let data: unknown;
      try {
        data = parseLocalAnswer(content);
      } catch {
        return fail(`${label} lieferte kein gültiges JSON.`);
      }
      const usage = (body as { usage?: { prompt_tokens?: unknown; completion_tokens?: unknown } }).usage;
      const usedModel = typeof (body as { model?: unknown }).model === "string" ? (body as { model: string }).model : model;
      return {
        ok: true,
        provider: "local",
        data,
        model: usedModel,
        durationMs: Date.now() - started,
        ...(usage && typeof usage.prompt_tokens === "number" && typeof usage.completion_tokens === "number"
          ? { usage: { inputTokens: usage.prompt_tokens, outputTokens: usage.completion_tokens } }
          : {}),
      };
    }
    return fail(`${label} hat die Anfrage abgelehnt (${lastError}).`);
  } catch (e) {
    if (opts.signal?.aborted) return fail(`${label}: Abgebrochen.`);
    if (isTimeout(e)) return fail(`${label} hat nicht innerhalb von ${Math.round(timeoutMs / 1000)} Sekunden geantwortet.`);
    return fail(`${label}: ${base} ist nicht erreichbar (${causeText(e)}).`);
  }
}
