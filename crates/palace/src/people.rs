//! People (Bearbeiter): add, rename, remove, names (actions.ts assignees part) and the task export for
//! Teams / e-mail (lib/exportTasks.ts, plain text).

use crate::markdown::TopicIndex;
use crate::model::{AssigneeInfo, Entry, MindpalaceData};
use serde_json::Value;

/// Normalises a code: no "@", upper case. Err with a user-facing text when invalid.
pub fn clean_code(raw: &str) -> Result<String, String> {
    let c = raw.trim().trim_start_matches('@').to_uppercase();
    if c.is_empty() || c.chars().count() > 8 || !c.chars().all(|ch| ch.is_ascii_alphanumeric() || "ÄÖÜ".contains(ch)) {
        return Err(tr!("Ein Kürzel hat 1 bis 8 Buchstaben oder Ziffern.", "Initials are 1 to 8 letters or digits.").into());
    }
    Ok(c)
}

pub fn add_assignee(d: &mut MindpalaceData, code: &str) {
    if !d.assignees.iter().any(|a| a == code) {
        d.assignees.push(code.to_string());
    }
}

fn trash_entries_mut(d: &mut MindpalaceData) -> impl Iterator<Item = &mut serde_json::Map<String, Value>> {
    d.trash.iter_mut().filter_map(|t| t.get_mut("entry")).filter_map(Value::as_object_mut)
}

/// A trashed entry is raw JSON: swaps (or with None drops) `code` in its "assignee" and "assignees".
fn replace_in_trashed(e: &mut serde_json::Map<String, Value>, code: &str, to: Option<&str>) {
    let swap = |v: &Value| -> Option<Value> {
        match v.as_str() {
            Some(c) if c == code => Some(to.map(|t| Value::String(t.into())).unwrap_or(Value::Null)),
            _ => Some(v.clone()),
        }
    };
    let list: Vec<Value> = e.get("assignees").and_then(Value::as_array).map(|a| a.iter().filter_map(swap).filter(|v| !v.is_null()).collect()).unwrap_or_default();
    if e.contains_key("assignees") {
        e.insert("assignees".into(), Value::Array(list.clone()));
    }
    if e.get("assignee").and_then(Value::as_str) == Some(code) {
        // the next one in the list moves up when the first is removed
        let next = to.map(|t| Value::String(t.into())).or_else(|| list.first().cloned()).unwrap_or(Value::Null);
        e.insert("assignee".into(), next);
    }
}

/// Removes a person; with `unassign` their tasks (also in the trash) and folder defaults lose the code.
pub fn remove_assignee(d: &mut MindpalaceData, code: &str, unassign: bool) {
    d.assignees.retain(|a| a != code);
    d.assignee_colors.remove(code);
    d.assignee_info.remove(code);
    if !unassign {
        return;
    }
    if d.me.as_deref() == Some(code) {
        d.me = None;
    }
    for e in d.entries.iter_mut().filter(|e| e.has_assignee(code)) {
        let rest: Vec<String> = e.who().iter().filter(|c| *c != code).cloned().collect();
        e.set_who(rest);
    }
    for e in trash_entries_mut(d) {
        replace_in_trashed(e, code, None);
    }
    for t in d.topics.iter_mut().filter(|t| t.default_assignee.as_deref() == Some(code)) {
        t.default_assignee = None;
    }
}

/// Renames a person everywhere. Err when the new code is invalid or taken.
pub fn rename_assignee(d: &mut MindpalaceData, from: &str, to: &str) -> Result<(), String> {
    let next = clean_code(to)?;
    if next == from {
        return Ok(());
    }
    if d.assignees.iter().any(|a| *a == next) {
        return Err(trf!("{next} gibt es schon.", "{next} already exists."));
    }
    for a in d.assignees.iter_mut().filter(|a| *a == from) {
        *a = next.clone();
    }
    if !d.assignees.contains(&next) {
        d.assignees.push(next.clone());
    }
    if d.me.as_deref() == Some(from) {
        d.me = Some(next.clone());
    }
    for e in d.entries.iter_mut().filter(|e| e.has_assignee(from)) {
        let renamed: Vec<String> = e.who().iter().map(|c| if c == from { next.clone() } else { c.clone() }).collect();
        e.set_who(renamed);
    }
    for e in trash_entries_mut(d) {
        replace_in_trashed(e, from, Some(&next));
    }
    for t in d.topics.iter_mut().filter(|t| t.default_assignee.as_deref() == Some(from)) {
        t.default_assignee = Some(next.clone());
    }
    if let Some(c) = d.assignee_colors.remove(from) {
        d.assignee_colors.insert(next.clone(), c);
    }
    if let Some(i) = d.assignee_info.remove(from) {
        d.assignee_info.insert(next, i);
    }
    Ok(())
}

/// Full name and other names; empty values remove the info. Returns false when nothing changed.
pub fn set_assignee_info(d: &mut MindpalaceData, code: &str, name: &str, aliases: &str) -> bool {
    if !d.assignees.iter().any(|a| a == code) {
        return false;
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut list: Vec<String> = vec![];
    for a in aliases.split([',', ';']).map(str::trim).filter(|a| !a.is_empty()) {
        if !list.iter().any(|x| x == a) {
            list.push(a.to_string());
        }
    }
    let cur = d.assignee_info.get(code);
    if cur.map(|c| c.name.as_str()).unwrap_or("") == name && cur.map(|c| c.aliases.clone()).unwrap_or_default() == list {
        return false;
    }
    if name.is_empty() && list.is_empty() {
        d.assignee_info.remove(code);
    } else {
        d.assignee_info.insert(code.to_string(), AssigneeInfo { name, aliases: list, ..Default::default() });
    }
    true
}

fn priority_word(p: u8) -> &'static str {
    tr!(["", "Priorität niedrig", "Priorität mittel", "Priorität hoch", "dringend"], ["", "low priority", "medium priority", "high priority", "urgent"])[p.min(4) as usize]
}

fn date_de(iso: &str) -> String {
    let p: Vec<&str> = iso.split('-').collect();
    if p.len() == 3 { trf!("{}.{}.{}", "{}/{}/{}", p[2], p[1], p[0]) } else { iso.to_string() }
}

/// exportTasks.ts tasksToText: one block per person, grouped by folder.
pub fn tasks_to_text(d: &MindpalaceData, blocks: &[(Option<String>, Vec<&Entry>)]) -> String {
    let idx = TopicIndex::new(&d.topics);
    let mut out: Vec<String> = vec![];
    for (code, tasks) in blocks {
        if tasks.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(String::new());
        }
        let heading = code.as_deref().map(|c| trf!("Aufgaben für {c}", "Tasks for {c}")).unwrap_or_else(|| tr!("Aufgaben ohne Bearbeiter", "Tasks without an assignee").into());
        out.push(trf!("{heading} ({} offen)", "{heading} ({} open)", tasks.len()));
        let mut groups: Vec<(String, Vec<&Entry>)> = vec![];
        for e in tasks {
            let k = idx.path_label(e.topic_id.as_deref());
            match groups.iter_mut().find(|(g, _)| *g == k) {
                Some((_, v)) => v.push(e),
                None => groups.push((k, vec![e])),
            }
        }
        for (topic, list) in groups {
            out.push(String::new());
            out.push(topic);
            for e in list {
                let mut meta = vec![];
                if e.is_task() && e.priority > 0 {
                    meta.push(priority_word(e.priority).to_string());
                }
                if let Some(due) = &e.due {
                    meta.push(trf!("fällig {}", "due {}", date_de(due)));
                }
                out.push(format!("• {}{}", e.title, if meta.is_empty() { String::new() } else { format!(" ({})", meta.join(", ")) }));
                for line in e.body.trim().split('\n').filter(|l| !l.trim().is_empty()) {
                    out.push(format!("   {line}"));
                }
                for s in &e.subtasks {
                    out.push(format!("   {} {}", if s.done { "☑" } else { "☐" }, s.text));
                }
            }
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Topic;

    #[test]
    fn several_assignees_rename_and_remove() {
        let mut d = MindpalaceData { assignees: vec!["TB".into(), "EM".into()], me: Some("TB".into()), ..Default::default() };
        let mut e = Entry { id: "1".into(), ..Default::default() };
        e.set_who(["TB".to_string(), "EM".to_string()]);
        d.entries.push(e);
        d.trash.push(serde_json::json!({ "id": "x", "type": "entry", "entry": { "id": "2", "assignee": "TB", "assignees": ["TB", "EM"] } }));
        rename_assignee(&mut d, "TB", "MX").unwrap();
        assert_eq!(d.entries[0].who(), ["MX", "EM"]);
        assert_eq!(d.me.as_deref(), Some("MX"));
        assert_eq!(d.trash[0]["entry"]["assignees"], serde_json::json!(["MX", "EM"]));
        remove_assignee(&mut d, "MX", true);
        assert_eq!(d.entries[0].who(), ["EM"]);
        assert!(d.me.is_none());
        assert_eq!(d.trash[0]["entry"]["assignee"], "EM");
    }

    #[test]
    fn rename_moves_everything() {
        let mut d = MindpalaceData { assignees: vec!["TB".into(), "NV".into()], ..Default::default() };
        d.entries.push(Entry { id: "1".into(), assignee: Some("TB".into()), ..Default::default() });
        d.topics.push(Topic { id: "t".into(), default_assignee: Some("TB".into()), ..Default::default() });
        d.trash.push(serde_json::json!({ "id": "x", "type": "entry", "entry": { "id": "2", "assignee": "TB" } }));
        set_assignee_info(&mut d, "TB", "Toni  Beispiel", "Tobi, Tobi");
        assert!(rename_assignee(&mut d, "TB", "nv").unwrap_err().contains("gibt es schon"));
        rename_assignee(&mut d, "TB", "@tb2").unwrap();
        assert_eq!(d.assignees, vec!["TB2", "NV"]);
        assert_eq!(d.entries[0].assignee.as_deref(), Some("TB2"));
        assert_eq!(d.topics[0].default_assignee.as_deref(), Some("TB2"));
        assert_eq!(d.trash[0]["entry"]["assignee"], "TB2");
        assert_eq!(d.assignee_info["TB2"].name, "Toni Beispiel");
        assert_eq!(d.assignee_info["TB2"].aliases, vec!["Tobi"]);
        remove_assignee(&mut d, "TB2", true);
        assert!(d.entries[0].assignee.is_none() && d.assignee_info.is_empty());
    }
}
