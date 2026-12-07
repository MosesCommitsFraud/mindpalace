import { useSyncExternalStore } from "react";

export type Selection =
  | { type: "all" }
  | { type: "topic"; id: string }
  | { type: "unsorted" }
  | { type: "trash" }
  | { type: "archive"; topicId: string | null }
  | { type: "assignee"; code: string }
  /** Overview of all assignees with their open tasks (copy / export). */
  | { type: "people" };

export type EntryFilter = "all" | "gedanken" | "offen" | "erledigt";

export interface ViewState {
  sel: Selection;
  filter: EntryFilter;
  /** null = alle, "__none" = ohne Bearbeiter */
  assignee: string | null;
  search: string;
  searchArchive: boolean;
  /** Show only stale thoughts (from the "Ansehen" button of the stale hint). */
  staleOnly: boolean;
  /** Entry to scroll to + flash. */
  focusEntry: string | null;
  /** Person (code) on the Bearbeiter page to scroll to + flash. */
  focusPerson: string | null;
  /** Entry ids with expanded body / bullets in the list. */
  expanded: Record<string, boolean>;
  settingsOpen: false | "general" | "appearance" | "providers" | "usage" | "updates" | "dictation" | "notifications";
  /** Narrow windows: the sidebar is hidden and slides in over the content while this is true. */
  sidebarOpen: boolean;
  /** "Fragen": the chat view replaces the entry list. */
  chatOpen: boolean;
  /** Wide windows: the sidebar is folded away (remembered across starts). */
  sidebarCollapsed: boolean;
  /** Sizes of the back / forward history, for the arrow buttons. */
  histBack: number;
  histForward: number;
}

const COLLAPSED_KEY = "mindpalace:sidebarCollapsed";
function readCollapsed(): boolean {
  try {
    return localStorage.getItem(COLLAPSED_KEY) === "1";
  } catch {
    return false;
  }
}

let view: ViewState = {
  sel: { type: "all" },
  filter: "all",
  assignee: null,
  search: "",
  searchArchive: false,
  staleOnly: false,
  focusEntry: null,
  focusPerson: null,
  expanded: {},
  settingsOpen: false,
  sidebarOpen: false,
  chatOpen: false,
  sidebarCollapsed: readCollapsed(),
  histBack: 0,
  histForward: 0,
};
const ls = new Set<() => void>();

export function getView() {
  return view;
}

export function setView(patch: Partial<ViewState> | ((v: ViewState) => Partial<ViewState>)) {
  const p = typeof patch === "function" ? patch(view) : patch;
  const before = location(view);
  let next = { ...view, ...p };
  // Every change of place (view, topic, Fragen) becomes a step back/forward can return to.
  if (!navigating && !sameLocation(before, location(next))) {
    back.push(before);
    if (back.length > 100) back.shift();
    forward = [];
    next = { ...next, histBack: back.length, histForward: 0 };
  }
  view = next;
  for (const l of ls) l();
}

/* ---------------- back / forward ---------------- */

interface Location {
  sel: Selection;
  chatOpen: boolean;
}
const back: Location[] = [];
let forward: Location[] = [];
let navigating = false;
const location = (v: ViewState): Location => ({ sel: v.sel, chatOpen: v.chatOpen });
const sameLocation = (a: Location, b: Location) => a.chatOpen === b.chatOpen && (a.chatOpen || sameSel(a.sel, b.sel));

function go(from: Location[], to: Location[]) {
  const target = from.pop();
  if (!target) return;
  to.push(location(view));
  navigating = true;
  setView({ sel: target.sel, chatOpen: target.chatOpen, search: "", staleOnly: false, sidebarOpen: false, histBack: back.length, histForward: forward.length });
  navigating = false;
}
export function goBack() {
  go(back, forward);
}
export function goForward() {
  go(forward, back);
}

/** Wide windows fold the sidebar away; narrow windows slide it in over the content. */
export function toggleSidebar() {
  if (window.matchMedia(NARROW_QUERY).matches) return setView((v) => ({ sidebarOpen: !v.sidebarOpen }));
  const collapsed = !view.sidebarCollapsed;
  try {
    localStorage.setItem(COLLAPSED_KEY, collapsed ? "1" : "0");
  } catch {
    /* ignore */
  }
  setView({ sidebarCollapsed: collapsed });
}

export function useView<T>(sel: (v: ViewState) => T): T {
  return useSyncExternalStore(
    (l) => {
      ls.add(l);
      return () => ls.delete(l);
    },
    () => sel(view),
  );
}

export function select(sel: Selection) {
  setView({ sel, staleOnly: false, search: "", sidebarOpen: false, chatOpen: false });
}

/** A person's tag was clicked: open the Bearbeiter page at that person. */
export function openPerson(code: string) {
  setView({ sel: { type: "people" }, focusPerson: code, staleOnly: false, search: "", sidebarOpen: false, chatOpen: false });
}

export function sameSel(a: Selection, b: Selection) {
  if (a.type !== b.type) return false;
  if (a.type === "topic" && b.type === "topic") return a.id === b.id;
  if (a.type === "archive" && b.type === "archive") return a.topicId === b.topicId;
  if (a.type === "assignee" && b.type === "assignee") return a.code === b.code;
  return true;
}

/* Focus bus for the capture input (N key, global hotkey). */
type Fn = () => void;
const focusListeners = new Set<Fn>();
export function onFocusCapture(fn: Fn) {
  focusListeners.add(fn);
  return () => {
    focusListeners.delete(fn);
  };
}
export function focusCapture() {
  for (const f of focusListeners) f();
}

/**
 * "Neue Notiz": go to a view that has the composer (leaving Fragen, search, people, archive or
 * trash), scroll it into view and focus it once it is mounted.
 */
export function openNewNote() {
  const v = getView();
  const hasComposer = v.sel.type === "all" || v.sel.type === "topic" || v.sel.type === "unsorted" || v.sel.type === "assignee";
  setView({ chatOpen: false, search: "", sidebarOpen: false, ...(hasComposer ? {} : { sel: { type: "all" } as Selection }) });
  // Two frames: the view switch renders first, then the composer registers its focus listener.
  requestAnimationFrame(() => requestAnimationFrame(focusCapture));
}

/** Below this window width the sidebar collapses into an overlay. */
export const NARROW_QUERY = "(max-width: 759px)";

export function useNarrow(): boolean {
  return useSyncExternalStore(
    (l) => {
      const mq = window.matchMedia(NARROW_QUERY);
      mq.addEventListener("change", l);
      return () => mq.removeEventListener("change", l);
    },
    () => window.matchMedia(NARROW_QUERY).matches,
  );
}
