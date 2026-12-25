//! "Fragen" (port of src/renderer/lib/chat.ts, the chat part of lib/ai.ts and ChatMarkdown.tsx's parser): prompt,
//! asking a provider, chats.json and a small Markdown parser for the answers.

use crate::model::{ChatMessage, ChatThread, ChatsFile, MindpalaceData, uid};
use crate::providers::Task;
use crate::search::{ContextOptions, build_chat_context, fold};
use crate::settings::Settings;
use serde_json::{Value, json};
use std::path::Path;

pub const MAX_CHATS: usize = 50;

/// ai.ts CHAT_SCHEMA.
pub fn chat_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["answer", "citations"],
        "properties": { "answer": { "type": "string" }, "citations": { "type": "array", "items": { "type": "string" } } }
    })
}

fn people_legend(data: &MindpalaceData) -> String {
    data.assignees
        .iter()
        .filter(|c| data.assignee_info.contains_key(*c) || data.me.as_ref() == Some(*c))
        .map(|c| format!("- {}{}", crate::ai::person_label(data, c), if data.me.as_ref() == Some(c) { " – das ist der Nutzer selbst („ich“, „meine Aufgaben“)" } else { "" }))
        .collect::<Vec<_>>()
        .join("\n")
}

/// ai.ts buildChatPrompt: `history` are earlier (role, text) turns of the chat.
pub fn build_chat_prompt(question: &str, context: &str, history: &[(String, String)], attached: bool, data: &MindpalaceData) -> String {
    let legend = people_legend(data);
    let start = history.len().saturating_sub(6);
    let hist = history[start..]
        .iter()
        .map(|(role, text)| {
            let t = if text.chars().count() > 1500 { format!("{} …", text.chars().take(1500).collect::<String>()) } else { text.clone() };
            format!("{}: {t}", if role == "user" { "Frage" } else { "Antwort" })
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut s = String::from(
        "Du bist der Assistent der Notiz-App „Mindpalace“. Beantworte die Frage des Nutzers ausschließlich auf Grundlage seiner Einträge unten (Gedanken und Aufgaben, sortiert nach Themen).

Regeln:
- {language} Antwort als Markdown (Absätze, Aufzählungen mit „- “, **fett** sparsam, bei Bedarf kurze Überschriften mit „###“).
- Belege jede Aussage zu einem Eintrag direkt dahinter mit seiner Kennung in doppelten eckigen Klammern, genau wie im Material, z. B. „Angebot an Müller schicken [[a1b2c3]]“. Keine anderen Link-Formate.
- citations: die Kennungen (ohne Klammern) aller Einträge, auf die sich die Antwort stützt.
- Kennungen erscheinen in der Antwort NUR in [[…]]; nie als Text („x15“) und nie zum Zählen oder Erwähnen.
- Datumsangaben relativ zu heute einordnen (z. B. „morgen“, „seit 2 Tagen überfällig“). „Bis Freitag“ = bis zum nächsten Freitag.
- Steht etwas nicht im Material, sag das offen. Erfinde keine Einträge, Namen, Termine oder Zahlen.
- Bearbeiter sind Kürzel wie „KP“; nenne sie so (bei bekanntem Namen gern „Erika Muster (EM)“). Fragt der Nutzer nach einem Namen („Was muss Erika noch machen?“), ist das Kürzel dieser Person gemeint.
",
    );
    s = s.replace("{language}", crate::ai::output_language());
    if !legend.is_empty() {
        s += &format!("Personen:\n{legend}\n");
    }
    if attached {
        s += "- Der Nutzer hat Einträge in den Chat gezogen (Abschnitt „Vom Nutzer angehängte Einträge“). „Das“, „dieser Eintrag“, „die Aufgabe“ usw. meinen diese Einträge. Soll etwas umformuliert, ergänzt oder aufgeteilt werden, gib den fertigen Vorschlag direkt aus.\n";
    }
    if !hist.is_empty() {
        s += &format!("\nBisheriger Verlauf:\n{hist}\n");
    }
    s += &format!("\nMaterial:\n\"\"\"\n{context}\n\"\"\"\n\nFrage: {question}");
    s
}

/// chat.ts titleFrom.
pub fn title_from(q: &str) -> String {
    let t = q.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 60 { format!("{} …", t.chars().take(57).collect::<String>()) } else { t }
}

/// storage.ts saveChats: chats.json next to mindpalace.json, `JSON.stringify(chats, null, 1)`, newest 50.
pub fn save_chats(dir: &Path, chats: &ChatsFile) -> anyhow::Result<()> {
    let mut file = chats.clone();
    file.chats.truncate(MAX_CHATS);
    let mut buf = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, serde_json::ser::PrettyFormatter::with_indent(b" "));
    serde::Serialize::serialize(&file, &mut ser)?;
    crate::storage::write_atomic(&dir.join(crate::storage::CHATS_FILE), &buf)
}

/// The ids cited inline as `[[id]]`.
pub fn inline_citations(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(a) = rest.find("[[") {
        let after = &rest[a + 2..];
        match after.find("]]") {
            Some(b) if b > 0 && !after[..b].chars().any(char::is_whitespace) && !after[..b].contains('[') => {
                out.push(after[..b].to_string());
                rest = &after[b + 2..];
            }
            _ => rest = after,
        }
    }
    out
}

pub struct AskInput<'a> {
    pub question: &'a str,
    /// Earlier turns of the chat (errors left out).
    pub history: Vec<(String, String)>,
    pub include_archive: bool,
    /// Entries attached to the chat (kept in focus for follow-ups).
    pub pinned: Vec<String>,
    /// Provider picked in the composer; None = the active one.
    pub provider: Option<String>,
    /// Model and level picked in the composer (empty = the provider's settings).
    pub pick: crate::model_catalog::Pick,
}

/// chat.ts ask, minus the state handling: retrieval, prompt, provider call → the assistant message (an error
/// message on failure).
pub fn answer(s: &Settings, data: &MindpalaceData, input: &AskInput) -> ChatMessage {
    let prev: Vec<&str> = input.history.iter().filter(|(r, _)| r == "user").map(|(_, t)| t.as_str()).collect();
    let prev = prev[prev.len().saturating_sub(2)..].join("\n");
    let pinned: Vec<String> = input.pinned.iter().filter(|id| data.entries.iter().any(|e| &e.id == *id)).cloned().collect();
    let ctx = build_chat_context(input.question, data, &ContextOptions { include_archive: input.include_archive, history: &prev, pinned: &pinned, ..Default::default() });
    let prompt = build_chat_prompt(input.question, &ctx.text, &input.history, !pinned.is_empty(), data);
    let now = crate::time::now_ms();
    match crate::run_ai::run_ai_pick(s, input.provider.as_deref(), Some(&input.pick), Task::Chat, &prompt, &chat_schema()) {
        Ok(run) => {
            let text = run.data.get("answer").and_then(Value::as_str).unwrap_or("").trim().to_string();
            let mut cites: Vec<String> = run.data.get("citations").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
            cites.extend(inline_citations(&text));
            let mut seen = std::collections::HashSet::new();
            let cites: Vec<String> = cites.into_iter().filter(|id| data.entries.iter().any(|e| &e.id == id) && seen.insert(id.clone())).collect();
            ChatMessage {
                id: uid(),
                role: "assistant".into(),
                text: if text.is_empty() { tr!("(keine Antwort)", "(no answer)").into() } else { text },
                citations: Some(cites),
                provider: Some(run.provider),
                model: run.model,
                duration_ms: Some(run.duration_ms as i64),
                at: crate::time::now_ms(),
                ..Default::default()
            }
        }
        Err(e) => ChatMessage { id: uid(), role: "assistant".into(), text: e, error: Some(true), at: now.max(crate::time::now_ms()), ..Default::default() },
    }
}

/// chat.ts: a question mentioning the archive searches it too.
pub fn mentions_archive(q: &str) -> bool {
    fold(q).split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.starts_with("archiv"))
}

/// Last question before an assistant message (for "Als Gedanke speichern").
pub fn question_for(chat: &ChatThread, message_id: &str) -> String {
    let i = chat.messages.iter().position(|m| m.id == message_id).unwrap_or(0);
    chat.messages[..i].iter().rev().find(|m| m.role == "user").map(|m| m.text.clone()).unwrap_or_else(|| chat.title.clone())
}

/* ---------------- Markdown (ChatMarkdown.tsx) ---------------- */

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(u8, String),
    Para(String),
    Code(String),
    Quote(Vec<Block>),
    Rule,
    List { ordered: bool, start: u32, items: Vec<ListItem> },
    Table { head: Vec<String>, rows: Vec<Vec<String>> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    pub text: String,
    pub checked: Option<bool>,
    pub children: Vec<Block>,
}

/// LIST_RE: indent, marker, rest.
fn list_line(l: &str) -> Option<(usize, String, String)> {
    let indent = l.len() - l.trim_start().len();
    let t = &l[indent..];
    let (marker, rest) = if let Some(r) = t.strip_prefix(['-', '*', '+']) {
        (t[..1].to_string(), r)
    } else {
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let after = &t[digits..];
        let r = after.strip_prefix(['.', ')'])?;
        (t[..digits + 1].to_string(), r)
    };
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = rest.trim_start();
    if rest.is_empty() {
        return None;
    }
    Some((indent, marker, rest.to_string()))
}

fn is_fence(l: &str) -> Option<&'static str> {
    let t = l.trim_start();
    if t.starts_with("```") {
        Some("```")
    } else if t.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

fn heading(l: &str) -> Option<(u8, String)> {
    let indent = l.len() - l.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let t = &l[indent..];
    let n = t.chars().take_while(|c| *c == '#').count();
    if n == 0 || n > 6 || !t[n..].starts_with([' ', '\t']) {
        return None;
    }
    let text = t[n..].trim().trim_end_matches('#').trim_end().to_string();
    Some((n as u8, text))
}

fn is_rule(l: &str) -> bool {
    let t: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_')) && l.len() - l.trim_start().len() <= 3
}

fn is_quote(l: &str) -> bool {
    let indent = l.len() - l.trim_start_matches(' ').len();
    indent <= 3 && l[indent..].starts_with('>')
}

fn is_table_sep(l: &str) -> bool {
    let t = l.trim().trim_start_matches('|').trim_end_matches('|');
    !t.is_empty() && t.split('|').all(|c| {
        let c = c.trim().trim_start_matches(':').trim_end_matches(':');
        c.len() >= 2 && c.chars().all(|x| x == '-')
    })
}

fn cells(l: &str) -> Vec<String> {
    l.trim().trim_start_matches('|').trim_end_matches('|').split('|').map(|c| c.trim().to_string()).collect()
}

pub fn parse_blocks(src: &str) -> Vec<Block> {
    let src = src.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = src.split('\n').collect();
    let mut out = vec![];
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        if let Some(f) = is_fence(line) {
            let mut body = vec![];
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with(f) {
                body.push(lines[i]);
                i += 1;
            }
            i += 1;
            out.push(Block::Code(body.join("\n")));
            continue;
        }
        if let Some((n, t)) = heading(line) {
            out.push(Block::Heading(n, t));
            i += 1;
            continue;
        }
        if is_rule(line) {
            out.push(Block::Rule);
            i += 1;
            continue;
        }
        if is_quote(line) {
            let mut body = vec![];
            while i < lines.len() && is_quote(lines[i]) {
                let t = lines[i].trim_start().trim_start_matches('>');
                body.push(t.strip_prefix(' ').unwrap_or(t).to_string());
                i += 1;
            }
            out.push(Block::Quote(parse_blocks(&body.join("\n"))));
            continue;
        }
        if line.contains('|') && i + 1 < lines.len() && is_table_sep(lines[i + 1]) {
            let head = cells(line);
            i += 2;
            let mut rows = vec![];
            while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                rows.push(cells(lines[i]));
                i += 1;
            }
            out.push(Block::Table { head, rows });
            continue;
        }
        if list_line(line).is_some() {
            let (b, next) = parse_list(&lines, i);
            out.push(b);
            i = next;
            continue;
        }
        let mut para = vec![];
        while i < lines.len() && !lines[i].trim().is_empty() && list_line(lines[i]).is_none() && is_fence(lines[i]).is_none() && heading(lines[i]).is_none() && !is_quote(lines[i]) {
            para.push(lines[i].trim());
            i += 1;
        }
        if para.is_empty() {
            // a line none of the rules take (e.g. "#tag"): keep it as text
            para.push(lines[i].trim());
            i += 1;
        }
        out.push(Block::Para(para.join("\n")));
    }
    out
}

fn parse_list(lines: &[&str], start: usize) -> (Block, usize) {
    let (indent, marker, _) = list_line(lines[start]).unwrap();
    let ordered = marker.chars().next().is_some_and(|c| c.is_ascii_digit());
    let start_no = if ordered { marker.trim_end_matches(['.', ')']).parse().unwrap_or(1) } else { 1 };
    let mut items: Vec<ListItem> = vec![];
    let mut i = start;
    while i < lines.len() {
        let m = list_line(lines[i]);
        let same = m.as_ref().is_some_and(|(ind, mk, _)| *ind == indent && mk.chars().next().is_some_and(|c| c.is_ascii_digit()) == ordered);
        if !same {
            if let Some((ind, _, _)) = &m
                && *ind > indent
                && !items.is_empty()
            {
                let (child, next) = parse_list(lines, i);
                items.last_mut().unwrap().children.push(child);
                i = next;
                continue;
            }
            let l = lines[i];
            if !l.trim().is_empty() && m.is_none() && l.starts_with([' ', '\t']) && !items.is_empty() {
                let last = items.last_mut().unwrap();
                last.text.push('\n');
                last.text.push_str(l.trim());
                i += 1;
                continue;
            }
            if l.trim().is_empty() && i + 1 < lines.len() && list_line(lines[i + 1]).is_some_and(|(ind, _, _)| ind >= indent) {
                i += 1;
                continue;
            }
            break;
        }
        let rest = m.unwrap().2;
        let task = rest.strip_prefix('[').and_then(|r| {
            let mut ch = r.chars();
            let c = ch.next()?;
            let r = ch.as_str().strip_prefix("] ")?;
            matches!(c, ' ' | 'x' | 'X').then(|| (c != ' ', r.trim_start().to_string()))
        });
        let (text, checked) = match task {
            Some((done, t)) => (t, Some(done)),
            None => (rest, None),
        };
        items.push(ListItem { text, checked, children: vec![] });
        i += 1;
    }
    (Block::List { ordered, start: start_no, items }, i)
}

/// One run of inline text with its style (ChatMarkdown renderInline, flattened).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    /// `[[id]]` citation (text is empty; the UI shows the entry).
    pub cite: Option<String>,
    /// Safe http(s)/mailto link.
    pub link: Option<String>,
}

fn find_close(s: &str, from: usize, pat: &str) -> Option<usize> {
    s[from..].find(pat).map(|p| p + from)
}

/// Inline Markdown: `[[id]]`, `code`, **bold**/__bold__, *italic*/_italic_, [text](href). Newlines stay in the text.
pub fn parse_inline(text: &str) -> Vec<Span> {
    let mut out = vec![];
    inline_into(text, false, false, &mut out);
    out
}

fn inline_into(text: &str, bold: bool, italic: bool, out: &mut Vec<Span>) {
    let mut plain = String::new();
    let flush = |plain: &mut String, out: &mut Vec<Span>| {
        if !plain.is_empty() {
            out.push(Span { text: std::mem::take(plain), bold, italic, ..Default::default() });
        }
    };
    let b = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        // [[id]]
        if rest.starts_with("[[")
            && let Some(end) = find_close(text, i + 2, "]]")
        {
            let id = &text[i + 2..end];
            if !id.is_empty() && !id.chars().any(|c| c.is_whitespace() || c == ']') {
                flush(&mut plain, out);
                out.push(Span { cite: Some(id.to_string()), bold, italic, ..Default::default() });
                i = end + 2;
                continue;
            }
        }
        // `code`
        if rest.starts_with('`')
            && let Some(end) = find_close(text, i + 1, "`")
            && end > i + 1
        {
            flush(&mut plain, out);
            out.push(Span { text: text[i + 1..end].to_string(), bold, italic, code: true, ..Default::default() });
            i = end + 1;
            continue;
        }
        // **bold** / __bold__
        let mut matched = false;
        for pat in ["**", "__"] {
            if rest.starts_with(pat)
                && let Some(end) = find_close(text, i + 2, pat)
                && end > i + 2
                && !text[i + 2..end].contains(&pat[..1])
            {
                flush(&mut plain, out);
                inline_into(&text[i + 2..end], true, italic, out);
                i = end + 2;
                matched = true;
                break;
            }
        }
        if matched {
            continue;
        }
        // *italic* / _italic_ (underscore only between non-alphanumerics)
        let c = b[i];
        if (c == b'*' || c == b'_') && i + 1 < text.len() && !(b[i + 1] as char).is_whitespace() && b[i + 1] != c {
            let prev_ok = c == b'*' || i == 0 || !(b[i - 1] as char).is_ascii_alphanumeric();
            if prev_ok && let Some(end) = find_close(text, i + 1, if c == b'*' { "*" } else { "_" }) {
                let next_ok = c == b'*' || end + 1 >= text.len() || !(b[end + 1] as char).is_ascii_alphanumeric();
                if next_ok && end > i + 1 {
                    flush(&mut plain, out);
                    inline_into(&text[i + 1..end], bold, true, out);
                    i = end + 1;
                    continue;
                }
            }
        }
        // [text](href)
        if c == b'['
            && let Some(close) = find_close(text, i + 1, "](")
            && !text[i + 1..close].contains(']')
            && let Some(end) = find_close(text, close + 2, ")")
        {
            let href = &text[close + 2..end];
            if !href.is_empty() && !href.chars().any(char::is_whitespace) {
                flush(&mut plain, out);
                let lower = href.to_ascii_lowercase();
                let safe = lower.starts_with("http:") || lower.starts_with("https:") || lower.starts_with("mailto:");
                let start = out.len();
                inline_into(&text[i + 1..close], bold, italic, out);
                if safe {
                    for s in &mut out[start..] {
                        s.link = Some(href.to_string());
                    }
                }
                i = end + 1;
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        plain.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut plain, out);
}

/// markdownToPlain: citations become entry titles, markup is dropped (for copying / saving as a thought).
pub fn markdown_to_plain(text: &str, title: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    for (n, line) in text.lines().enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let l = match heading(line) {
            Some((_, t)) => t,
            None => line.to_string(),
        };
        for s in parse_inline(&l) {
            match &s.cite {
                Some(id) => {
                    while out.ends_with([' ', '\t']) {
                        out.pop();
                    }
                    if let Some(t) = title(id) {
                        out.push_str(&format!(" („{t}“)"));
                    }
                }
                None => out.push_str(&s.text),
            }
        }
    }
    out.trim().to_string()
}

/// A chat with a new user message appended (or a new chat), as chat.ts ask does before the request.
pub fn with_question(chat: Option<&ChatThread>, q: &str, include_archive: bool, attachments: Vec<String>, provider: Option<String>) -> ChatThread {
    let now = crate::time::now_ms();
    let msg = ChatMessage {
        id: uid(),
        role: "user".into(),
        text: q.to_string(),
        include_archive: include_archive.then_some(true),
        attachments: (!attachments.is_empty()).then_some(attachments),
        at: now,
        ..Default::default()
    };
    match chat {
        Some(c) => {
            let mut c = c.clone();
            c.provider = provider;
            c.updated_at = now;
            c.messages.push(msg);
            c
        }
        None => ChatThread { id: uid(), title: title_from(q), provider, created_at: now, updated_at: now, messages: vec![msg], ..Default::default() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks() {
        let b = parse_blocks("### Offen\n\nDas ist **wichtig** [[e1]].\nZweite Zeile\n\n- eins\n  - unter\n- zwei\n\n1. a\n2. b\n\n```\ncode\n```\n> zitat\n\n---\n| a | b |\n|---|---|\n| 1 | 2 |");
        assert_eq!(b[0], Block::Heading(3, "Offen".into()));
        assert_eq!(b[1], Block::Para("Das ist **wichtig** [[e1]].\nZweite Zeile".into()));
        match &b[2] {
            Block::List { ordered: false, items, .. } => {
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].children.len(), 1);
            }
            x => panic!("{x:?}"),
        }
        assert!(matches!(&b[3], Block::List { ordered: true, start: 1, items } if items.len() == 2));
        assert_eq!(b[4], Block::Code("code".into()));
        assert_eq!(b[5], Block::Quote(vec![Block::Para("zitat".into())]));
        assert_eq!(b[6], Block::Rule);
        assert!(matches!(&b[7], Block::Table { head, rows } if head.len() == 2 && rows.len() == 1));
    }

    #[test]
    fn inline() {
        let s = parse_inline("Das **ist** `x` *kursiv* [[ab12]] und [Link](https://a.b) snake_case_name");
        assert_eq!(s[0].text, "Das ");
        assert!(s[1].bold && s[1].text == "ist");
        assert!(s[3].code && s[3].text == "x");
        assert!(s[5].italic && s[5].text == "kursiv");
        assert_eq!(s[7].cite.as_deref(), Some("ab12"));
        assert!(s.iter().any(|x| x.link.as_deref() == Some("https://a.b") && x.text == "Link"));
        assert!(s.last().unwrap().text.ends_with("snake_case_name"));
        assert_eq!(inline_citations("a [[x1]] b [[y 2]] [[z3]]"), vec!["x1", "z3"]);
    }

    #[test]
    fn plain_text() {
        let p = markdown_to_plain("### Titel\n- **Angebot** schicken [[e1]]\n- weg [[gone]]", |id| (id == "e1").then(|| "Angebot an Müller".to_string()));
        assert_eq!(p, "Titel\n- Angebot schicken („Angebot an Müller“)\n- weg");
    }

    #[test]
    fn titles_and_archive() {
        assert_eq!(title_from("  Was   ist offen? "), "Was ist offen?");
        assert_eq!(title_from(&"x".repeat(70)).chars().count(), 59);
        assert!(mentions_archive("Was steht im Archiv?"));
        assert!(!mentions_archive("Was ist offen?"));
    }

    #[test]
    fn prompt_contains_history_and_material() {
        let data = MindpalaceData::default();
        let p = build_chat_prompt("Was ist offen?", "MATERIAL", &[("user".into(), "Vorher?".into()), ("assistant".into(), "Antwort.".into())], false, &data);
        assert!(p.contains("Bisheriger Verlauf:\nFrage: Vorher?\n\nAntwort: Antwort."));
        assert!(p.ends_with("Material:\n\"\"\"\nMATERIAL\n\"\"\"\n\nFrage: Was ist offen?"));
    }

    #[test]
    fn chats_roundtrip() {
        let dir = std::env::temp_dir().join(format!("mp-chats-{}", uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = with_question(None, "Was ist offen?", false, vec![], None);
        save_chats(&dir, &ChatsFile { chats: vec![c.clone()], ..Default::default() }).unwrap();
        let text = std::fs::read_to_string(dir.join("chats.json")).unwrap();
        assert!(text.starts_with("{\n \"version\": 1,"));
        let back = crate::storage::load_chats(&dir);
        assert_eq!(back.chats[0].title, "Was ist offen?");
        assert_eq!(back.chats[0].messages[0].role, "user");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
