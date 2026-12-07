// Minimal ZIP reader for backup imports: the Gedankenbuch artifact saves "Gedankenbuch <date>.zip"
// (stored, with gedankenbuch.json + Markdown files); Mindpalace's own backup ZIP holds mindpalace.json.
import { inflateRawSync } from "node:zlib";

export interface ZipEntry {
  name: string;
  data: Buffer;
}

/** Reads all file entries of a ZIP archive (stored or deflated). Throws on anything else. */
export function readZip(buf: Buffer): ZipEntry[] {
  // End of central directory: scan backwards (a comment of up to 64 KiB may follow it).
  let eocd = -1;
  for (let i = buf.length - 22; i >= Math.max(0, buf.length - 22 - 0xffff); i--) {
    if (buf.readUInt32LE(i) === 0x06054b50) {
      eocd = i;
      break;
    }
  }
  if (eocd < 0) throw new Error("Keine gültige ZIP-Datei.");
  const count = buf.readUInt16LE(eocd + 10);
  let p = buf.readUInt32LE(eocd + 16);
  const out: ZipEntry[] = [];
  for (let n = 0; n < count; n++) {
    if (buf.readUInt32LE(p) !== 0x02014b50) throw new Error("ZIP-Verzeichnis ist beschädigt.");
    const method = buf.readUInt16LE(p + 10);
    const csize = buf.readUInt32LE(p + 20);
    const nameLen = buf.readUInt16LE(p + 28);
    const extraLen = buf.readUInt16LE(p + 30);
    const commentLen = buf.readUInt16LE(p + 32);
    const local = buf.readUInt32LE(p + 42);
    const name = buf.subarray(p + 46, p + 46 + nameLen).toString("utf8");
    p += 46 + nameLen + extraLen + commentLen;
    if (name.endsWith("/")) continue;
    if (buf.readUInt32LE(local) !== 0x04034b50) throw new Error("ZIP-Eintrag ist beschädigt.");
    const start = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
    const raw = buf.subarray(start, start + csize);
    if (method === 0) out.push({ name, data: Buffer.from(raw) });
    else if (method === 8) out.push({ name, data: inflateRawSync(raw) });
    // Other methods (e.g. encrypted) are skipped.
  }
  return out;
}

/** Picks the data file from a backup ZIP: mindpalace.json, gedankenbuch.json, else the only .json. */
export function backupJsonFromZip(buf: Buffer): string | null {
  const entries = readZip(buf).filter((e) => e.name.toLowerCase().endsWith(".json"));
  const base = (e: ZipEntry) => e.name.split("/").pop()!.toLowerCase();
  const pick =
    entries.find((e) => base(e) === "mindpalace.json") ??
    entries.find((e) => base(e) === "gedankenbuch.json") ??
    (entries.length === 1 ? entries[0] : undefined);
  return pick ? pick.data.toString("utf8").replace(/^﻿/, "") : null;
}
