// Task lists per assignee as clipboard text (plain + HTML), for pasting into Teams chats or e-mails.

import type { Entry, MindpalaceData } from "../../shared/api";
import { derived } from "./derive";
import { isOpenTask, pathLabel, sortTasks } from "./model";

/** Codes from the managed list first, then codes that only appear on tasks. */
export function peopleCodes(data: MindpalaceData): string[] {
  const d = derived(data);
  const extra = new Set<string>();
  for (const e of d.active) if (e.kind === "aufgabe" && e.assignee && !data.assignees.includes(e.assignee)) extra.add(e.assignee);
  return [...data.assignees, ...[...extra].sort()];
}

/** Open tasks of one assignee (null = without assignee), urgent first, then by due date. */
export function openTasksOf(data: MindpalaceData, code: string | null): Entry[] {
  const d = derived(data);
  return sortTasks(
    d.active.filter((e) => isOpenTask(e) && (code ? e.assignee === code : !e.assignee)),
    "due",
  );
}

const dateDe = (iso: string) => new Date(iso + "T00:00:00").toLocaleDateString("de-DE", { day: "2-digit", month: "2-digit", year: "numeric" });
const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

const PRIORITY_WORD = ["", "Priorität niedrig", "Priorität mittel", "Priorität hoch", "dringend"];

function meta(e: Entry): string[] {
  const m: string[] = [];
  if (e.kind === "aufgabe" && e.priority) m.push(PRIORITY_WORD[e.priority]);
  if (e.due) m.push(`fällig ${dateDe(e.due)}`);
  return m;
}

function groupByTopic(data: MindpalaceData, tasks: Entry[]): [string, Entry[]][] {
  const d = derived(data);
  const groups = new Map<string, Entry[]>();
  for (const e of tasks) {
    const k = pathLabel(d.idx, e.topicId);
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k)!.push(e);
  }
  return [...groups.entries()];
}

export interface PersonBlock {
  code: string | null;
  tasks: Entry[];
}

const heading = (code: string | null) => (code ? `Aufgaben für ${code}` : "Aufgaben ohne Bearbeiter");

export function tasksToText(data: MindpalaceData, blocks: PersonBlock[]): string {
  const out: string[] = [];
  for (const b of blocks) {
    if (!b.tasks.length) continue;
    if (out.length) out.push("");
    out.push(`${heading(b.code)} (${b.tasks.length} offen)`);
    for (const [topic, list] of groupByTopic(data, b.tasks)) {
      out.push("", topic);
      for (const e of list) {
        const m = meta(e);
        out.push(`• ${e.title}${m.length ? ` (${m.join(", ")})` : ""}`);
        if (e.body.trim()) for (const line of e.body.trim().split(/\n+/)) out.push(`   ${line}`);
        for (const s of e.subtasks) out.push(`   ${s.done ? "☑" : "☐"} ${s.text}`);
      }
    }
  }
  return out.join("\n");
}

export function tasksToHtml(data: MindpalaceData, blocks: PersonBlock[]): string {
  const out: string[] = [];
  for (const b of blocks) {
    if (!b.tasks.length) continue;
    out.push(`<p><b>${esc(heading(b.code))}</b> (${b.tasks.length} offen)</p>`);
    for (const [topic, list] of groupByTopic(data, b.tasks)) {
      out.push(`<p><u>${esc(topic)}</u></p><ul>`);
      for (const e of list) {
        const m = meta(e);
        let li = `<li><b>${esc(e.title)}</b>`;
        if (m.length) li += ` <i>(${esc(m.join(", "))})</i>`;
        if (e.body.trim()) li += `<br>${esc(e.body.trim()).replace(/\n+/g, "<br>")}`;
        if (e.subtasks.length) li += `<ul>${e.subtasks.map((s) => `<li>${s.done ? "☑" : "☐"} ${esc(s.text)}</li>`).join("")}</ul>`;
        out.push(li + "</li>");
      }
      out.push("</ul>");
    }
  }
  return out.join("");
}

/**
 * One entry as a short message for the person who has to do it: no assignee, topic or labels,
 * only the title (with "dringend" / due date), the description and what is still open.
 */
function messageParts(e: Entry) {
  const info: string[] = [];
  if (e.kind === "aufgabe" && e.priority === 4) info.push("dringend");
  if (e.kind === "aufgabe" && e.due) info.push(`bis ${dateDe(e.due)}`);
  const points = e.kind === "aufgabe" ? e.subtasks.filter((st) => !st.done).map((st) => st.text) : e.bullets;
  return { title: e.title, info, body: e.body.trim(), points };
}

export function entryToText(_data: MindpalaceData, e: Entry): string {
  const m = messageParts(e);
  const out = [m.info.length ? `${m.title} (${m.info.join(", ")})` : m.title];
  if (m.body) out.push(...m.body.split(/\n+/));
  out.push(...m.points.map((p) => `• ${p}`));
  return out.join("\n");
}

export function entryToHtml(_data: MindpalaceData, e: Entry): string {
  const m = messageParts(e);
  let html = `<p><b>${esc(m.title)}</b>${m.info.length ? ` (${esc(m.info.join(", "))})` : ""}`;
  if (m.body) html += `<br>${esc(m.body).replace(/\n+/g, "<br>")}`;
  html += "</p>";
  if (m.points.length) html += `<ul>${m.points.map((p) => `<li>${esc(p)}</li>`).join("")}</ul>`;
  return html;
}

/** Copies one entry for a Teams chat or an e-mail (HTML with a plain-text fallback). */
export async function copyEntry(data: MindpalaceData, e: Entry): Promise<void> {
  await writeClipboard(entryToText(data, e), entryToHtml(data, e));
}

async function writeClipboard(text: string, html: string) {
  try {
    await navigator.clipboard.write([
      new ClipboardItem({
        "text/plain": new Blob([text], { type: "text/plain" }),
        "text/html": new Blob([html], { type: "text/html" }),
      }),
    ]);
  } catch {
    await navigator.clipboard.writeText(text);
  }
}

/** Copies rich HTML (Teams / Outlook keep the formatting) with a plain-text fallback. */
export async function copyTasks(data: MindpalaceData, blocks: PersonBlock[]): Promise<number> {
  const count = blocks.reduce((n, b) => n + b.tasks.length, 0);
  const text = tasksToText(data, blocks);
  const html = tasksToHtml(data, blocks);
  try {
    await navigator.clipboard.write([
      new ClipboardItem({
        "text/plain": new Blob([text], { type: "text/plain" }),
        "text/html": new Blob([html], { type: "text/html" }),
      }),
    ]);
  } catch {
    await navigator.clipboard.writeText(text);
  }
  return count;
}
