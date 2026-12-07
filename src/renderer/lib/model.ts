import type { AssigneeInfo, Entry, ImportSource, MindpalaceData, Priority, Topic } from "../../shared/api";
import { parseRecurrence } from "../../shared/reminders";

export const DAY = 86_400_000;
export const TRASH_DAYS = 30;
/** Short codes the first versions pre-filled for every user. People are now created by the user. */
const LEGACY_DEFAULT_ASSIGNEES = ["MF", "MH", "MS2", "RS"];

export function uid(): string {
  return Math.random().toString(36).slice(2, 10) + Date.now().toString(36).slice(-4);
}

export function emptyData(): MindpalaceData {
  return {
    version: 1,
    topics: [],
    entries: [],
    trash: [],
    assignees: [],
    snoozedStaleHint: {},
    assigneeAdoptionDismissed: false,
    ignoredDuplicates: [],
  };
}

/** Fill missing fields of data read from disk / an import (older backups from the web version). */
export function normalizeData(raw: unknown): MindpalaceData {
  const d = (raw && typeof raw === "object" ? raw : {}) as Partial<MindpalaceData> & Record<string, unknown>;
  const base = emptyData();
  const now = Date.now();
  const topics: Topic[] = (Array.isArray(d.topics) ? d.topics : []).map((t: Partial<Topic>) => ({
    id: String(t.id ?? uid()),
    name: String(t.name ?? "Ohne Namen"),
    parentId: t.parentId ?? null,
    archived: !!t.archived,
    archivedAt: t.archivedAt ?? null,
    defaultAssignee: t.defaultAssignee ?? null,
    summary: t.summary ?? null,
    icon: t.icon ?? null,
    createdAt: t.createdAt ?? now,
  }));
  const entries: Entry[] = (Array.isArray(d.entries) ? d.entries : []).map((e: Partial<Entry> & { type?: string }, i) =>
    normalizeEntry(e, i),
  );
  return {
    ...base,
    topics,
    entries,
    trash: Array.isArray(d.trash) ? d.trash.map((t) => (t && t.entry ? { ...t, entry: normalizeEntry(t.entry) } : t)) : [],
    assignees: normalizeAssignees(d.assignees, entries, topics),
    assigneeColors:
      d.assigneeColors && typeof d.assigneeColors === "object"
        ? Object.fromEntries(
            Object.entries(d.assigneeColors).filter(
              ([k, v]) => typeof k === "string" && ((typeof v === "number" && v >= 0 && v < 360) || (typeof v === "string" && /^#[0-9a-f]{6}$/i.test(v))),
            ),
          )
        : {},
    assigneeInfo: normalizeAssigneeInfo(d.assigneeInfo),
    snoozedStaleHint: d.snoozedStaleHint ?? {},
    assigneeAdoptionDismissed: !!d.assigneeAdoptionDismissed,
    viewSummaries: d.viewSummaries && typeof d.viewSummaries === "object" ? d.viewSummaries : {},
    ignoredDuplicates: Array.isArray(d.ignoredDuplicates) ? d.ignoredDuplicates.filter((k): k is string => typeof k === "string") : [],
  };
}

/** Drops the old pre-filled codes (MF, MH, MS2, RS) unless something uses them. */
function normalizeAssigneeInfo(raw: unknown): Record<string, AssigneeInfo> {
  if (!raw || typeof raw !== "object") return {};
  const out: Record<string, AssigneeInfo> = {};
  for (const [code, v] of Object.entries(raw as Record<string, Partial<AssigneeInfo>>)) {
    if (!v || typeof v !== "object") continue;
    const name = typeof v.name === "string" ? v.name.trim() : "";
    const aliases = Array.isArray(v.aliases) ? v.aliases.filter((a): a is string => typeof a === "string" && !!a.trim()).map((a) => a.trim()) : [];
    if (name || aliases.length) out[code] = { name, aliases };
  }
  return out;
}

/** "Lena Krüger" for "LK", or null when no name is stored. */
export function assigneeName(data: Pick<MindpalaceData, "assigneeInfo">, code: string): string | null {
  return data.assigneeInfo?.[code]?.name || null;
}

/** All names a person goes by: full name, its first name, aliases (for search, @-menu and the AI). */
export function assigneeNames(data: Pick<MindpalaceData, "assigneeInfo">, code: string): string[] {
  const info = data.assigneeInfo?.[code];
  if (!info) return [];
  const first = info.name.split(/\s+/)[0] ?? "";
  return [...new Set([info.name, first, ...info.aliases].filter(Boolean))];
}

function normalizeAssignees(raw: unknown, entries: Entry[], topics: Topic[]): string[] {
  const list = Array.isArray(raw) ? [...new Set(raw.filter((a): a is string => typeof a === "string" && !!a.trim()))] : [];
  const legacy = list.length === LEGACY_DEFAULT_ASSIGNEES.length && LEGACY_DEFAULT_ASSIGNEES.every((a) => list.includes(a));
  if (!legacy) return list;
  const used = new Set<string>([...entries.map((e) => e.assignee ?? ""), ...topics.map((t) => t.defaultAssignee ?? "")]);
  return list.filter((a) => used.has(a));
}

export function normalizeEntry(e: Partial<Entry> & { type?: string }, i = 0): Entry {
  const now = Date.now();
  const kindRaw = e.kind ?? e.type;
  const kind = kindRaw === "aufgabe" || kindRaw === "todo" || kindRaw === "task" ? "aufgabe" : "gedanke";
  return {
    id: String(e.id ?? uid()),
    kind,
    title: String(e.title ?? ""),
    body: String(e.body ?? ""),
    bullets: Array.isArray(e.bullets) ? e.bullets.map(String) : [],
    topicId: e.topicId ?? null,
    due: e.due ?? null,
    ...priorityFields(kind === "aufgabe" ? (isPriority(e.priority) ? e.priority : e.urgent ? 4 : 0) : 0),
    done: !!e.done,
    doneAt: e.doneAt ?? null,
    subtasks: Array.isArray(e.subtasks) ? e.subtasks.map((s) => ({ id: s.id ?? uid(), text: String(s.text ?? ""), done: !!s.done })) : [],
    assignee: kind === "aufgabe" ? e.assignee ?? null : null,
    pinned: !!e.pinned,
    archived: !!e.archived,
    archivedAt: e.archivedAt ?? null,
    original: String(e.original ?? ""),
    createdAt: e.createdAt ?? now,
    updatedAt: e.updatedAt ?? e.createdAt ?? now,
    order: typeof e.order === "number" ? e.order : i,
    remindAt: typeof e.remindAt === "number" && Number.isFinite(e.remindAt) ? e.remindAt : null,
    recurrence: kind === "aufgabe" ? parseRecurrence(e.recurrence) : null,
    source: IMPORT_SOURCES.includes(e.source as ImportSource) ? (e.source as ImportSource) : null,
    links: Array.isArray(e.links) ? [...new Set(e.links.map(String))].filter((l) => l !== String(e.id ?? "")) : [],
  };
}

export function isPriority(v: unknown): v is Priority {
  return v === 0 || v === 1 || v === 2 || v === 3 || v === 4;
}

/** priority plus the matching legacy urgent flag. */
export function priorityFields(p: Priority): { priority: Priority; urgent: boolean } {
  return { priority: p, urgent: p === 4 };
}

const IMPORT_SOURCES: ImportSource[] = ["outlook", "teams", "mail", "text", "web"];

/* ---------------- topic tree helpers ---------------- */

export type TopicIndex = {
  byId: Map<string, Topic>;
  children: Map<string | null, Topic[]>;
};

export function indexTopics(topics: Topic[]): TopicIndex {
  const byId = new Map<string, Topic>();
  const children = new Map<string | null, Topic[]>();
  for (const t of topics) byId.set(t.id, t);
  for (const t of topics) {
    const p = t.parentId && byId.has(t.parentId) ? t.parentId : null;
    const list = children.get(p) ?? [];
    list.push(t);
    children.set(p, list);
  }
  for (const list of children.values()) list.sort((a, b) => a.name.localeCompare(b.name, "de", { sensitivity: "base" }));
  return { byId, children };
}

export function topicPath(idx: TopicIndex, id: string | null): Topic[] {
  const out: Topic[] = [];
  let cur = id ? idx.byId.get(id) : undefined;
  const seen = new Set<string>();
  while (cur && !seen.has(cur.id)) {
    seen.add(cur.id);
    out.unshift(cur);
    cur = cur.parentId ? idx.byId.get(cur.parentId) : undefined;
  }
  return out;
}

export function pathLabel(idx: TopicIndex, id: string | null, from = 0): string {
  if (!id) return "Unsortiert";
  return topicPath(idx, id)
    .slice(from)
    .map((t) => t.name)
    .join(" › ");
}

export function descendantIds(idx: TopicIndex, id: string): string[] {
  const out: string[] = [];
  const walk = (pid: string) => {
    for (const c of idx.children.get(pid) ?? []) {
      out.push(c.id);
      walk(c.id);
    }
  };
  walk(id);
  return out;
}

export function isAncestor(idx: TopicIndex, ancestorId: string, id: string | null): boolean {
  let cur = id ? idx.byId.get(id) : undefined;
  while (cur) {
    if (cur.id === ancestorId) return true;
    cur = cur.parentId ? idx.byId.get(cur.parentId) : undefined;
  }
  return false;
}

/** A topic counts as archived if it or any ancestor is archived. */
export function isTopicArchived(idx: TopicIndex, id: string | null): boolean {
  return topicPath(idx, id).some((t) => t.archived);
}

/** Find a topic by "A › B › C" path (case-insensitive). Returns null if any segment is missing. */
export function findTopicByPath(idx: TopicIndex, path: string): Topic | null {
  const parts = splitPath(path);
  let parent: string | null = null;
  let found: Topic | null = null;
  for (const p of parts) {
    const match: Topic | undefined = (idx.children.get(parent) ?? []).find((t) => t.name.toLowerCase() === p.toLowerCase());
    if (!match) return null;
    found = match;
    parent = match.id;
  }
  return found;
}

export function splitPath(path: string): string[] {
  return path
    .split(/\s*(?:›|>|\/)\s*/)
    .map((s) => s.trim())
    .filter(Boolean);
}

/* ---------------- entries ---------------- */

export function isOpenTask(e: Entry) {
  return e.kind === "aufgabe" && !e.done && !e.archived;
}

export function todayIso(d = new Date()): string {
  const z = new Date(d.getTime() - d.getTimezoneOffset() * 60000);
  return z.toISOString().slice(0, 10);
}

export function daysUntil(iso: string): number {
  const t = new Date(iso + "T00:00:00").getTime();
  const today = new Date(todayIso() + "T00:00:00").getTime();
  return Math.round((t - today) / DAY);
}

export function isOverdue(e: Entry) {
  return !!e.due && !e.done && daysUntil(e.due) < 0;
}

export function formatDue(iso: string): string {
  const d = daysUntil(iso);
  if (d === 0) return "heute";
  if (d === 1) return "morgen";
  if (d === -1) return "gestern";
  if (d < 0) return `${-d} T. überfällig`;
  if (d < 7) return new Date(iso + "T00:00:00").toLocaleDateString("de-DE", { weekday: "short", day: "numeric", month: "short" });
  return new Date(iso + "T00:00:00").toLocaleDateString("de-DE", { day: "numeric", month: "short" });
}

export function formatDate(ts: number): string {
  return new Date(ts).toLocaleDateString("de-DE", { day: "numeric", month: "short", year: "numeric" });
}

export function formatDateTime(ts: number): string {
  return new Date(ts).toLocaleString("de-DE", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
}

/** Strip a trailing "(MS2)"-style suffix if it equals one of the names on the topic path. */
export function displayTitle(title: string, pathNames: string[]): string {
  const m = /\s*\(([^()]{1,24})\)\s*$/.exec(title);
  if (m && pathNames.some((n) => n.toLowerCase() === m[1].trim().toLowerCase())) return title.slice(0, m.index);
  return title;
}

export type ThoughtSort = "newest" | "oldest" | "edited" | "alpha" | "custom";
export type TaskSort = "due" | ThoughtSort;

export const THOUGHT_SORT_LABEL: Record<ThoughtSort, string> = {
  newest: "Neueste zuerst",
  oldest: "Älteste zuerst",
  edited: "Zuletzt bearbeitet",
  alpha: "A–Z",
  custom: "Eigene Reihenfolge",
};
export const TASK_SORT_LABEL: Record<TaskSort, string> = { due: "Fälligkeit", ...THOUGHT_SORT_LABEL };

function baseCompare(sort: ThoughtSort | TaskSort, a: Entry, b: Entry): number {
  switch (sort) {
    case "due": {
      if (a.due && b.due) return a.due.localeCompare(b.due) || b.createdAt - a.createdAt;
      if (a.due) return -1;
      if (b.due) return 1;
      return b.createdAt - a.createdAt;
    }
    case "newest":
      return b.createdAt - a.createdAt;
    case "oldest":
      return a.createdAt - b.createdAt;
    case "edited":
      return b.updatedAt - a.updatedAt;
    case "alpha":
      return a.title.localeCompare(b.title, "de", { sensitivity: "base" });
    case "custom":
      return a.order - b.order || b.createdAt - a.createdAt;
  }
}

export function sortTasks(list: Entry[], sort: TaskSort): Entry[] {
  return [...list].sort((a, b) => (b.priority ?? 0) - (a.priority ?? 0) || baseCompare(sort, a, b));
}

export function sortThoughts(list: Entry[], sort: ThoughtSort): Entry[] {
  return [...list].sort((a, b) => Number(b.pinned) - Number(a.pinned) || baseCompare(sort, a, b));
}

/** Parse "Talos anbinden @MS2" -> { text: "Talos anbinden", assignee: "MS2" } */
export function parseAssigneeTag(text: string): { text: string; assignee: string | null } {
  const m = /(^|\s)@([A-Za-z0-9ÄÖÜäöü]{1,8})\b/.exec(text);
  if (!m) return { text, assignee: null };
  const cleaned = (text.slice(0, m.index) + text.slice(m.index + m[0].length)).replace(/\s{2,}/g, " ").trim();
  return { text: cleaned, assignee: m[2].toUpperCase() };
}

/** Assignee inherited from the folder path: nearest defaultAssignee, or a folder named like a known code. */
export function inheritedAssignee(idx: TopicIndex, topicId: string | null, assignees: string[]): string | null {
  const path = topicPath(idx, topicId).reverse();
  for (const t of path) {
    if (t.defaultAssignee) return t.defaultAssignee;
    const code = assignees.find((a) => a.toLowerCase() === t.name.trim().toLowerCase());
    if (code) return code;
  }
  return null;
}

export const URGENT_RE = /\b(dringend|asap|sofort|heute noch|eilig|urgent)\b|!!/i;

/** Colors offered for people (hues of the pill/avatar palette). */
export const ASSIGNEE_HUES: { hue: number; label: string }[] = [
  { hue: 220, label: "Blau" },
  { hue: 195, label: "Cyan" },
  { hue: 160, label: "Grün" },
  { hue: 100, label: "Oliv" },
  { hue: 60, label: "Gelb" },
  { hue: 30, label: "Orange" },
  { hue: 0, label: "Rot" },
  { hue: 340, label: "Pink" },
  { hue: 280, label: "Lila" },
  { hue: 250, label: "Indigo" },
];

export function assigneeHue(code: string, colors?: Record<string, number | string>): number {
  const set = colors?.[code];
  if (typeof set === "number") return set;
  let h = 0;
  for (const ch of code) h = (h * 31 + ch.charCodeAt(0)) % 360;
  const hues = [220, 160, 280, 30, 340, 195, 100, 250];
  return hues[h % hues.length];
}

/* ---------------- import from the Gedankenbuch web artifact (gedankenbuch.json) ---------------- */

type GbTopic = { id: string; kind?: string; name: string; parent?: string; summary?: string; summaryAt?: number; created?: number; archived?: boolean; archivedAt?: number; defAssignee?: string; deleted?: boolean };
type GbEntry = {
  id: string; kind?: string; type?: string; title?: string; text?: string; topic?: string; done?: boolean; doneAt?: number; due?: string;
  subs?: { id?: string; t?: string; d?: boolean }[]; prio?: boolean; assignee?: string; created?: number; updated?: number;
  raw?: string; pinned?: boolean; archived?: boolean; archivedAt?: number; ord?: number; deleted?: boolean;
};
type GbCollection<T> = T[] | Record<string, T> | undefined;

/** The artifact keeps its buckets either as arrays (export) or as objects keyed by id (localStorage "gedankenbuch-v1"). */
function gbList<T extends { id?: string }>(c: GbCollection<T>): T[] {
  if (Array.isArray(c)) return c.filter(Boolean);
  if (c && typeof c === "object") return Object.entries(c).map(([id, o]) => ({ ...o, id: o?.id ?? id }) as T).filter(Boolean);
  return [];
}

export function isGedankenbuchBackup(raw: unknown): boolean {
  const d = raw as Record<string, unknown> | null;
  if (!d || typeof d !== "object") return false;
  if (d.app === "Gedankenbuch") return true;
  // localStorage dump: objects keyed by id, with "arch"/"cfg" buckets.
  if ("arch" in d || "cfg" in d) return true;
  const entries = gbList(d.entries as GbCollection<GbEntry>);
  const topics = gbList(d.topics as GbCollection<GbTopic>);
  return entries.some((e) => "text" in e || "subs" in e || "topic" in e || e.type === "todo") || topics.some((t) => "parent" in t || t.kind === "topic");
}

const GB_BULLET = /^\s*[-•*]\s+/;

/** Converts a gedankenbuch.json (web artifact export, or its localStorage state) into Mindpalace data. */
export function fromGedankenbuch(raw: unknown, assignees: string[]): MindpalaceData {
  const d = raw as { topics?: GbCollection<GbTopic>; entries?: GbCollection<GbEntry>; archive?: GbCollection<GbEntry>; arch?: GbCollection<GbEntry>; cfg?: Record<string, { people?: string[] }> };
  const now = Date.now();
  const topics: Topic[] = gbList(d.topics)
    .filter((t) => t.id && t.name && !t.deleted)
    .map((t) => ({
      id: t.id,
      name: String(t.name),
      parentId: t.parent && t.parent !== t.id ? t.parent : null,
      archived: !!t.archived,
      archivedAt: t.archivedAt ?? null,
      defaultAssignee: t.defAssignee || null,
      summary: t.summary ? { text: t.summary, at: t.summaryAt ?? now } : null,
      icon: null,
      createdAt: t.created ?? now,
    }));
  const all = [...gbList(d.entries), ...[...gbList(d.archive), ...gbList(d.arch)].map((e) => ({ ...e, archived: true }))].filter(
    (e) => e.id && !e.deleted && e.kind !== "topic" && e.kind !== "config",
  );
  const codes = new Set(assignees);
  for (const p of d.cfg?.cfg_people?.people ?? []) if (typeof p === "string" && p.trim()) codes.add(p.trim());
  const seen = new Set<string>();
  const entries: Entry[] = all
    .filter((e) => (seen.has(e.id) ? false : (seen.add(e.id), true)))
    .map((e, i) => {
      const kind = e.type === "todo" ? "aufgabe" : "gedanke";
      const lines = String(e.text ?? "").split("\n");
      const bulletLines = lines.filter((l) => GB_BULLET.test(l)).map((l) => l.replace(GB_BULLET, "").trim()).filter(Boolean);
      const bodyLines = lines.filter((l) => !GB_BULLET.test(l));
      if (e.assignee) codes.add(e.assignee);
      return normalizeEntry(
        {
          id: e.id,
          kind,
          title: e.title ?? "",
          body: kind === "gedanke" ? bodyLines.join("\n").trim() : String(e.text ?? "").trim(),
          bullets: kind === "gedanke" ? bulletLines : [],
          topicId: e.topic || null,
          due: e.due || null,
          urgent: !!e.prio,
          done: !!e.done,
          doneAt: e.doneAt ?? null,
          subtasks: (e.subs ?? []).map((s) => ({ id: s.id ?? uid(), text: String(s.t ?? ""), done: !!s.d })),
          assignee: e.assignee || null,
          pinned: !!e.pinned,
          archived: !!e.archived,
          archivedAt: e.archivedAt ?? null,
          original: e.raw ?? "",
          createdAt: e.created ?? now,
          updatedAt: e.updated ?? e.created ?? now,
          order: typeof e.ord === "number" ? e.ord : i,
        },
        i,
      );
    });
  // Entries pointing at a topic that is not in the file land in "Unsortiert".
  const topicIds = new Set(topics.map((t) => t.id));
  for (const e of entries) if (e.topicId && !topicIds.has(e.topicId)) e.topicId = null;
  for (const t of topics) if (t.parentId && !topicIds.has(t.parentId)) t.parentId = null;
  return { ...emptyData(), topics, entries, assignees: [...codes] };
}
