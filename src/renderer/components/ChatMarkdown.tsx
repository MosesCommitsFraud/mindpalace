// A small Markdown renderer for chat answers, styled by DevBench's `.chat-markdown` rules
// (ported into devbench.css). Supports headings, paragraphs, nested lists, task lists, quotes,
// code fences, tables, hr and inline bold/italic/code/links. Entry citations `[[id]]` render
// as DevBench-style context chips through `renderCitation`. No raw HTML is ever rendered.
import { Fragment, type ReactNode } from "react";
import { cn } from "../lib/cn";

type Block =
  | { t: "h"; level: number; text: string }
  | { t: "p"; text: string }
  | { t: "code"; text: string }
  | { t: "quote"; blocks: Block[] }
  | { t: "hr" }
  | { t: "list"; ordered: boolean; start: number; items: { text: string; checked: boolean | null; children: Block[] }[] }
  | { t: "table"; head: string[]; rows: string[][] };

const LIST_RE = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;

function parseBlocks(src: string): Block[] {
  const lines = src.replace(/\r\n?/g, "\n").split("\n");
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const fence = /^\s*(```|~~~)/.exec(line);
    if (fence) {
      const body: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trim().startsWith(fence[1])) body.push(lines[i++]);
      i++;
      out.push({ t: "code", text: body.join("\n") });
      continue;
    }
    const h = /^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$/.exec(line);
    if (h) {
      out.push({ t: "h", level: h[1].length, text: h[2] });
      i++;
      continue;
    }
    if (/^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(line)) {
      out.push({ t: "hr" });
      i++;
      continue;
    }
    if (/^\s{0,3}>/.test(line)) {
      const body: string[] = [];
      while (i < lines.length && /^\s{0,3}>/.test(lines[i])) body.push(lines[i++].replace(/^\s{0,3}>\s?/, ""));
      out.push({ t: "quote", blocks: parseBlocks(body.join("\n")) });
      continue;
    }
    if (line.includes("|") && i + 1 < lines.length && /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(lines[i + 1])) {
      const cells = (l: string) => l.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map((c) => c.trim());
      const head = cells(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].includes("|") && lines[i].trim()) rows.push(cells(lines[i++]));
      out.push({ t: "table", head, rows });
      continue;
    }
    if (LIST_RE.test(line)) {
      const [block, next] = parseList(lines, i);
      out.push(block);
      i = next;
      continue;
    }
    const para: string[] = [];
    while (i < lines.length && lines[i].trim() && !LIST_RE.test(lines[i]) && !/^\s*(```|~~~|#{1,6}\s|>)/.test(lines[i])) para.push(lines[i++].trim());
    out.push({ t: "p", text: para.join("\n") });
  }
  return out;
}

function parseList(lines: string[], start: number): [Block, number] {
  const first = LIST_RE.exec(lines[start])!;
  const indent = first[1].length;
  const ordered = /\d/.test(first[2]);
  const block: Extract<Block, { t: "list" }> = { t: "list", ordered, start: ordered ? parseInt(first[2], 10) : 1, items: [] };
  let i = start;
  while (i < lines.length) {
    const m = LIST_RE.exec(lines[i]);
    if (!m || m[1].length !== indent || /\d/.test(m[2]) !== ordered) {
      if (m && m[1].length > indent && block.items.length) {
        const [child, next] = parseList(lines, i);
        block.items[block.items.length - 1].children.push(child);
        i = next;
        continue;
      }
      // continuation line of the previous item
      if (lines[i].trim() && !m && /^\s+/.test(lines[i]) && block.items.length) {
        block.items[block.items.length - 1].text += "\n" + lines[i].trim();
        i++;
        continue;
      }
      if (!lines[i].trim() && i + 1 < lines.length && LIST_RE.test(lines[i + 1]) && (LIST_RE.exec(lines[i + 1])![1].length >= indent)) {
        i++;
        continue;
      }
      break;
    }
    const task = /^\[([ xX])\]\s+(.*)$/.exec(m[3]);
    block.items.push({ text: task ? task[2] : m[3], checked: task ? task[1] !== " " : null, children: [] });
    i++;
  }
  return [block, i];
}

/* ---------------- inline ---------------- */

const INLINE_RE = /(\[\[([^\]\s]+)\]\])|(`([^`]+)`)|(\*\*([^*]+)\*\*|__([^_]+)__)|(\*([^*\s][^*]*?)\*|(?<![A-Za-z0-9])_([^_\s][^_]*?)_(?![A-Za-z0-9]))|(\[([^\]]+)\]\(([^)\s]+)\))/g;

function renderInline(text: string, cite: (id: string) => ReactNode, key = "i"): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let n = 0;
  const pushText = (s: string) => {
    const parts = s.split("\n");
    parts.forEach((p, j) => {
      if (j) out.push(<br key={`${key}-br${n++}`} />);
      if (p) out.push(p);
    });
  };
  for (const m of text.matchAll(INLINE_RE)) {
    if (m.index! > last) pushText(text.slice(last, m.index));
    const k = `${key}-${n++}`;
    if (m[1]) out.push(<Fragment key={k}>{cite(m[2])}</Fragment>);
    else if (m[3]) out.push(<code key={k}>{m[4]}</code>);
    else if (m[5]) out.push(<strong key={k}>{renderInline(m[6] ?? m[7], cite, k)}</strong>);
    else if (m[8]) out.push(<em key={k}>{renderInline(m[9] ?? m[10], cite, k)}</em>);
    else if (m[11]) {
      const href = m[13];
      const safe = /^(https?:|mailto:)/i.test(href);
      out.push(
        safe ? (
          <a
            key={k}
            href={href}
            onClick={(e) => {
              e.preventDefault();
              window.mindpalace.window.openExternal(href);
            }}
          >
            {renderInline(m[12], cite, k)}
          </a>
        ) : (
          <Fragment key={k}>{renderInline(m[12], cite, k)}</Fragment>
        ),
      );
    }
    last = m.index! + m[0].length;
  }
  if (last < text.length) pushText(text.slice(last));
  return out;
}

function renderBlocks(blocks: Block[], cite: (id: string) => ReactNode, key: string): ReactNode[] {
  return blocks.map((b, i) => {
    const k = `${key}.${i}`;
    switch (b.t) {
      case "h": {
        // Message headings start at h3 like DevBench's MESSAGE_HEADING_LEVEL offset.
        const level = Math.min(6, b.level + 2);
        const H = `h${level}` as "h3";
        return <H key={k}>{renderInline(b.text, cite, k)}</H>;
      }
      case "p":
        return <p key={k}>{renderInline(b.text, cite, k)}</p>;
      case "code":
        return (
          <pre key={k}>
            <code>{b.text}</code>
          </pre>
        );
      case "hr":
        return <hr key={k} />;
      case "quote":
        return <blockquote key={k}>{renderBlocks(b.blocks, cite, k)}</blockquote>;
      case "table":
        return (
          <div key={k} className="chat-markdown-table-container">
            <table>
              <thead>
                <tr>
                  {b.head.map((c, j) => (
                    <th key={j}>{renderInline(c, cite, `${k}h${j}`)}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {b.rows.map((r, ri) => (
                  <tr key={ri}>
                    {r.map((c, j) => (
                      <td key={j}>{renderInline(c, cite, `${k}r${ri}c${j}`)}</td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        );
      case "list": {
        const items = b.items.map((it, j) => (
          <li key={j} className={cn(it.checked !== null && "task-list-item")}>
            {it.checked !== null && <input type="checkbox" checked={it.checked} disabled readOnly />}
            {renderInline(it.text, cite, `${k}l${j}`)}
            {renderBlocks(it.children, cite, `${k}l${j}`)}
          </li>
        ));
        return b.ordered ? (
          <ol key={k} start={b.start}>
            {items}
          </ol>
        ) : (
          <ul key={k}>{items}</ul>
        );
      }
    }
  });
}

export function ChatMarkdown({ text, className, renderCitation }: { text: string; className?: string; renderCitation?: (id: string) => ReactNode }) {
  const cite = renderCitation ?? ((id: string) => `[[${id}]]`);
  return <div className={cn("chat-markdown w-full min-w-0 [overflow-wrap:anywhere] [word-break:break-word]", className)}>{renderBlocks(parseBlocks(text), cite, "b")}</div>;
}

/** Plain text of a Markdown answer (for saving it as a thought). Citations become entry titles. */
export function markdownToPlain(text: string, title: (id: string) => string): string {
  return text
    .replace(/\s*\[\[([^\]\s]+)\]\]/g, (_m, id: string) => {
      const t = title(id);
      return t ? ` („${t}“)` : "";
    })
    .replace(/\*\*([^*]+)\*\*|__([^_]+)__/g, "$1$2")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/^\s{0,3}#{1,6}\s+/gm, "")
    .trim();
}
