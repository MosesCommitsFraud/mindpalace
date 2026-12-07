// Main window side of the quick-capture window ("Schnellerfassung"): the main window owns the data,
// so a capture arrives here via IPC, is saved raw at once, then formulated in the background and the
// AI's first proposal is applied to the saved entry (further proposals become extra entries).
import type { QuickCapturePayload } from "../../shared/api";
import { addEntries, ensureTopicPathDraft } from "./actions";
import { buildFormulatePrompt, FORMULATE_SCHEMA, resolveFormulated, runAi, type FormulatedEntry } from "./ai";
import { findTopicByPath, indexTopics, inheritedAssignee, parseAssigneeTag, uid, URGENT_RE } from "./model";
import { commit, getState, showToast } from "./store";

/** Raw entry like "Direkt speichern": assignee tag → task, else thought. */
function rawEntry(note: string, topicId: string | null) {
  const { text: clean, assignee } = parseAssigneeTag(note);
  const lines = clean.split("\n");
  const first = lines[0].trim();
  const long = first.length > 90;
  const kind = assignee ? ("aufgabe" as const) : ("gedanke" as const);
  return {
    kind,
    title: long ? first.slice(0, 87) + " …" : first,
    body: lines.length > 1 || long ? clean : "",
    topicId,
    urgent: kind === "aufgabe" && URGENT_RE.test(note),
    assignee: kind === "aufgabe" ? assignee : null,
    original: note,
  };
}

const handled = new Set<number>();

export async function handleQuickCapture(p: QuickCapturePayload): Promise<void> {
  const note = p.text.trim();
  if (!note || handled.has(p.at)) return;
  handled.add(p.at);
  const state = getState();
  const topicId = p.topicId && state.data.topics.some((t) => t.id === p.topicId) ? p.topicId : null;
  const [id] = addEntries([rawEntry(note, topicId)], "Schnellerfassung gespeichert");
  if (!id) return;
  const settings = state.settings;
  const provider = settings?.activeProvider ?? "claude";
  if (!settings?.providers[provider]?.enabled) return;
  const savedAt = getState().data.entries.find((e) => e.id === id)?.updatedAt ?? 0;

  let proposals: FormulatedEntry[];
  try {
    const prompt = buildFormulatePrompt({ note, data: getState().data, topicId });
    const res = await runAi<{ entries: FormulatedEntry[] }>("formulate", prompt, FORMULATE_SCHEMA);
    proposals = resolveFormulated(res.entries ?? [], getState().data).filter((x) => x.title?.trim()).slice(0, 8);
  } catch (e) {
    showToast(`Schnellerfassung gespeichert, Ausformulieren fehlgeschlagen: ${(e as Error).message}`, { ms: 10000 });
    return;
  }
  if (!proposals.length) return;
  const current = getState().data.entries.find((e) => e.id === id);
  // Edited, moved or deleted in the meantime: the user's version wins.
  if (!current || current.updatedAt !== savedAt || current.archived) return;

  const fromTag = parseAssigneeTag(note).assignee;
  const [first, ...rest] = proposals;
  const kindOf = (x: FormulatedEntry) => (x.kind === "aufgabe" ? ("aufgabe" as const) : ("gedanke" as const));
  const dueOf = (x: FormulatedEntry) => (/^\d{4}-\d{2}-\d{2}$/.test(x.due) ? x.due : null);
  commit(
    `„${first.title.trim()}“ ausformuliert`,
    (d) => {
      const e = d.entries.find((x) => x.id === id);
      if (!e) return;
      const kind = kindOf(first);
      let tId = e.topicId;
      if (!topicId && first.topicPath?.trim()) {
        const existing = findTopicByPath(indexTopics(d.topics), first.topicPath);
        tId = existing?.id ?? ensureTopicPathDraft(d, first.topicPath);
      }
      let assignee = kind === "aufgabe" ? (first.assignee || fromTag || inheritedAssignee(indexTopics(d.topics), tId, d.assignees) || null) : null;
      if (assignee) assignee = assignee.replace(/^@/, "").toUpperCase();
      if (assignee && !d.assignees.includes(assignee)) d.assignees.push(assignee);
      Object.assign(e, {
        kind,
        title: first.title.trim(),
        body: first.body?.trim() ?? "",
        bullets: kind === "gedanke" ? (first.bullets ?? []).filter((b) => b.trim()) : [],
        topicId: tId,
        due: kind === "aufgabe" ? dueOf(first) : null,
        urgent: kind === "aufgabe" && (first.urgent || URGENT_RE.test(note)),
        subtasks: kind === "aufgabe" ? (first.subtasks ?? []).filter((s) => s.trim()).map((s) => ({ id: uid(), text: s.trim(), done: false })) : [],
        assignee,
        updatedAt: Date.now(),
      });
    },
    { toast: true },
  );
  if (rest.length) {
    addEntries(
      rest.map((x) => {
        const kind = kindOf(x);
        const path = topicId ? "" : x.topicPath?.trim() ?? "";
        const existing = path ? findTopicByPath(indexTopics(getState().data.topics), path) : null;
        return {
          kind,
          title: x.title,
          body: x.body,
          bullets: kind === "gedanke" ? x.bullets : [],
          topicId: topicId ?? existing?.id ?? null,
          topicPath: existing || topicId ? null : path || null,
          due: kind === "aufgabe" ? dueOf(x) : null,
          urgent: kind === "aufgabe" && x.urgent,
          subtasks: kind === "aufgabe" ? x.subtasks : [],
          assignee: kind === "aufgabe" ? x.assignee?.replace(/^@/, "").toUpperCase() || null : null,
          original: note,
        };
      }),
    );
  }
}

/** Wire up in the main window once data is loaded: drains captures that arrived earlier, then listens. */
export function startQuickCaptureListener(): () => void {
  const off = window.mindpalace.quick.onCapture((p) => void handleQuickCapture(p));
  void window.mindpalace.quick.takePending().then((list) => {
    for (const p of list) void handleQuickCapture(p);
  });
  return off;
}
