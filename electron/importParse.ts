// Dependency-free parsers for imports: .eml (MIME), .msg (OLE compound file), HTML and pasted text
// (Teams messages, Outlook mails copied with headers, URLs). No Electron imports, so tests can load it.
import type { ImportedMessage, ImportResult } from "../src/shared/api";

/** Bodies are cut to this many characters before they go to the AI. */
export const MAX_BODY = 8000;

/* ------------------------------------------------------------------ */
/* Byte / charset helpers                                              */
/* ------------------------------------------------------------------ */

/** Bytes -> "binary" string (one char per byte), so MIME structure can be parsed before decoding charsets. */
function latin1(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return s;
}

function binaryToBytes(s: string): Uint8Array {
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i) & 0xff;
  return out;
}

export function decodeCharset(bytes: Uint8Array, charset: string | undefined): string {
  let cs = (charset || "utf-8").trim().toLowerCase().replace(/^"|"$/g, "");
  if (cs === "us-ascii" || cs === "ascii") cs = "utf-8";
  if (cs === "iso-8859-1" || cs === "latin1") cs = "windows-1252"; // superset, what mailers really mean
  try {
    return new TextDecoder(cs).decode(bytes);
  } catch {
    try {
      return new TextDecoder("utf-8").decode(bytes);
    } catch {
      return latin1(bytes);
    }
  }
}

/** Quoted-printable -> bytes (RFC 2045). `header` = RFC 2047 "Q" encoding (underscore = space). */
export function decodeQuotedPrintable(input: string, header = false): Uint8Array {
  const s = header ? input.replace(/_/g, " ") : input.replace(/=\r?\n/g, "");
  const out: number[] = [];
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === "=" && /^[0-9A-Fa-f]{2}$/.test(s.slice(i + 1, i + 3))) {
      out.push(parseInt(s.slice(i + 1, i + 3), 16));
      i += 2;
    } else out.push(s.charCodeAt(i) & 0xff);
  }
  return Uint8Array.from(out);
}

const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/** Base64 -> bytes; ignores whitespace and junk, tolerates missing padding. */
export function decodeBase64(input: string): Uint8Array {
  const clean = input.replace(/[^A-Za-z0-9+/]/g, "");
  const out: number[] = [];
  let buf = 0;
  let bits = 0;
  for (const ch of clean) {
    buf = (buf << 6) | B64.indexOf(ch);
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      out.push((buf >> bits) & 0xff);
    }
  }
  return Uint8Array.from(out);
}

/** RFC 2047 encoded words ("=?utf-8?Q?Gr=C3=BC=C3=9Fe?="); whitespace between adjacent words is dropped. */
export function decodeMimeWords(s: string): string {
  const joined = s.replace(/(=\?[^?]+\?[BbQq]\?[^?]*\?=)\s+(?==\?[^?]+\?[BbQq]\?[^?]*\?=)/g, "$1");
  return joined.replace(/=\?([^?*]+)(?:\*[^?]*)?\?([BbQq])\?([^?]*)\?=/g, (_m, cs: string, enc: string, text: string) => {
    const bytes = enc.toUpperCase() === "B" ? decodeBase64(text) : decodeQuotedPrintable(text, true);
    return decodeCharset(bytes, cs);
  });
}

/* ------------------------------------------------------------------ */
/* HTML -> text                                                        */
/* ------------------------------------------------------------------ */

const ENTITIES: Record<string, string> = {
  nbsp: " ", amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", auml: "ä", ouml: "ö", uuml: "ü", Auml: "Ä", Ouml: "Ö", Uuml: "Ü",
  szlig: "ß", euro: "€", ndash: "–", mdash: "—", hellip: "…", bdquo: "„", ldquo: "“", rdquo: "”", lsquo: "‘", rsquo: "’", sbquo: "‚",
  laquo: "«", raquo: "»", middot: "·", bull: "•", copy: "©", reg: "®", eacute: "é", egrave: "è", agrave: "à", shy: "",
};

export function decodeEntities(s: string): string {
  return s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e: string) => {
    if (e[0] === "#") {
      const n = e[1] === "x" || e[1] === "X" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
      try {
        return String.fromCodePoint(n);
      } catch {
        return m;
      }
    }
    return ENTITIES[e] ?? ENTITIES[e.toLowerCase()] ?? m;
  });
}

export function htmlToText(html: string): string {
  let s = html
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<(head|style|script|title|xml)\b[\s\S]*?<\/\1\s*>/gi, "")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<li\b[^>]*>/gi, "\n- ")
    .replace(/<\/(p|h[1-6])\s*>/gi, "\n\n")
    .replace(/<\/(div|tr|blockquote|table|ul|ol)\s*>/gi, "\n")
    .replace(/<\/t[dh]\s*>/gi, "\t")
    .replace(/<[^>]+>/g, "");
  s = decodeEntities(s);
  return tidy(s);
}

/** Normalizes whitespace: no trailing spaces, at most one empty line in a row. */
export function tidy(s: string): string {
  return s
    .replace(/\r\n?/g, "\n")
    .replace(/ /g, " ")
    .split("\n")
    .map((l) => l.replace(/[ \t]+/g, " ").trimEnd())
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

function clip(s: string): string {
  return s.length > MAX_BODY ? `${s.slice(0, MAX_BODY)} …` : s;
}

/* ------------------------------------------------------------------ */
/* .eml                                                                */
/* ------------------------------------------------------------------ */

interface MimePart {
  headers: Record<string, string>;
  /** Raw body as binary string. */
  body: string;
}

function splitPart(raw: string): MimePart {
  const m = /\r?\n\r?\n/.exec(raw);
  const head = m ? raw.slice(0, m.index) : raw;
  const body = m ? raw.slice(m.index + m[0].length) : "";
  const headers: Record<string, string> = {};
  const unfolded = head.replace(/\r?\n[ \t]+/g, " ");
  for (const line of unfolded.split(/\r?\n/)) {
    const i = line.indexOf(":");
    if (i <= 0) continue;
    const k = line.slice(0, i).trim().toLowerCase();
    if (!(k in headers)) headers[k] = line.slice(i + 1).trim();
  }
  return { headers, body };
}

function headerParam(value: string | undefined, name: string): string | undefined {
  if (!value) return undefined;
  const m = new RegExp(`(?:^|;)\\s*${name}\\s*=\\s*(?:"([^"]*)"|([^;\\s]+))`, "i").exec(value);
  return m ? (m[1] ?? m[2]) : undefined;
}

function decodePartBody(p: MimePart): string {
  const enc = (p.headers["content-transfer-encoding"] || "").toLowerCase();
  const bytes = enc.includes("base64") ? decodeBase64(p.body) : enc.includes("quoted-printable") ? decodeQuotedPrintable(p.body) : binaryToBytes(p.body);
  return decodeCharset(bytes, headerParam(p.headers["content-type"], "charset"));
}

/** Finds the best text of a MIME tree: text/plain first, else text/html converted. Attachments are skipped. */
function bestText(p: MimePart, depth = 0): { plain?: string; html?: string } {
  const ct = (p.headers["content-type"] || "text/plain").toLowerCase();
  const disp = (p.headers["content-disposition"] || "").toLowerCase();
  if (depth > 8) return {};
  if (ct.startsWith("multipart/")) {
    const boundary = headerParam(p.headers["content-type"], "boundary");
    if (!boundary) return {};
    const b = boundary.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const close = new RegExp(`(?:^|\\r?\\n)--${b}--`).exec(p.body);
    const inner = close ? p.body.slice(0, close.index) : p.body;
    const chunks = inner.split(new RegExp(`(?:^|\\r?\\n)--${b}[ \\t]*\\r?\\n`));
    const out: { plain?: string; html?: string } = {};
    for (const c of chunks.slice(1)) {
      if (!c.trim()) continue;
      const sub = bestText(splitPart(c), depth + 1);
      out.plain ??= sub.plain;
      out.html ??= sub.html;
    }
    return out;
  }
  if (disp.startsWith("attachment")) return {};
  if (ct.startsWith("text/html")) return { html: decodePartBody(p) };
  if (ct.startsWith("text/plain") || !p.headers["content-type"]) return { plain: decodePartBody(p) };
  return {};
}

function isoDate(v: string | undefined | null): string | null {
  if (!v) return null;
  const t = Date.parse(v.replace(/\s*\([^)]*\)\s*$/, ""));
  return Number.isFinite(t) ? new Date(t).toISOString() : null;
}

/** "Max Muster <max@x.de>" -> "Max Muster <max@x.de>", quotes removed. */
function cleanAddress(v: string): string {
  return decodeMimeWords(v).replace(/"/g, "").replace(/\s+/g, " ").trim();
}

export function parseEml(bytes: Uint8Array): ImportedMessage {
  const root = splitPart(latin1(bytes));
  if (!Object.keys(root.headers).length) throw new Error("Keine E-Mail-Kopfzeilen gefunden");
  const { plain, html } = bestText(root);
  const body = plain?.trim() ? tidy(plain) : html ? htmlToText(html) : "";
  return {
    source: "mail",
    subject: decodeMimeWords(root.headers["subject"] ?? "").trim(),
    from: cleanAddress(root.headers["from"] ?? ""),
    date: isoDate(root.headers["date"]),
    body: clip(body),
  };
}

/* ------------------------------------------------------------------ */
/* .msg (Compound File Binary)                                         */
/* ------------------------------------------------------------------ */

const CFB_SIG = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const ENDOFCHAIN = 0xfffffffe;
const FREESECT = 0xffffffff;
const NOSTREAM = 0xffffffff;

interface DirEntry {
  name: string;
  type: number; // 1 storage, 2 stream, 5 root
  left: number;
  right: number;
  child: number;
  start: number;
  size: number;
}

/** Minimal read-only CFB reader: lists the root storage's streams and reads them. */
export class CfbReader {
  private view: DataView;
  private sectorSize: number;
  private miniSectorSize: number;
  private miniCutoff: number;
  private fat: number[] = [];
  private miniFat: number[] = [];
  private dir: DirEntry[] = [];
  private miniStream: Uint8Array = new Uint8Array(0);

  constructor(private bytes: Uint8Array) {
    if (bytes.length < 512 || !CFB_SIG.every((b, i) => bytes[i] === b)) throw new Error("Keine Outlook-Nachricht (.msg)");
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const shift = this.u16(0x1e);
    const miniShift = this.u16(0x20);
    if (shift !== 9 && shift !== 12) throw new Error("Unbekanntes .msg-Format");
    this.sectorSize = 1 << shift;
    this.miniSectorSize = 1 << (miniShift || 6);
    this.miniCutoff = this.u32(0x38) || 4096;
    this.readFat();
    this.readDir();
    const root = this.dir[0];
    if (!root || root.type !== 5) throw new Error("Beschädigte .msg-Datei (kein Stammverzeichnis)");
    this.miniStream = this.readChain(root.start, root.size, this.fat, this.sectorSize, (s) => this.sector(s));
    this.miniFat = this.chainWords(this.u32(0x3c));
  }

  private u16(o: number) {
    return this.view.getUint16(o, true);
  }
  private u32(o: number) {
    return this.view.getUint32(o, true);
  }

  private sector(n: number): Uint8Array {
    const off = (n + 1) * this.sectorSize;
    if (off >= this.bytes.length) throw new Error("Beschädigte .msg-Datei (Sektor außerhalb)");
    return this.bytes.subarray(off, Math.min(off + this.sectorSize, this.bytes.length));
  }

  private readFat() {
    const fatSectors: number[] = [];
    for (let i = 0; i < 109; i++) {
      const s = this.u32(0x4c + i * 4);
      if (s !== FREESECT && s !== ENDOFCHAIN) fatSectors.push(s);
    }
    let difat = this.u32(0x44);
    const per = this.sectorSize / 4 - 1;
    for (let guard = 0; difat !== ENDOFCHAIN && difat !== FREESECT && guard < 10000; guard++) {
      const sec = this.sector(difat);
      const dv = new DataView(sec.buffer, sec.byteOffset, sec.byteLength);
      for (let i = 0; i < per; i++) {
        const s = dv.getUint32(i * 4, true);
        if (s !== FREESECT && s !== ENDOFCHAIN) fatSectors.push(s);
      }
      difat = dv.getUint32(per * 4, true);
    }
    for (const s of fatSectors) {
      const sec = this.sector(s);
      const dv = new DataView(sec.buffer, sec.byteOffset, sec.byteLength);
      for (let i = 0; i + 4 <= sec.length; i += 4) this.fat.push(dv.getUint32(i, true));
    }
  }

  /** Follows a FAT chain; guards against loops and out-of-range links. */
  private chain(start: number, table: number[]): number[] {
    const out: number[] = [];
    const seen = new Set<number>();
    let s = start;
    while (s < table.length && !seen.has(s)) {
      seen.add(s);
      out.push(s);
      s = table[s];
    }
    return out;
  }

  private readChain(start: number, size: number, table: number[], unit: number, get: (n: number) => Uint8Array): Uint8Array {
    if (start === ENDOFCHAIN || start === FREESECT) return new Uint8Array(0);
    const secs = this.chain(start, table);
    const out = new Uint8Array(secs.length * unit);
    secs.forEach((s, i) => out.set(get(s).subarray(0, unit), i * unit));
    return size >= 0 ? out.subarray(0, Math.min(size, out.length)) : out;
  }

  private chainWords(start: number): number[] {
    const data = this.readChain(start, -1, this.fat, this.sectorSize, (s) => this.sector(s));
    const dv = new DataView(data.buffer, data.byteOffset, data.byteLength);
    const out: number[] = [];
    for (let i = 0; i + 4 <= data.length; i += 4) out.push(dv.getUint32(i, true));
    return out;
  }

  private readDir() {
    const data = this.readChain(this.u32(0x30), -1, this.fat, this.sectorSize, (s) => this.sector(s));
    const dv = new DataView(data.buffer, data.byteOffset, data.byteLength);
    for (let o = 0; o + 128 <= data.length; o += 128) {
      const nameLen = Math.min(64, dv.getUint16(o + 64, true));
      let name = "";
      for (let i = 0; i < nameLen - 2 && i < 62; i += 2) {
        const c = dv.getUint16(o + i, true);
        if (!c) break;
        name += String.fromCharCode(c);
      }
      this.dir.push({
        name,
        type: dv.getUint8(o + 66),
        left: dv.getUint32(o + 68, true),
        right: dv.getUint32(o + 72, true),
        child: dv.getUint32(o + 76, true),
        start: dv.getUint32(o + 116, true),
        size: dv.getUint32(o + 120, true),
      });
    }
  }

  /** Names -> entries of the direct children of the root storage. */
  rootStreams(): Map<string, DirEntry> {
    const out = new Map<string, DirEntry>();
    const stack = [this.dir[0]?.child ?? NOSTREAM];
    const seen = new Set<number>();
    while (stack.length) {
      const i = stack.pop()!;
      if (i === NOSTREAM || i >= this.dir.length || seen.has(i)) continue;
      seen.add(i);
      const e = this.dir[i];
      if (e.type === 2) out.set(e.name.toLowerCase(), e);
      stack.push(e.left, e.right);
    }
    return out;
  }

  read(e: DirEntry): Uint8Array {
    if (e.size < this.miniCutoff) {
      const ms = this.miniSectorSize;
      return this.readChain(e.start, e.size, this.miniFat, ms, (n) => this.miniStream.subarray(n * ms, n * ms + ms));
    }
    return this.readChain(e.start, e.size, this.fat, this.sectorSize, (s) => this.sector(s));
  }
}

const PT_STRING8 = 0x001e;
const PT_UNICODE = 0x001f;
const PT_BINARY = 0x0102;
const PT_SYSTIME = 0x0040;

function filetimeToIso(lo: number, hi: number): string | null {
  const ms = (hi * 2 ** 32 + lo) / 10000 - 11644473600000;
  return ms > 0 && ms < 4102444800000 ? new Date(ms).toISOString() : null;
}

export function parseMsg(bytes: Uint8Array): ImportedMessage {
  const cfb = new CfbReader(bytes);
  const streams = cfb.rootStreams();
  const prop = (id: number, types: number[]): { type: number; data: Uint8Array } | null => {
    for (const t of types) {
      const name = `__substg1.0_${id.toString(16).padStart(4, "0")}${t.toString(16).padStart(4, "0")}`.toLowerCase();
      const e = streams.get(name);
      if (e) return { type: t, data: cfb.read(e) };
    }
    return null;
  };
  const text = (id: number): string => {
    const p = prop(id, [PT_UNICODE, PT_STRING8]);
    if (!p) return "";
    const s = p.type === PT_UNICODE ? new TextDecoder("utf-16le").decode(p.data) : decodeCharset(p.data, "windows-1252");
    return s.replace(/\0+$/, "");
  };

  const subject = text(0x0037) || text(0x0e1d);
  const fromName = text(0x0c1a) || text(0x0042);
  const fromMail = text(0x0c1f) || text(0x0065);
  let body = text(0x1000);
  if (!body.trim()) {
    const html = prop(0x1013, [PT_BINARY, PT_UNICODE, PT_STRING8]);
    if (html) body = htmlToText(html.type === PT_UNICODE ? new TextDecoder("utf-16le").decode(html.data) : decodeCharset(html.data, "utf-8"));
  }

  // Fixed-size properties (PT_SYSTIME) live in __properties_version1.0: 32 byte header, then 16 byte records.
  let date: string | null = null;
  const propsEntry = streams.get("__properties_version1.0");
  if (propsEntry) {
    const data = cfb.read(propsEntry);
    const dv = new DataView(data.buffer, data.byteOffset, data.byteLength);
    const found: Record<number, string | null> = {};
    for (let o = 32; o + 16 <= data.length; o += 16) {
      const tag = dv.getUint32(o, true);
      if ((tag & 0xffff) !== PT_SYSTIME) continue;
      found[tag >>> 16] = filetimeToIso(dv.getUint32(o + 8, true), dv.getUint32(o + 12, true));
    }
    date = found[0x0039] ?? found[0x0e06] ?? null; // client submit time, else delivery time
  }
  if (!date) {
    const headers = text(0x007d);
    const m = /^Date:\s*(.+)$/im.exec(headers);
    date = m ? isoDate(m[1]) : null;
  }
  if (!subject && !body.trim()) throw new Error("Keine Nachricht in der .msg-Datei gefunden");
  return {
    source: "outlook",
    subject: subject.trim(),
    from: fromName && fromMail && fromName !== fromMail && fromMail.includes("@") ? `${fromName} <${fromMail}>` : fromName || fromMail,
    date,
    body: clip(tidy(body)),
  };
}

/* ------------------------------------------------------------------ */
/* Pasted / dropped text                                               */
/* ------------------------------------------------------------------ */

const TEAMS_HTML = /schema\.skype\.com|teams\.microsoft\.com|data-tid=|itemprop="copy-paste-block"|class="?[^"]*\bfui-/i;
const HEADER_KEYS: Record<string, "from" | "date" | "subject" | "to"> = {
  von: "from", from: "from", gesendet: "date", sent: "date", datum: "date", date: "date", betreff: "subject", subject: "subject",
  an: "to", to: "to", cc: "to",
};

/** German / English Outlook date lines ("Montag, 7. Dezember 2026 10:15") -> ISO when parseable. */
function parseLooseDate(s: string): string | null {
  const direct = isoDate(s);
  if (direct) return direct;
  const months = ["januar", "februar", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "dezember"];
  const m = /(\d{1,2})\.\s*([A-Za-zäÄ]+)\s+(\d{4})(?:\s+(\d{1,2}):(\d{2}))?/.exec(s);
  if (m) {
    const mi = months.indexOf(m[2].toLowerCase());
    if (mi >= 0) return new Date(Number(m[3]), mi, Number(m[1]), Number(m[4] ?? 0), Number(m[5] ?? 0)).toISOString();
  }
  const n = /(\d{1,2})\.(\d{1,2})\.(\d{4})(?:,?\s+(\d{1,2}):(\d{2}))?/.exec(s);
  if (n) return new Date(Number(n[3]), Number(n[2]) - 1, Number(n[1]), Number(n[4] ?? 0), Number(n[5] ?? 0)).toISOString();
  return null;
}

/**
 * Turns pasted / dropped text (+ optional HTML) into a message. Recognizes:
 * - a single URL -> "web"
 * - Outlook headers ("Von:", "Gesendet:", "Betreff:") at the top -> "outlook" with sender/date/subject
 * - Teams markup or "[10:32] Name" / "Name 10:32" first lines -> "teams"
 */
export function parseTextImport(text: string, html?: string): ImportedMessage | null {
  let body = tidy(text || "");
  if (!body && html) body = htmlToText(html);
  if (!body) return null;

  if (/^https?:\/\/\S+$/i.test(body)) return { source: "web", subject: body, from: "", date: null, body };

  const lines = body.split("\n");
  const head: Partial<Record<"from" | "date" | "subject" | "to", string>> = {};
  let i = 0;
  for (; i < Math.min(lines.length, 12); i++) {
    const m = /^([A-Za-zäöü]+):\s*(.*)$/.exec(lines[i].trim());
    if (!m || !HEADER_KEYS[m[1].toLowerCase()]) {
      if (!lines[i].trim() && Object.keys(head).length) continue;
      if (Object.keys(head).length) break;
      if (i > 3) break;
      continue;
    }
    head[HEADER_KEYS[m[1].toLowerCase()]] ??= m[2].trim();
  }
  if (head.from && (head.subject || head.date)) {
    return {
      source: "outlook",
      subject: head.subject ?? "",
      from: head.from,
      date: head.date ? parseLooseDate(head.date) : null,
      body: clip(tidy(lines.slice(i).join("\n"))),
    };
  }

  const teamsHtml = !!html && TEAMS_HTML.test(html);
  const first = lines[0].trim();
  const bracket = /^\[(\d{1,2}[.:]\d{2}(?:\s*(?:AM|PM))?|[^\]]{3,30})\]\s+(.{2,60})$/.exec(first);
  const trailing = /^(.{2,60}?)\s+(?:\d{1,2}\.\d{1,2}\.(?:\d{2,4})?\s+)?(\d{1,2}:\d{2})$/.exec(first);
  if (teamsHtml || bracket || (trailing && lines.length > 1)) {
    const from = bracket ? bracket[2] : trailing ? trailing[1] : "";
    const rest = bracket || (trailing && lines.length > 1) ? lines.slice(1).join("\n") : body;
    return { source: "teams", subject: "", from: from.trim(), date: null, body: clip(tidy(rest) || body) };
  }
  return { source: "text", subject: "", from: "", date: null, body: clip(body) };
}

/* ------------------------------------------------------------------ */
/* Dispatch                                                            */
/* ------------------------------------------------------------------ */

export function parseImportFile(name: string, bytes: Uint8Array): ImportResult {
  const ext = (/\.([a-z0-9]+)$/i.exec(name)?.[1] ?? "").toLowerCase();
  const fallback: ImportedMessage = { source: ext === "msg" ? "outlook" : "mail", subject: name.replace(/\.[^.]+$/, ""), from: "", date: null, body: "", fileName: name };
  try {
    let msg: ImportedMessage;
    const isCfb = CFB_SIG.every((b, i) => bytes[i] === b);
    if (ext === "msg" || isCfb) msg = parseMsg(bytes);
    else if (ext === "eml" || ext === "mht" || ext === "mhtml") msg = parseEml(bytes);
    else if (ext === "txt" || ext === "md") {
      const t = parseTextImport(decodeCharset(bytes, "utf-8"));
      if (!t) throw new Error("Datei ist leer");
      msg = t;
    } else if (ext === "html" || ext === "htm") {
      const t = parseTextImport("", decodeCharset(bytes, "utf-8"));
      if (!t) throw new Error("Datei ist leer");
      msg = t;
    } else throw new Error("Nur .msg, .eml, .txt und .html werden unterstützt");
    return { ok: true, message: { ...msg, fileName: name } };
  } catch (e) {
    return { ok: false, error: (e as Error).message || String(e), fallback };
  }
}
