// Pure helpers for dictation (no DOM): hold-key specs and inserting a transcript at the caret.

export interface KeySpec {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  meta: boolean;
  /** KeyboardEvent.code, e.g. "Space", "F8", "KeyD". */
  code: string;
}

/** "Ctrl+Space" / "Ctrl+Shift+Space" / "F8" → KeySpec; "" or garbage → null. */
export function parseKeySpec(s: string): KeySpec | null {
  if (!s.trim()) return null;
  const spec: KeySpec = { ctrl: false, alt: false, shift: false, meta: false, code: "" };
  for (const raw of s.split("+")) {
    const p = raw.trim().toLowerCase();
    if (p === "ctrl" || p === "control" || p === "strg") spec.ctrl = true;
    else if (p === "alt") spec.alt = true;
    else if (p === "shift" || p === "umschalt") spec.shift = true;
    else if (p === "meta" || p === "win" || p === "cmd") spec.meta = true;
    else if (p === "space" || p === "leertaste") spec.code = "Space";
    else if (/^f\d{1,2}$/.test(p)) spec.code = p.toUpperCase();
    else if (/^[a-z]$/.test(p)) spec.code = `Key${p.toUpperCase()}`;
    else if (/^\d$/.test(p)) spec.code = `Digit${p}`;
    else return null;
  }
  return spec.code ? spec : null;
}

interface KeyLike {
  code: string;
  key: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

export function matchesKeyDown(e: KeyLike, spec: KeySpec): boolean {
  return e.code === spec.code && e.ctrlKey === spec.ctrl && e.altKey === spec.alt && e.shiftKey === spec.shift && e.metaKey === spec.meta;
}

/** keyup of the main key or of one of the spec's modifiers ends a hold. */
export function isReleaseOf(e: KeyLike, spec: KeySpec): boolean {
  if (e.code === spec.code) return true;
  return (spec.ctrl && e.key === "Control") || (spec.alt && e.key === "Alt") || (spec.shift && e.key === "Shift") || (spec.meta && e.key === "Meta");
}

/** German label: "Strg+Leertaste". */
export function keyLabel(s: string): string {
  const spec = parseKeySpec(s);
  if (!spec) return "";
  const parts: string[] = [];
  if (spec.ctrl) parts.push("Strg");
  if (spec.alt) parts.push("Alt");
  if (spec.shift) parts.push("Umschalt");
  if (spec.meta) parts.push("Win");
  parts.push(spec.code === "Space" ? "Leertaste" : spec.code.replace(/^Key|^Digit/, ""));
  return parts.join("+");
}

/** Electron accelerator ("Alt+Shift+N") → German label ("Alt+Umschalt+N"). */
export function acceleratorLabel(accel: string): string {
  return accel
    .split("+")
    .map((p) => ({ Shift: "Umschalt", Control: "Strg", Ctrl: "Strg", CommandOrControl: "Strg", CmdOrCtrl: "Strg", Super: "Win", Space: "Leertaste" })[p.trim()] ?? p.trim())
    .join("+");
}

/**
 * Inserts dictated text at the selection, with sensible spaces: a space before when the caret
 * follows a word, a space after when a word follows. Returns the new value and caret position.
 */
export function insertTranscript(value: string, selStart: number, selEnd: number, text: string): { value: string; caret: number } {
  const t = text.trim();
  if (!t) return { value, caret: selEnd };
  const start = Math.max(0, Math.min(selStart, value.length));
  const end = Math.max(start, Math.min(selEnd, value.length));
  const before = value.slice(0, start);
  const after = value.slice(end);
  const lead = before && !/\s$/.test(before) ? " " : "";
  const trail = after && !/^[\s.,;:!?)]/.test(after) ? " " : "";
  const inserted = lead + t + trail;
  return { value: before + inserted + after, caret: before.length + lead.length + t.length };
}
