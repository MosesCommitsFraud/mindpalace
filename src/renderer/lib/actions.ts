import type { Entry, MindpalaceData, Topic } from "../../shared/api";
import { commit, getState, showToast } from "./store";
import {
  descendantIds,
  findTopicByPath,
  indexTopics,
  inheritedAssignee,
  isAncestor,
  isOpenTask,
  isTopicArchived,
  normalizeEntry,
  pathLabel,
  splitPath,
  topicPath,
  uid,
} from "./model";

/* ---------------- low-level helpers on a draft ---------------- */

function entry(d: MindpalaceData, id: string): Entry | undefined {
  return d.entries.find((e) => e.id === id);
}

function topic(d: MindpalaceData, id: string): Topic | undefined {
  return d.topics.find((t) => t.id === id);
}

/** Make sure a topic and all its ancestors are not archived (a new entry landed in it). */
function unarchivePath(d: MindpalaceData, topicId: string | null) {
  const idx = indexTopics(d.topics);
  for (const t of topicPath(idx, topicId)) {
    const real = topic(d, t.id);
    if (real?.archived) {
      real.archived = false;
      real.archivedAt = null;
    }
  }
}

/** Create topics along "A › B › C" under parentId; returns the leaf id. */
export function ensureTopicPathDraft(d: MindpalaceData, path: string, parentId: string | null = null): string | null {
  const parts = splitPath(path);
  let parent = parentId;
  for (const name of parts) {
    let t = d.topics.find((x) => (x.parentId ?? null) === parent && x.name.toLowerCase() === name.toLowerCase());
    if (!t) {
      t = { id: uid(), name, parentId: parent, archived: false, archivedAt: null, defaultAssignee: null, summary: null, createdAt: Date.now() };
      d.topics.push(t);
    }
    parent = t.id;
  }
  return parent;
}

function nextOrder(d: MindpalaceData, topicId: string | null): number {
  const orders = d.entries.filter((e) => e.topicId === topicId).map((e) => e.order);
  return orders.length ? Math.min(...orders) - 1 : 0;
}

/* ---------------- entries ---------------- */

export interface NewEntryInput {
  kind: Entry["kind"];
  title: string;
  body?: string;
  bullets?: string[];
  topicId?: string | null;
  topicPath?: string | null; // used when topicId missing: created if needed
  due?: string | null;
  urgent?: boolean;
  subtasks?: string[];
  assignee?: string | null;
  original?: string;
}

export function addEntries(items: NewEntryInput[], label?: string) {
  commit(
    label ?? (items.length === 1 ? `„${items[0].title}“ angelegt` : `${items.length} Einträge angelegt`),
    (d) => {
      for (const it of items) {
        let topicId = it.topicId ?? null;
        if (!topicId && it.topicPath) topicId = ensureTopicPathDraft(d, it.topicPath);
        const idx = indexTopics(d.topics);
        let assignee = it.kind === "aufgabe" ? it.assignee ?? inheritedAssignee(idx, topicId, d.assignees) : null;
        if (assignee && !d.assignees.includes(assignee)) d.assignees.push(assignee);
        const now = Date.now();
        d.entries.push(
          normalizeEntry({
            id: uid(),
            kind: it.kind,
            title: it.title.trim(),
            body: it.body?.trim() ?? "",
            bullets: it.bullets ?? [],
            topicId,
            due: it.due ?? null,
            urgent: !!it.urgent,
            subtasks: (it.subtasks ?? []).filter((s) => s.trim()).map((s) => ({ id: uid(), text: s.trim(), done: false })),
            assignee,
            original: it.original ?? "",
            createdAt: now,
            updatedAt: now,
            order: nextOrder(d, topicId),
          }),
        );
        unarchivePath(d, topicId);
      }
    },
    { toast: true },
  );
}

export function updateEntry(id: string, patch: Partial<Entry>, label = "Eintrag bearbeitet") {
  commit(label, (d) => {
    const e = entry(d, id);
    if (!e) return;
    Object.assign(e, patch, { updatedAt: Date.now() });
    if (e.kind === "gedanke") e.assignee = null;
    if (e.assignee && !d.assignees.includes(e.assignee)) d.assignees.push(e.assignee);
  });
}

export function toggleDone(id: string) {
  const e = getState().data.entries.find((x) => x.id === id);
  if (!e) return;
  commit(e.done ? `„${e.title}“ wieder geöffnet` : `„${e.title}“ erledigt`, (d) => {
    const x = entry(d, id)!;
    x.done = !x.done;
    x.doneAt = x.done ? Date.now() : null;
    x.updatedAt = Date.now();
  });
}

export function addSubtask(id: string, text: string) {
  const { text: clean } = { text: text.trim() };
  if (!clean) return;
  commit(`Unteraufgabe „${clean}“`, (d) => {
    const e = entry(d, id);
    if (!e) return;
    e.subtasks.push({ id: uid(), text: clean, done: false });
    e.updatedAt = Date.now();
  });
}

export function addSubtasks(id: string, texts: string[]) {
  commit(`${texts.length} Unteraufgaben vorgeschlagen`, (d) => {
    const e = entry(d, id);
    if (!e) return;
    for (const t of texts) if (t.trim()) e.subtasks.push({ id: uid(), text: t.trim(), done: false });
    e.updatedAt = Date.now();
  });
}

export function toggleSubtask(id: string, subId: string): boolean {
  let allDone = false;
  commit("Unteraufgabe abgehakt", (d) => {
    const e = entry(d, id);
    const s = e?.subtasks.find((x) => x.id === subId);
    if (!e || !s) return;
    s.done = !s.done;
    e.updatedAt = Date.now();
    allDone = s.done && e.subtasks.every((x) => x.done) && !e.done;
  });
  return allDone;
}

export function updateSubtask(id: string, subId: string, text: string) {
  commit("Unteraufgabe bearbeitet", (d) => {
    const s = entry(d, id)?.subtasks.find((x) => x.id === subId);
    if (s) s.text = text;
  });
}

export function deleteSubtask(id: string, subId: string) {
  commit("Unteraufgabe gelöscht", (d) => {
    const e = entry(d, id);
    if (e) e.subtasks = e.subtasks.filter((s) => s.id !== subId);
  }, { toast: true });
}

export function moveEntry(id: string, topicId: string | null) {
  const s = getState();
  const e = s.data.entries.find((x) => x.id === id);
  if (!e || e.topicId === topicId) return;
  const idx = indexTopics(s.data.topics);
  commit(`„${e.title}“ nach ${pathLabel(idx, topicId)} verschoben`, (d) => {
    const x = entry(d, id)!;
    x.topicId = topicId;
    x.order = nextOrder(d, topicId);
    x.updatedAt = Date.now();
    unarchivePath(d, topicId);
  }, { toast: true });
}

/** Persist a custom order for a set of entries (given in their new order). */
export function reorderEntries(ids: string[]) {
  commit("Reihenfolge geändert", (d) => {
    ids.forEach((id, i) => {
      const e = entry(d, id);
      if (e) e.order = i;
    });
  }, { toast: true });
}

export function trashEntry(id: string) {
  const e = getState().data.entries.find((x) => x.id === id);
  if (!e) return;
  commit(`„${e.title}“ in den Papierkorb`, (d) => {
    const i = d.entries.findIndex((x) => x.id === id);
    const [removed] = d.entries.splice(i, 1);
    d.trash.push({ id: uid(), deletedAt: Date.now(), type: "entry", entry: removed });
  }, { toast: true });
}

export function archiveEntries(ids: string[], label?: string) {
  if (!ids.length) return;
  commit(label ?? (ids.length === 1 ? "Eintrag archiviert" : `${ids.length} Einträge archiviert`), (d) => {
    for (const id of ids) {
      const e = entry(d, id);
      if (e) {
        e.archived = true;
        e.archivedAt = Date.now();
        e.pinned = false;
      }
    }
  }, { toast: true });
}

export function unarchiveEntry(id: string) {
  commit("Eintrag zurückgeholt", (d) => {
    const e = entry(d, id);
    if (!e) return;
    e.archived = false;
    e.archivedAt = null;
    unarchivePath(d, e.topicId);
  }, { toast: true });
}

/* ---------------- topics ---------------- */

export function createTopic(name: string, parentId: string | null): string {
  const id = uid();
  const clean = name.trim();
  commit(`Thema „${clean}“ angelegt`, (d) => {
    d.topics.push({ id, name: clean, parentId, archived: false, archivedAt: null, defaultAssignee: null, summary: null, createdAt: Date.now() });
    unarchivePath(d, parentId);
  });
  return id;
}

export function renameTopic(id: string, name: string) {
  commit(`Thema in „${name}“ umbenannt`, (d) => {
    const t = topic(d, id);
    if (t) t.name = name.trim();
  });
}

export function moveTopic(id: string, parentId: string | null): boolean {
  const s = getState();
  const idx = indexTopics(s.data.topics);
  const t = idx.byId.get(id);
  if (!t || t.parentId === parentId || id === parentId) return false;
  if (parentId && isAncestor(idx, id, parentId)) {
    showToast("Ein Thema kann nicht in seinen eigenen Unterordner verschoben werden.");
    return false;
  }
  commit(`„${t.name}“ nach ${parentId ? pathLabel(idx, parentId) : "oberste Ebene"} verschoben`, (d) => {
    topic(d, id)!.parentId = parentId;
  }, { toast: true });
  return true;
}

export function setTopicDefaultAssignee(id: string, code: string | null) {
  commit(code ? `Standard-Bearbeiter ${code}` : "Standard-Bearbeiter entfernt", (d) => {
    const t = topic(d, id);
    if (t) t.defaultAssignee = code;
  });
}

export function setTopicSummary(id: string, text: string | null) {
  commit(text ? "Zusammenfassung erstellt" : "Zusammenfassung entfernt", (d) => {
    const t = topic(d, id);
    if (t) t.summary = text ? { text, at: Date.now() } : null;
  }, { toast: !text });
}

/** Delete a topic into the trash. Its children and entries move up one level. */
export function trashTopic(id: string) {
  const s = getState();
  const t = s.data.topics.find((x) => x.id === id);
  if (!t) return;
  const movedT = s.data.topics.filter((x) => x.parentId === id).map((x) => x.id);
  const movedE = s.data.entries.filter((x) => x.topicId === id).map((x) => x.id);
  const extra = movedT.length + movedE.length;
  commit(`„${t.name}“ in den Papierkorb${extra ? ` (+${extra})` : ""}`, (d) => {
    const i = d.topics.findIndex((x) => x.id === id);
    const [removed] = d.topics.splice(i, 1);
    for (const c of d.topics) if (c.parentId === id) c.parentId = removed.parentId;
    for (const e of d.entries) if (e.topicId === id) e.topicId = removed.parentId;
    d.trash.push({ id: uid(), deletedAt: Date.now(), type: "topic", topic: removed, movedTopicIds: movedT, movedEntryIds: movedE });
  }, { toast: true });
}

function restoreTrashDraft(d: MindpalaceData, trashId: string) {
  const i = d.trash.findIndex((x) => x.id === trashId);
  if (i < 0) return;
  const [item] = d.trash.splice(i, 1);
  if (item.type === "topic" && item.topic) {
    const t = item.topic;
    // Parent itself in the trash? bring it back first.
    if (t.parentId && !topic(d, t.parentId)) {
      const parentItem = d.trash.find((x) => x.type === "topic" && x.topic?.id === t.parentId);
      if (parentItem) restoreTrashDraft(d, parentItem.id);
      else t.parentId = null;
    }
    d.topics.push(t);
    for (const cid of item.movedTopicIds ?? []) {
      const c = topic(d, cid);
      if (c) c.parentId = t.id;
    }
    for (const eid of item.movedEntryIds ?? []) {
      const e = entry(d, eid);
      if (e) e.topicId = t.id;
    }
  } else if (item.entry) {
    const e = item.entry;
    if (e.topicId && !topic(d, e.topicId)) {
      const parentItem = d.trash.find((x) => x.type === "topic" && x.topic?.id === e.topicId);
      if (parentItem) restoreTrashDraft(d, parentItem.id);
      else e.topicId = null;
    }
    d.entries.push(e);
    unarchivePath(d, e.topicId);
  }
}

export function restoreTrash(trashId: string) {
  commit("Aus dem Papierkorb wiederhergestellt", (d) => restoreTrashDraft(d, trashId), { toast: true });
}

export function purgeTrash(trashId: string) {
  commit("Endgültig gelöscht", (d) => {
    d.trash = d.trash.filter((x) => x.id !== trashId);
  }, { toast: true });
}

export function emptyTrash() {
  const n = getState().data.trash.length;
  commit(`Papierkorb geleert (${n})`, (d) => {
    d.trash = [];
  }, { toast: true });
}

/**
 * Archive a folder. Without open tasks the whole folder (with subfolders) moves to the archive tree.
 * With open tasks only thoughts and finished tasks are archived; the folder stays visible.
 */
export function archiveTopic(id: string) {
  const s = getState();
  const idx = indexTopics(s.data.topics);
  const t = idx.byId.get(id);
  if (!t) return;
  const ids = new Set([id, ...descendantIds(idx, id)]);
  const inFolder = s.data.entries.filter((e) => e.topicId && ids.has(e.topicId));
  const hasOpen = inFolder.some(isOpenTask);
  if (hasOpen) {
    const toArchive = inFolder.filter((e) => !e.archived && (e.kind === "gedanke" || e.done)).map((e) => e.id);
    archiveEntries(toArchive, `Gedanken & Erledigtes in „${t.name}“ archiviert (${toArchive.length})`);
  } else {
    commit(`Ordner „${t.name}“ archiviert`, (d) => {
      const x = topic(d, id)!;
      x.archived = true;
      x.archivedAt = Date.now();
    }, { toast: true });
  }
}

export function unarchiveTopic(id: string) {
  const s = getState();
  const idx = indexTopics(s.data.topics);
  const t = idx.byId.get(id);
  if (!t) return;
  const ids = new Set([id, ...descendantIds(idx, id)]);
  commit(`Ordner „${t.name}“ zurückgeholt`, (d) => {
    unarchivePath(d, id);
    for (const x of d.topics) if (ids.has(x.id)) {
      x.archived = false;
      x.archivedAt = null;
    }
    for (const e of d.entries) if (e.topicId && ids.has(e.topicId) && e.archived) {
      e.archived = false;
      e.archivedAt = null;
    }
  }, { toast: true });
}

export function folderHasOpenTasks(id: string): boolean {
  const s = getState();
  const idx = indexTopics(s.data.topics);
  const ids = new Set([id, ...descendantIds(idx, id)]);
  return s.data.entries.some((e) => e.topicId && ids.has(e.topicId) && isOpenTask(e));
}

/** Folder whose visible contents are now empty but which still holds archived entries. */
export function folderOnlyArchived(id: string): boolean {
  const s = getState();
  const idx = indexTopics(s.data.topics);
  if (isTopicArchived(idx, id)) return false;
  const ids = new Set([id, ...descendantIds(idx, id)]);
  const inFolder = s.data.entries.filter((e) => e.topicId && ids.has(e.topicId));
  return inFolder.length > 0 && inFolder.every((e) => e.archived);
}

/* ---------------- assignees ---------------- */

export function addAssignee(code: string) {
  const c = code.trim().toUpperCase();
  if (!c || getState().data.assignees.includes(c)) return;
  commit(`Bearbeiter ${c} angelegt`, (d) => {
    d.assignees.push(c);
  });
}

export function removeAssignee(code: string) {
  commit(`Bearbeiter ${code} aus der Liste entfernt`, (d) => {
    d.assignees = d.assignees.filter((a) => a !== code);
  }, { toast: true });
}

/** Tasks without assignee that live in a folder named like an assignee code. */
export function adoptableAssignees(data: MindpalaceData): { id: string; code: string }[] {
  const idx = indexTopics(data.topics);
  const out: { id: string; code: string }[] = [];
  for (const e of data.entries) {
    if (e.kind !== "aufgabe" || e.assignee || e.archived) continue;
    const code = inheritedAssignee(idx, e.topicId, data.assignees);
    if (code) out.push({ id: e.id, code });
  }
  return out;
}

export function adoptAssignees() {
  const list = adoptableAssignees(getState().data);
  commit(`Bearbeiter für ${list.length} Aufgaben übernommen`, (d) => {
    for (const { id, code } of list) {
      const e = entry(d, id);
      if (e) e.assignee = code;
    }
    d.assigneeAdoptionDismissed = true;
  }, { toast: true });
}

export function dismissAssigneeAdoption() {
  commit("Hinweis ausgeblendet", (d) => {
    d.assigneeAdoptionDismissed = true;
  });
}

export function snoozeStaleHint(key: string, days = 14) {
  commit("Hinweis für 14 Tage ausgeblendet", (d) => {
    d.snoozedStaleHint[key] = Date.now() + days * 86_400_000;
  });
}

export { findTopicByPath };
