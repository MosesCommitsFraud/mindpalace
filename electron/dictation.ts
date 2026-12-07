// Dictation engines: an OpenAI-compatible transcription server (e.g. vLLM with Cohere Transcribe on a
// DGX Spark) or the built-in local engine (localStt.ts: Hex's models on transcribe.cpp, in-process).
// The renderer records and encodes WAV; this module only transcribes.
// No Electron imports: main.ts wires it to IPC, smoke scripts can load it directly.
import type { DictationResult, DictationSettings, DictationStatus, DictationTestResult, LocalModelInfo, Settings } from "../src/shared/api";
import { encodeWav, wavInfo, wavToPcm } from "../src/shared/wav";
import {
  buildMultipart,
  httpErrorText,
  networkErrorText,
  normalizeBaseUrl,
  parseModelList,
  parseTranscriptionResponse,
  transcriptionFields,
} from "./dictationCore";
import { DEFAULT_LOCAL_MODEL, findLocalModel, supportsLanguage } from "./localModels";
import type { LocalStt } from "./localStt";

export interface DictationContext {
  getSettings(): Settings;
  local: LocalStt;
  /** Windows: the Visual C++ runtime for the engine's DLLs is missing (vcRuntime.ts). */
  runtimeMissing?(): boolean;
}

const RUNTIME_MISSING = "Für die Spracherkennung fehlt die Microsoft Visual C++ Runtime. Unter Einstellungen › Diktieren installieren.";

const SERVER_TIMEOUT_MS = 120_000;
const MAX_WAV_BYTES = 60 * 1024 * 1024;

function localModelId(d: DictationSettings): string {
  return findLocalModel(d.localModel) ? d.localModel : DEFAULT_LOCAL_MODEL;
}

export function stopDictation(ctx: DictationContext): void {
  ctx.local.unload();
}

/* ------------------------------------------------------------------ */
/* Server (OpenAI-compatible)                                          */
/* ------------------------------------------------------------------ */

async function serverTranscribe(d: DictationSettings, wav: Uint8Array): Promise<string> {
  const base = normalizeBaseUrl(d.serverUrl);
  const url = `${base}/audio/transcriptions`;
  const { body, contentType } = buildMultipart(transcriptionFields(d.serverModel || "cohere-transcribe", d.language), {
    name: "file",
    filename: "diktat.wav",
    contentType: "audio/wav",
    data: wav,
  });
  const headers: Record<string, string> = { "Content-Type": contentType, Accept: "application/json" };
  if (d.serverApiKey) headers.Authorization = `Bearer ${d.serverApiKey}`;
  let res: Response;
  try {
    res = await fetch(url, { method: "POST", headers, body: body as unknown as BodyInit, signal: AbortSignal.timeout(SERVER_TIMEOUT_MS) });
  } catch (e) {
    throw new Error(networkErrorText(e, base));
  }
  const text = await res.text();
  if (!res.ok) throw new Error(httpErrorText(res.status, text));
  return parseTranscriptionResponse(text, res.headers.get("content-type") ?? "");
}

/* ------------------------------------------------------------------ */
/* Public API (wired to IPC in main.ts)                                */
/* ------------------------------------------------------------------ */

function cleanText(t: string): string {
  return t.replace(/\s+/g, " ").trim();
}

export async function transcribe(ctx: DictationContext, wav: Uint8Array): Promise<DictationResult> {
  const d = ctx.getSettings().dictation;
  const started = Date.now();
  try {
    if (!(wav instanceof Uint8Array)) wav = new Uint8Array(wav as ArrayBufferLike);
    if (wav.byteLength > MAX_WAV_BYTES) return { ok: false, error: "Die Aufnahme ist zu lang." };
    const info = wavInfo(wav);
    if (d.engine === "off") return { ok: false, error: "Diktieren ist in den Einstellungen ausgeschaltet." };
    if (d.engine === "local" && ctx.runtimeMissing?.()) return { ok: false, error: RUNTIME_MISSING };
    const text = d.engine === "server" ? await serverTranscribe(d, wav) : await ctx.local.transcribe(localModelId(d), d.language, wavToPcm(wav));
    return { ok: true, text: cleanText(text), durationMs: info.durationMs, elapsedMs: Date.now() - started };
  } catch (e) {
    return { ok: false, error: (e as Error)?.message ?? String(e) };
  }
}

export async function prepare(ctx: DictationContext): Promise<void> {
  const d = ctx.getSettings().dictation;
  if (d.engine !== "local") return;
  await ctx.local.prepare(localModelId(d)).catch(() => undefined);
}

export function models(ctx: DictationContext): LocalModelInfo[] {
  return ctx.local.list();
}

export function status(ctx: DictationContext): DictationStatus {
  const d = ctx.getSettings().dictation;
  const id = localModelId(d);
  const m = findLocalModel(id)!;
  const installed = ctx.local.isInstalled(m);
  const local = { modelsDir: ctx.local.modelsDir, model: id, installed, loaded: ctx.local.loadedModel === id };
  if (d.engine === "off") return { engine: "off", ready: false, message: "Aus", local };
  if (d.engine === "server") {
    let ok = false;
    let message: string;
    try {
      message = `${normalizeBaseUrl(d.serverUrl)} · ${d.serverModel || "cohere-transcribe"}`;
      ok = true;
    } catch (e) {
      message = (e as Error).message;
    }
    return { engine: "server", ready: ok, message, local };
  }
  if (ctx.runtimeMissing?.()) return { engine: "local", ready: false, message: "Microsoft Visual C++ Runtime fehlt", local, runtimeMissing: true };
  let message = installed ? m.name : `${m.name} ist noch nicht heruntergeladen.`;
  if (installed && !supportsLanguage(m, d.language)) message += d.language === "auto" ? " (erkennt die Sprache nicht selbst)" : " (Sprache nicht unterstützt)";
  return { engine: "local", ready: installed, message, local };
}

/** One second of silence: enough for every engine's minimum clip length. */
function silentClip(): Uint8Array {
  return encodeWav(new Float32Array(16_000));
}

function seconds(ms: number): string {
  return (ms / 1000).toFixed(1).replace(".", ",");
}

export async function test(ctx: DictationContext): Promise<DictationTestResult> {
  const d = ctx.getSettings().dictation;
  try {
    if (d.engine === "off") return { ok: false, error: "Diktieren ist ausgeschaltet." };
    if (d.engine === "server") {
      const base = normalizeBaseUrl(d.serverUrl);
      const headers: Record<string, string> = {};
      if (d.serverApiKey) headers.Authorization = `Bearer ${d.serverApiKey}`;
      let note = "";
      try {
        const r = await fetch(`${base}/models`, { headers, signal: AbortSignal.timeout(10_000) });
        const body = await r.text();
        if (r.status === 401 || r.status === 403) return { ok: false, error: httpErrorText(r.status, body) };
        const ids = r.ok ? parseModelList(body) : [];
        if (ids.length && !ids.includes(d.serverModel)) note = ` Hinweis: „${d.serverModel}“ steht nicht in der Modell-Liste (${ids.slice(0, 4).join(", ")}).`;
      } catch (e) {
        return { ok: false, error: networkErrorText(e, base) };
      }
      const started = Date.now();
      await serverTranscribe(d, silentClip());
      return { ok: true, message: `Verbunden – Testaufnahme in ${seconds(Date.now() - started)} s verarbeitet.${note}` };
    }
    const id = localModelId(d);
    const m = findLocalModel(id)!;
    const wasLoaded = ctx.local.loadedModel === id;
    const t0 = Date.now();
    await ctx.local.prepare(id);
    const loadMs = Date.now() - t0;
    const t1 = Date.now();
    await ctx.local.transcribe(id, d.language, wavToPcm(silentClip()));
    const device = await ctx.local.device();
    return {
      ok: true,
      message: `${m.name} bereit${wasLoaded ? "" : ` – geladen in ${seconds(loadMs)} s`}, Testaufnahme in ${seconds(Date.now() - t1)} s verarbeitet${device ? ` (${device})` : ""}.`,
    };
  } catch (e) {
    return { ok: false, error: (e as Error)?.message ?? String(e) };
  }
}
