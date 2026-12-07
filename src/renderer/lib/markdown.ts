import type { Entry, MindpalaceData } from "../../shared/api";
import { indexTopics, isTopicArchived, pathLabel, todayIso, type TopicIndex } from "./model";

function safeName(name: string): string {
  return name.replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_").replace(/\s+/g, " ").trim().slice(0, 80) || "Thema";
}

function entryMd(e: Entry): string {
  const lines: string[] = [];
  const meta: string[] = [];
  if (e.urgent) meta.push("**dringend**");
  if (e.due) meta.push(`fällig ${e.due}`);
  const assignee = e.assignee ? ` [${e.assignee}]` : "";
  if (e.kind === "aufgabe") {
    lines.push(`- [${e.done ? "x" : " "}] ${e.title}${assignee}${meta.length ? ` — ${meta.join(", ")}` : ""}`);
    if (e.body) lines.push(`  ${e.body.replace(/\n/g, "\n  ")}`);
    for (const s of e.subtasks) lines.push(`  - [${s.done ? "x" : " "}] ${s.text}`);
  } else {
    lines.push(`- **${e.title}**${e.pinned ? " 📌" : ""}`);
    if (e.body) lines.push(`  ${e.body.replace(/\n/g, "\n  ")}`);
    for (const b of e.bullets) lines.push(`  - ${b}`);
  }
  return lines.join("\n");
}

function section(title: string, list: Entry[]): string {
  if (!list.length) return "";
  return `**${title}**\n\n${list.map(entryMd).join("\n")}\n\n`;
}

function topicBody(idx: TopicIndex, data: MindpalaceData, topicId: string, depth: number, archived: boolean): string {
  const t = idx.byId.get(topicId)!;
  const own = data.entries.filter((e) => e.topicId === topicId && (archived ? e.archived || isTopicArchived(idx, topicId) : !e.archived));
  let out = "";
  if (depth > 0) out += `${"#".repeat(Math.min(depth + 1, 6))} ${t.name}\n\n`;
  if (depth === 0 && t.summary && !archived) out += `> **Zusammenfassung** (${new Date(t.summary.at).toLocaleDateString("de-DE")})\n>\n> ${t.summary.text.replace(/\n/g, "\n> ")}\n\n`;
  out += section("Aufgaben", own.filter((e) => e.kind === "aufgabe" && !e.done));
  out += section("Gedanken", own.filter((e) => e.kind === "gedanke"));
  out += section("Erledigt", own.filter((e) => e.kind === "aufgabe" && e.done));
  for (const c of idx.children.get(topicId) ?? []) out += topicBody(idx, data, c.id, depth + 1, archived);
  return out;
}

/** Markdown mirror: one file per top-level topic under Themen/, plus Archiv.md and Unsortiert.md. */
export function buildMarkdownFiles(data: MindpalaceData): Record<string, string> {
  const idx = indexTopics(data.topics);
  const files: Record<string, string> = {};
  const used = new Set<string>();
  for (const root of idx.children.get(null) ?? []) {
    if (root.archived) continue;
    let name = safeName(root.name);
    while (used.has(name.toLowerCase())) name += "_";
    used.add(name.toLowerCase());
    files[`Themen/${name}.md`] = `# ${root.name}\n\n${topicBody(idx, data, root.id, 0, false)}`.trimEnd() + "\n";
  }
  const unsorted = data.entries.filter((e) => !e.topicId && !e.archived);
  if (unsorted.length) {
    files["Themen/Unsortiert.md"] =
      `# Unsortiert\n\n${section("Aufgaben", unsorted.filter((e) => e.kind === "aufgabe" && !e.done))}${section("Gedanken", unsorted.filter((e) => e.kind === "gedanke"))}${section("Erledigt", unsorted.filter((e) => e.kind === "aufgabe" && e.done))}`.trimEnd() + "\n";
  }
  // Archive grouped by folder path.
  const archived = data.entries.filter((e) => e.archived || isTopicArchived(idx, e.topicId));
  if (archived.length) {
    const byPath = new Map<string, Entry[]>();
    for (const e of archived) {
      const p = pathLabel(idx, e.topicId);
      byPath.set(p, [...(byPath.get(p) ?? []), e]);
    }
    let md = "# Archiv\n\n";
    for (const p of [...byPath.keys()].sort((a, b) => a.localeCompare(b, "de"))) {
      md += `## ${p}\n\n${byPath.get(p)!.map(entryMd).join("\n")}\n\n`;
    }
    files["Archiv.md"] = md.trimEnd() + "\n";
  }
  return files;
}

export async function buildBackupZip(data: MindpalaceData): Promise<{ name: string; bytes: Uint8Array }> {
  const { default: JSZip } = await import("jszip");
  const zip = new JSZip();
  for (const [path, content] of Object.entries(buildMarkdownFiles(data))) zip.file(path, content);
  zip.file("mindpalace.json", JSON.stringify(data, null, 2));
  const bytes = await zip.generateAsync({ type: "uint8array", compression: "DEFLATE" });
  return { name: `Mindpalace ${todayIso()}.zip`, bytes };
}
