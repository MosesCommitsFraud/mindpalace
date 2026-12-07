// Local retrieval for "Fragen" (BM25) and duplicate / related-entry detection.
// Pure module (no DOM, no store) so node --test can load it.
import type { Entry, MindpalaceData } from "../../shared/api";
import { descendantIds, indexTopics, isTopicArchived, pathLabel, todayIso, topicPath, type TopicIndex } from "./model";

/* ------------------------------------------------------------------ */
/* Text normalisation (German-aware)                                   */
/* ------------------------------------------------------------------ */

/** Lowercase, fold umlauts (ä→ae, ö→oe, ü→ue, ß→ss) and strip remaining diacritics. */
export function fold(text: string): string {
  return text
    .toLowerCase()
    .replace(/ä/g, "ae")
    .replace(/ö/g, "oe")
    .replace(/ü/g, "ue")
    .replace(/ß/g, "ss")
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "");
}

const STOPWORDS = new Set(
  (
    "aber alle alles als also am an auch auf aus bei bin bis bist da damit dann das dass dein deine dem den der des dessen die dies diese dieser dieses doch dort du durch ein eine einem einen einer eines er es etwas euch fuer gibt hab habe haben hat hatte hier ich ihm ihn ihr ihre im in ist ja jede jeder jetzt kann kein keine man mehr mein meine mich mir mit muss nach nicht noch nur ob oder ohne sein seine sich sie sind so soll sollte ueber um und uns unser unter vom von vor war waren was weil welche wenn wer werden wie wieder wir wird wo wurde zu zum zur zwischen " +
    "fasse zusammen bitte zeige zeig gib sag sage welcher welches wann warum wieso gerade eigentlich mal"
  ).split(/\s+/),
);

const SUFFIXES = ["ungen", "ung", "ern", "em", "er", "en", "es", "nd", "e", "s", "n"];

/** Very small German stemmer: strips one common inflection suffix, keeps at least 3 chars. */
export function stem(token: string): string {
  if (token.length <= 4 || /\d/.test(token)) return token;
  for (const s of SUFFIXES) {
    if (token.endsWith(s) && token.length - s.length >= 4) return token.slice(0, -s.length);
  }
  return token;
}

/** Folded, stop-word-free, stemmed tokens. */
export function tokenize(text: string): string[] {
  const out: string[] = [];
  for (const raw of fold(text).split(/[^a-z0-9]+/)) {
    if (raw.length < 2 || STOPWORDS.has(raw)) continue;
    out.push(stem(raw));
  }
  return out;
}

/* ------------------------------------------------------------------ */
/* BM25                                                                */
/* ------------------------------------------------------------------ */

export interface Bm25Doc {
  id: string;
  tokens: string[];
}

export class Bm25 {
  private tf = new Map<string, Map<string, number>>();
  private len = new Map<string, number>();
  private df = new Map<string, number>();
  private avgdl = 1;
  readonly n: number;
  constructor(docs: Bm25Doc[], private k1 = 1.2, private b = 0.75) {
    let total = 0;
    for (const d of docs) {
      const m = new Map<string, number>();
      for (const t of d.tokens) m.set(t, (m.get(t) ?? 0) + 1);
      this.tf.set(d.id, m);
      this.len.set(d.id, d.tokens.length);
      total += d.tokens.length;
      for (const t of m.keys()) this.df.set(t, (this.df.get(t) ?? 0) + 1);
    }
    this.n = docs.length;
    this.avgdl = this.n ? Math.max(1, total / this.n) : 1;
  }

  idf(term: string): number {
    const df = this.df.get(term) ?? 0;
    return Math.log(1 + (this.n - df + 0.5) / (df + 0.5));
  }

  /**
   * Query terms plus vocabulary terms that contain them (German compounds: "tests" finds
   * "regressionstest"), the latter at half weight.
   */
  expand(query: string[]): Map<string, number> {
    const out = new Map<string, number>();
    for (const q of query) {
      out.set(q, Math.max(out.get(q) ?? 0, 1));
      if (q.length < 4) continue;
      for (const v of this.df.keys()) if (v !== q && v.includes(q)) out.set(v, Math.max(out.get(v) ?? 0, 0.5));
    }
    return out;
  }

  /** Scores for all docs with score > 0, best first. */
  search(query: string[], limit = Infinity): { id: string; score: number }[] {
    const terms = this.expand(query);
    const res: { id: string; score: number }[] = [];
    for (const [id, m] of this.tf) {
      let s = 0;
      const dl = this.len.get(id)!;
      for (const [t, w] of terms) {
        const f = m.get(t);
        if (!f) continue;
        s += w * this.idf(t) * ((f * (this.k1 + 1)) / (f + this.k1 * (1 - this.b + (this.b * dl) / this.avgdl)));
      }
      if (s > 0) res.push({ id, score: s });
    }
    res.sort((a, b) => b.score - a.score);
    return res.slice(0, limit);
  }
}

/** Entry as BM25 document: title ×3, topic path ×2, assignee ×2, body/bullets/subtasks ×1. */
export function entryTokens(e: Entry, idx: TopicIndex): string[] {
  const title = tokenize(e.title);
  const path = e.topicId ? tokenize(pathLabel(idx, e.topicId)) : [];
  const who = e.assignee ? [fold(e.assignee)] : [];
  return [
    ...title, ...title, ...title,
    ...path, ...path,
    ...who, ...who,
    ...tokenize(e.body),
    ...e.bullets.flatMap(tokenize),
    ...e.subtasks.flatMap((s) => tokenize(s.text)),
  ];
}

/* ------------------------------------------------------------------ */
/* Similarity / duplicates                                             */
/* ------------------------------------------------------------------ */

export interface SimilarityInput {
  id?: string;
  title: string;
  body?: string;
  bullets?: string[];
  subtasks?: (string | { text: string })[];
  topicId?: string | null;
}

interface Features {
  grams: Set<string>;
  tokens: Map<string, number>;
  titleTokens: Set<string>;
}

function trigrams(text: string): Set<string> {
  const s = ` ${fold(text).replace(/[^a-z0-9]+/g, " ").trim()} `;
  const out = new Set<string>();
  for (let i = 0; i < s.length - 2; i++) out.add(s.slice(i, i + 3));
  return out;
}

function dice(a: Set<string>, b: Set<string>): number {
  if (!a.size || !b.size) return 0;
  let inter = 0;
  for (const x of a) if (b.has(x)) inter++;
  return (2 * inter) / (a.size + b.size);
}

function features(x: SimilarityInput): Features {
  const title = tokenize(x.title);
  const rest = [x.body ?? "", ...(x.bullets ?? []), ...(x.subtasks ?? []).map((s) => (typeof s === "string" ? s : s.text))].flatMap(tokenize);
  const tokens = new Map<string, number>();
  for (const t of [...title, ...title, ...rest]) tokens.set(t, (tokens.get(t) ?? 0) + 1);
  return { grams: trigrams(x.title), tokens, titleTokens: new Set(title) };
}

class Corpus {
  private df = new Map<string, number>();
  n = 0;
  add(f: Features) {
    this.n++;
    for (const t of f.tokens.keys()) this.df.set(t, (this.df.get(t) ?? 0) + 1);
  }
  idf(t: string) {
    return Math.log(1 + (this.n + 1) / ((this.df.get(t) ?? 0) + 0.5));
  }
  cosine(a: Map<string, number>, b: Map<string, number>): number {
    let dot = 0,
      na = 0,
      nb = 0;
    for (const [t, c] of a) {
      const w = c * this.idf(t);
      na += w * w;
      const cb = b.get(t);
      if (cb) dot += w * cb * this.idf(t);
    }
    for (const [t, c] of b) {
      const w = c * this.idf(t);
      nb += w * w;
    }
    return na && nb ? dot / Math.sqrt(na * nb) : 0;
  }
}

/** IDF-weighted share of a's title words that also occur in b (title or text). */
function coverage(c: Corpus, a: Features, b: Features): number {
  let all = 0,
    hit = 0;
  for (const t of a.titleTokens) {
    const w = c.idf(t);
    all += w;
    if (b.tokens.has(t)) hit += w;
  }
  return all ? hit / all : 0;
}

function pairScore(c: Corpus, a: Features, b: Features): number {
  // Titles must share at least one content word; otherwise similar-looking strings are noise.
  let shared = false;
  for (const t of a.titleTokens) if (b.titleTokens.has(t)) shared = true;
  if (!shared) return 0;
  // The weaker side's coverage punishes distinct rare words (names: "Schulz" vs "Müller").
  const cov = Math.min(coverage(c, a, b), coverage(c, b, a));
  return 0.35 * dice(a.grams, b.grams) + 0.3 * c.cosine(a.tokens, b.tokens) + 0.35 * cov;
}

/** Threshold for "Ähnlich" hints; slightly lower inside the same topic subtree. */
export const SIMILAR_THRESHOLD = 0.52;
export const SIMILAR_THRESHOLD_SAME_TREE = 0.5;

function rootOf(idx: TopicIndex, id: string | null | undefined): string | null {
  return id ? topicPath(idx, id)[0]?.id ?? null : null;
}

/** Entries that are candidates for duplicate hints: visible, not finished. */
export function duplicateCandidates(data: MindpalaceData, idx = indexTopics(data.topics)): Entry[] {
  return data.entries.filter((e) => !e.archived && !isTopicArchived(idx, e.topicId) && !(e.kind === "aufgabe" && e.done));
}

export interface SimilarHit {
  entry: Entry;
  score: number;
  sameTree: boolean;
}

/** Existing entries most similar to a new / draft entry, above threshold, best first. */
export function findSimilar(input: SimilarityInput, data: MindpalaceData, opts: { limit?: number; exclude?: string[] } = {}): SimilarHit[] {
  const idx = indexTopics(data.topics);
  const exclude = new Set([...(opts.exclude ?? []), ...(input.id ? [input.id] : [])]);
  const pool = duplicateCandidates(data, idx).filter((e) => !exclude.has(e.id));
  const corpus = new Corpus();
  const fs = pool.map((e) => {
    const f = features(e);
    corpus.add(f);
    return f;
  });
  const q = features(input);
  corpus.add(q);
  const root = rootOf(idx, input.topicId);
  const hits: SimilarHit[] = [];
  pool.forEach((e, i) => {
    const score = pairScore(corpus, q, fs[i]);
    const sameTree = !!root && rootOf(idx, e.topicId) === root;
    if (score >= (sameTree ? SIMILAR_THRESHOLD_SAME_TREE : SIMILAR_THRESHOLD)) hits.push({ entry: e, score, sameTree });
  });
  hits.sort((a, b) => Number(b.sameTree) - Number(a.sameTree) || b.score - a.score);
  return hits.slice(0, opts.limit ?? 3);
}

export function pairKey(a: string, b: string): string {
  return a < b ? `${a}|${b}` : `${b}|${a}`;
}

export interface DuplicatePair {
  a: Entry;
  b: Entry;
  score: number;
}

/** Stricter threshold for the list hint (pairs among existing entries). */
export const DUPLICATE_PAIR_THRESHOLD = 0.55;
const MAX_PAIR_ENTRIES = 600;

/** Likely duplicate pairs within a list of entries (e.g. the current view), ignored pairs excluded. */
export function findDuplicatePairs(entries: Entry[], data: MindpalaceData, opts: { ignored?: Iterable<string>; limit?: number } = {}): DuplicatePair[] {
  const ignored = new Set(opts.ignored ?? data.ignoredDuplicates ?? []);
  const idx = indexTopics(data.topics);
  const list = entries
    .filter((e) => !e.archived && !(e.kind === "aufgabe" && e.done))
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, MAX_PAIR_ENTRIES);
  const corpus = new Corpus();
  const fs = list.map((e) => {
    const f = features(e);
    corpus.add(f);
    return f;
  });
  const out: DuplicatePair[] = [];
  for (let i = 0; i < list.length; i++) {
    for (let j = i + 1; j < list.length; j++) {
      const a = list[i],
        b = list[j];
      if (ignored.has(pairKey(a.id, b.id)) || (a.links ?? []).includes(b.id)) continue;
      const sameTree = !!a.topicId && rootOf(idx, a.topicId) === rootOf(idx, b.topicId);
      const score = pairScore(corpus, fs[i], fs[j]) + (sameTree ? 0.03 : 0);
      if (score >= DUPLICATE_PAIR_THRESHOLD) out.push({ a, b, score });
    }
  }
  out.sort((x, y) => y.score - x.score);
  return out.slice(0, opts.limit ?? 10);
}

/* ------------------------------------------------------------------ */
/* Chat context                                                        */
/* ------------------------------------------------------------------ */

/** ~3.5 characters per token for German text (conservative). */
export function estimateTokens(text: string): number {
  return Math.ceil(text.length / 3.5);
}

const DATE_RE = /\b(bis|f(ä|ae)llig\w*|frist\w*|deadline\w*|termin\w*|wann|heute|morgen|(ü|ue)bermorgen|woche\w*|wochenende|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag|(ü|ue)berf(ä|ae)llig\w*|datum|monat\w*|demn(ä|ae)chst|bald)\b/i;
const OPEN_RE = /\b(offen\w*|erledig\w*|to-?dos?|zu tun|aufgaben?|dringend\w*)\b/i;

function recencyWindow(q: string): number | null {
  const f = fold(q);
  if (/seit gestern|gestern/.test(f)) return 2;
  if (/(seit|letzte\w*|vergangene\w*|diese\w*) woche|neulich|kuerzlich|zuletzt|neu\w* eintraeg/.test(f)) return 8;
  if (/(seit|letzte\w*|vergangene\w*|diese\w*) monat/.test(f)) return 31;
  return null;
}

const WEEKDAYS = ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];

function dueLabel(iso: string, now: Date): string {
  const t = new Date(iso + "T00:00:00").getTime();
  const today = new Date(todayIso(now) + "T00:00:00").getTime();
  const d = Math.round((t - today) / 86_400_000);
  const wd = WEEKDAYS[new Date(iso + "T00:00:00").getDay()];
  if (d === 0) return `${iso}, heute`;
  if (d === 1) return `${iso}, morgen`;
  if (d < 0) return `${iso}, ${-d} T. überfällig`;
  return `${iso}, ${wd}, in ${d} T.`;
}

function factLine(e: Entry, idx: TopicIndex, now: Date): string {
  const bits = [
    e.kind === "aufgabe" ? (e.done ? "erledigt" : "offen") : "Gedanke",
    e.urgent && !e.done ? "dringend" : "",
    e.due ? `fällig ${dueLabel(e.due, now)}` : "",
    e.assignee ? `@${e.assignee}` : "",
    e.archived ? "archiviert" : "",
  ].filter(Boolean);
  return `- [[${e.id}]] ${e.title} (${bits.join(", ")}) — ${pathLabel(idx, e.topicId)}`;
}

function entryBlock(e: Entry, idx: TopicIndex, now: Date): string {
  const lines = [factLine(e, idx, now)];
  lines.push(`  erstellt ${todayIso(new Date(e.createdAt))}, geändert ${todayIso(new Date(e.updatedAt))}${e.done && e.doneAt ? `, erledigt ${todayIso(new Date(e.doneAt))}` : ""}`);
  if (e.body) lines.push(`  ${e.body.replace(/\s*\n\s*/g, " ")}`);
  for (const b of e.bullets) lines.push(`  • ${b}`);
  for (const s of e.subtasks) lines.push(`  ${s.done ? "☑" : "☐"} ${s.text}`);
  return lines.join("\n");
}

export interface ChatContext {
  text: string;
  /** Entries whose details or facts are in the context. */
  entryIds: string[];
  tokens: number;
}

/**
 * Builds the retrieval context for a question: structured facts (due dates, assignees, urgent),
 * summaries of mentioned topics and the best-ranked entries, capped at `maxTokens`.
 */
export function buildChatContext(
  question: string,
  data: MindpalaceData,
  opts: { includeArchive?: boolean; maxTokens?: number; now?: Date; history?: string; pinned?: string[] } = {},
): ChatContext {
  const now = opts.now ?? new Date();
  const maxTokens = opts.maxTokens ?? 12_000;
  const idx = indexTopics(data.topics);
  const pool = data.entries.filter((e) => opts.includeArchive || (!e.archived && !isTopicArchived(idx, e.topicId)));
  const byId = new Map(pool.map((e) => [e.id, e]));
  const qTokens = tokenize(question);
  // Follow-up questions ("und was davon ist dringend?") inherit terms from the previous turn.
  const histTokens = opts.history ? tokenize(opts.history) : [];
  const fq = fold(question);
  const words = new Set(fq.split(/[^a-z0-9]+/).filter(Boolean));

  const assigneeHits = data.assignees.filter((a) => words.has(fold(a)));
  const topicHits = data.topics.filter((t) => {
    if (!opts.includeArchive && isTopicArchived(idx, t.id)) return false;
    const n = fold(t.name).trim();
    if (n.length < 2) return false;
    const nw = n.split(/[^a-z0-9]+/).filter(Boolean);
    return nw.length > 0 && nw.every((w) => words.has(w) || words.has(stem(w)) || [...words].some((x) => stem(x) === stem(w)));
  });
  const topicEntryIds = new Set<string>();
  for (const t of topicHits) {
    const ids = new Set([t.id, ...descendantIds(idx, t.id)]);
    for (const e of pool) if (e.topicId && ids.has(e.topicId)) topicEntryIds.add(e.id);
  }
  const dateQ = DATE_RE.test(question);
  const openQ = OPEN_RE.test(question);
  const recentDays = recencyWindow(question);
  const since = recentDays ? now.getTime() - recentDays * 86_400_000 : null;

  const bm = new Bm25(pool.map((e) => ({ id: e.id, tokens: entryTokens(e, idx) })));
  const ranked = bm.search([...qTokens, ...histTokens.slice(0, 20)]);
  const top = ranked[0]?.score ?? 1;
  const score = new Map<string, number>();
  for (const r of ranked) score.set(r.id, r.score / top);
  for (const id of topicEntryIds) score.set(id, (score.get(id) ?? 0) + 1);
  for (const e of pool) {
    if (assigneeHits.includes(e.assignee ?? "")) score.set(e.id, (score.get(e.id) ?? 0) + 0.8);
    if (since && Math.max(e.createdAt, e.updatedAt) >= since) score.set(e.id, (score.get(e.id) ?? 0) + 0.6);
    if ((dateQ || openQ) && e.kind === "aufgabe" && !e.done && (e.due || e.urgent)) score.set(e.id, (score.get(e.id) ?? 0) + 0.3);
  }
  // Nothing matched at all: open tasks by urgency/due, then recent thoughts.
  if (!score.size) {
    for (const e of pool) {
      const s = e.kind === "aufgabe" && !e.done ? 0.5 + (e.urgent ? 0.3 : 0) + (e.due ? 0.2 : 0) : 0.1 + Math.max(0, 1 - (now.getTime() - e.updatedAt) / (60 * 86_400_000)) * 0.3;
      score.set(e.id, s);
    }
  }
  const order = [...score.entries()].sort((a, b) => b[1] - a[1]).map(([id]) => byId.get(id)!).filter(Boolean);

  const parts: string[] = [];
  const ids = new Set<string>();
  let used = 0;
  const push = (text: string, entryIds: string[] = []): boolean => {
    const t = estimateTokens(text) + 1;
    if (used + t > maxTokens) return false;
    parts.push(text);
    used += t;
    for (const id of entryIds) ids.add(id);
    return true;
  };

  push(`Heute ist ${WEEKDAYS[now.getDay()]}, der ${todayIso(now)}. ${pool.length} Einträge${opts.includeArchive ? " (inkl. Archiv)" : ""}, ${data.topics.length} Themen.`);

  // Entries the user dragged into the chat come first and in full, whatever the question says.
  const pinned = (opts.pinned ?? []).map((id) => data.entries.find((e) => e.id === id)).filter((e): e is Entry => !!e);
  if (pinned.length) push(["## Vom Nutzer angehängte Einträge (darauf bezieht sich die Frage)", ...pinned.map((e) => entryBlock(e, idx, now))].join("\n\n"), pinned.map((e) => e.id));

  // Structured facts for date / assignee / open questions.
  if (dateQ || openQ || assigneeHits.length || since) {
    const open = pool.filter((e) => e.kind === "aufgabe" && !e.done);
    const scoped = (list: Entry[]) => {
      let out = list;
      if (topicEntryIds.size) out = out.filter((e) => topicEntryIds.has(e.id));
      if (assigneeHits.length) out = out.filter((e) => e.assignee && assigneeHits.includes(e.assignee));
      return out;
    };
    const facts: string[] = [];
    const withDue = scoped(open.filter((e) => e.due)).sort((a, b) => a.due!.localeCompare(b.due!));
    if (withDue.length) facts.push("Offene Aufgaben mit Fälligkeit (nach Datum):", ...withDue.slice(0, 60).map((e) => factLine(e, idx, now)));
    const urgent = scoped(open.filter((e) => e.urgent && !e.due));
    if (urgent.length) facts.push("Dringend ohne Datum:", ...urgent.slice(0, 30).map((e) => factLine(e, idx, now)));
    if (assigneeHits.length) {
      const mine = scoped(open.filter((e) => !e.due && !e.urgent));
      if (mine.length) facts.push(`Weitere offene Aufgaben von ${assigneeHits.join(", ")}:`, ...mine.slice(0, 40).map((e) => factLine(e, idx, now)));
    }
    if (since) {
      const recent = scoped(pool.filter((e) => Math.max(e.createdAt, e.updatedAt) >= since)).sort((a, b) => b.updatedAt - a.updatedAt);
      if (recent.length) facts.push(`Neu oder geändert seit ${todayIso(new Date(since))}:`, ...recent.slice(0, 40).map((e) => factLine(e, idx, now)));
    }
    const counts = data.assignees.map((a) => `${a}: ${open.filter((e) => e.assignee === a).length}`).join(", ");
    facts.push(`Offene Aufgaben insgesamt je Bearbeiter (alle Themen): ${counts || "–"}; ohne Bearbeiter: ${open.filter((e) => !e.assignee).length}.`);
    const factIds = [...withDue, ...urgent].map((e) => e.id);
    // Facts can be long: add line by line until the budget for them (40 %) is used.
    const budget = Math.floor(maxTokens * 0.4);
    const lines: string[] = ["## Fakten"];
    let t = 0;
    for (const l of facts) {
      const lt = estimateTokens(l) + 1;
      if (t + lt > budget) break;
      lines.push(l);
      t += lt;
      const m = /\[\[([^\]]+)\]\]/.exec(l);
      if (m) factIds.push(m[1]);
    }
    push(lines.join("\n"), factIds.filter((id) => lines.some((l) => l.includes(`[[${id}]]`))));
  }

  // Summaries of mentioned topics, plus the topics of the three best entries.
  const sumTopics = new Set(topicHits.map((t) => t.id));
  for (const e of order.slice(0, 3)) for (const t of topicPath(idx, e.topicId)) if (t.summary) sumTopics.add(t.id);
  const summaries = [...sumTopics].map((id) => idx.byId.get(id)!).filter((t) => t?.summary);
  if (summaries.length) {
    const block = ["## Themen-Zusammenfassungen", ...summaries.map((t) => `### ${pathLabel(idx, t.id)} (Stand ${todayIso(new Date(t.summary!.at))})\n${t.summary!.text}`)].join("\n");
    if (!push(block)) push(block.slice(0, Math.max(0, (maxTokens - used - 50) * 3.5)));
  }

  // Entry details, best first, until the budget is used up.
  const header = "## Einträge (relevanteste zuerst)";
  push(header);
  for (const e of order) {
    if (ids.has(e.id) && pinned.some((p) => p.id === e.id)) continue;
    if (!push(entryBlock(e, idx, now), [e.id])) {
      // One that does not fit may be followed by smaller ones; stop after a few misses.
      if (used > maxTokens - 40) break;
    }
  }
  const text = parts.join("\n\n");
  return { text, entryIds: [...ids], tokens: estimateTokens(text) };
}
