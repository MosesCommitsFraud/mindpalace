// Import of Outlook mails (.msg/.eml), Teams messages, text and links: drop / clipboard -> parsed
// message -> the composer (Capture.tsx) runs the AI and shows the proposal for review.
import type { ImportedMessage, ImportSource } from "../../shared/api";
import { showToast } from "./store";
import { getView, select } from "./view";

export const SOURCE_LABEL: Record<ImportSource, string> = { outlook: "Outlook", mail: "E-Mail", teams: "Teams", text: "Text", web: "Link" };

/** Short reference kept in entry.original: "Outlook · Von X · Betreff Y · 05.12.2026, 14:03". */
export function sourceLine(msg: ImportedMessage): string {
  const name = msg.from.replace(/\s*<[^>]*>\s*$/, "").trim() || msg.from;
  const date = msg.date ? new Date(msg.date).toLocaleString("de-DE", { dateStyle: "medium", timeStyle: "short" }) : "";
  return [
    SOURCE_LABEL[msg.source],
    name && `Von ${name}`,
    msg.subject && msg.source !== "web" ? `Betreff ${msg.subject}` : msg.source === "web" ? msg.subject : "",
    date,
    msg.fileName && !msg.subject ? msg.fileName : "",
  ]
    .filter(Boolean)
    .join(", ");
}

/* ---------------- bus to the composer ---------------- */

type Listener = (msg: ImportedMessage) => void;
const listeners = new Set<Listener>();
let pending: ImportedMessage | null = null;

/** The composer subscribes; a message that arrived while it was not mounted is delivered on subscribe. */
export function onImport(l: Listener): () => void {
  listeners.add(l);
  if (pending) {
    const p = pending;
    pending = null;
    queueMicrotask(() => l(p));
  }
  return () => {
    listeners.delete(l);
  };
}

export function startImport(msg: ImportedMessage) {
  // The composer is hidden in trash / archive: go to a view that shows it.
  const sel = getView().sel;
  if (sel.type === "trash" || sel.type === "archive") select({ type: "all" });
  if (!listeners.size) {
    pending = msg;
    return;
  }
  for (const l of listeners) l(msg);
}

/* ---------------- sources ---------------- */

const FILE_RE = /\.(msg|eml|mht|mhtml|txt|html?)$/i;

export function isImportDrag(dt: DataTransfer | null): boolean {
  if (!dt) return false;
  const types = [...dt.types];
  if (types.includes("application/x-mp-entry") || types.includes("application/x-mp-reorder")) return false;
  return types.includes("Files") || types.includes("text/uri-list") || types.includes("text/plain") || types.includes("text/html");
}

/** Handles a drop on the window: files first (Outlook drags arrive as .msg files), then links, then text. */
export async function importFromDrop(dt: DataTransfer): Promise<void> {
  const files = [...dt.files];
  if (files.length) {
    const usable = files.filter((f) => FILE_RE.test(f.name));
    if (!usable.length) return showToast(`„${files[0].name}“ kann nicht importiert werden – nur .msg, .eml, Text oder Links.`);
    for (const f of usable.slice(0, 1)) {
      const bytes = new Uint8Array(await f.arrayBuffer());
      const res = await window.mindpalace.importer.parseFile(f.name, bytes);
      if (res.ok) startImport(res.message);
      else {
        showToast(`„${f.name}“ konnte nicht gelesen werden: ${res.error}`, { ms: 9000 });
        startImport(res.fallback);
      }
    }
    if (usable.length > 1) showToast(`Nur „${usable[0].name}“ übernommen – bitte Dateien einzeln ablegen.`);
    return;
  }
  const uri = dt.getData("text/uri-list").split("\n").find((l) => l.trim() && !l.startsWith("#"));
  const text = dt.getData("text/plain");
  const html = dt.getData("text/html");
  const msg = await window.mindpalace.importer.parseText(text || uri?.trim() || "", html || undefined);
  if (msg) startImport(msg);
}

export async function importFromClipboard(): Promise<void> {
  const msg = await window.mindpalace.importer.fromClipboard();
  if (!msg) return showToast("Die Zwischenablage ist leer.");
  startImport(msg);
}
