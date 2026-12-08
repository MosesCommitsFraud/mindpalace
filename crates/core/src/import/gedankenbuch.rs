//! Backups of the old Gedankenbuch web artifact (gedankenbuch.json export or its localStorage state)
//! → Mindpalace data (port of model.ts isGedankenbuchBackup / fromGedankenbuch).

use crate::model::{Entry, EntryKind, MindpalaceData, Subtask, Topic, TopicSummary, uid};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// The artifact keeps its buckets either as arrays (export) or as objects keyed by id (localStorage).
fn gb_list(c: Option<&Value>) -> Vec<Map<String, Value>> {
    match c {
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_object().cloned()).collect(),
        Some(Value::Object(o)) => o
            .iter()
            .filter_map(|(id, v)| {
                let mut m = v.as_object()?.clone();
                if m.get("id").and_then(Value::as_str).is_none() {
                    m.insert("id".into(), Value::String(id.clone()));
                }
                Some(m)
            })
            .collect(),
        _ => vec![],
    }
}

fn s<'a>(m: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    m.get(k).and_then(Value::as_str)
}
fn b(m: &Map<String, Value>, k: &str) -> bool {
    m.get(k).and_then(Value::as_bool).unwrap_or(false)
}
fn n(m: &Map<String, Value>, k: &str) -> Option<i64> {
    m.get(k).and_then(Value::as_f64).map(|f| f as i64)
}

pub fn is_gedankenbuch_backup(raw: &Value) -> bool {
    let Some(d) = raw.as_object() else { return false };
    if d.get("app").and_then(Value::as_str) == Some("Gedankenbuch") {
        return true;
    }
    // localStorage dump: objects keyed by id, with "arch" / "cfg" buckets
    if d.contains_key("arch") || d.contains_key("cfg") {
        return true;
    }
    let entries = gb_list(d.get("entries"));
    let topics = gb_list(d.get("topics"));
    entries.iter().any(|e| e.contains_key("text") || e.contains_key("subs") || e.contains_key("topic") || s(e, "type") == Some("todo"))
        || topics.iter().any(|t| t.contains_key("parent") || s(t, "kind") == Some("topic"))
}

fn is_bullet(l: &str) -> Option<&str> {
    let t = l.trim_start();
    for p in ['-', '•', '*'] {
        if let Some(rest) = t.strip_prefix(p)
            && rest.starts_with(char::is_whitespace)
        {
            return Some(rest.trim());
        }
    }
    None
}

/// Converts a gedankenbuch.json (web artifact export, or its localStorage state) into Mindpalace data.
pub fn from_gedankenbuch(raw: &Value, assignees: &[String]) -> MindpalaceData {
    let now = crate::time::now_ms();
    let d = raw.as_object().cloned().unwrap_or_default();
    let mut topics: Vec<Topic> = gb_list(d.get("topics"))
        .into_iter()
        .filter(|t| s(t, "id").is_some_and(|x| !x.is_empty()) && s(t, "name").is_some_and(|x| !x.is_empty()) && !b(t, "deleted"))
        .map(|t| {
            let id = s(&t, "id").unwrap().to_string();
            Topic {
                parent_id: s(&t, "parent").filter(|p| !p.is_empty() && *p != id).map(str::to_string),
                name: s(&t, "name").unwrap().to_string(),
                archived: b(&t, "archived"),
                archived_at: n(&t, "archivedAt"),
                default_assignee: s(&t, "defAssignee").filter(|a| !a.is_empty()).map(str::to_string),
                summary: s(&t, "summary").filter(|x| !x.is_empty()).map(|text| TopicSummary { text: text.to_string(), at: n(&t, "summaryAt").unwrap_or(now) }),
                icon: None,
                created_at: n(&t, "created").unwrap_or(now),
                id,
                ..Default::default()
            }
        })
        .collect();
    let mut all = gb_list(d.get("entries"));
    for mut e in gb_list(d.get("archive")).into_iter().chain(gb_list(d.get("arch"))) {
        e.insert("archived".into(), Value::Bool(true));
        all.push(e);
    }
    let all: Vec<_> = all.into_iter().filter(|e| s(e, "id").is_some_and(|x| !x.is_empty()) && !b(e, "deleted") && !matches!(s(e, "kind"), Some("topic") | Some("config"))).collect();
    let mut codes: Vec<String> = vec![];
    let mut add_code = |c: &str| {
        if !codes.iter().any(|x| x == c) {
            codes.push(c.to_string());
        }
    };
    for a in assignees {
        add_code(a);
    }
    if let Some(people) = d.get("cfg").and_then(|c| c.get("cfg_people")).and_then(|p| p.get("people")).and_then(Value::as_array) {
        for p in people.iter().filter_map(Value::as_str).map(str::trim).filter(|p| !p.is_empty()) {
            add_code(p);
        }
    }
    let mut seen = HashSet::new();
    let mut entries: Vec<Entry> = vec![];
    for (i, e) in all.iter().filter(|e| seen.insert(s(e, "id").unwrap().to_string())).enumerate() {
        let task = s(e, "type") == Some("todo");
        let text = s(e, "text").unwrap_or("");
        let bullets: Vec<String> = text.split('\n').filter_map(is_bullet).filter(|x| !x.is_empty()).map(str::to_string).collect();
        let body_lines: Vec<&str> = text.split('\n').filter(|l| is_bullet(l).is_none()).collect();
        if let Some(a) = s(e, "assignee").filter(|a| !a.is_empty()) {
            add_code(a);
        }
        let urgent = task && b(e, "prio");
        let created = n(e, "created").unwrap_or(now);
        entries.push(Entry {
            id: s(e, "id").unwrap().to_string(),
            kind: if task { EntryKind::Aufgabe } else { EntryKind::Gedanke },
            title: s(e, "title").unwrap_or("").to_string(),
            body: if task { text.trim().to_string() } else { body_lines.join("\n").trim().to_string() },
            bullets: if task { vec![] } else { bullets },
            topic_id: s(e, "topic").filter(|t| !t.is_empty()).map(str::to_string),
            due: s(e, "due").filter(|x| !x.is_empty()).map(str::to_string),
            priority: if urgent { 4 } else { 0 },
            urgent,
            done: b(e, "done"),
            done_at: n(e, "doneAt"),
            subtasks: e
                .get("subs")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_object)
                        .map(|x| Subtask { id: s(x, "id").map(str::to_string).unwrap_or_else(uid), text: s(x, "t").unwrap_or("").to_string(), done: b(x, "d") })
                        .collect()
                })
                .unwrap_or_default(),
            assignee: if task { s(e, "assignee").filter(|a| !a.is_empty()).map(str::to_string) } else { None },
            pinned: b(e, "pinned"),
            archived: b(e, "archived"),
            archived_at: n(e, "archivedAt"),
            original: s(e, "raw").unwrap_or("").to_string(),
            created_at: created,
            updated_at: n(e, "updated").unwrap_or(created),
            order: e.get("ord").and_then(Value::as_f64).unwrap_or(i as f64),
            ..Default::default()
        });
    }
    // entries pointing at a topic that is not in the file land in "Unsortiert"
    let ids: HashSet<String> = topics.iter().map(|t| t.id.clone()).collect();
    for e in &mut entries {
        if e.topic_id.as_ref().is_some_and(|t| !ids.contains(t)) {
            e.topic_id = None;
        }
    }
    for t in &mut topics {
        if t.parent_id.as_ref().is_some_and(|p| !ids.contains(p)) {
            t.parent_id = None;
        }
    }
    MindpalaceData { topics, entries, assignees: codes, ..Default::default() }
}
