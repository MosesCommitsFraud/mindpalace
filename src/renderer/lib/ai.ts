import type { AiTask, Entry, MindpalaceData } from "../../shared/api";
import { descendantIds, indexTopics, isOpenTask, isTopicArchived, pathLabel, todayIso } from "./model";

/* Schemas are "strict" compatible (Codex/OpenAI): every property required, no additional props, no nulls. */

const str = { type: "string" } as const;
const strArr = { type: "array", items: { type: "string" } } as const;

export const FORMULATE_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["entries"],
  properties: {
    entries: {
      type: "array",
      items: {
        type: "object",
        additionalProperties: false,
        required: ["kind", "title", "body", "bullets", "topicPath", "due", "urgent", "subtasks", "assignee"],
        properties: {
          kind: { type: "string", enum: ["gedanke", "aufgabe"] },
          title: str,
          body: str,
          bullets: strArr,
          topicPath: str,
          due: str,
          urgent: { type: "boolean" },
          subtasks: strArr,
          assignee: str,
        },
      },
    },
  },
};

export const STEPS_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["steps"],
  properties: { steps: strArr },
};

export const SUMMARY_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["summary", "thoughts", "nextSteps"],
  properties: { summary: str, thoughts: strArr, nextSteps: strArr },
};

export const STRUCTURE_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["title", "core", "bullets"],
  properties: { title: str, core: str, bullets: strArr },
};

const WEEKDAYS = ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];

const STYLE_RULES = `Formulierungsregeln:
- Sprache: Deutsch, sachlich, knapp.
- Aufgaben werden IMMER allgemein formuliert: kein „ich“, „wir“, „du“, „mein“, „unser“. Titel und Unteraufgaben im Infinitiv (z. B. „Angebot an Müller schicken“). Beschreibung in 1–2 neutralen Sätzen (z. B. „Das Angebot muss bis Freitag raus.“).
- Gedanken ebenfalls sachlich und möglichst ohne Ich-Form.
- Hänge NIE den Themennamen oder ein Kürzel in Klammern an Titel oder Text an (also nicht „… (MS2)“).
- Keine Rückfragen und keine Platzhalter wie „noch unklar“ – formuliere das Bestmögliche aus dem, was da ist.
- Erfinde keine Fakten, Namen oder Zahlen.`;

export function buildFormulatePrompt(opts: {
  note: string;
  data: MindpalaceData;
  topicId: string | null; // the topic the user writes in / selected, null = automatic
}): string {
  const { note, data, topicId } = opts;
  const idx = indexTopics(data.topics);
  const now = new Date();
  const topics = data.topics
    .filter((t) => !isTopicArchived(idx, t.id))
    .map((t) => pathLabel(idx, t.id))
    .sort((a, b) => a.localeCompare(b, "de"));
  let context = "";
  if (topicId) {
    const ids = new Set([topicId, ...descendantIds(idx, topicId)]);
    const open = data.entries.filter((e) => e.topicId && ids.has(e.topicId) && isOpenTask(e)).slice(0, 30);
    context = `\nDie Notiz wird im Thema „${pathLabel(idx, topicId)}“ geschrieben. Beziehe knappe Notizen wie „dringend erledigen“ auf dieses Thema selbst (z. B. Aufgabe „${idx.byId.get(topicId)?.name} dringend fertigstellen“). Verwende dieses Thema als topicPath, außer die Notiz gehört eindeutig woandershin.
Offene Aufgaben in diesem Thema:\n${open.length ? open.map((e) => `- ${e.title}${e.assignee ? ` [${e.assignee}]` : ""}`).join("\n") : "- (keine)"}\n`;
  }
  return `Du bist der Assistent einer persönlichen Notiz-App („Mindpalace“). Der Nutzer tippt schnelle Stichworte oder diktiert. Deine Aufgabe: die Notiz ausformulieren und als Einträge strukturieren.

Heute ist ${WEEKDAYS[now.getDay()]}, der ${todayIso(now)}.

Regeln für die Einträge:
- kind: „aufgabe“, wenn etwas zu tun ist, sonst „gedanke“.
- Enthält die Notiz mehrere unabhängige Punkte, erzeuge mehrere Einträge. Teilschritte EINER Aufgabe (z. B. „vorher preise mit jana klären“) werden zu subtasks dieser Aufgabe, nicht zu eigenen Einträgen.
- title: kurz, prägnant (max. ~60 Zeichen).
- body: Aufgaben 1–2 Sätze. Gedanken: ein Kernsatz; hat der Gedanke mehrere Aspekte, kommen die in bullets (Format „Stichwort: Inhalt“, z. B. „Offen: Rücksprache mit MS“). Einfache Gedanken: bullets leer.
- topicPath: passendes vorhandenes Thema als vollständiger Pfad mit „ › “ als Trenner. Passt keines, schlage ein neues vor (auch als Unterthema eines vorhandenen, z. B. „Vertrieb › Angebote“). Leer lassen nur, wenn wirklich nichts passt.
- due: Fälligkeitsdatum als YYYY-MM-DD, wenn ein Termin genannt wird (relative Angaben wie „freitag“, „morgen“, „nächste woche“ in echtes Datum umrechnen; „freitag“ = der nächste kommende Freitag). Sonst leerer String.
- urgent: true bei „dringend“, „asap“, „sofort“, „heute noch“, „!!“ o. ä. Nur für Aufgaben.
- assignee: Nur bei Aufgaben. Kürzel des Bearbeiters, wenn die Notiz eine Person aus der Liste nennt („@MF“, „MF soll …“, „bei MH nachfragen“). Sonst leer. Bekannte Kürzel: ${data.assignees.join(", ") || "(keine)"}.
- subtasks: nur bei Aufgaben, sonst leer.

${STYLE_RULES}

Vorhandene Themen:
${topics.length ? topics.map((t) => `- ${t}`).join("\n") : "- (noch keine)"}
${context}
Notiz des Nutzers:
"""
${note}
"""`;
}

export function buildStepsPrompt(e: Entry, path: string): string {
  return `Zerlege die folgende Aufgabe in 2–6 konkrete, umsetzbare Unteraufgaben. Nenne nur neue Schritte, die nicht schon als Unteraufgabe existieren.

${STYLE_RULES}

Thema: ${path}
Aufgabe: ${e.title}
${e.body ? `Beschreibung: ${e.body}\n` : ""}Vorhandene Unteraufgaben:
${e.subtasks.length ? e.subtasks.map((s) => `- ${s.text}`).join("\n") : "- (keine)"}`;
}

export function buildSummaryPrompt(data: MindpalaceData, topicId: string): string {
  const idx = indexTopics(data.topics);
  const ids = new Set([topicId, ...descendantIds(idx, topicId)]);
  const list = data.entries.filter((e) => e.topicId && ids.has(e.topicId) && !e.archived);
  const fmt = (e: Entry) =>
    `- [${e.kind === "aufgabe" ? (e.done ? "erledigt" : e.urgent ? "offen, dringend" : "offen") : "Gedanke"}] ${e.title}` +
    `${e.assignee ? ` [${e.assignee}]` : ""}${e.due ? ` (fällig ${e.due})` : ""} — Ort: ${pathLabel(idx, e.topicId)}` +
    `${e.body ? `\n  ${e.body}` : ""}${e.bullets.map((b) => `\n  • ${b}`).join("")}` +
    `${e.subtasks.map((s) => `\n  ${s.done ? "☑" : "☐"} ${s.text}`).join("")}`;
  return `Fasse das Thema „${pathLabel(idx, topicId)}“ zusammen. Unten stehen die Gedanken und Aufgaben dazu (mit Unteraufgaben und ggf. Unterthema). Deutsch, knapp, sachlich.
- summary: „Kern“ – 2–3 Sätze, worum es geht und wo es steht.
- thoughts: „Wichtigste Gedanken“ – 3–6 Stichpunkte.
- nextSteps: „Offen & nächste Schritte“ – offene Aufgaben/Unteraufgaben und sinnvolle nächste Schritte, nur aus dem Material abgeleitet, im Infinitiv.
Reiner Text ohne Markdown-Zeichen.
${STYLE_RULES}

Heute: ${todayIso()}
Einträge:
${list.map(fmt).join("\n") || "- (keine)"}`;
}

export function buildStructurePrompt(e: Entry, path: string): string {
  return `Strukturiere den folgenden Gedanken um: ein Kernsatz plus Stichpunkte.
- Behalte ALLE Fakten, Namen, Zahlen und Entscheidungen. Nichts weglassen, nichts erfinden – nur ordnen.
- title: auf die Kernaussage geschärft (max. ~60 Zeichen).
- core: ein Satz mit der Kernaussage.
- bullets: 2–8 Stichpunkte im Format „Stichwort: Inhalt“ (z. B. „Stand: …“, „Entscheidung: …“, „Offen: …“).
${STYLE_RULES}

Thema: ${path}
Titel: ${e.title}
Text:
"""
${[e.body, ...e.bullets].filter(Boolean).join("\n")}
"""`;
}

export async function runAi<T>(task: AiTask, prompt: string, schema: Record<string, unknown>): Promise<T> {
  const res = await window.mindpalace.ai.run({ task, prompt, schema });
  if (!res.ok) throw new Error(res.error);
  return res.data as T;
}

export interface FormulatedEntry {
  kind: "gedanke" | "aufgabe";
  title: string;
  body: string;
  bullets: string[];
  topicPath: string;
  due: string;
  urgent: boolean;
  subtasks: string[];
  assignee: string;
}

/** Thoughts count as "long" when they are prose (no bullets) over ~280 chars. */
export function isLongThought(e: Entry) {
  return e.kind === "gedanke" && e.bullets.length === 0 && e.body.length > 280;
}
