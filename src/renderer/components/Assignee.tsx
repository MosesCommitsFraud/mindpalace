// People (assignee short codes): colored pill/avatar and the editor (rename, color, delete).
import { CheckIcon, PlusIcon, Trash2Icon, UserRoundXIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { removeAssignee, renameAssignee, setAssigneeColor, setAssigneeInfo } from "../lib/actions";
import { cn } from "../lib/cn";
import { ASSIGNEE_HUES, assigneeHue } from "../lib/model";
import { useStore } from "../lib/store";
import { Button } from "./db/button";
import { Input } from "./db/input";

const TINT =
  "bg-[oklch(0.94_0.04_var(--hue))] text-[oklch(0.45_0.12_var(--hue))] dark:bg-[oklch(0.32_0.07_var(--hue))] dark:text-[oklch(0.86_0.08_var(--hue))]";
/** Free colors: a light tint of the color with darker (dark mode: lighter) text of the same color. */
/**
 * Codes are capitals and digits: trim the text box to cap height and baseline, so flex centering puts the letters in
 * the optical middle of the badge (line-height alone leaves them sitting high or low, depending on the font metrics).
 */
/** On a block-level child: text-box trimming applies to block containers, not to the flex badge itself. */
const CAPS_CENTER = "block [text-box:trim-both_cap_alphabetic]";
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

export function AssigneePill({ code, className }: { code: string; className?: string }) {
  const tint = useAssigneeTint(code);
  const name = useStore((s) => s.data.assigneeInfo?.[code]?.name);
  return (
    <span title={name || undefined} className={cn("inline-flex h-5 shrink-0 items-center rounded-sm px-1.5 text-2xs leading-none font-semibold tracking-wide", tint.className, className)} style={tint.style}>
      <span className={CAPS_CENTER}>{code}</span>
    </span>
  );
}

/** Round avatar with the code. */
export function AssigneeAvatar({ code, className }: { code: string; className?: string }) {
  const tint = useAssigneeTint(code);
  return (
    <span
      className={cn("inline-flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full px-1 text-[0.625rem] leading-none font-semibold tracking-tight", tint.className, className)}
      style={tint.style}
      title={code}
    >
      <span className={CAPS_CENTER}>{code.length > 3 ? code.slice(0, 3) : code}</span>
    </span>
  );
}

/** Hue (palette) -> a hex the native color input can show. */
function hueToHex(h: number): string {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const c = 0.62 - 0.5 * Math.max(Math.min(k - 3, 9 - k, 1), -1);
    return Math.round(c * 255).toString(16).padStart(2, "0");
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}

/** Rename, recolor or delete one person. Used in a popover (sidebar list, people overview). */
export function AssigneeEditor({ code, onDone }: { code: string; onDone?: () => void }) {
  const tint = useAssigneeTint(code);
  const hue = tint.hue;
  const colorTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const openTasks = useStore((s) => s.data.entries.filter((e) => e.kind === "aufgabe" && !e.done && e.assignee === code).length);
  const [name, setName] = useState(code);
  const info = useStore((s) => s.data.assigneeInfo?.[code]);
  const [fullName, setFullName] = useState(info?.name ?? "");
  const [aliases, setAliases] = useState((info?.aliases ?? []).join(", "));
  const [confirm, setConfirm] = useState(false);
  const save = () => {
    if (renameAssignee(code, name)) onDone?.();
  };
  /** Saved on blur / Enter, so typing stays one undo step. */
  const saveInfo = () => setAssigneeInfo(code, fullName, aliases.split(/[,;]/));
  // Closing the popover (Escape, click outside) unmounts without a blur: save what was typed.
  const latest = useRef({ fullName, aliases });
  latest.current = { fullName, aliases };
  useEffect(() => () => setAssigneeInfo(code, latest.current.fullName, latest.current.aliases.split(/[,;]/)), [code]);
  return (
    <div className="flex w-full min-w-72 flex-col gap-3 p-3">
      <div className="flex items-center gap-2">
        <AssigneeAvatar code={code} className="size-7 text-xs" />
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
        <span className="text-xs font-medium text-muted-foreground">Voller Name</span>
        <Input
          size="sm"
          value={fullName}
          placeholder="z. B. Max Huber"
          aria-label="Voller Name"
          onChange={(e) => setFullName(e.target.value)}
          onBlur={saveInfo}
          onKeyDown={(e) => e.key === "Enter" && saveInfo()}
        />
        <span className="mt-1 text-xs font-medium text-muted-foreground">Wird auch genannt</span>
        <Input
          size="sm"
          value={aliases}
          placeholder="z. B. Maxi, Herr Huber"
          aria-label="Weitere Namen, durch Komma getrennt"
          onChange={(e) => setAliases(e.target.value)}
          onBlur={saveInfo}
          onKeyDown={(e) => e.key === "Enter" && saveInfo()}
        />
        <span className="text-2xs text-muted-foreground">
          Sagst du in einer Notiz „{fullName.trim().split(/\s+/)[0] || "Max"} muss …“, ordnet die KI die Aufgabe {code} zu.
        </span>
      </div>
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">Farbe</span>
        <div className="grid grid-cols-11 gap-1">
          {ASSIGNEE_HUES.map((h) => (
            <button
              key={h.hue}
              type="button"
              title={h.label}
              aria-label={h.label}
              aria-pressed={hue === h.hue}
              onClick={() => setAssigneeColor(code, h.hue)}
              className="relative grid aspect-square w-full max-w-6 cursor-pointer place-items-center rounded-full bg-[oklch(0.7_0.14_var(--hue))] ring-offset-2 ring-offset-popover outline-none focus-visible:ring-2 focus-visible:ring-ring aria-pressed:ring-2 aria-pressed:ring-foreground/60"
              style={{ ["--hue" as string]: h.hue }}
            >
              {hue === h.hue && <CheckIcon className="size-3.5 text-white" />}
            </button>
          ))}
          {/* Free color: the system color picker. */}
          <label
            title="Eigene Farbe"
            className={cn(
              "relative grid aspect-square w-full max-w-6 cursor-pointer place-items-center overflow-hidden rounded-full ring-offset-2 ring-offset-popover focus-within:ring-2 focus-within:ring-ring",
              tint.hex ? "ring-2 ring-foreground/60" : "bg-[conic-gradient(from_0deg,#ef4444,#f59e0b,#84cc16,#10b981,#06b6d4,#6366f1,#d946ef,#ef4444)]",
            )}
            style={tint.hex ? { background: tint.hex } : undefined}
          >
            {tint.hex ? <CheckIcon className="size-3.5 text-white mix-blend-difference" /> : <PlusIcon className="size-3 text-white drop-shadow" />}
            <input
              type="color"
              aria-label="Eigene Farbe wählen"
              value={tint.hex ?? hueToHex(hue ?? 220)}
              onChange={(e) => {
                // The picker fires while dragging: save once the color settles (one undo step).
                const v = e.target.value;
                if (colorTimer.current) clearTimeout(colorTimer.current);
                colorTimer.current = setTimeout(() => setAssigneeColor(code, v), 250);
              }}
              className="absolute inset-0 size-full cursor-pointer opacity-0"
            />
          </label>
        </div>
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
