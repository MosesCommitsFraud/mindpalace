// People (assignee short codes): colored tag and the editor (rename, name, color, delete).
import { CheckIcon, PlusIcon, Trash2Icon, UserRoundXIcon } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { removeAssignee, renameAssignee, setAssigneeColor, setAssigneeInfo } from "../lib/actions";
import { cn } from "../lib/cn";
import { ASSIGNEE_HUES, assigneeHue } from "../lib/model";
import { useStore } from "../lib/store";
import { Button } from "./db/button";
import { Input } from "./db/input";

const TINT =
  "bg-[oklch(0.94_0.04_var(--hue))] text-[oklch(0.45_0.12_var(--hue))] dark:bg-[oklch(0.32_0.07_var(--hue))] dark:text-[oklch(0.86_0.08_var(--hue))]";
/**
 * Codes are capitals and digits: trim the text box to cap height and baseline, so flex centering puts the letters in
 * the optical middle of the badge (line-height alone leaves them sitting high or low, depending on the font metrics).
 * On a block-level child: text-box trimming applies to block containers, not to the flex badge itself.
 */
const CAPS_CENTER = "block [text-box:trim-both_cap_alphabetic]";
/** Free colors: a light tint of the color with darker (dark mode: lighter) text of the same color. */
const TINT_HEX =
  "bg-[color-mix(in_oklab,var(--c)_18%,var(--background))] text-[color-mix(in_oklab,var(--c)_72%,black)] dark:bg-[color-mix(in_oklab,var(--c)_30%,var(--background))] dark:text-[color-mix(in_oklab,var(--c)_55%,white)]";

/** Class + style for a person's color (palette hue or free hex). */
export function useAssigneeTint(code: string): { className: string; style: React.CSSProperties; hue: number | null; hex: string | null } {
  const colors = useStore((s) => s.data.assigneeColors);
  const set = colors?.[code];
  if (typeof set === "string") return { className: TINT_HEX, style: { ["--c" as string]: set }, hue: null, hex: set };
  const hue = assigneeHue(code, colors);
  return { className: TINT, style: { ["--hue" as string]: hue }, hue, hex: null };
}

export function useAssigneeHue(code: string): number {
  const colors = useStore((s) => s.data.assigneeColors);
  return assigneeHue(code, colors);
}

/** The code as a small tag. `previewHex` shows a color that is not saved yet (while picking). */
export function AssigneePill({ code, className, previewHex }: { code: string; className?: string; previewHex?: string | null }) {
  const tint = useAssigneeTint(code);
  const name = useStore((s) => s.data.assigneeInfo?.[code]?.name);
  const look = previewHex ? { className: TINT_HEX, style: { ["--c" as string]: previewHex } } : tint;
  return (
    <span
      title={name || undefined}
      className={cn("inline-flex h-5 shrink-0 items-center rounded-sm px-1.5 text-2xs leading-none font-semibold tracking-wide", look.className, className)}
      style={look.style}
    >
      <span className={CAPS_CENTER}>{code}</span>
    </span>
  );
}

// --- Color math for the picker (HSV, as color pickers work; stored as hex). ---

type Hsv = { h: number; s: number; v: number };

function hsvToHex({ h, s, v }: Hsv): string {
  const f = (n: number) => {
    const k = (n + h / 60) % 6;
    const c = v - v * s * Math.max(0, Math.min(k, 4 - k, 1));
    return Math.round(c * 255).toString(16).padStart(2, "0");
  };
  return `#${f(5)}${f(3)}${f(1)}`;
}

function hexToHsv(hex: string): Hsv | null {
  const m = /^#?([0-9a-f]{6}|[0-9a-f]{3})$/i.exec(hex.trim());
  if (!m) return null;
  const x = m[1].length === 3 ? [...m[1]].map((c) => c + c).join("") : m[1];
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(x.slice(i, i + 2), 16) / 255);
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  let h = 0;
  if (d) h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return { h: (h * 60 + 360) % 360, s: max ? d / max : 0, v: max };
}

/** A palette swatch (oklch(0.7 0.14 hue), see the swatch class) as hex, so the picker starts on exactly that color. */
function hueToHex(hue: number): string {
  const [L, C, h] = [0.7, 0.14, (hue * Math.PI) / 180];
  const [a, b] = [C * Math.cos(h), C * Math.sin(h)];
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const lin = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s];
  const enc = (x: number) => Math.round(255 * Math.min(1, Math.max(0, x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055)));
  return `#${lin.map((x) => enc(x).toString(16).padStart(2, "0")).join("")}`;
}

const clamp = (n: number) => Math.min(1, Math.max(0, n));

/**
 * Own color picker in the app's look: a saturation/brightness field, a hue strip and a hex field. Shows the color
 * live via `onPreview`; saves (one undo step) when the pointer is released, the hex field is confirmed, or keys settle.
 */
function ColorPicker({ initial, onPreview, onCommit }: { initial: string; onPreview: (hex: string) => void; onCommit: (hex: string) => void }) {
  const [hsv, setHsv] = useState<Hsv>(() => hexToHsv(initial) ?? { h: 220, s: 0.6, v: 0.8 });
  const [hexText, setHexText] = useState(initial);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pending = useRef<string | null>(null);
  // Only real changes are saved: tabbing through the hex field must not turn a palette color into a free one.
  const last = useRef(initial.toLowerCase());
  const commit = (hex: string) => {
    if (timer.current) clearTimeout(timer.current);
    pending.current = null;
    if (hex.toLowerCase() === last.current) return;
    last.current = hex.toLowerCase();
    onCommit(hex);
  };
  const commitRef = useRef(commit);
  commitRef.current = commit;
  // Closed while arrow keys were still settling: save what is shown.
  useEffect(() => () => void (pending.current && commitRef.current(pending.current)), []);

  const show = (next: Hsv) => {
    setHsv(next);
    const hex = hsvToHex(next);
    setHexText(hex);
    onPreview(hex);
    return hex;
  };
  const commitSoon = (hex: string) => {
    if (timer.current) clearTimeout(timer.current);
    pending.current = hex;
    timer.current = setTimeout(() => commit(hex), 400);
  };

  /** Pointer drag on the field or the strip: preview while moving, save on release. */
  const drag = (read: (x: number, y: number) => Hsv) => ({
    onPointerDown(e: PointerEvent<HTMLDivElement>) {
      const el = e.currentTarget;
      try {
        el.setPointerCapture(e.pointerId);
      } catch {
        /* not a live pointer (synthetic event) */
      }
      el.focus();
      const at = (ev: { clientX: number; clientY: number }) => {
        const r = el.getBoundingClientRect();
        return show(read(clamp((ev.clientX - r.left) / r.width), clamp((ev.clientY - r.top) / r.height)));
      };
      let last = at(e);
      const move = (ev: globalThis.PointerEvent) => void (last = at(ev));
      const up = () => {
        el.removeEventListener("pointermove", move);
        el.removeEventListener("pointerup", up);
        el.removeEventListener("pointercancel", up);
        commit(last);
      };
      el.addEventListener("pointermove", move);
      el.addEventListener("pointerup", up);
      el.addEventListener("pointercancel", up);
    },
  });

  const keys = (step: (dx: number, dy: number) => Hsv) => (e: KeyboardEvent<HTMLDivElement>) => {
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!d) return;
    e.preventDefault();
    const k = e.shiftKey ? 5 : 1;
    commitSoon(show(step(d[0] * k, d[1] * k)));
  };

  const pure = hsvToHex({ h: hsv.h, s: 1, v: 1 });
  const thumb = "pointer-events-none absolute rounded-[4px] border-2 border-white shadow-[0_0_0_1px_rgb(0_0_0/0.25),0_1px_3px_rgb(0_0_0/0.3)]";
  return (
    <div className="flex flex-col gap-2 rounded-lg border border-border/60 bg-background/60 p-2 animate-in fade-in slide-in-from-top-1 duration-150">
      <div
        role="slider"
        tabIndex={0}
        aria-label="Sättigung und Helligkeit"
        aria-valuetext={`Sättigung ${Math.round(hsv.s * 100)} %, Helligkeit ${Math.round(hsv.v * 100)} %`}
        className="relative h-28 cursor-crosshair touch-none rounded-md outline-none focus-visible:ring-2 focus-visible:ring-ring"
        style={{ background: `linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, ${pure})` }}
        {...drag((x, y) => ({ h: hsv.h, s: x, v: 1 - y }))}
        onKeyDown={keys((dx, dy) => ({ h: hsv.h, s: clamp(hsv.s + dx * 0.02), v: clamp(hsv.v - dy * 0.02) }))}
      >
        <span className={cn(thumb, "size-3.5 -translate-x-1/2 -translate-y-1/2")} style={{ left: `${hsv.s * 100}%`, top: `${(1 - hsv.v) * 100}%`, background: hsvToHex(hsv) }} />
      </div>
      <div
        role="slider"
        tabIndex={0}
        aria-label="Farbton"
        aria-valuemin={0}
        aria-valuemax={360}
        aria-valuenow={Math.round(hsv.h)}
        className="relative mx-1.5 h-3 cursor-pointer touch-none rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-popover"
        style={{ background: "linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00)" }}
        {...drag((x) => ({ ...hsv, h: Math.min(359.9, x * 360) }))}
        onKeyDown={keys((dx) => ({ ...hsv, h: (hsv.h + dx * 4 + 360) % 360 }))}
      >
        <span className={cn(thumb, "top-1/2 h-4 w-2.5 -translate-x-1/2 -translate-y-1/2")} style={{ left: `${(hsv.h / 360) * 100}%`, background: pure }} />
      </div>
      <Input
        size="sm"
        nativeInput
        value={hexText}
        aria-label="Farbe als Hex-Wert"
        spellCheck={false}
        className="font-mono text-xs"
        onChange={(e) => {
          setHexText(e.target.value);
          const next = hexToHsv(e.target.value);
          if (next) {
            setHsv(next);
            onPreview(hsvToHex(next));
          }
        }}
        onKeyDown={(e) => {
          const next = hexToHsv(hexText);
          if (e.key === "Enter" && next) commit(hsvToHex(next));
        }}
        onBlur={() => {
          const next = hexToHsv(hexText);
          if (next) commit(hsvToHex(next));
          else setHexText(hsvToHex(hsv));
        }}
      />
    </div>
  );
}

/** Rename, name, recolor or delete one person. Used in a popover (sidebar list, people overview). */
export function AssigneeEditor({ code, onDone }: { code: string; onDone?: () => void }) {
  const tint = useAssigneeTint(code);
  const hue = tint.hue;
  const openTasks = useStore((s) => s.data.entries.filter((e) => e.kind === "aufgabe" && !e.done && e.assignee === code).length);
  const [name, setName] = useState(code);
  const info = useStore((s) => s.data.assigneeInfo?.[code]);
  const [fullName, setFullName] = useState(info?.name ?? "");
  const [aliases, setAliases] = useState((info?.aliases ?? []).join(", "));
  const [confirm, setConfirm] = useState(false);
  const [custom, setCustom] = useState(false);
  const [preview, setPreview] = useState<string | null>(null);
  const save = () => {
    if (renameAssignee(code, name)) onDone?.();
  };
  /** Saved on blur / Enter, so typing stays one undo step. */
  const saveInfo = () => setAssigneeInfo(code, fullName, aliases.split(/[,;]/));
  // Closing the popover (Escape, click outside) unmounts without a blur: save what was typed.
  const latest = useRef({ fullName, aliases });
  latest.current = { fullName, aliases };
  useEffect(() => () => setAssigneeInfo(code, latest.current.fullName, latest.current.aliases.split(/[,;]/)), [code]);
  const commitColor = (hex: string) => {
    setPreview(null);
    if (hex.toLowerCase() !== tint.hex?.toLowerCase()) setAssigneeColor(code, hex);
  };

  const swatch =
    "relative grid h-6 w-full cursor-pointer place-items-center rounded-sm outline-none ring-offset-2 ring-offset-popover focus-visible:ring-2 focus-visible:ring-ring";
  return (
    <div className="flex w-full min-w-72 flex-col gap-3 p-3">
      <div className="flex items-center gap-2">
        <AssigneePill code={code} previewHex={preview} className="h-8 min-w-10 justify-center rounded-md px-2 text-xs" />
        <Input
          size="sm"
          value={name}
          maxLength={8}
          aria-label="Kürzel"
          onChange={(e) => setName(e.target.value.toUpperCase())}
          onKeyDown={(e) => e.key === "Enter" && save()}
          className="flex-1 font-medium"
        />
        <Button size="sm" disabled={!name.trim() || name.trim() === code} onClick={save}>
          Umbenennen
        </Button>
      </div>
      <div className="flex flex-col gap-1.5">
        <Input
          size="sm"
          value={fullName}
          placeholder="Voller Name"
          aria-label="Voller Name"
          onChange={(e) => setFullName(e.target.value)}
          onBlur={saveInfo}
          onKeyDown={(e) => e.key === "Enter" && saveInfo()}
        />
        <Input
          size="sm"
          value={aliases}
          placeholder="Wird auch genannt (mit Komma getrennt)"
          aria-label="Weitere Namen, durch Komma getrennt"
          onChange={(e) => setAliases(e.target.value)}
          onBlur={saveInfo}
          onKeyDown={(e) => e.key === "Enter" && saveInfo()}
        />
      </div>
      <div className="flex flex-col gap-2">
        <div className="grid grid-cols-11 gap-1">
          {ASSIGNEE_HUES.map((h) => (
            <button
              key={h.hue}
              type="button"
              title={h.label}
              aria-label={h.label}
              aria-pressed={hue === h.hue}
              onClick={() => (setAssigneeColor(code, h.hue), setCustom(false), setPreview(null))}
              className={cn(swatch, "bg-[oklch(0.7_0.14_var(--hue))] aria-pressed:ring-2 aria-pressed:ring-foreground/60")}
              style={{ ["--hue" as string]: h.hue }}
            >
              {hue === h.hue && <CheckIcon className="size-3.5 text-white" />}
            </button>
          ))}
          <button
            type="button"
            title="Eigene Farbe"
            aria-label="Eigene Farbe"
            aria-expanded={custom}
            onClick={() => setCustom(!custom)}
            className={cn(
              swatch,
              tint.hex || preview ? "ring-2 ring-foreground/60" : "bg-[conic-gradient(from_0deg,#ef4444,#f59e0b,#84cc16,#10b981,#06b6d4,#6366f1,#d946ef,#ef4444)]",
            )}
            style={preview || tint.hex ? { background: preview ?? tint.hex! } : undefined}
          >
            {tint.hex || preview ? <CheckIcon className="size-3.5 text-white mix-blend-difference" /> : <PlusIcon className="size-3 text-white drop-shadow" />}
          </button>
        </div>
        {custom && <ColorPicker initial={tint.hex ?? hueToHex(hue ?? 220)} onPreview={setPreview} onCommit={commitColor} />}
      </div>
      <div className="border-t border-border/60 pt-3">
        {confirm ? (
          <div className="flex flex-col gap-2">
            <p className="text-xs text-muted-foreground">
              {openTasks ? `${code} hat ${openTasks} offene ${openTasks === 1 ? "Aufgabe" : "Aufgaben"}.` : `${code} hat keine offenen Aufgaben.`} Was soll mit den Aufgaben passieren?
            </p>
            <div className="flex flex-wrap gap-1">
              <Button size="xs" variant="destructive" onClick={() => (removeAssignee(code, true), onDone?.())}>
                <UserRoundXIcon /> Löschen, Aufgaben freigeben
              </Button>
              <Button size="xs" variant="outline" onClick={() => (removeAssignee(code, false), onDone?.())}>
                Nur aus der Liste
              </Button>
              <Button size="xs" variant="ghost-muted" onClick={() => setConfirm(false)}>
                Abbrechen
              </Button>
            </div>
          </div>
        ) : (
          <Button size="xs" variant="ghost" className="text-destructive-foreground" onClick={() => setConfirm(true)}>
            <Trash2Icon /> {code} löschen …
          </Button>
        )}
      </div>
    </div>
  );
}

/** Assignees as clickable pills: one click assigns, a second click on the active one removes it. Replaces the
 *  "Kein Bearbeiter" dropdown in forms. A code that is set but not (yet) in the list still shows up. */
export function AssigneeChips({ value, onChange, className }: { value: string; onChange: (code: string) => void; className?: string }) {
  const assignees = useStore((s) => s.data.assignees);
  const info = useStore((s) => s.data.assigneeInfo);
  const codes = [...new Set([...assignees, ...(value ? [value] : [])])];
  if (!codes.length) return <span className={cn("text-xs text-muted-foreground", className)}>Noch keine Bearbeiter</span>;
  return (
    <div role="radiogroup" aria-label="Bearbeiter" className={cn("flex min-w-0 flex-wrap items-center gap-1", className)}>
      {codes.map((c) => {
        const on = c === value;
        return (
          <button
            key={c}
            type="button"
            role="radio"
            aria-checked={on}
            title={`${info?.[c]?.name ? `${info[c].name} (${c})` : c} ${on ? "entfernen" : "zuweisen"}`}
            onClick={() => onChange(on ? "" : c)}
            className={cn(
              "cursor-pointer rounded-sm outline-none transition-[opacity,box-shadow] focus-visible:ring-2 focus-visible:ring-ring",
              on ? "ring-2 ring-foreground/70 ring-offset-1 ring-offset-background" : "opacity-45 hover:opacity-100",
            )}
          >
            <AssigneePill code={c} />
          </button>
        );
      })}
    </div>
  );
}
