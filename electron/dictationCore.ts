// Pure dictation helpers (no Electron imports) so tests can load them: multipart bodies for
// OpenAI-compatible /audio/transcriptions, URL handling and server responses.

/* ------------------------------------------------------------------ */
/* multipart/form-data                                                 */
/* ------------------------------------------------------------------ */

export interface MultipartFile {
  name: string;
  filename: string;
  contentType: string;
  data: Uint8Array;
}

/** Builds a multipart/form-data body: text fields first, then the file part. */
export function buildMultipart(fields: [string, string][], file: MultipartFile, boundary = `----mindpalace${Math.random().toString(16).slice(2)}${Date.now().toString(16)}`): { body: Uint8Array; contentType: string } {
  const enc = new TextEncoder();
  const esc = (s: string) => s.replace(/["\r\n]/g, (c) => (c === '"' ? "%22" : ""));
  const parts: Uint8Array[] = [];
  for (const [name, value] of fields) {
    parts.push(enc.encode(`--${boundary}\r\nContent-Disposition: form-data; name="${esc(name)}"\r\n\r\n${value}\r\n`));
  }
  parts.push(enc.encode(`--${boundary}\r\nContent-Disposition: form-data; name="${esc(file.name)}"; filename="${esc(file.filename)}"\r\nContent-Type: ${file.contentType}\r\n\r\n`));
  parts.push(file.data);
  parts.push(enc.encode(`\r\n--${boundary}--\r\n`));
  const total = parts.reduce((n, p) => n + p.length, 0);
  const body = new Uint8Array(total);
  let off = 0;
  for (const p of parts) {
    body.set(p, off);
    off += p.length;
  }
  return { body, contentType: `multipart/form-data; boundary=${boundary}` };
}

/** Form fields of an OpenAI-compatible transcription request. language "auto"/"" is omitted (server detects). */
export function transcriptionFields(model: string, language: string): [string, string][] {
  const f: [string, string][] = [["model", model]];
  if (language && language !== "auto") f.push(["language", language]);
  f.push(["response_format", "json"], ["temperature", "0"]);
  return f;
}

/* ------------------------------------------------------------------ */
/* Server URLs and responses                                           */
/* ------------------------------------------------------------------ */

/** "talos:8000/v1/" → "http://talos:8000/v1"; strips a pasted "/audio/transcriptions". Throws on garbage. */
export function normalizeBaseUrl(raw: string): string {
  let s = raw.trim();
  if (!s) throw new Error("Keine Server-Adresse eingetragen.");
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) s = `http://${s}`;
  const u = new URL(s);
  if (u.protocol !== "http:" && u.protocol !== "https:") throw new Error("Die Server-Adresse muss mit http:// oder https:// beginnen.");
  let p = u.pathname.replace(/\/+$/, "");
  p = p.replace(/\/audio\/transcriptions$/i, "").replace(/\/models$/i, "");
  return `${u.protocol}//${u.host}${p}`;
}

/** Text of a transcription response: OpenAI {text}, {transcript}, or plain text. */
export function parseTranscriptionResponse(body: string, contentType = ""): string {
  const t = body.trim();
  if (contentType.includes("json") || t.startsWith("{")) {
    let j: unknown;
    try {
      j = JSON.parse(t);
    } catch {
      throw new Error("Der Server lieferte kein gültiges JSON.");
    }
    if (j && typeof j === "object") {
      const o = j as Record<string, unknown>;
      if (typeof o.text === "string") return o.text.trim();
      if (typeof o.transcript === "string") return o.transcript.trim();
    }
    throw new Error("Die Antwort des Servers enthält keinen Text.");
  }
  return t;
}

/** Short German reason for a failed HTTP response (OpenAI {error:{message}}, vLLM {message}, {code}). */
export function httpErrorText(status: number, body: string): string {
  let detail = "";
  try {
    const j = JSON.parse(body) as Record<string, unknown>;
    const err = j.error as Record<string, unknown> | string | undefined;
    detail = (typeof err === "object" && err && typeof err.message === "string" ? err.message : typeof err === "string" ? err : "") || (typeof j.message === "string" ? j.message : "") || (typeof j.detail === "string" ? j.detail : "") || (typeof j.code === "string" ? j.code : "");
  } catch {
    detail = body.trim().slice(0, 200);
  }
  const head =
    status === 401 || status === 403
      ? "Zugriff verweigert – API-Schlüssel prüfen"
      : status === 404
        ? "Endpunkt nicht gefunden – Adresse prüfen (meist endet sie auf /v1)"
        : status === 413
          ? "Aufnahme zu groß für den Server"
          : `Server-Fehler ${status}`;
  return detail ? `${head}: ${detail}` : `${head}.`;
}

/** German message for a fetch() that threw (no HTTP response at all). */
export function networkErrorText(e: unknown, url: string): string {
  const err = e as { name?: string; message?: string; cause?: { code?: string; message?: string } };
  if (err?.name === "TimeoutError" || err?.name === "AbortError") return `Keine Antwort von ${url} (Zeitüberschreitung).`;
  const code = err?.cause?.code ?? "";
  if (code === "ECONNREFUSED") return `${url} lehnt die Verbindung ab – läuft der Server?`;
  if (code === "ENOTFOUND" || code === "EAI_AGAIN") return `Rechner nicht gefunden: ${url}`;
  if (code === "ETIMEDOUT" || code === "EHOSTUNREACH" || code === "ENETUNREACH") return `${url} ist nicht erreichbar (Netzwerk/VPN?).`;
  return `Verbindung zu ${url} fehlgeschlagen: ${err?.cause?.message || err?.message || String(e)}`;
}

/** Model ids from an OpenAI-compatible GET /models response. */
export function parseModelList(body: string): string[] {
  try {
    const j = JSON.parse(body) as { data?: { id?: unknown }[] };
    return (j.data ?? []).map((m) => (typeof m.id === "string" ? m.id : "")).filter(Boolean);
  } catch {
    return [];
  }
}
