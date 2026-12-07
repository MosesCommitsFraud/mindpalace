// "@" in a composer: pick (or create) a person or a topic, like the @-mention menus in chat apps.
// Typing narrows the list; Tab or Ctrl+←/→ switches between "Alle", "Themen" and "Bearbeiter".
import { useMemo, useState, type KeyboardEvent, type RefObject } from "react";
import { FolderIcon, PlusIcon, UserRoundIcon } from "lucide-react";
import { addAssignee, createTopic } from "../lib/actions";
import { cn } from "../lib/cn";
import { derived } from "../lib/derive";
import { assigneeName, assigneeNames, pathLabel } from "../lib/model";
import { useStore } from "../lib/store";
import { Kbd } from "./db/kbd";

export type MentionKind = "all" | "topic" | "person";

type Item =
  | { type: "person"; code: string; isNew?: boolean }
  | { type: "topic"; id: string; label: string; isNew?: false }
  | { type: "new-topic"; name: string };

interface Token {
  /** Index of the "@". */
  start: number;
  /** Caret position (end of the token). */
  end: number;
  query: string;
}

const CODE_RE = /^[A-Za-z0-9ÄÖÜäöü]{1,8}$/;
const MAX_ITEMS = 8;

/** "@query" right before the caret, at the start or after whitespace. */
function tokenAt(text: string, caret: number): Token | null {
  const m = /(^|\s)@([^\s@]{0,40})$/.exec(text.slice(0, caret));
  if (!m) return null;
  return { start: caret - m[2].length - 1, end: caret, query: m[2] };
}

export interface MentionApi {
  /** Call from the textarea's onKeyDown first; true = handled (the menu used the key). */
  onKeyDown(e: KeyboardEvent<HTMLTextAreaElement>): boolean;
  /** Re-read the caret (onChange / onSelect / onClick). */
  sync(): void;
  open: boolean;
  /** Render inside a `relative` wrapper around the composer; it opens above or below it. */
  menu: React.ReactNode;
}

/**
 * @param onTopic What a picked topic does. Return the text that replaces "@query" (e.g. "" when the
 *   composer shows the topic elsewhere, or the topic name for a question).
 */
export function useMentions({
  taRef,
  text,
  setText,
  onTopic,
  placement = "above",
}: {
  /** "below" for composers at the top of a scrolling page, "above" for ones docked at the bottom. */
  placement?: "above" | "below";
  taRef: RefObject<HTMLTextAreaElement | null>;
  text: string;
  setText: (v: string) => void;
  onTopic: (id: string, label: string) => string;
}): MentionApi {
  const data = useStore((s) => s.data);
  const [caret, setCaret] = useState<number | null>(null);
  const [dismissedAt, setDismissedAt] = useState<number | null>(null);
  const [kind, setKind] = useState<MentionKind>("all");
  const [active, setActive] = useState(0);

  const token = caret === null ? null : tokenAt(text, caret);
  const open = !!token && dismissedAt !== token.start;

  const items = useMemo<Item[]>(() => {
    if (!token) return [];
    const d = derived(data);
    const q = token.query.toLowerCase();
    // People are found by code and by name ("@lena" finds LK = Lena Krüger).
    const keys = (c: string) => [c, ...assigneeNames(data, c)].map((s) => s.toLowerCase());
    const people: Item[] = [...new Set(data.assignees)]
      .filter((c) => !q || keys(c).some((k) => k.includes(q)))
      .sort((a, b) => Number(!keys(a).some((k) => k.startsWith(q))) - Number(!keys(b).some((k) => k.startsWith(q))) || a.localeCompare(b, "de"))
      .map((code) => ({ type: "person", code }));
    const topics: Item[] = data.topics
      .filter((t) => !d.archivedTopic(t.id))
      .map((t) => ({ id: t.id, name: t.name, label: pathLabel(d.idx, t.id) }))
      .filter((t) => !q || t.label.toLowerCase().includes(q))
      .sort((a, b) => Number(!a.name.toLowerCase().startsWith(q)) - Number(!b.name.toLowerCase().startsWith(q)) || a.label.localeCompare(b.label, "de"))
      .map((t) => ({ type: "topic", id: t.id, label: t.label }));
    const out: Item[] = [];
    if (kind !== "topic") out.push(...people);
    if (kind !== "person") out.push(...topics);
    const list = out.slice(0, MAX_ITEMS);
    // Offer to create what is not there yet.
    const raw = token.query.trim();
    if (raw) {
      const known = data.assignees.some((a) => keys(a).some((k) => k === raw.toLowerCase() || k.split(/\s+/)[0] === raw.toLowerCase()));
      if (kind !== "topic" && CODE_RE.test(raw) && !known) list.push({ type: "person", code: raw.toUpperCase(), isNew: true });
      if (kind !== "person" && !data.topics.some((t) => t.name.toLowerCase() === raw.toLowerCase())) list.push({ type: "new-topic", name: raw });
    }
    return list;
  }, [data, token?.query, kind, !!token]);

  const sel = Math.min(active, Math.max(0, items.length - 1));

  function replaceToken(replacement: string) {
    if (!token) return;
    const after = text.slice(token.end).replace(/^ /, "");
    const insert = replacement ? `${replacement} ` : "";
    const next = text.slice(0, token.start) + insert + after;
    const pos = token.start + insert.length;
    setText(next);
    setCaret(null);
    setActive(0);
    requestAnimationFrame(() => {
      const ta = taRef.current;
      if (!ta) return;
      ta.focus();
      ta.setSelectionRange(pos, pos);
    });
  }

  function pick(it: Item) {
    if (it.type === "person") {
      if (it.isNew) addAssignee(it.code);
      replaceToken(`@${it.code}`);
    } else if (it.type === "topic") {
      replaceToken(onTopic(it.id, it.label));
    } else {
      const id = createTopic(it.name, null);
      replaceToken(onTopic(id, it.name));
    }
  }

  const cycleKind = (dir: 1 | -1) => {
    const order: MentionKind[] = ["all", "topic", "person"];
    setKind(order[(order.indexOf(kind) + dir + order.length) % order.length]);
    setActive(0);
  };

  return {
    open,
    sync() {
      const ta = taRef.current;
      setCaret(ta && document.activeElement === ta ? ta.selectionStart : null);
    },
    onKeyDown(e) {
      if (!open || e.nativeEvent.isComposing) return false;
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const n = items.length || 1;
        setActive((sel + (e.key === "ArrowDown" ? 1 : -1) + n) % n);
        return true;
      }
      if (e.key === "Tab") {
        e.preventDefault();
        cycleKind(e.shiftKey ? -1 : 1);
        return true;
      }
      // Ctrl+←/→ steps through the tabs too, wrapping around at either end.
      if (e.ctrlKey && !e.altKey && !e.metaKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
        e.preventDefault();
        cycleKind(e.key === "ArrowRight" ? 1 : -1);
        return true;
      }
      if (e.key === "Enter" && !e.shiftKey && items[sel]) {
        e.preventDefault();
        pick(items[sel]);
        return true;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setDismissedAt(token!.start);
        return true;
      }
      return false;
    },
    menu: open ? (
      <MentionDrawer placement={placement} kind={kind} onKind={(k) => (setKind(k), setActive(0))}>
        {items.length === 0 ? (
          <p className="px-3 pt-1.5 pb-2 text-xs text-secondary-label">
            {kind === "person" ? "Noch keine Bearbeiter. Tippe ein Kürzel, um einen anzulegen." : kind === "topic" ? "Noch keine Themen. Tippe einen Namen, um eines anzulegen." : "Tippe einen Namen oder ein Kürzel."}
          </p>
        ) : (
          items.map((it, i) => {
            const key = it.type === "person" ? `p:${it.code}:${!!it.isNew}` : it.type === "topic" ? `t:${it.id}` : `n:${it.name}`;
            const isNew = it.type === "new-topic" || (it.type === "person" && it.isNew);
            const Icon = isNew ? PlusIcon : it.type === "person" ? UserRoundIcon : FolderIcon;
            const label = it.type === "person" ? (it.isNew ? `@${it.code}` : `@${it.code}`) : it.type === "topic" ? it.label : it.name;
            const description = isNew
              ? it.type === "person"
                ? "Als Bearbeiter anlegen"
                : "Als neues Thema anlegen"
              : it.type === "person"
                ? (assigneeName(data, it.code) ?? "Bearbeiter")
                : "Thema";
            return (
              <div
                key={key}
                role="option"
                aria-selected={i === sel}
                data-active={i === sel || undefined}
                onMouseMove={() => i !== sel && setActive(i)}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => pick(it)}
                className={cn(
                  "flex min-h-8 cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-foreground outline-none",
                  i === sel && "bg-accent text-accent-foreground",
                )}
              >
                <Icon aria-hidden className="size-4 shrink-0 text-secondary-label" />
                <span className="flex min-w-0 flex-1 items-center gap-2">
                  <span className="min-w-0 max-w-[60%] shrink-0 truncate text-xs font-medium">{label}</span>
                  <span className="min-w-0 flex-1 truncate text-left text-xs text-secondary-label">{description}</span>
                </span>
              </div>
            );
          })
        )}
      </MentionDrawer>
    ) : null,
  };
}

/**
 * DevBench's composer command drawer (ComposerCommandMenu on a ComposerBanner surface): a panel
 * inset from the composer's sides that tucks under it and slides out below (or above).
 */
function MentionDrawer({ placement, kind, onKind, children }: { placement: "above" | "below"; kind: MentionKind; onKind: (k: MentionKind) => void; children: React.ReactNode }) {
  const below = placement === "below";
  const filters = (
    <div className="flex items-center gap-0.5 px-1.5">
      {(
        [
          ["all", "Alle"],
          ["topic", "Themen"],
          ["person", "Bearbeiter"],
        ] as const
      ).map(([k, label]) => (
        <button
          key={k}
          type="button"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => onKind(k)}
          className={cn(
            "h-6 cursor-pointer rounded-md px-2 text-xs text-secondary-label transition-colors hover:text-foreground",
            kind === k && "bg-foreground/[0.07] font-medium text-foreground",
          )}
        >
          {label}
        </button>
      ))}
      <span className="ms-auto hidden items-center gap-1 pe-1 text-2xs text-secondary-label sm:inline-flex">
        <Kbd>Strg ←/→</Kbd> Filter <Kbd className="ms-1">Enter</Kbd> übernehmen
      </span>
    </div>
  );
  return (
    <div
      role="listbox"
      aria-label="Bearbeiter oder Thema erwähnen"
      data-composer-command-drawer="true"
      className={cn(
        // Inset like DevBench's --chat-composer-drawer-inset and tucked 1rem under the composer.
        "absolute inset-x-[1.375rem] z-0 flex flex-col overflow-hidden border border-[rgb(0_0_0/8%)] bg-card shadow-composer dark:border-white/5 dark:bg-(--surface-raised) dark:shadow-composer-dark",
        "[html[data-theme-id]_&]:border-(--app-theme-toolbar-border) [html[data-theme-id]_&]:bg-(--app-theme-surface-raised)",
        below
          ? "top-[calc(100%-1rem-1px)] rounded-b-2xl border-t-0 pt-[calc(1rem+1px)] animate-in fade-in slide-in-from-top-2 duration-150"
          : "bottom-[calc(100%-1rem-1px)] rounded-t-2xl border-b-0 pb-[calc(1rem+1px)] animate-in fade-in slide-in-from-bottom-2 duration-150",
      )}
    >
      {!below && <div className="border-b border-border/50 py-1.5">{filters}</div>}
      <div className="max-h-72 overflow-y-auto p-2">{children}</div>
      {below && <div className="border-t border-border/50 py-1.5">{filters}</div>}
    </div>
  );
}
