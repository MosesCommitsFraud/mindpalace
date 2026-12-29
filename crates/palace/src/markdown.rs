//! Markdown mirror (port of src/renderer/lib/markdown.ts): one file per top-level topic under Themen/,
//! plus Themen/Unsortiert.md and Archiv.md.

use crate::model::{Entry, MindpalaceData, Topic};
use std::collections::{BTreeMap, HashMap};

/// `localeCompare(b, "de", { sensitivity: "base" })` for the strings the app sorts: case and umlauts fold.
pub fn de_key(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .flat_map(|c| match c {
            'ä' | 'á' | 'à' | 'â' => vec!['a'],
            'ö' | 'ó' | 'ò' | 'ô' => vec!['o'],
            'ü' | 'ú' | 'ù' | 'û' => vec!['u'],
            'é' | 'è' | 'ê' => vec!['e'],
            'ß' => vec!['s', 's'],
            c => vec![c],
        })
        .collect()
}

/// model.ts indexTopics: children per parent (unknown parents count as top level), sorted by name.
pub struct TopicIndex<'a> {
    pub by_id: HashMap<&'a str, &'a Topic>,
    pub children: HashMap<Option<&'a str>, Vec<&'a Topic>>,
}

impl<'a> TopicIndex<'a> {
    pub fn new(topics: &'a [Topic]) -> Self {
        let by_id: HashMap<&str, &Topic> = topics.iter().map(|t| (t.id.as_str(), t)).collect();
        let mut children: HashMap<Option<&str>, Vec<&Topic>> = HashMap::new();
        for t in topics {
            let p = t.parent_id.as_deref().filter(|p| by_id.contains_key(p));
            children.entry(p).or_default().push(t);
        }
        for list in children.values_mut() {
            list.sort_by_key(|t| de_key(&t.name));
        }
        Self { by_id, children }
    }

    pub fn path(&self, id: Option<&str>) -> Vec<&'a Topic> {
        let mut out = vec![];
        let mut cur = id.and_then(|i| self.by_id.get(i).copied());
        let mut guard = 0;
        while let Some(t) = cur {
            out.push(t);
            cur = t.parent_id.as_deref().and_then(|p| self.by_id.get(p).copied());
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        out.reverse();
        out
    }

    pub fn path_label(&self, id: Option<&str>) -> String {
        if id.is_none() {
            return tr!("Unsortiert", "Unsorted").into();
        }
        self.path(id).iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(" › ")
    }

    pub fn is_archived(&self, id: Option<&str>) -> bool {
        self.path(id).iter().any(|t| t.archived)
    }
}

fn safe_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20 { '_' } else { c }).collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = collapsed.trim().chars().take(80).collect();
    if cut.is_empty() { tr!("Thema", "Topic").into() } else { cut }
}

fn entry_md(e: &Entry) -> String {
    let mut lines = vec![];
    let mut meta = vec![];
    if e.urgent {
        meta.push(tr!("**dringend**", "**urgent**").to_string());
    }
    if let Some(d) = &e.due {
        meta.push(trf!("fällig {d}", "due {d}"));
    }
    let assignee = if e.has_any_assignee() { format!(" [{}]", e.who_label()) } else { String::new() };
    if e.is_task() {
        let m = if meta.is_empty() { String::new() } else { format!(" — {}", meta.join(", ")) };
        lines.push(format!("- [{}] {}{assignee}{m}", if e.done { "x" } else { " " }, e.title));
        if !e.body.is_empty() {
            lines.push(format!("  {}", e.body.replace('\n', "\n  ")));
        }
        for s in &e.subtasks {
            lines.push(format!("  - [{}] {}", if s.done { "x" } else { " " }, s.text));
        }
    } else {
        lines.push(format!("- **{}**{}", e.title, if e.pinned { " 📌" } else { "" }));
        if !e.body.is_empty() {
            lines.push(format!("  {}", e.body.replace('\n', "\n  ")));
        }
        for b in &e.bullets {
            lines.push(format!("  - {b}"));
        }
    }
    lines.join("\n")
}

fn section(title: &str, list: &[&Entry]) -> String {
    if list.is_empty() {
        return String::new();
    }
    format!("**{title}**\n\n{}\n\n", list.iter().map(|e| entry_md(e)).collect::<Vec<_>>().join("\n"))
}

/// `new Date(ms).toLocaleDateString("de-DE")` = "7.12.2026".
fn de_date(ms: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    Local.timestamp_millis_opt(ms).single().map(|t| trf!("{}.{}.{}", "{}/{}/{}", t.day(), t.month(), t.year())).unwrap_or_default()
}

fn topic_body(idx: &TopicIndex, data: &MindpalaceData, topic_id: &str, depth: usize, archived: bool) -> String {
    let t = idx.by_id[topic_id];
    let own: Vec<&Entry> = data
        .entries
        .iter()
        .filter(|e| e.topic_id.as_deref() == Some(topic_id) && if archived { e.archived || idx.is_archived(Some(topic_id)) } else { !e.archived })
        .collect();
    let mut out = String::new();
    if depth > 0 {
        out += &format!("{} {}\n\n", "#".repeat((depth + 1).min(6)), t.name);
    }
    if depth == 0
        && !archived
        && let Some(s) = &t.summary
    {
        out += &trf!("> **Zusammenfassung** ({})\n>\n> {}\n\n", "> **Summary** ({})\n>\n> {}\n\n", de_date(s.at), s.text.replace('\n', "\n> "));
    }
    let tasks: Vec<&Entry> = own.iter().copied().filter(|e| e.is_task() && !e.done).collect();
    let thoughts: Vec<&Entry> = own.iter().copied().filter(|e| !e.is_task()).collect();
    let done: Vec<&Entry> = own.iter().copied().filter(|e| e.is_task() && e.done).collect();
    out += &section(tr!("Aufgaben", "Tasks"), &tasks);
    out += &section(tr!("Gedanken", "Thoughts"), &thoughts);
    out += &section(tr!("Erledigt", "Done"), &done);
    for c in idx.children.get(&Some(topic_id)).map(Vec::as_slice).unwrap_or(&[]) {
        out += &topic_body(idx, data, &c.id, depth + 1, archived);
    }
    out
}

/// Relative path ("Themen/Nordwind.md") → file content.
pub fn build_markdown_files(data: &MindpalaceData) -> BTreeMap<String, String> {
    let idx = TopicIndex::new(&data.topics);
    let mut files = BTreeMap::new();
    let mut used = std::collections::HashSet::new();
    for root in idx.children.get(&None).map(Vec::as_slice).unwrap_or(&[]) {
        if root.archived {
            continue;
        }
        let mut name = safe_name(&root.name);
        while used.contains(&name.to_lowercase()) {
            name.push('_');
        }
        used.insert(name.to_lowercase());
        files.insert(format!("Themen/{name}.md"), format!("# {}\n\n{}", root.name, topic_body(&idx, data, &root.id, 0, false)).trim_end().to_string() + "\n");
    }
    let unsorted: Vec<&Entry> = data.entries.iter().filter(|e| e.topic_id.is_none() && !e.archived).collect();
    if !unsorted.is_empty() {
        let tasks: Vec<&Entry> = unsorted.iter().copied().filter(|e| e.is_task() && !e.done).collect();
        let thoughts: Vec<&Entry> = unsorted.iter().copied().filter(|e| !e.is_task()).collect();
        let done: Vec<&Entry> = unsorted.iter().copied().filter(|e| e.is_task() && e.done).collect();
        files.insert(
            "Themen/Unsortiert.md".into(),
            trf!("# Unsortiert\n\n{}{}{}", "# Unsorted\n\n{}{}{}", section(tr!("Aufgaben", "Tasks"), &tasks), section(tr!("Gedanken", "Thoughts"), &thoughts), section(tr!("Erledigt", "Done"), &done)).trim_end().to_string() + "\n",
        );
    }
    let archived: Vec<&Entry> = data.entries.iter().filter(|e| e.archived || idx.is_archived(e.topic_id.as_deref())).collect();
    if !archived.is_empty() {
        let mut by_path: Vec<(String, Vec<&Entry>)> = vec![];
        for e in archived {
            let p = idx.path_label(e.topic_id.as_deref());
            match by_path.iter_mut().find(|(k, _)| *k == p) {
                Some((_, v)) => v.push(e),
                None => by_path.push((p, vec![e])),
            }
        }
        by_path.sort_by_key(|(k, _)| de_key(k));
        let mut md = tr!("# Archiv\n\n", "# Archive\n\n").to_string();
        for (p, list) in by_path {
            md += &format!("## {p}\n\n{}\n\n", list.iter().map(|e| entry_md(e)).collect::<Vec<_>>().join("\n"));
        }
        files.insert("Archiv.md".into(), md.trim_end().to_string() + "\n");
    }
    files
}
