import type { AiEffort, AiTask, Entry, ProviderId, ImportedMessage, MindpalaceData } from "../../shared/api";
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
        required: ["kind", "title", "body", "bullets", "topicPath", "due", "urgent", "subtasks", "assignee", "recurrence"],
        properties: {
          recurrence: str,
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

const RECURRENCE_RULE = `- recurrence: Nur bei Aufgaben, die sich wiederholen. „täglich“/„jeden Tag“ → daily, „werktags“/„jeden Werktag“ → weekdays, „wöchentlich“/„jeden Montag“/„jede Woche“ → weekly, „alle zwei Wochen“ → weekly:2, „monatlich“/„jeden Monat“/„jeden 1.“ → monthly, „alle drei Monate“/„quartalsweise“ → monthly:3. Setze due dann auf das nächste Vorkommen (bei „jeden Montag“ der nächste Montag). Sonst leerer String.`;

export function buildFormulatePrompt(opts: {
  note: string;
  data: MindpalaceData;
  topicId: string | null; // the topic the user writes in / selected, null = automatic
  /** Import (mail / chat message): replaces the intro and labels the note. */
  importIntro?: string;
  noteLabel?: string;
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
  return `${opts.importIntro ?? "Du bist der Assistent einer persönlichen Notiz-App („Mindpalace“). Der Nutzer tippt schnelle Stichworte oder diktiert. Deine Aufgabe: die Notiz ausformulieren und als Einträge strukturieren."}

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
${RECURRENCE_RULE}

${STYLE_RULES}

Vorhandene Themen:
${topics.length ? topics.map((t) => `- ${t}`).join("\n") : "- (noch keine)"}
${context}
${opts.noteLabel ?? "Notiz des Nutzers"}:
"""
${note}
"""`;
}

const IMPORT_LABEL: Record<ImportedMessage["source"], string> = { outlook: "Outlook-Mail", mail: "E-Mail", teams: "Teams-Nachricht", text: "Text", web: "Link" };

/** Mail / Teams message / pasted text -> tasks and thoughts (same schema as formulate). */
export function buildImportPrompt(opts: { msg: ImportedMessage; data: MindpalaceData; topicId: string | null }): string {
  const { msg } = opts;
  const date = msg.date ? new Date(msg.date) : null;
  const meta = [
    `Quelle: ${IMPORT_LABEL[msg.source]}`,
    msg.from && `Absender: ${msg.from}`,
    date && `Datum: ${WEEKDAYS[date.getDay()]}, ${date.toLocaleString("de-DE", { dateStyle: "medium", timeStyle: "short" })}`,
    msg.subject && `Betreff: ${msg.subject}`,
  ]
    .filter(Boolean)
    .join("\n");
  const intro = `Du bist der Assistent einer persönlichen Notiz-App („Mindpalace“). Der Nutzer hat eine ${IMPORT_LABEL[msg.source]} importiert. Deine Aufgabe: daraus die Einträge ableiten, die der Nutzer behalten will.
- Aufgaben: alles, worum der Nutzer gebeten wird, was er zugesagt hat oder was mit Frist erledigt werden muss. Allgemein formuliert (siehe Formulierungsregeln), Absender oder Kunde gern im Titel nennen (z. B. „Angebot an Müller schicken“).
- Gedanken: wichtige Informationen, Entscheidungen oder Termine ohne To-do.
- Ignoriere Grußformeln, Signaturen, Disclaimer, Werbung und zitierte ältere Nachrichten (unter „Von: … Gesendet: …“), außer sie werden für den Kontext gebraucht.
- Relative Fristen („bis Freitag“, „nächste Woche“) beziehen sich auf das Datum der Nachricht.
- Höchstens 5 Einträge; lieber eine Aufgabe mit Unteraufgaben als viele kleine Einträge.

${meta}`;
  const body = [msg.subject && !msg.body.includes(msg.subject) ? `Betreff: ${msg.subject}` : "", msg.body].filter(Boolean).join("\n\n");
  return buildFormulatePrompt({ note: body || msg.subject, data: opts.data, topicId: opts.topicId, importIntro: intro, noteLabel: "Nachricht" });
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
  return buildEntriesSummaryPrompt(data, `das Thema „${pathLabel(idx, topicId)}“`, list);
}

/** Summary over any set of entries (a topic with its subtopics, "Alle Einträge", a filtered view …). */
export function buildEntriesSummaryPrompt(data: MindpalaceData, what: string, list: Entry[]): string {
  const idx = indexTopics(data.topics);
  const fmt = (e: Entry) =>
    `- [${e.kind === "aufgabe" ? (e.done ? "erledigt" : e.urgent ? "offen, dringend" : "offen") : "Gedanke"}] ${e.title}` +
    `${e.assignee ? ` [${e.assignee}]` : ""}${e.due ? ` (fällig ${e.due})` : ""} — Ort: ${pathLabel(idx, e.topicId)}` +
    `${e.body ? `\n  ${e.body}` : ""}${e.bullets.map((b) => `\n  • ${b}`).join("")}` +
    `${e.subtasks.map((s) => `\n  ${s.done ? "☑" : "☐"} ${s.text}`).join("")}`;
  return `Fasse ${what} zusammen. Unten stehen die Gedanken und Aufgaben dazu (mit Unteraufgaben und ggf. Unterthema). Deutsch, knapp, sachlich.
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

export async function runAi<T>(task: AiTask, prompt: string, schema: Record<string, unknown>, effort?: AiEffort): Promise<T> {
  const res = await window.mindpalace.ai.run({ task, prompt, schema, ...(effort ? { effort } : {}) });
  if (!res.ok) throw new Error(res.error);
  return res.data as T;
}

/** Like runAi, plus who answered (chat shows the model per message). */
export async function runAiFull<T>(
  task: AiTask,
  prompt: string,
  schema: Record<string, unknown>,
  opts: { provider?: ProviderId; model?: string; effort?: AiEffort; fastMode?: boolean; contextWindow?: string; thinking?: boolean } = {},
): Promise<{ data: T; provider: ProviderId; model: string | null; durationMs: number }> {
  const res = await window.mindpalace.ai.run({
    task,
    prompt,
    schema,
    ...(opts.provider ? { provider: opts.provider } : {}),
    ...(opts.model !== undefined ? { model: opts.model } : {}),
    ...(opts.effort ? { effort: opts.effort } : {}),
    ...(opts.fastMode ? { fastMode: true } : {}),
    ...(opts.contextWindow ? { contextWindow: opts.contextWindow } : {}),
    ...(typeof opts.thinking === "boolean" ? { thinking: opts.thinking } : {}),
  });
  if (!res.ok) throw new Error(res.error);
  return { data: res.data as T, provider: res.provider, model: res.model, durationMs: res.durationMs };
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
  /** "", "daily", "weekdays", "weekly", "weekly:2", "monthly", … (see parseRecurrence). */
  recurrence: string;
}

/** Thoughts count as "long" when they are prose (no bullets) over ~280 chars. */
export function isLongThought(e: Entry) {
  return e.kind === "gedanke" && e.bullets.length === 0 && e.body.length > 280;
}

/* ---------------- Fragen (chat) ---------------- */

export const CHAT_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["answer", "citations"],
  properties: { answer: str, citations: strArr },
};

export interface ChatTurn {
  role: "user" | "assistant";
  text: string;
}

/** Prompt for a question over the Gedankenpalast; `context` comes from search.buildChatContext. */
export function buildChatPrompt(opts: { question: string; context: string; history: ChatTurn[]; attached?: boolean }): string {
  const hist = opts.history
    .slice(-6)
    .map((t) => `${t.role === "user" ? "Frage" : "Antwort"}: ${t.text.length > 1500 ? t.text.slice(0, 1500) + " …" : t.text}`)
    .join("\n\n");
  return `Du bist der Assistent der Notiz-App „Mindpalace“. Beantworte die Frage des Nutzers ausschließlich auf Grundlage seiner Einträge unten (Gedanken und Aufgaben, sortiert nach Themen).

Regeln:
- Deutsch, sachlich, knapp. Antwort als Markdown (Absätze, Aufzählungen mit „- “, **fett** sparsam, bei Bedarf kurze Überschriften mit „###“).
- Belege jede Aussage zu einem Eintrag direkt dahinter mit seiner Kennung in doppelten eckigen Klammern, genau wie im Material, z. B. „Angebot an Müller schicken [[a1b2c3]]“. Keine anderen Link-Formate.
- citations: die Kennungen (ohne Klammern) aller Einträge, auf die sich die Antwort stützt.
- Kennungen erscheinen in der Antwort NUR in [[…]]; nie als Text („x15“) und nie zum Zählen oder Erwähnen.
- Datumsangaben relativ zu heute einordnen (z. B. „morgen“, „seit 2 Tagen überfällig“). „Bis Freitag“ = bis zum nächsten Freitag.
- Steht etwas nicht im Material, sag das offen. Erfinde keine Einträge, Namen, Termine oder Zahlen.
- Bearbeiter sind Kürzel wie „MF“; nenne sie so.
${opts.attached ? "- Der Nutzer hat Einträge in den Chat gezogen (Abschnitt „Vom Nutzer angehängte Einträge“). „Das“, „dieser Eintrag“, „die Aufgabe“ usw. meinen diese Einträge. Soll etwas umformuliert, ergänzt oder aufgeteilt werden, gib den fertigen Vorschlag direkt aus.\n" : ""}${hist ? `\nBisheriger Verlauf:\n${hist}\n` : ""}
Material:
"""
${opts.context}
"""

Frage: ${opts.question}`;
}

/* ---------------- Zusammenführen ---------------- */

export const MERGE_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["title", "body", "bullets", "subtasks"],
  properties: { title: str, body: str, bullets: strArr, subtasks: strArr },
};

type MergeText = { title: string; body: string; bullets: string[]; subtasks: { text: string }[] };

export function buildMergePrompt(target: MergeText & { kind: Entry["kind"] }, source: MergeText, path: string): string {
  const fmt = (e: MergeText) =>
    `Titel: ${e.title}\n${e.body ? `Text: ${e.body}\n` : ""}${e.bullets.length ? `Stichpunkte:\n${e.bullets.map((b) => `- ${b}`).join("\n")}\n` : ""}${e.subtasks.length ? `Unteraufgaben:\n${e.subtasks.map((s) => `- ${s.text}`).join("\n")}\n` : ""}`;
  const task = target.kind === "aufgabe";
  return `Zwei Einträge beschreiben dasselbe. Führe den zweiten in den ersten (${task ? "eine Aufgabe" : "einen Gedanken"}) zusammen.
- Behalte ALLE Fakten, Namen, Zahlen und Termine aus beiden. Nichts erfinden, Doppeltes nur einmal.
- title: der bessere, prägnante Titel (max. ~60 Zeichen).
- body: ${task ? "1–2 neutrale Sätze." : "ein Kernsatz bzw. kurzer Text."}
- bullets: ${task ? "leer." : "Stichpunkte im Format „Stichwort: Inhalt“ (leer, wenn nicht nötig)."}
- subtasks: ${task ? "alle Unteraufgaben beider Einträge ohne Dopplungen, im Infinitiv." : "leer."}
${STYLE_RULES}

Thema: ${path}

Eintrag 1 (bleibt bestehen):
${fmt(target)}
Eintrag 2 (wird eingearbeitet):
${fmt(source)}`;
}
