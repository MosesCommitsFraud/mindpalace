// Local speech recognition built in the way Hex does it: pinned GGUF models from Hugging Face,
// checked against their SHA-256, run in-process on transcribe.cpp (ggml; Vulkan GPU, else CPU).
// No Electron imports: main.ts passes the models folder and forwards progress to the windows.
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, existsSync, mkdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import type { LocalModelInfo, LocalModelProgress } from "../src/shared/api";
import { findLocalModel, languageHint, LOCAL_MODELS, modelDownloadUrl, modelFileName, type LocalModelDef } from "./localModels";

const IDLE_UNLOAD_MS = 10 * 60_000; // free the model's memory when nobody dictates
const PROGRESS_EVERY_MS = 250;
const MAX_ATTEMPTS = 8;
const STALL_MS = 30_000; // no bytes for this long = dead connection

class StallError extends Error {
  constructor() {
    super("Keine Daten mehr von Hugging Face.");
    this.name = "StallError";
  }
}
class HttpError extends Error {
  constructor(readonly status: number) {
    super(status === 404 ? "Modelldatei nicht gefunden (HTTP 404)." : status === 401 || status === 403 ? `Zugriff verweigert (HTTP ${status}).` : `Download fehlgeschlagen (HTTP ${status}).`);
  }
}
class RangeIgnored extends Error {}

/** Network hiccups, stalls, 5xx/429 and short reads are worth another try; 4xx and disk errors are not. */
function retryable(e: unknown): boolean {
  if (e instanceof StallError) return true;
  if (e instanceof HttpError) return e.status >= 500 || e.status === 429 || e.status === 408;
  const err = e as { message?: string; code?: string; cause?: { code?: string } };
  const code = err?.cause?.code ?? err?.code ?? "";
  if (code === "ENOSPC" || code === "EACCES" || code === "EPERM") return false;
  return true; // "terminated", ECONNRESET, UND_ERR_SOCKET, SHORT, RANGE, ...
}

function sleep(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    const t = setTimeout(resolve, ms);
    signal.addEventListener("abort", () => {
      clearTimeout(t);
      resolve();
    }, { once: true });
  });
}

/** HF_ENDPOINT, like Hex and huggingface_hub, for mirrors. */
function hfEndpoint(): string {
  return process.env.HF_ENDPOINT?.trim() || "https://huggingface.co";
}

type TranscribeCpp = typeof import("transcribe-cpp");
type Model = import("transcribe-cpp").TranscribeModel;

export interface LocalSttOptions {
  modelsDir: string;
  onProgress(p: LocalModelProgress): void;
  /** Absolute path of transcribe.dll when the default package lookup cannot work (packaged app). */
  libraryPath?: string;
  /** Hugging Face endpoint (default: HF_ENDPOINT or https://huggingface.co). */
  endpoint?: string;
  /** Where transcribe-cpp's dist/index.js lives (packaged app: outside the asar). Default: normal resolution. */
  moduleUrl?: string;
}

interface VerifiedMarker {
  bytes: number;
  sha256: string;
}

export class LocalStt {
  private lib: Promise<TranscribeCpp> | null = null;
  private loaded: { id: string; model: Model } | null = null;
  private loading: { id: string; promise: Promise<Model> } | null = null;
  private idleTimer: ReturnType<typeof setTimeout> | null = null;
  private downloads = new Map<string, { abort: AbortController; progress: LocalModelProgress }>();
  private queue: Promise<unknown> = Promise.resolve();

  constructor(private opts: LocalSttOptions) {}

  get modelsDir(): string {
    return this.opts.modelsDir;
  }

  /* -------------------------------- models -------------------------------- */

  filePath(m: LocalModelDef): string {
    return path.join(this.opts.modelsDir, modelFileName(m));
  }

  /** Installed = the file has the catalog size and was verified once (marker with matching size + hash). */
  isInstalled(m: LocalModelDef): boolean {
    const file = this.filePath(m);
    try {
      if (statSync(file).size !== m.bytes) return false;
      const marker = JSON.parse(readFileSync(`${file}.verified.json`, "utf8")) as VerifiedMarker;
      return marker.bytes === m.bytes && marker.sha256 === m.sha256;
    } catch {
      return false;
    }
  }

  list(): LocalModelInfo[] {
    return LOCAL_MODELS.map((m) => ({
      id: m.id,
      name: m.name,
      note: m.note ?? null,
      languages: m.languages,
      detectsLanguage: m.detectsLanguage,
      bytes: m.bytes,
      wer: m.wer,
      realtime: m.realtime,
      repository: m.repository,
      installed: this.isInstalled(m),
      loaded: this.loaded?.id === m.id,
      progress: this.downloads.get(m.id)?.progress ?? null,
    }));
  }

  /** Downloads (resuming a partial file), verifies the SHA-256 and moves it into place. */
  async download(id: string): Promise<void> {
    const m = findLocalModel(id);
    if (!m) throw new Error(`Unbekanntes Modell: ${id}`);
    if (this.isInstalled(m)) return;
    if (this.downloads.has(id)) return;
    const abort = new AbortController();
    const entry = { abort, progress: { id, state: "downloading", receivedBytes: 0, totalBytes: m.bytes } as LocalModelProgress };
    this.downloads.set(id, entry);
    const emit = (p: Partial<LocalModelProgress>) => {
      entry.progress = { ...entry.progress, ...p };
      this.opts.onProgress(entry.progress);
    };
    const final = this.filePath(m);
    const part = `${final}.part`;
    try {
      mkdirSync(this.opts.modelsDir, { recursive: true });
      let sha = "";
      // Hugging Face's CDN drops long transfers now and then: resume from the partial file instead of failing.
      for (let attempt = 1; ; attempt++) {
        try {
          sha = await this.fetchPart(m, part, abort.signal, emit);
          break;
        } catch (e) {
          if (abort.signal.aborted || attempt >= MAX_ATTEMPTS || !retryable(e)) throw e;
          emit({ state: "downloading", error: `Verbindung unterbrochen – setze fort (Versuch ${attempt + 1} von ${MAX_ATTEMPTS}) …` });
          await sleep(Math.min(15_000, 1000 * 2 ** (attempt - 1)), abort.signal);
        }
      }
      await this.finish(m, part, final, sha, emit);
    } catch (e) {
      if (abort.signal.aborted) emit({ state: "cancelled", error: undefined });
      else emit({ state: "error", error: downloadError(e) });
      throw abort.signal.aborted ? new Error("Download abgebrochen.") : new Error(downloadError(e));
    } finally {
      this.downloads.delete(id);
    }
  }

  /** One attempt: hashes what is already on disk, requests the rest (Range) and appends it. Returns the SHA-256. */
  private async fetchPart(m: LocalModelDef, part: string, userAbort: AbortSignal, emit: (p: Partial<LocalModelProgress>) => void): Promise<string> {
    let hash = createHash("sha256");
    let have = existsSync(part) ? statSync(part).size : 0;
    if (have > m.bytes) {
      rmSync(part, { force: true });
      have = 0;
    }
    if (have > 0) {
      emit({ state: "downloading", receivedBytes: have });
      await new Promise<void>((resolve, reject) => {
        createReadStream(part)
          .on("data", (c) => hash.update(c))
          .on("end", () => resolve())
          .on("error", reject);
      });
    }
    if (have === m.bytes) return hash.digest("hex");
    // aborts on cancel, and when no data arrives for STALL_MS
    const attempt = new AbortController();
    const onUser = () => attempt.abort();
    userAbort.addEventListener("abort", onUser);
    let stallTimer: ReturnType<typeof setTimeout> | null = null;
    const kick = () => {
      if (stallTimer) clearTimeout(stallTimer);
      stallTimer = setTimeout(() => attempt.abort(new StallError()), STALL_MS);
    };
    kick();
    const out = createWriteStream(part, { flags: have > 0 ? "a" : "w" });
    let received = have;
    try {
      const res = await fetch(modelDownloadUrl(m, this.opts.endpoint ?? hfEndpoint()), {
        headers: have > 0 ? { Range: `bytes=${have}-` } : {},
        redirect: "follow",
        signal: attempt.signal,
      });
      if (!res.ok || !res.body) throw new HttpError(res.status);
      if (res.status === 200 && have > 0) {
        // the server ignored the range: start over
        out.close();
        throw new RangeIgnored();
      }
      emit({ state: "downloading", receivedBytes: received, error: undefined });
      let last = 0;
      const reader = res.body.getReader();
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        kick();
        hash.update(value);
        received += value.byteLength;
        if (!out.write(value)) await new Promise<void>((r) => out.once("drain", () => r()));
        const now = Date.now();
        if (now - last > PROGRESS_EVERY_MS) {
          last = now;
          emit({ state: "downloading", receivedBytes: received });
        }
      }
    } catch (e) {
      if (e instanceof RangeIgnored) {
        rmSync(part, { force: true });
        throw new Error("Server unterstützt kein Fortsetzen – starte neu.", { cause: { code: "RANGE" } });
      }
      throw attempt.signal.reason instanceof StallError ? attempt.signal.reason : e;
    } finally {
      if (stallTimer) clearTimeout(stallTimer);
      userAbort.removeEventListener("abort", onUser);
      await new Promise<void>((resolve) => (out.closed ? resolve() : out.end(() => resolve())));
    }
    emit({ state: "downloading", receivedBytes: received });
    if (received !== m.bytes) throw new Error(`Download unvollständig (${received} von ${m.bytes} Bytes).`, { cause: { code: "SHORT" } });
    return hash.digest("hex");
  }

  private async finish(m: LocalModelDef, part: string, final: string, sha256: string, emit: (p: Partial<LocalModelProgress>) => void): Promise<void> {
    emit({ state: "verifying", receivedBytes: m.bytes });
    if (sha256 !== m.sha256) {
      rmSync(part, { force: true });
      throw new Error("Prüfsumme stimmt nicht – die Datei wurde verworfen. Bitte erneut laden.");
    }
    if (this.loaded && modelFileName(findLocalModel(this.loaded.id)!) === modelFileName(m)) this.unload();
    rmSync(final, { force: true });
    renameSync(part, final);
    writeFileSync(`${final}.verified.json`, JSON.stringify({ bytes: m.bytes, sha256: m.sha256, verifiedAt: new Date().toISOString() }));
    emit({ state: "done", receivedBytes: m.bytes });
  }

  cancelDownload(id: string): void {
    this.downloads.get(id)?.abort.abort();
  }

  /** Deletes the model file (and a partial download). */
  remove(id: string): void {
    const m = findLocalModel(id);
    if (!m) return;
    this.cancelDownload(id);
    if (this.loaded?.id === id) this.unload();
    const file = this.filePath(m);
    for (const f of [file, `${file}.verified.json`, `${file}.part`]) rmSync(f, { force: true });
    this.opts.onProgress({ id, state: "removed", receivedBytes: 0, totalBytes: m.bytes });
  }

  /* -------------------------------- engine -------------------------------- */

  private library(): Promise<TranscribeCpp> {
    if (!this.lib) {
      if (this.opts.libraryPath && existsSync(this.opts.libraryPath)) process.env.TRANSCRIBE_LIBRARY = this.opts.libraryPath;
      const spec = this.opts.moduleUrl ?? "transcribe-cpp";
      this.lib = (import(/* @vite-ignore */ spec) as Promise<TranscribeCpp>).catch((e) => {
        this.lib = null;
        throw new Error(`Die Spracherkennung konnte nicht geladen werden: ${(e as Error).message}`);
      });
    }
    return this.lib;
  }

  private touch(): void {
    if (this.idleTimer) clearTimeout(this.idleTimer);
    this.idleTimer = setTimeout(() => this.unload(), IDLE_UNLOAD_MS);
    this.idleTimer.unref?.();
  }

  /** Loads the model into memory (GPU via Vulkan when available). Never downloads. */
  async prepare(id: string): Promise<Model> {
    this.touch();
    if (this.loaded?.id === id) return this.loaded.model;
    if (this.loading?.id === id) return this.loading.promise;
    const m = findLocalModel(id);
    if (!m) throw new Error(`Unbekanntes Modell: ${id}`);
    if (!this.isInstalled(m)) throw new Error(`„${m.name}“ ist noch nicht heruntergeladen. Bitte in den Einstellungen unter Diktieren laden.`);
    this.unload();
    const promise = (async () => {
      const t = await this.library();
      return t.TranscribeModel.load(this.filePath(m));
    })();
    this.loading = { id, promise };
    try {
      const model = await promise;
      if (this.loading?.id === id) this.loaded = { id, model };
      else model.dispose(); // superseded while loading
      return model;
    } finally {
      if (this.loading?.promise === promise) this.loading = null;
    }
  }

  /** 16 kHz mono float samples → text. Calls are serialized (one compute per model). */
  transcribe(id: string, language: string, pcm: Float32Array): Promise<string> {
    const run = async () => {
      const model = await this.prepare(id);
      const m = findLocalModel(id)!;
      const hint = languageHint(m, language);
      const result = await model.transcribe(pcm, hint ? { language: hint } : {});
      this.touch();
      return result.text;
    };
    const p = this.queue.then(run, run);
    this.queue = p.catch(() => undefined);
    return p;
  }

  get loadedModel(): string | null {
    return this.loaded?.id ?? null;
  }

  async device(): Promise<string | null> {
    try {
      const t = await this.library();
      const devices = await t.getAvailableBackendsAsync();
      const gpu = devices.find((d) => d.deviceType !== "cpu");
      return gpu ? `${gpu.kind || gpu.name} · ${gpu.description || gpu.name}` : "CPU";
    } catch {
      return null;
    }
  }

  unload(): void {
    if (this.idleTimer) clearTimeout(this.idleTimer);
    this.idleTimer = null;
    const l = this.loaded;
    this.loaded = null;
    try {
      l?.model.dispose();
    } catch {
      /* already gone */
    }
  }

  dispose(): void {
    for (const d of this.downloads.values()) d.abort.abort();
    this.unload();
  }
}

function downloadError(e: unknown): string {
  const err = e as { name?: string; message?: string; cause?: { code?: string } };
  const code = err?.cause?.code ?? "";
  if (code === "ENOTFOUND" || code === "EAI_AGAIN" || code === "ECONNREFUSED" || code === "ETIMEDOUT") return "Hugging Face ist nicht erreichbar – Internetverbindung prüfen.";
  if (code === "ENOSPC" || /ENOSPC/.test(err?.message ?? "")) return "Nicht genug Speicherplatz.";
  return err?.message || String(e);
}

/** For main.ts in a packaged app: the transcribe-cpp files live in app.asar.unpacked. */
export function packagedTranscribePaths(resourcesPath: string): { libraryPath: string; moduleUrl: string } {
  const nm = path.join(resourcesPath, "app.asar.unpacked", "node_modules");
  return {
    libraryPath: path.join(nm, "@transcribe-cpp", "win32-x64-cpu-vulkan", "transcribe.dll"),
    moduleUrl: pathToFileURL(path.join(nm, "transcribe-cpp", "dist", "index.js")).href,
  };
}
