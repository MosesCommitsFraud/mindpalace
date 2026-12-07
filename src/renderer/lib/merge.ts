// Merging a duplicate into an existing entry ("Zusammenführen"). Pure: no store, no DOM.
import type { Entry, Subtask } from "../../shared/api";
import { fold } from "./search";
import { uid } from "./model";

/** What the AI returns for a merge (MERGE_SCHEMA). */
export interface MergeAiResult {
  title: string;
  body: string;
  bullets: string[];
  subtasks: string[];
}

/** The part of an entry a merge reads from the duplicate (an existing entry or a composer draft). */
export interface MergeSource {
  id?: string;
  kind: Entry["kind"];
  title: string;
  body: string;
  bullets: string[];
  subtasks: { text: string; done?: boolean }[];
  due: string | null;
  urgent: boolean;
  priority?: Entry["priority"];
  assignee: string | null;
  original?: string;
  createdAt: number;
  links?: string[];
}

const key = (s: string) => fold(s).replace(/[^a-z0-9]+/g, " ").trim();

function uniqueTexts(list: string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const t of list.map((x) => x.trim()).filter(Boolean)) {
    const k = key(t);
    if (seen.has(k)) continue;
    seen.add(k);
    out.push(t);
  }
  return out;
}

function grams(s: string): Set<string> {
  const t = ` ${key(s)} `;
  const g = new Set<string>();
  for (let i = 0; i < t.length - 2; i++) g.add(t.slice(i, i + 3));
  return g;
}

function sim(a: string, b: string): number {
  const x = grams(a),
    y = grams(b);
  let i = 0;
  for (const v of x) if (y.has(v)) i++;
  return x.size + y.size ? (2 * i) / (x.size + y.size) : 0;
}

/**
 * Patch for `target` after merging `source` into it.
 * - Text, bullets and subtasks come from the AI result when given, else a deterministic union.
 * - Subtasks keep their id and done state when the merged text matches an existing one; a done
 *   subtask is never lost.
 * - The newer entry's due date wins (when it has one) and its urgent flag is kept.
 * - Links are united; the source's own id is dropped.
 */
export function mergePatch(target: Entry, source: MergeSource, ai?: MergeAiResult | null): Partial<Entry> {
  const newer = source.createdAt >= target.createdAt ? source : target;
  const older = newer === source ? target : source;
  const body = ai?.body?.trim()
    ? ai.body.trim()
    : uniqueTexts([target.body, source.body]).join("\n\n");
  const bullets =
    target.kind === "gedanke" ? (ai ? uniqueTexts(ai.bullets) : uniqueTexts([...target.bullets, ...source.bullets])) : [];

  let subtasks: Subtask[] = [];
  if (target.kind === "aufgabe") {
    const existing: Subtask[] = [
      ...target.subtasks,
      ...source.subtasks.map((s) => ({ id: uid(), text: s.text, done: !!s.done })),
    ];
    const wanted = ai ? uniqueTexts(ai.subtasks) : uniqueTexts(existing.map((s) => s.text));
    const used = new Set<Subtask>();
    for (const text of wanted) {
      let best: Subtask | null = null,
        bestScore = 0;
      for (const s of existing) {
        if (used.has(s)) continue;
        const sc = key(s.text) === key(text) ? 1 : sim(s.text, text);
        if (sc > bestScore) (best = s), (bestScore = sc);
      }
      if (best && bestScore >= 0.6) {
        used.add(best);
        subtasks.push({ ...best, text });
      } else subtasks.push({ id: uid(), text, done: false });
    }
    // Completed work is never dropped by a merge.
    for (const s of existing) if (s.done && !used.has(s) && !subtasks.some((x) => key(x.text) === key(s.text))) subtasks.push(s);
  }

  const links = [...new Set([...(target.links ?? []), ...(source.links ?? [])])].filter((l) => l !== target.id && l !== source.id);
  const isTask = target.kind === "aufgabe";
  return {
    title: ai?.title?.trim() || target.title,
    body,
    bullets,
    subtasks,
    due: isTask ? newer.due || older.due || null : null,
    ...(() => {
      // The higher priority of the two wins.
      const p = isTask ? (Math.max(target.priority ?? (target.urgent ? 4 : 0), source.priority ?? (source.urgent ? 4 : 0)) as Entry["priority"]) : 0;
      return { priority: p, urgent: p === 4 };
    })(),
    assignee: isTask ? target.assignee ?? source.assignee ?? null : null,
    original: uniqueTexts([target.original, source.original ?? ""]).join("\n---\n"),
    links,
    updatedAt: Date.now(),
  };
}
