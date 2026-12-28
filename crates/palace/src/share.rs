//! Self-contained links. Only the visible content travels, never local IDs, people or original notes.

use crate::capture::Draft;
use crate::model::{Entry, EntryKind};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use serde::{Deserialize, Serialize};
use std::io::Write;

const PREFIX: &str = "mindpalace://entry/v1/";
const MAX_LINK: usize = 8000;
const MAX_JSON: usize = 65536;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SharedEntry {
    kind: EntryKind,
    title: String,
    body: String,
    items: Vec<String>,
    due: String,
    priority: u8,
}

/// The link to an entry; None when it is too large for one.
pub fn encode(e: &Entry) -> Option<String> {
    let task = e.is_task();
    let data = SharedEntry {
        kind: e.kind,
        title: e.title.clone(),
        body: e.body.clone(),
        items: if task {
            e.subtasks.iter().map(|s| s.text.clone()).collect()
        } else {
            e.bullets.clone()
        },
        due: if task { e.due.clone().unwrap_or_default() } else { String::new() },
        priority: if task { e.priority.min(4) } else { 0 },
    };
    let bytes = serde_json::to_vec(&data).ok()?;
    if bytes.len() > MAX_JSON {
        return None;
    }
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(&bytes).ok()?;
    let link = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(z.finish().ok()?));
    (link.len() <= MAX_LINK).then_some(link)
}

/// Mail clients may enclose links in angle brackets or append punctuation.
pub fn clipboard_link(text: &str) -> Option<&str> {
    let start = text.find("mindpalace:")?;
    let link = text[start..].split_whitespace().next()?;
    Some(link.trim_end_matches(['>', ')', ']', '.', ',', ';', '!', '"', '”']))
}

/// The entry in a link; None when the link is damaged.
pub fn decode(link: &str) -> Option<Draft> {
    if link.len() > MAX_LINK {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(link.strip_prefix(PREFIX)?).ok()?;
    let mut json = Vec::with_capacity(MAX_JSON + 1);
    let mut z = Decompress::new(true);
    if z.decompress_vec(&bytes, &mut json, FlushDecompress::Finish).ok()? != Status::StreamEnd
        || z.total_in() != bytes.len() as u64
        || json.len() > MAX_JSON
    {
        return None;
    }
    let data: SharedEntry = serde_json::from_slice(&json).ok()?;
    if data.title.trim().is_empty()
        || data.priority > 4
        || (!data.due.is_empty() && (data.due.len() != 10 || chrono::NaiveDate::parse_from_str(&data.due, "%Y-%m-%d").is_err()))
    {
        return None;
    }
    let (bullets, subtasks) = match data.kind {
        EntryKind::Aufgabe => (vec![], data.items),
        EntryKind::Gedanke => (data.items, vec![]),
    };
    Some(Draft {
        kind: data.kind,
        title: data.title,
        body: data.body,
        bullets,
        subtasks,
        topic_path: String::new(),
        due: data.due,
        priority: data.priority,
        urgent: data.priority == 4,
        assignees: vec![],
        recurrence: None,
    })
}

#[cfg(test)]
mod tests {
    use super::{Entry, EntryKind, MAX_JSON, MAX_LINK, PREFIX, clipboard_link, decode, encode};
    use crate::capture::add_drafts;
    use crate::model::{MindpalaceData, Subtask};

    #[test]
    fn task_is_an_independent_open_copy() {
        let entry = Entry {
            id: "local".into(),
            title: "Prüfen 🔍".into(),
            kind: EntryKind::Aufgabe,
            body: "A & B\nhttps://example.org".into(),
            priority: 3,
            due: Some("2027-01-27".into()),
            subtasks: vec![Subtask {
                id: "old".into(),
                text: "Test".into(),
                done: true,
            }],
            done: true,
            original: "Private".into(),
            assignee: Some("TB".into()),
            topic_id: Some("private".into()),
            ..Default::default()
        };
        let link = encode(&entry).unwrap();
        let mut clean = entry.clone();
        clean.original.clear();
        clean.set_who(Vec::<String>::new());
        clean.topic_id = None;
        clean.id.clear();
        assert_eq!(encode(&clean).unwrap(), link);
        let draft = decode(&link).unwrap();
        assert!(draft.topic_path.is_empty());
        let mut data = MindpalaceData::default();
        add_drafts(&mut data, &[draft], "", "");
        let copy = &data.entries[0];
        assert_eq!(copy.title, entry.title);
        assert_eq!(copy.body, entry.body);
        assert_eq!(copy.due, entry.due);
        assert_eq!(copy.priority, 3);
        assert_ne!(copy.id, entry.id);
        assert_ne!(copy.subtasks[0].id, "old");
        assert_eq!(copy.subtasks[0].text, "Test");
        assert!(!copy.done && !copy.subtasks[0].done && copy.assignee.is_none());
    }

    #[test]
    fn thought_and_invalid_links() {
        let mut e = Entry {
            title: "Idea".into(),
            bullets: vec!["one".into(), "two".into()],
            ..Default::default()
        };
        let link = encode(&e).unwrap();
        assert_eq!(clipboard_link(&format!("Mail: <{link}>. More")), Some(link.as_str()));
        assert_eq!(clipboard_link("https://example.org"), None);
        assert_eq!(decode(&link).unwrap().bullets, e.bullets);
        assert!(decode(&link[..link.len() - 2]).is_none());
        assert!(decode(&link.replace("/v1/", "/v2/")).is_none());
        assert!(decode(&format!("{PREFIX}!!!")).is_none());
        assert!(decode(&format!("{PREFIX}{}", "a".repeat(MAX_LINK))).is_none());
        e.body = "x".repeat(MAX_JSON);
        assert!(encode(&e).is_none());

        // A short link may expand far beyond the maximum permitted size.
        use base64::Engine;
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&vec![b'x'; MAX_JSON * 4]).unwrap();
        let compressed = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(z.finish().unwrap());
        assert!(decode(&format!("{PREFIX}{compressed}")).is_none());
    }
}
