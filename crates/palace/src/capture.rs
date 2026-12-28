//! From a formulated note to entries (ports of lib/ai.ts resolveFormulated, Capture.tsx toDrafts and
//! lib/actions.ts addEntries / ensureTopicPathDraft).

use crate::ai::FormulatedEntry;
use crate::markdown::TopicIndex;
use crate::model::{Entry, EntryKind, MindpalaceData, Recurrence, Subtask, Topic, uid};
use crate::{reminders, time};
use std::collections::HashMap;

/// ai.ts norm: lowercase, accents removed, only a-z0-9.
pub fn norm(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| {
            let c = match c {
                'ä' | 'á' | 'à' | 'â' | 'ã' => 'a',
                'ö' | 'ó' | 'ò' | 'ô' | 'õ' => 'o',
                'ü' | 'ú' | 'ù' | 'û' => 'u',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ç' => 'c',
                'ñ' => 'n',
                c => c,
            };
            c.is_ascii_alphanumeric().then_some(c)
        })
        .collect()
}

pub fn split_path(path: &str) -> Vec<String> {
    path.split(['›', '>', '/']).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect()
}

/// model.ts assigneeNames: full name, first name and aliases.
pub fn assignee_names(data: &MindpalaceData, code: &str) -> Vec<String> {
    let Some(info) = data.assignee_info.get(code) else { return vec![] };
    let first = info.name.split_whitespace().next().unwrap_or("").to_string();
    let mut v: Vec<String> = vec![];
    for n in std::iter::once(info.name.clone()).chain(std::iter::once(first)).chain(info.aliases.iter().cloned()) {
        if !n.is_empty() && !v.contains(&n) {
            v.push(n);
        }
    }
    v
}

/// Snaps the model's topicPath / assignee onto existing topics and people (spelling details, leaf names, names
/// instead of codes when unambiguous).
pub fn resolve_formulated(entries: Vec<FormulatedEntry>, data: &MindpalaceData) -> Vec<FormulatedEntry> {
    let idx = TopicIndex::new(&data.topics);
    let live: Vec<&Topic> = data.topics.iter().filter(|t| !idx.is_archived(Some(&t.id))).collect();
    let by_path: HashMap<String, &str> =
        live.iter().map(|t| (idx.path_label(Some(&t.id)).split(" › ").map(norm).collect::<Vec<_>>().join("/"), t.id.as_str())).collect();
    let mut by_name: HashMap<String, Vec<&str>> = HashMap::new();
    for t in &live {
        by_name.entry(norm(&t.name)).or_default().push(&t.id);
    }
    let topic_path_of = |p: &str| -> String {
        let parts = split_path(p);
        if parts.is_empty() {
            return p.to_string();
        }
        if let Some(id) = by_path.get(&parts.iter().map(|x| norm(x)).collect::<Vec<_>>().join("/")) {
            return idx.path_label(Some(id));
        }
        if parts.len() == 1
            && let Some(ids) = by_name.get(&norm(&parts[0]))
            && ids.len() == 1
        {
            return idx.path_label(Some(ids[0]));
        }
        p.to_string()
    };
    let people: HashMap<String, &str> = data.assignees.iter().map(|a| (norm(a), a.as_str())).collect();
    let mut by_person: HashMap<String, Option<&str>> = HashMap::new();
    for a in &data.assignees {
        for n in assignee_names(data, a) {
            let k = norm(&n);
            if k.is_empty() || people.contains_key(&k) {
                continue;
            }
            let v = match by_person.get(&k) {
                Some(Some(prev)) if *prev != a.as_str() => None,
                Some(None) => None,
                _ => Some(a.as_str()),
            };
            by_person.insert(k, v);
        }
    }
    let code_of = |raw: &str| -> String {
        if let Some(me) = me_code(data, raw) {
            return me;
        }
        let k = norm(raw.trim_start_matches('@'));
        people.get(&k).map(|s| s.to_string()).or_else(|| by_person.get(&k).copied().flatten().map(String::from)).unwrap_or_else(|| raw.to_string())
    };
    entries
        .into_iter()
        .map(|mut x| {
            if !x.topic_path.is_empty() {
                x.topic_path = topic_path_of(&x.topic_path);
            }
            if !x.assignee.is_empty() {
                x.assignee = split_codes(&x.assignee).iter().map(|c| code_of(c)).collect::<Vec<_>>().join(", ");
            }
            x
        })
        .collect()
}

/// "TB, EM", "TB und EM", "TB/EM" → ["TB", "EM"].
pub fn split_codes(s: &str) -> Vec<String> {
    s.replace(" und ", ",").replace(" and ", ",").split([',', ';', '&', '+', '/']).map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect()
}

/// "ich", "mir", "@ich", "me" … → the user's own code, when one is set.
pub fn me_code(data: &MindpalaceData, word: &str) -> Option<String> {
    let me = data.me.as_ref().filter(|m| !m.is_empty())?;
    is_me_word(word).then(|| me.clone())
}

fn is_me_word(word: &str) -> bool {
    let w = word.trim().trim_start_matches('@').trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    matches!(w.as_str(), "ich" | "mir" | "mich" | "me" | "myself" | "selbst")
}

/// The code an "@…" word stands for: "@ich" is the user's own code (no tag while none is set).
fn tag_code(data: &MindpalaceData, word: &str) -> Option<String> {
    let w = word.strip_prefix('@')?;
    if is_me_word(w) {
        return me_code(data, w);
    }
    let c = w.trim_matches(|ch: char| !ch.is_alphanumeric()).to_uppercase();
    (!c.is_empty() && c.chars().count() <= 8).then_some(c)
}

/// Every "@CODE" in a note (Assignee.tsx parseAssigneeTag, several allowed).
pub fn note_tags(data: &MindpalaceData, note: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for c in note.split_whitespace().filter_map(|w| tag_code(data, w)) {
        if !v.contains(&c) {
            v.push(c);
        }
    }
    v
}

/// Removes every "@CODE" from a text: (text without them, codes in order).
pub fn strip_tags(data: &MindpalaceData, text: &str) -> (String, Vec<String>) {
    let mut codes: Vec<String> = vec![];
    let words: Vec<&str> = text
        .split(' ')
        .filter(|w| match tag_code(data, w) {
            Some(c) => {
                if !codes.contains(&c) {
                    codes.push(c);
                }
                false
            }
            None => true,
        })
        .collect();
    (words.join(" ").trim().to_string(), codes)
}

/// model.ts findTopicByPath (case-insensitive, segment by segment).
pub fn find_topic_by_path<'a>(data: &'a MindpalaceData, path: &str) -> Option<&'a Topic> {
    let idx = TopicIndex::new(&data.topics);
    let mut parent: Option<&str> = None;
    let mut found = None;
    for p in split_path(path) {
        let m = idx.children.get(&parent)?.iter().find(|t| t.name.to_lowercase() == p.to_lowercase())?;
        found = Some(*m);
        parent = Some(&m.id);
    }
    found
}

/// model.ts inheritedAssignee: nearest default assignee on the path, or a folder named like a known code.
pub fn inherited_assignee(data: &MindpalaceData, topic_id: Option<&str>) -> Option<String> {
    inherited_assignee_in(&TopicIndex::new(&data.topics), data, topic_id)
}

/// `inherited_assignee` for many topics: the caller builds the index once.
pub fn inherited_assignee_in(idx: &TopicIndex, data: &MindpalaceData, topic_id: Option<&str>) -> Option<String> {
    for t in idx.path(topic_id).into_iter().rev() {
        if let Some(a) = &t.default_assignee {
            return Some(a.clone());
        }
        if let Some(code) = data.assignees.iter().find(|a| a.to_lowercase() == t.name.trim().to_lowercase()) {
            return Some(code.clone());
        }
    }
    None
}

/// reminders.ts parseRecurrence for the model's "weekly:2" strings.
pub fn parse_recurrence(raw: &str) -> Option<Recurrence> {
    let raw = raw.trim().to_lowercase();
    let (kind, n) = match raw.split_once(':') {
        Some((k, n)) => (k.trim().to_string(), n.trim().parse::<u32>().ok()?),
        None => (raw.clone(), 1),
    };
    if !["daily", "weekly", "monthly", "weekdays"].contains(&kind.as_str()) {
        return None;
    }
    let n = n.clamp(1, 99);
    Some(Recurrence { kind: kind.clone(), interval: (n > 1 && kind != "weekdays").then_some(n) })
}

pub const URGENT_WORDS: [&str; 8] = ["dringend", "asap", "sofort", "heute noch", "eilig", "urgent", "immediately", "right away"];

pub fn looks_urgent(note: &str) -> bool {
    let l = note.to_lowercase();
    l.contains("!!") || URGENT_WORDS.iter().any(|w| l.split(|c: char| !c.is_alphanumeric() && c != ' ').any(|part| part.contains(w)))
}

/// One proposed entry the user confirms (Capture.tsx Draft).
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub kind: EntryKind,
    pub title: String,
    pub body: String,
    pub bullets: Vec<String>,
    pub topic_path: String,
    pub due: String,
    pub urgent: bool,
    pub subtasks: Vec<String>,
    pub assignees: Vec<String>,
    pub recurrence: Option<Recurrence>,
    /// 0-4 as picked in the proposal form; 0 falls back to `urgent` (4) for drafts nobody edited.
    pub priority: u8,
}

/// Capture.tsx toDrafts: kind/topic forced by the composer selects, context topic as fallback, assignee from an
/// @-tag or the folder.
pub fn to_drafts(entries: Vec<FormulatedEntry>, note: &str, data: &MindpalaceData, forced_kind: Option<EntryKind>, forced_topic: Option<&str>, context_topic: Option<&str>) -> Vec<Draft> {
    let idx = TopicIndex::new(&data.topics);
    // Whole-note hints are ambiguous once the model has split the input.
    let single = entries.len() == 1;
    let tags = if single { note_tags(data, note) } else { vec![] };
    entries
        .into_iter()
        .map(|x| {
            let kind = forced_kind.unwrap_or(if x.kind == "aufgabe" { EntryKind::Aufgabe } else { EntryKind::Gedanke });
            let task = kind == EntryKind::Aufgabe;
            let topic_path = match forced_topic {
                Some(t) => idx.path_label(Some(t)),
                None if !x.topic_path.is_empty() => x.topic_path.clone(),
                None => context_topic.map(|t| idx.path_label(Some(t))).unwrap_or_default(),
            };
            let topic = find_topic_by_path(data, &topic_path).map(|t| t.id.clone());
            let assignees = if task {
                let mut a = split_codes(&x.assignee);
                a.extend(tags.iter().cloned());
                if a.is_empty() {
                    a.extend(inherited_assignee(data, topic.as_deref()));
                }
                let mut out: Vec<String> = vec![];
                for c in a.iter().map(|c| me_code(data, c).unwrap_or_else(|| c.trim_start_matches('@').to_uppercase())) {
                    if !out.contains(&c) {
                        out.push(c);
                    }
                }
                out
            } else {
                vec![]
            };
            let due_ok = x.due.len() == 10 && chrono::NaiveDate::parse_from_str(&x.due, "%Y-%m-%d").is_ok();
            Draft {
                kind,
                title: x.title,
                body: x.body,
                bullets: if task { vec![] } else { x.bullets },
                topic_path,
                due: if due_ok { x.due } else { String::new() },
                urgent: task && (x.urgent || (single && looks_urgent(note))),
                subtasks: if task { x.subtasks } else { vec![] },
                assignees,
                recurrence: if task { parse_recurrence(&x.recurrence) } else { None },
                priority: 0,
            }
        })
        .collect()
}

/// actions.ts ensureTopicPathDraft: finds or creates every segment of "A › B".
pub fn ensure_topic_path(d: &mut MindpalaceData, path: &str) -> Option<String> {
    let mut parent: Option<String> = None;
    for name in split_path(path) {
        let found = d.topics.iter().find(|t| t.parent_id == parent && t.name.to_lowercase() == name.to_lowercase()).map(|t| t.id.clone());
        let id = match found {
            Some(id) => id,
            None => {
                let t = Topic { id: uid(), name, parent_id: parent.clone(), created_at: time::now_ms(), ..Default::default() };
                let id = t.id.clone();
                d.topics.push(t);
                id
            }
        };
        parent = Some(id);
    }
    parent
}

/// actions.ts addEntries for confirmed drafts; returns the new ids.
pub fn add_drafts(d: &mut MindpalaceData, drafts: &[Draft], original: &str, default_reminder_time: &str) -> Vec<String> {
    let mut ids = vec![];
    for x in drafts.iter().filter(|x| !x.title.trim().is_empty()) {
        let topic_id = if x.topic_path.trim().is_empty() {
            None
        } else {
            find_topic_by_path(d, &x.topic_path).map(|t| t.id.clone()).or_else(|| ensure_topic_path(d, &x.topic_path))
        };
        let task = x.kind == EntryKind::Aufgabe;
        let who: Vec<String> = if !task {
            vec![]
        } else if !x.assignees.is_empty() {
            x.assignees.clone()
        } else {
            inherited_assignee(d, topic_id.as_deref()).into_iter().collect()
        };
        for a in &who {
            if !d.assignees.contains(a) {
                d.assignees.push(a.clone());
            }
        }
        let now = time::now_ms();
        let priority = if !task { 0 } else if x.priority > 0 { x.priority.min(4) } else if x.urgent { 4 } else { 0 };
        let due = (task && !x.due.is_empty()).then(|| x.due.clone());
        let order = d.entries.iter().filter(|e| e.topic_id == topic_id).map(|e| e.order).fold(f64::INFINITY, f64::min);
        let id = uid();
        ids.push(id.clone());
        let mut e = Entry {
            id,
            kind: x.kind,
            title: x.title.trim().to_string(),
            body: x.body.trim().to_string(),
            bullets: x.bullets.iter().filter(|b| !b.trim().is_empty()).cloned().collect(),
            topic_id,
            remind_at: if task { reminders::default_remind_at(due.as_deref(), default_reminder_time, now) } else { None },
            due,
            priority,
            urgent: priority == 4,
            subtasks: x.subtasks.iter().filter(|s| !s.trim().is_empty()).map(|s| Subtask { id: uid(), text: s.trim().to_string(), done: false }).collect(),
            original: original.to_string(),
            created_at: now,
            updated_at: now,
            order: if order.is_finite() { order - 1. } else { 0. },
            recurrence: x.recurrence.clone(),
            ..Default::default()
        };
        e.set_who(who);
        d.entries.push(e);
    }
    ids
}

/// The entry a note becomes before any AI has seen it: an @-tag makes it a task, otherwise it is a thought.
/// None when nothing but tags was written.
pub fn raw_draft(data: &MindpalaceData, note: &str, topic: Option<&str>) -> Option<Draft> {
    let (clean, assignees) = strip_tags(data, note);
    let mut lines = clean.lines();
    let first = lines.next().unwrap_or("").trim().to_string();
    let long = first.chars().count() > 90;
    let kind = if assignees.is_empty() { EntryKind::Gedanke } else { EntryKind::Aufgabe };
    let draft = Draft {
        kind,
        title: if long { format!("{} …", first.chars().take(87).collect::<String>()) } else { first },
        body: if lines.next().is_some() || long { clean.clone() } else { String::new() },
        topic_path: topic.map(|id| data.topic_path(id)).unwrap_or_default(),
        urgent: kind == EntryKind::Aufgabe && looks_urgent(note),
        assignees,
        ..Default::default()
    };
    (!draft.title.trim().is_empty()).then_some(draft)
}

/// What the AI made of a captured note, ready to be put into place.
pub fn formulated_drafts(data: &MindpalaceData, answer: crate::ai::Formulated, note: &str, forced_kind: Option<EntryKind>, topic: Option<&str>) -> Vec<Draft> {
    let resolved = resolve_formulated(answer.entries, data);
    let mut drafts = to_drafts(resolved, note, data, forced_kind, topic, topic);
    drafts.retain(|d| !d.title.trim().is_empty());
    drafts.truncate(8);
    drafts
}

/// Writes the first draft into the entry the note was stored as and adds the others. Returns their ids.
pub fn apply_drafts(d: &mut MindpalaceData, id: &str, drafts: Vec<Draft>, note: &str, reminder_time: &str) -> Vec<String> {
    let mut drafts = drafts.into_iter();
    let Some(first) = drafts.next() else { return vec![] };
    let topic_id = if !first.topic_path.trim().is_empty() {
        find_topic_by_path(d, &first.topic_path).map(|t| t.id.clone()).or_else(|| ensure_topic_path(d, &first.topic_path))
    } else {
        d.entries.iter().find(|e| e.id == id).and_then(|e| e.topic_id.clone())
    };
    let task = first.kind == EntryKind::Aufgabe;
    let who: Vec<String> = if !task {
        vec![]
    } else if !first.assignees.is_empty() {
        first.assignees.clone()
    } else {
        inherited_assignee(d, topic_id.as_deref()).into_iter().collect()
    };
    for a in &who {
        if !d.assignees.contains(a) {
            d.assignees.push(a.clone());
        }
    }
    let now = crate::time::now_ms();
    let Some(e) = d.entries.iter_mut().find(|e| e.id == id) else { return vec![] };
    e.kind = first.kind;
    e.title = first.title.trim().to_string();
    e.body = first.body.trim().to_string();
    e.bullets = if task { vec![] } else { first.bullets.iter().filter(|b| !b.trim().is_empty()).cloned().collect() };
    e.topic_id = topic_id;
    e.due = (task && !first.due.is_empty()).then(|| first.due.clone());
    let urgent = task && first.urgent;
    e.priority = if urgent { 4 } else { 0 };
    e.urgent = urgent;
    e.subtasks = if task { first.subtasks.iter().filter(|s| !s.trim().is_empty()).map(|s| Subtask { id: uid(), text: s.trim().to_string(), done: false }).collect() } else { vec![] };
    e.set_who(who);
    e.recurrence = if task { first.recurrence.clone() } else { None };
    if task && e.remind_at.is_none() {
        e.remind_at = crate::reminders::default_remind_at(e.due.as_deref(), reminder_time, now);
    }
    e.updated_at = now;
    let rest: Vec<Draft> = drafts.collect();
    if rest.is_empty() { vec![] } else { add_drafts(d, &rest, note, reminder_time) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fe(topic: &str, assignee: &str) -> FormulatedEntry {
        FormulatedEntry { kind: "aufgabe".into(), title: "t".into(), body: String::new(), bullets: vec![], topic_path: topic.into(), due: String::new(), urgent: false, subtasks: vec![], assignee: assignee.into(), recurrence: String::new() }
    }

    #[test]
    fn split_tasks_keep_their_own_metadata() {
        let data = MindpalaceData::default();
        let mut entries: Vec<_> = (0..9).map(|_| fe("", "")).collect();
        entries[8].assignee = "EM".into();
        entries[8].urgent = true;
        let drafts = to_drafts(entries, "Einkaufen und @EM soll dringend anrufen", &data, None, None, None);
        assert_eq!(drafts.len(), 9);
        assert!(drafts[..8].iter().all(|d| !d.urgent && d.assignees.is_empty()));
        assert!(drafts[8].urgent && drafts[8].assignees == ["EM"]);
        let single = to_drafts(vec![fe("", "")], "@EM dringend anrufen", &data, None, None, None);
        assert!(single[0].urgent && single[0].assignees == ["EM"]);
    }

    #[test]
    fn several_assignees_and_me() {
        let mut d = MindpalaceData::from_json(r#"{"assignees":["EM","TB"],"me":"TB"}"#).unwrap();
        let r = resolve_formulated(vec![fe("", "EM, ich")], &d);
        assert_eq!(r[0].assignee, "EM, TB");
        let drafts = to_drafts(vec![fe("", "")], "@ich und @em anrufen", &d, None, None, None);
        assert_eq!(drafts[0].assignees, ["TB", "EM"]);
        add_drafts(&mut d, &drafts, "n", "09:00");
        let e = &d.entries[0];
        assert_eq!(e.who(), ["TB", "EM"]);
        assert!(e.has_assignee("EM") && e.assignee.as_deref() == Some("TB"));
        let json = d.to_json().unwrap();
        let back = MindpalaceData::from_json(&json).unwrap();
        assert_eq!(back.entries[0].who(), ["TB", "EM"]);
        // another version changed only `assignee`: the stale list is ignored
        let mut stale = back.entries[0].clone();
        stale.assignee = Some("EM".into());
        assert_eq!(stale.who(), ["EM"]);
    }

    #[test]
    fn resolves_and_adds() {
        let mut d = MindpalaceData::from_json(
            r#"{"topics":[{"id":"k","name":"Kunden"},{"id":"l","name":"Nordwind","parentId":"k"}],"assignees":["EM","TB2"],"assigneeInfo":{"EM":{"name":"Erika Muster","aliases":["Eri"]}}}"#,
        )
        .unwrap();
        let r = resolve_formulated(vec![fe("nordwind", "tb 2"), fe("Kunden > NordWind", "Eri"), fe("Neu › Thema", "Muster")], &d);
        assert_eq!(r[0].topic_path, "Kunden › Nordwind");
        assert_eq!(r[0].assignee, "TB2");
        assert_eq!(r[1].assignee, "EM");
        assert_eq!(r[2].assignee, "Muster");
        let drafts = to_drafts(r, "dringend!!", &d, None, None, None);
        assert!(!drafts[0].urgent);
        let ids = add_drafts(&mut d, &drafts, "note", "09:00");
        assert_eq!(ids.len(), 3);
        assert!(d.topics.iter().any(|t| t.name == "Thema"));
        assert_eq!(parse_recurrence("weekly:2").unwrap().interval, Some(2));
    }
}
