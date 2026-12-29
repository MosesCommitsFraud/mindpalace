//! An open editor while the entry changes on another device: what the user has changed wins, everything else stays as
//! it is by now.

use crate::model::{ChatsFile, Entry, MindpalaceData};
use mindpalace_sync::{Flat, flatten, unflatten};
use std::collections::BTreeSet;

fn table(e: &Entry) -> Flat {
    flatten(&MindpalaceData { entries: vec![e.clone()], ..Default::default() }, &ChatsFile::default(), "")
}

/// Whether two states of an entry differ in anything the user sees.
pub fn differs(a: &Entry, b: &Entry) -> bool {
    let strip = |e: &Entry| {
        let mut t = table(e);
        t.values_mut().for_each(|f| drop(f.remove("updatedAt")));
        t
    };
    strip(a) != strip(b)
}

/// The entry as it should be saved. `opened`: when the editor was opened, `edited`: the same with the user's
/// changes, `now`: its present state.
pub fn merge(opened: &Entry, edited: Entry, now: &Entry) -> Entry {
    if !differs(opened, now) {
        return edited;
    }
    let rec = format!("e/{}", now.id);
    let (before, after) = (table(opened).remove(&rec).unwrap_or_default(), table(&edited).remove(&rec).unwrap_or_default());
    let mut current = table(now);
    let fields = current.entry(rec).or_default();
    for f in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        if before.get(f) != after.get(f) {
            match after.get(f) {
                Some(v) => drop(fields.insert(f.clone(), v.clone())),
                None => drop(fields.remove(f)),
            }
        }
    }
    let local = MindpalaceData { entries: vec![edited.clone(), now.clone()], ..Default::default() };
    unflatten(&current, &local, &ChatsFile::default()).0.entries.pop().unwrap_or(edited)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Subtask;

    fn sub(id: &str, text: &str) -> Subtask {
        Subtask { id: id.into(), text: text.into(), done: false }
    }

    #[test]
    fn both_sides_keep_their_changes() {
        let opened = Entry { id: "e".into(), title: "Alt".into(), body: "Text".into(), subtasks: vec![sub("1", "eins"), sub("2", "zwei")], ..Default::default() };
        let mut edited = opened.clone();
        edited.title = "Mein Titel".into();
        edited.subtasks.remove(0);
        edited.updated_at = 9;
        assert_eq!(merge(&opened, edited.clone(), &Entry { updated_at: 5, ..opened.clone() }).title, "Mein Titel");

        let mut now = opened.clone();
        now.title = "Titel von fern".into();
        now.body = "Text von fern".into();
        now.priority = 3;
        now.subtasks[1].done = true;
        now.subtasks.push(sub("3", "drei"));
        assert!(differs(&opened, &now) && !differs(&opened, &Entry { updated_at: 5, ..opened.clone() }));
        let m = merge(&opened, edited, &now);
        assert_eq!((m.title.as_str(), m.body.as_str(), m.priority, m.updated_at), ("Mein Titel", "Text von fern", 3, 9));
        assert_eq!(m.subtasks.iter().map(|s| (s.id.as_str(), s.done)).collect::<Vec<_>>(), [("2", true), ("3", false)]);
    }
}
