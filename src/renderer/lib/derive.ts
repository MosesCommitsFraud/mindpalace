import type { Entry, MindpalaceData, Topic } from "../../shared/api";
import { DAY, descendantIds, indexTopics, isOpenTask, isTopicArchived, type TopicIndex } from "./model";
import type { ViewState } from "./view";

export interface Derived {
  idx: TopicIndex;
  /** topicId -> archived (self or ancestor) */
  archivedTopic: (id: string | null) => boolean;
  /** Entries that are visible in the normal (non-archive) views. */
  active: Entry[];
  /** Per topic aggregated (subtree) counts over active entries. */
  agg: Map<string, { open: number; urgent: number; thoughts: number; done: number; subfolders: number }>;
}

export function derive(data: MindpalaceData): Derived {
  const idx = indexTopics(data.topics);
  const archCache = new Map<string | null, boolean>();
  const archivedTopic = (id: string | null) => {
    if (!archCache.has(id)) archCache.set(id, isTopicArchived(idx, id));
    return archCache.get(id)!;
  };
  const active = data.entries.filter((e) => !e.archived && !archivedTopic(e.topicId));
  const agg = new Map<string, { open: number; urgent: number; thoughts: number; done: number; subfolders: number }>();
  for (const t of data.topics) agg.set(t.id, { open: 0, urgent: 0, thoughts: 0, done: 0, subfolders: 0 });
  for (const e of active) {
    let cur: Topic | undefined = e.topicId ? idx.byId.get(e.topicId) : undefined;
    const seen = new Set<string>();
    while (cur && !seen.has(cur.id)) {
      seen.add(cur.id);
      const a = agg.get(cur.id)!;
      if (e.kind === "gedanke") a.thoughts++;
      else if (e.done) a.done++;
      else {
        a.open++;
        if (e.urgent) a.urgent++;
      }
      cur = cur.parentId ? idx.byId.get(cur.parentId) : undefined;
    }
  }
  for (const t of data.topics) {
    if (archivedTopic(t.id)) continue;
    agg.get(t.id)!.subfolders = descendantIds(idx, t.id).filter((id) => !archivedTopic(id)).length;
  }
  return { idx, archivedTopic, active, agg };
}

export function matchesSearch(e: Entry, q: string): boolean {
  const hay = [e.title, e.body, e.original, e.assignee ?? "", ...e.bullets, ...e.subtasks.map((s) => s.text)].join("\n").toLowerCase();
  return q
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .every((w) => hay.includes(w));
}

export function isStale(e: Entry, days: number) {
  return e.kind === "gedanke" && !e.pinned && !e.archived && Date.now() - e.updatedAt > days * DAY;
}

/** The entry set the main list works on, before kind filter. */
export function baseEntries(data: MindpalaceData, d: Derived, v: ViewState, staleDays: number): Entry[] {
  const { sel } = v;
  let list: Entry[];
  if (v.search.trim()) {
    const pool = v.searchArchive ? data.entries : d.active;
    return pool.filter((e) => matchesSearch(e, v.search.trim()));
  }
  switch (sel.type) {
    case "all":
      list = d.active;
      break;
    case "topic": {
      const ids = new Set([sel.id, ...descendantIds(d.idx, sel.id)]);
      list = d.active.filter((e) => e.topicId && ids.has(e.topicId));
      break;
    }
    case "unsorted":
      list = d.active.filter((e) => !e.topicId);
      break;
    case "assignee":
      list = d.active.filter((e) => e.kind === "aufgabe" && e.assignee === sel.code);
      break;
    case "people":
      list = d.active.filter((e) => e.kind === "aufgabe");
      break;
    case "archive": {
      const archivedAll = data.entries.filter((e) => e.archived || d.archivedTopic(e.topicId));
      if (!sel.topicId) list = archivedAll;
      else {
        const ids = new Set([sel.topicId, ...descendantIds(d.idx, sel.topicId)]);
        list = archivedAll.filter((e) => e.topicId && ids.has(e.topicId));
      }
      break;
    }
    case "trash":
      list = [];
      break;
  }
  if (v.staleOnly) list = list.filter((e) => isStale(e, staleDays));
  return list;
}

export function applyFilters(list: Entry[], v: ViewState): Entry[] {
  let out = list;
  if (v.filter === "gedanken") out = out.filter((e) => e.kind === "gedanke");
  else if (v.filter === "offen") out = out.filter(isOpenTask);
  else if (v.filter === "erledigt") out = out.filter((e) => e.kind === "aufgabe" && e.done);
  if (v.assignee === "__none") out = out.filter((e) => e.kind === "aufgabe" && !e.assignee);
  else if (v.assignee) out = out.filter((e) => e.kind === "aufgabe" && e.assignee === v.assignee);
  return out;
}

export function stats(list: Entry[]) {
  let open = 0,
    urgent = 0,
    thoughts = 0,
    done = 0,
    dueSoon = 0,
    overdue = 0;
  const now = Date.now();
  for (const e of list) {
    if (e.kind === "gedanke") thoughts++;
    else if (e.done) done++;
    else {
      open++;
      if (e.urgent) urgent++;
      if (e.due) {
        const diff = new Date(e.due + "T23:59:59").getTime() - now;
        if (diff < 0) overdue++;
        else if (diff < 7 * DAY) dueSoon++;
      }
    }
  }
  return { open, urgent, thoughts, done, dueSoon, overdue };
}

/** Archive tree: topics that are archived themselves or contain archived entries in their subtree. */
export function archiveTree(data: MindpalaceData, d: Derived): Set<string> {
  const show = new Set<string>();
  const mark = (id: string | null) => {
    let cur = id ? d.idx.byId.get(id) : undefined;
    while (cur && !show.has(cur.id)) {
      show.add(cur.id);
      cur = cur.parentId ? d.idx.byId.get(cur.parentId) : undefined;
    }
  };
  for (const t of data.topics) if (t.archived) {
    mark(t.id);
    for (const c of descendantIds(d.idx, t.id)) show.add(c);
  }
  for (const e of data.entries) if (e.archived) mark(e.topicId);
  return show;
}

let lastData: MindpalaceData | null = null;
let lastDerived: Derived | null = null;
/** Memoized derive() keyed on the data object identity (data is immutable between commits). */
export function derived(data: MindpalaceData): Derived {
  if (data !== lastData) {
    lastData = data;
    lastDerived = derive(data);
  }
  return lastDerived!;
}
