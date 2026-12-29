//! Data model persisted as `mindpalace.json` in the user's data folder.
//! Mirrors `src/shared/api.ts` of the Electron app field by field (camelCase JSON), so both versions read and
//! write the same file. Fields this version does not know yet are kept in `extra` and written back unchanged.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub type Extra = Map<String, Value>;

/// JS numbers: whole values are written without ".0" (JSON.stringify writes 3, not 3.0).
fn whole_as_int<S: serde::Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.fract() == 0. && v.abs() < 9e15 { s.serialize_i64(*v as i64) } else { s.serialize_f64(*v) }
}

/// model.ts uid(): 8 random base36 chars + the last 4 base36 digits of the current time.
pub fn uid() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    // xorshift seeded from the clock and a counter: ids only need to be unique, not secret
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut x = (nanos as u64) ^ COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, std::sync::atomic::Ordering::Relaxed);
    let mut out = String::new();
    for _ in 0..8 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push(DIGITS[(x % 36) as usize] as char);
    }
    let mut ms = (nanos / 1_000_000) as u64;
    let mut tail = vec![];
    while ms > 0 {
        tail.push(DIGITS[(ms % 36) as usize] as char);
        ms /= 36;
    }
    let tail: String = tail.into_iter().rev().collect();
    out + &tail[tail.len().saturating_sub(4)..]
}

/// An id every device computes the same way from the same parts (FNV-1a, 128 bit), so that two devices doing the
/// same thing offline create one item, not two.
pub fn stable_id(parts: &[&str]) -> String {
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for p in parts {
        for b in p.bytes().chain([0]) {
            h = (h ^ b as u128).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        }
    }
    (0..14)
        .map(|_| {
            let c = b"0123456789abcdefghijklmnopqrstuvwxyz"[(h % 36) as usize] as char;
            h /= 36;
            c
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    #[default]
    Gedanke,
    Aufgabe,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Subtask {
    pub id: String,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recurrence {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Entry {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<crate::resources::Resource>,
    pub id: String,
    pub kind: EntryKind,
    pub title: String,
    pub body: String,
    pub bullets: Vec<String>,
    pub topic_id: Option<String>,
    pub due: Option<String>,
    /// 0 keine, 1 niedrig, 2 mittel, 3 hoch, 4 dringend.
    pub priority: u8,
    pub urgent: bool,
    pub done: bool,
    pub done_at: Option<i64>,
    pub subtasks: Vec<Subtask>,
    /// The first assignee (the field older versions read and write); all of them are in `assignees`.
    /// Read through `who()`, change through `set_who()`.
    pub assignee: Option<String>,
    /// Every assignee when there are several (first = `assignee`); empty with zero or one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
    pub pinned: bool,
    pub archived: bool,
    pub archived_at: Option<i64>,
    pub original: String,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(serialize_with = "whole_as_int")]
    pub order: f64,
    pub remind_at: Option<i64>,
    pub recurrence: Option<Recurrence>,
    pub source: Option<String>,
    pub links: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Entry {
    pub fn is_task(&self) -> bool {
        self.kind == EntryKind::Aufgabe
    }
    /// All assignees, first one first. A list another version left behind (first no longer matching
    /// `assignee`) is ignored.
    pub fn who(&self) -> &[String] {
        if self.assignees.len() > 1 && self.assignees.first() == self.assignee.as_ref() { &self.assignees } else { self.assignee.as_slice() }
    }
    pub fn has_assignee(&self, code: &str) -> bool {
        self.who().iter().any(|c| c == code)
    }
    pub fn has_any_assignee(&self) -> bool {
        self.assignee.is_some()
    }
    /// Sets the assignees (empty codes and repeats dropped, order kept).
    pub fn set_who(&mut self, codes: impl IntoIterator<Item = String>) {
        let mut v: Vec<String> = vec![];
        for c in codes {
            let c = c.trim().to_string();
            if !c.is_empty() && !v.contains(&c) {
                v.push(c);
            }
        }
        self.assignee = v.first().cloned();
        self.assignees = if v.len() > 1 { v } else { vec![] };
    }
    /// "TB, EM" for display and text exports.
    pub fn who_label(&self) -> String {
        self.who().join(", ")
    }
    pub fn subtasks_done(&self) -> usize {
        self.subtasks.iter().filter(|s| s.done).count()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TopicSummary {
    pub text: String,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Topic {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<crate::resources::Resource>,
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub archived: bool,
    pub archived_at: Option<i64>,
    pub default_assignee: Option<String>,
    pub summary: Option<TopicSummary>,
    pub icon: Option<String>,
    pub created_at: i64,
    /// Position among its siblings, set by dragging in the sidebar; topics without one follow, A–Z.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Sibling order of topics: dragged positions first, the rest alphabetically.
pub fn topic_cmp(a: &Topic, b: &Topic) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let by_name = || a.name.to_lowercase().cmp(&b.name.to_lowercase());
    match (a.order, b.order) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Equal).then_with(by_name),
        (Some(_), None) => Less,
        (None, Some(_)) => Greater,
        (None, None) => by_name(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AssigneeInfo {
    pub name: String,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MindpalaceData {
    pub version: u32,
    pub topics: Vec<Topic>,
    pub entries: Vec<Entry>,
    /// Kept as raw JSON for now (entries/topics inside are written back as read).
    pub trash: Vec<Value>,
    pub assignees: Vec<String>,
    pub assignee_colors: BTreeMap<String, Value>,
    pub assignee_info: BTreeMap<String, AssigneeInfo>,
    pub snoozed_stale_hint: BTreeMap<String, i64>,
    pub assignee_adoption_dismissed: bool,
    /// The user's own code: "ich", "mir", "@ich" in a note mean this person.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub me: Option<String>,
    pub view_summaries: BTreeMap<String, TopicSummary>,
    pub ignored_duplicates: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for MindpalaceData {
    fn default() -> Self {
        Self {
            version: 1,
            topics: vec![],
            entries: vec![],
            trash: vec![],
            assignees: vec![],
            assignee_colors: BTreeMap::new(),
            assignee_info: BTreeMap::new(),
            snoozed_stale_hint: BTreeMap::new(),
            assignee_adoption_dismissed: false,
            me: None,
            view_summaries: BTreeMap::new(),
            ignored_duplicates: vec![],
            extra: Map::new(),
        }
    }
}

impl MindpalaceData {
    pub fn from_json(text: &str) -> anyhow::Result<Self> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        Ok(serde_json::from_str(text)?)
    }

    pub fn to_json(&self) -> anyhow::Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn topic(&self, id: &str) -> Option<&Topic> {
        self.topics.iter().find(|t| t.id == id)
    }

    /// Active (not archived) direct children of `parent` (None = top level), by name.
    pub fn child_topics(&self, parent: Option<&str>) -> Vec<&Topic> {
        let mut v: Vec<&Topic> = self
            .topics
            .iter()
            .filter(|t| !t.archived && t.parent_id.as_deref() == parent)
            .collect();
        v.sort_by(|a, b| topic_cmp(a, b));
        v
    }

    /// "Kunden › Nordwind › Produkte".
    pub fn topic_path(&self, id: &str) -> String {
        let mut parts = vec![];
        let mut cur = self.topic(id);
        let mut guard = 0;
        while let Some(t) = cur {
            parts.push(t.name.as_str());
            cur = t.parent_id.as_deref().and_then(|p| self.topic(p));
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        parts.reverse();
        parts.join(" › ")
    }

    /// The topic and all its descendants.
    pub fn subtree_ids(&self, id: &str) -> Vec<String> {
        let mut out = vec![id.to_string()];
        let mut i = 0;
        while i < out.len() {
            let cur = out[i].clone();
            for t in &self.topics {
                if t.parent_id.as_deref() == Some(cur.as_str()) && !out.contains(&t.id) {
                    out.push(t.id.clone());
                }
            }
            i += 1;
        }
        out
    }

    /// Open (not archived) entries in a topic's subtree; None = everything.
    pub fn entries_in(&self, topic: Option<&str>) -> Vec<&Entry> {
        let ids = topic.map(|t| self.subtree_ids(t));
        let mut v: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| !e.archived)
            .filter(|e| match &ids {
                None => true,
                Some(ids) => e.topic_id.as_ref().is_some_and(|t| ids.contains(t)),
            })
            .collect();
        v.sort_by(|a, b| {
            a.done
                .cmp(&b.done)
                .then(b.pinned.cmp(&a.pinned))
                .then(a.order.partial_cmp(&b.order).unwrap_or(std::cmp::Ordering::Equal))
                .then(b.created_at.cmp(&a.created_at))
        });
        v
    }

    pub fn open_task_count(&self, topic: Option<&str>) -> usize {
        self.entries_in(topic).iter().filter(|e| e.is_task() && !e.done).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_unknown_fields() {
        let json = r#"{"version":1,"topics":[{"id":"a","name":"A","parentId":null,"futureField":7}],
            "entries":[{"id":"e","kind":"aufgabe","title":"T","topicId":"a","priority":4,"newThing":{"x":1}}],
            "somethingNew":true}"#;
        let d = MindpalaceData::from_json(json).unwrap();
        assert_eq!(d.entries[0].priority, 4);
        assert!(d.entries[0].is_task());
        let out: Value = serde_json::from_str(&d.to_json().unwrap()).unwrap();
        assert_eq!(out["somethingNew"], Value::Bool(true));
        assert_eq!(out["topics"][0]["futureField"], 7);
        assert_eq!(out["entries"][0]["newThing"]["x"], 1);
        assert_eq!(out["entries"][0]["topicId"], "a");
    }

    #[test]
    fn paths_and_subtrees() {
        let json = r#"{"topics":[{"id":"k","name":"Kunden"},{"id":"l","name":"Nordwind","parentId":"k"},{"id":"p","name":"Produkte","parentId":"l"}],
            "entries":[{"id":"1","topicId":"p"},{"id":"2","topicId":"k"},{"id":"3"}]}"#;
        let d = MindpalaceData::from_json(json).unwrap();
        assert_eq!(d.topic_path("p"), "Kunden › Nordwind › Produkte");
        assert_eq!(d.entries_in(Some("l")).len(), 1);
        assert_eq!(d.entries_in(Some("k")).len(), 2);
        assert_eq!(d.entries_in(None).len(), 3);
    }
}

/* ------------------------------------------------------------------ */
/* Chats ("Fragen"), persisted as chats.json next to mindpalace.json   */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatMessage {
    pub id: String,
    /// "user" | "assistant"
    pub role: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub citations: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_archive: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    pub at: i64,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatThread {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub messages: Vec<ChatMessage>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatsFile {
    pub version: u32,
    pub chats: Vec<ChatThread>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for ChatsFile {
    fn default() -> Self {
        Self { version: 1, chats: vec![], extra: Map::new() }
    }
}
