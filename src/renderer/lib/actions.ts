import type { Entry, ImportSource, MindpalaceData, Priority, Recurrence, Topic } from "../../shared/api";
import { defaultRemindAt, formatReminder, nextOccurrence, shiftReminder } from "../../shared/reminders";
import { commit, getState, setUi, showToast } from "./store";
import { setView, type Selection } from "./view";
import { findSimilar } from "./search";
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
  priorityFields,
  splitPath,
  todayIso,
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
  priority?: Priority;
  subtasks?: string[];
  assignee?: string | null;
  original?: string;
  /** undefined = default reminder for tasks with a due date (settings), null = none. */
  remindAt?: number | null;
  recurrence?: Recurrence | null;
  source?: ImportSource | null;
  /** Related entries ("Verknüpfen"); the link is stored on both sides. */
  links?: string[];
}

/** Configured default reminder time ("" = off). */
export function defaultReminderTime(): string {
  const n = getState().settings?.notifications;
  return n && n.enabled ? n.defaultReminderTime : "";
}

/** Adds entries. Entries without a title are never stored; returns the new ids (same order as the kept items). */
export function addEntries(all: NewEntryInput[], label?: string): string[] {
  const items = all.filter((it) => it.title.trim());
  if (!items.length) {
    showToast("Ein Eintrag braucht einen Titel.");
    return [];
  }
  const ids: string[] = [];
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
        const id = uid();
        ids.push(id);
        const links = (it.links ?? []).filter((l) => entry(d, l));
        for (const l of links) {
          const other = entry(d, l)!;
          other.links = [...new Set([...(other.links ?? []), id])];
        }
        d.entries.push(
          normalizeEntry({
            id,
            links,
            kind: it.kind,
            title: it.title.trim(),
            body: it.body?.trim() ?? "",
            bullets: it.bullets ?? [],
            topicId,
            due: it.due ?? null,
            ...priorityFields(it.kind === "aufgabe" ? it.priority ?? (it.urgent ? 4 : 0) : 0),
            subtasks: (it.subtasks ?? []).filter((s) => s.trim()).map((s) => ({ id: uid(), text: s.trim(), done: false })),
            assignee,
            original: it.original ?? "",
            remindAt: it.remindAt !== undefined ? it.remindAt : it.kind === "aufgabe" ? defaultRemindAt(it.due, defaultReminderTime(), now) : null,
            recurrence: it.kind === "aufgabe" ? it.recurrence ?? null : null,
            source: it.source ?? null,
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
  return ids;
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

const PRIORITY_LABEL = ["Keine Priorität", "Niedrig", "Mittel", "Hoch", "Dringend"];

export function setPriority(id: string, p: Priority) {
  updateEntry(id, priorityFields(p), p ? `Priorität: ${PRIORITY_LABEL[p]}` : "Priorität entfernt");
}

export function toggleDone(id: string) {
  const e = getState().data.entries.find((x) => x.id === id);
  if (!e) return;
  // Recurring task checked off: the next occurrence is created in the same undo step.
  const repeat = !e.done && e.kind === "aufgabe" && e.recurrence ? nextOccurrence(e.due, e.recurrence, todayIso()) : null;
  const label = e.done
    ? `„${e.title}“ wieder geöffnet`
    : repeat
      ? `„${e.title}“ erledigt, nächste ${new Date(repeat + "T00:00:00").toLocaleDateString("de-DE", { weekday: "short", day: "numeric", month: "short" })}`
      : `„${e.title}“ erledigt`;
  commit(
    label,
    (d) => {
      const x = entry(d, id)!;
      x.done = !x.done;
      x.doneAt = x.done ? Date.now() : null;
      x.updatedAt = Date.now();
      if (repeat && x.recurrence) {
        const now = Date.now();
        d.entries.push(
          normalizeEntry({
            ...structuredClone(x),
            id: uid(),
            done: false,
            doneAt: null,
            due: repeat,
            remindAt: shiftReminder(x.remindAt, x.due, repeat, defaultReminderTime(), now),
            subtasks: x.subtasks.map((s) => ({ id: uid(), text: s.text, done: false })),
            pinned: false,
            createdAt: now,
            updatedAt: now,
          }),
        );
        // The rule moves on to the new occurrence, so reopening this one does not duplicate it.
        x.recurrence = null;
      }
    },
    { toast: !!repeat },
  );
}

/** Sets or clears an entry's reminder. */
export function setReminder(id: string, at: number | null) {
  const e = getState().data.entries.find((x) => x.id === id);
  if (!e) return;
  commit(
    at ? `Erinnerung ${formatReminder(at)}` : `Erinnerung für „${e.title}“ entfernt`,
    (d) => {
      const x = entry(d, id);
      if (!x) return;
      x.remindAt = at;
      x.updatedAt = Date.now();
    },
    { toast: true },
  );
}

/** Applies a click on a reminder notification's "Erledigt" (no-op if already done). */
export function completeFromReminder(id: string) {
  const e = getState().data.entries.find((x) => x.id === id);
  if (!e) return;
  if (e.kind === "aufgabe" && !e.done) toggleDone(id);
  else if (e.kind === "gedanke") setReminder(id, null);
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

export function setTopicIcon(id: string, icon: string | null) {
  commit(icon ? "Symbol geändert" : "Symbol entfernt", (d) => {
    const t = topic(d, id);
    if (t) t.icon = icon;
  });
}

/** Summary of a non-topic view ("all", "unsorted", "assignee:MF"). */
export function setViewSummary(key: string, text: string | null) {
  commit(text ? "Zusammenfassung erstellt" : "Zusammenfassung entfernt", (d) => {
    const map = { ...(d.viewSummaries ?? {}) };
    if (text) map[key] = { text, at: Date.now() };
    else delete map[key];
    d.viewSummaries = map;
  }, { toast: !text });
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

/** Removes a person. With `unassign`, their tasks lose the code too (else they keep it). */
export function removeAssignee(code: string, unassign = false) {
  commit(unassign ? `Bearbeiter ${code} gelöscht` : `Bearbeiter ${code} aus der Liste entfernt`, (d) => {
    d.assignees = d.assignees.filter((a) => a !== code);
    if (d.assigneeColors) delete d.assigneeColors[code];
    if (d.assigneeInfo) delete d.assigneeInfo[code];
    if (!unassign) return;
    for (const e of [...d.entries, ...d.trash.map((t) => t.entry).filter((x): x is Entry => !!x)]) if (e.assignee === code) e.assignee = null;
    for (const t of d.topics) if (t.defaultAssignee === code) t.defaultAssignee = null;
  }, { toast: true });
}

/** Renames a person everywhere: list, tasks (also in the trash), folder defaults, color. Returns false if the name is taken. */
export function renameAssignee(from: string, to: string): boolean {
  const next = to.trim().replace(/^@/, "").toUpperCase();
  if (!next || next === from) return true;
  if (!/^[A-Z0-9ÄÖÜ]{1,8}$/.test(next)) {
    showToast("Ein Kürzel hat 1 bis 8 Buchstaben oder Ziffern.");
    return false;
  }
  if (getState().data.assignees.includes(next)) {
    showToast(`${next} gibt es schon.`);
    return false;
  }
  commit(`${from} in ${next} umbenannt`, (d) => {
    d.assignees = d.assignees.map((a) => (a === from ? next : a));
    if (!d.assignees.includes(next)) d.assignees.push(next);
    for (const e of [...d.entries, ...d.trash.map((t) => t.entry).filter((x): x is Entry => !!x)]) if (e.assignee === from) e.assignee = next;
    for (const t of d.topics) if (t.defaultAssignee === from) t.defaultAssignee = next;
    if (d.assigneeColors && from in d.assigneeColors) {
      d.assigneeColors[next] = d.assigneeColors[from];
      delete d.assigneeColors[from];
    }
    if (d.assigneeInfo && from in d.assigneeInfo) {
      d.assigneeInfo[next] = d.assigneeInfo[from];
      delete d.assigneeInfo[from];
    }
  }, { toast: true });
  return true;
}

/** Full name and other names of a person ("Lena Krüger", aliases "Leni"). Empty values remove the info. */
export function setAssigneeInfo(code: string, name: string, aliases: string[]) {
  const clean = { name: name.trim().replace(/\s+/g, " "), aliases: [...new Set(aliases.map((a) => a.trim()).filter(Boolean))] };
  // The editor saves on close; after a rename or delete the old code is gone and must not come back.
  if (!getState().data.assignees.includes(code)) return;
  const cur = getState().data.assigneeInfo?.[code];
  if ((cur?.name ?? "") === clean.name && (cur?.aliases ?? []).join("|") === clean.aliases.join("|")) return;
  commit(clean.name ? `Name von ${code}: ${clean.name}` : `Name von ${code} entfernt`, (d) => {
    const next = { ...(d.assigneeInfo ?? {}) };
    if (clean.name || clean.aliases.length) next[code] = clean;
    else delete next[code];
    d.assigneeInfo = next;
  });
}

export function setAssigneeColor(code: string, hue: number | string) {
  commit(`Farbe von ${code} geändert`, (d) => {
    d.assigneeColors = { ...(d.assigneeColors ?? {}), [code]: hue };
  });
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

/* ---------------- links, merge, duplicates ---------------- */

/** Links two entries (symmetric). */
export function linkEntries(a: string, b: string) {
  if (a === b) return;
  const s = getState().data;
  const ea = s.entries.find((x) => x.id === a);
  const eb = s.entries.find((x) => x.id === b);
  if (!ea || !eb) return;
  commit(`„${ea.title}“ mit „${eb.title}“ verknüpft`, (d) => {
    const x = entry(d, a)!,
      y = entry(d, b)!;
    x.links = [...new Set([...(x.links ?? []), b])];
    y.links = [...new Set([...(y.links ?? []), a])];
  }, { toast: true });
}

export function unlinkEntries(a: string, b: string) {
  commit("Verknüpfung entfernt", (d) => {
    const x = entry(d, a),
      y = entry(d, b);
    if (x) x.links = (x.links ?? []).filter((l) => l !== b);
    if (y) y.links = (y.links ?? []).filter((l) => l !== a);
  }, { toast: true });
}

/**
 * Applies a merge patch (see merge.mergePatch) to `targetId` as one undoable step. When `sourceId`
 * is an existing entry it goes to the trash and links pointing at it are moved to the target.
 */
export function applyMerge(targetId: string, patch: Partial<Entry>, sourceId?: string) {
  const t = getState().data.entries.find((x) => x.id === targetId);
  if (!t) return;
  commit(`In „${patch.title ?? t.title}“ zusammengeführt`, (d) => {
    const x = entry(d, targetId);
    if (!x) return;
    Object.assign(x, patch);
    if (x.assignee && !d.assignees.includes(x.assignee)) d.assignees.push(x.assignee);
    if (!sourceId) return;
    const i = d.entries.findIndex((e) => e.id === sourceId);
    if (i >= 0) {
      const [removed] = d.entries.splice(i, 1);
      d.trash.push({ id: uid(), deletedAt: Date.now(), type: "entry", entry: removed });
    }
    for (const e of d.entries) {
      if (!(e.links ?? []).includes(sourceId)) continue;
      e.links = e.links.filter((l) => l !== sourceId);
      if (e.id !== targetId && !e.links.includes(targetId)) {
        e.links.push(targetId);
        if (!x.links.includes(e.id)) x.links.push(e.id);
      }
    }
    x.links = x.links.filter((l) => l !== sourceId && l !== targetId);
    d.ignoredDuplicates = d.ignoredDuplicates.filter((k) => !k.split("|").includes(sourceId));
  }, { toast: true });
}

/**
 * After entries were added without the proposal step (direct save, sidebar): if one of them
 * looks like an existing entry, say so in the toast and offer "Verknüpfen" (undo stays available
 * through the sidebar / Strg+Z).
 */
export function notifySimilar(ids: string[]) {
  const data = getState().data;
  const idx = indexTopics(data.topics);
  for (const id of ids) {
    const e = data.entries.find((x) => x.id === id);
    if (!e) continue;
    const hit = findSimilar(e, data, { exclude: ids, limit: 1 })[0];
    if (!hit) continue;
    showToast(`„${e.title}“ angelegt. Ähnlich: ‚${hit.entry.title}‘ (${pathLabel(idx, hit.entry.topicId)})`, {
      undo: true,
      action: { label: "Verknüpfen", run: () => linkEntries(id, hit.entry.id) },
      ms: 10000,
    });
    return;
  }
}

/** "Ignorieren" on a duplicate pair: remembered in the data file. */
export function ignoreDuplicates(keys: string[]) {
  commit(keys.length === 1 ? "Duplikat-Hinweis ignoriert" : `${keys.length} Duplikat-Hinweise ignoriert`, (d) => {
    d.ignoredDuplicates = [...new Set([...(d.ignoredDuplicates ?? []), ...keys])];
  }, { toast: true });
}

/** Shows an entry in the list: selects its folder (or archive / Unsortiert), expands and flashes it. */
export function jumpToEntry(id: string): boolean {
  const s = getState().data;
  const e = s.entries.find((x) => x.id === id);
  if (!e) {
    showToast("Dieser Eintrag existiert nicht mehr.");
    return false;
  }
  const idx = indexTopics(s.topics);
  const archived = e.archived || isTopicArchived(idx, e.topicId);
  const sel: Selection = archived ? { type: "archive", topicId: e.topicId } : e.topicId ? { type: "topic", id: e.topicId } : { type: "unsorted" };
  setView((v) => ({ sel, chatOpen: false, staleOnly: false, search: "", filter: "all", assignee: null, focusEntry: id, expanded: { ...v.expanded, [id]: true } }));
  if (e.kind === "aufgabe" && e.done) setUi({ doneOpen: true });
  return true;
}
