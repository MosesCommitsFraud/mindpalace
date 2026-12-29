//! Data operations on topics and the trash (port of the topic / trash part of src/renderer/lib/actions.ts).
//! Pure functions on `MindpalaceData`; the app wraps each in an undoable commit with a label.

use crate::model::{MindpalaceData, Subtask, Topic, stable_id, uid};
use crate::reminders;
use crate::time::now_ms;
use serde_json::{Value, json};

/// actions.ts unarchivePath: un-archives every topic on the path to `topic_id`.
pub fn unarchive_path(d: &mut MindpalaceData, topic_id: Option<&str>) {
    let mut cur = topic_id.map(str::to_string);
    let mut guard = 0;
    while let Some(id) = cur {
        let Some(t) = d.topics.iter_mut().find(|t| t.id == id) else { break };
        if t.archived {
            t.archived = false;
            t.archived_at = None;
        }
        cur = t.parent_id.clone();
        guard += 1;
        if guard > 64 {
            break;
        }
    }
}

pub fn create_topic(d: &mut MindpalaceData, name: &str, parent_id: Option<&str>) -> String {
    let id = uid();
    d.topics.push(Topic { id: id.clone(), name: name.trim().to_string(), parent_id: parent_id.map(str::to_string), created_at: now_ms(), ..Default::default() });
    unarchive_path(d, parent_id);
    id
}

pub fn rename_topic(d: &mut MindpalaceData, id: &str, name: &str) {
    if let Some(t) = d.topics.iter_mut().find(|t| t.id == id) {
        t.name = name.trim().to_string();
    }
}

/// True when `ancestor` is on the path above (or equal to) `id`.
pub fn is_ancestor(d: &MindpalaceData, ancestor: &str, id: &str) -> bool {
    let mut cur = Some(id.to_string());
    let mut guard = 0;
    while let Some(c) = cur {
        if c == ancestor {
            return true;
        }
        cur = d.topic(&c).and_then(|t| t.parent_id.clone());
        guard += 1;
        if guard > 64 {
            break;
        }
    }
    false
}

/// Moves a topic under `parent` (None = top level). Err with a user-facing text when not possible.
pub fn move_topic(d: &mut MindpalaceData, id: &str, parent: Option<&str>) -> Result<(), String> {
    let Some(t) = d.topic(id) else { return Err(tr!("Thema nicht gefunden.", "Topic not found.").into()) };
    if t.parent_id.as_deref() == parent || Some(id) == parent {
        return Err(String::new());
    }
    if let Some(p) = parent
        && is_ancestor(d, id, p)
    {
        return Err(tr!("Ein Thema kann nicht in seinen eigenen Unterordner verschoben werden.", "A topic can't be moved into one of its own subtopics.").into());
    }
    if let Some(t) = d.topics.iter_mut().find(|t| t.id == id) {
        t.parent_id = parent.map(str::to_string);
    }
    Ok(())
}

/// Sidebar dragging: puts topic `id` under `parent`, right before / after its sibling `anchor`. All siblings are
/// renumbered 0, 1, 2, … in their shown order, so the rest keeps its place.
pub fn place_topic(d: &mut MindpalaceData, id: &str, parent: Option<&str>, anchor: &str, before: bool) -> Result<(), String> {
    if id == anchor || d.topic(id).is_none() {
        return Err(String::new());
    }
    if let Some(p) = parent
        && (p == id || is_ancestor(d, id, p))
    {
        return Err(tr!("Ein Thema kann nicht in seinen eigenen Unterordner verschoben werden.", "A topic can't be moved into one of its own subtopics.").into());
    }
    let mut sib: Vec<&Topic> = d.topics.iter().filter(|t| t.id != id && t.parent_id.as_deref() == parent).collect();
    sib.sort_by(|a, b| crate::model::topic_cmp(a, b));
    let mut ids: Vec<String> = sib.into_iter().map(|t| t.id.clone()).collect();
    let at = ids.iter().position(|x| x == anchor).map(|i| if before { i } else { i + 1 }).unwrap_or(ids.len());
    ids.insert(at, id.to_string());
    for (i, x) in ids.iter().enumerate() {
        if let Some(t) = d.topics.iter_mut().find(|t| &t.id == x) {
            t.order = Some(i as f64);
            if x == id {
                t.parent_id = parent.map(str::to_string);
            }
        }
    }
    Ok(())
}

pub fn set_topic_default_assignee(d: &mut MindpalaceData, id: &str, code: Option<&str>) {
    if let Some(t) = d.topics.iter_mut().find(|t| t.id == id) {
        t.default_assignee = code.map(str::to_string);
    }
}

pub fn set_topic_icon(d: &mut MindpalaceData, id: &str, icon: Option<&str>) {
    if let Some(t) = d.topics.iter_mut().find(|t| t.id == id) {
        t.icon = icon.map(str::to_string);
    }
}

/// Deletes a topic into the trash; its children and entries move up one level. Returns how many moved.
pub fn trash_topic(d: &mut MindpalaceData, id: &str) -> usize {
    let Some(i) = d.topics.iter().position(|t| t.id == id) else { return 0 };
    let removed = d.topics.remove(i);
    let moved_t: Vec<String> = d.topics.iter().filter(|t| t.parent_id.as_deref() == Some(id)).map(|t| t.id.clone()).collect();
    let moved_e: Vec<String> = d.entries.iter().filter(|e| e.topic_id.as_deref() == Some(id)).map(|e| e.id.clone()).collect();
    for c in d.topics.iter_mut().filter(|t| t.parent_id.as_deref() == Some(id)) {
        c.parent_id = removed.parent_id.clone();
    }
    for e in d.entries.iter_mut().filter(|e| e.topic_id.as_deref() == Some(id)) {
        e.topic_id = removed.parent_id.clone();
    }
    let n = moved_t.len() + moved_e.len();
    d.trash.push(json!({ "id": uid(), "deletedAt": now_ms(), "type": "topic", "topic": removed, "movedTopicIds": moved_t, "movedEntryIds": moved_e }));
    n
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn trash_topic_item(d: &MindpalaceData, topic_id: &str) -> Option<String> {
    d.trash
        .iter()
        .find(|x| x.get("type").and_then(Value::as_str) == Some("topic") && x.pointer("/topic/id").and_then(Value::as_str) == Some(topic_id))
        .and_then(|x| x.get("id").and_then(Value::as_str).map(str::to_string))
}

/// actions.ts restoreTrashDraft: brings an item back (and its parent topic first, if that is in the trash too).
pub fn restore_trash(d: &mut MindpalaceData, trash_id: &str) {
    let Some(i) = d.trash.iter().position(|x| x.get("id").and_then(Value::as_str) == Some(trash_id)) else { return };
    let item = d.trash.remove(i);
    if item.get("type").and_then(Value::as_str) == Some("topic") {
        let Some(mut t) = item.get("topic").and_then(|v| serde_json::from_value::<Topic>(v.clone()).ok()) else { return };
        if let Some(p) = t.parent_id.clone()
            && d.topic(&p).is_none()
        {
            match trash_topic_item(d, &p) {
                Some(pid) => restore_trash(d, &pid),
                None => t.parent_id = None,
            }
        }
        let tid = t.id.clone();
        d.topics.push(t);
        for cid in str_list(item.get("movedTopicIds")) {
            if let Some(c) = d.topics.iter_mut().find(|x| x.id == cid) {
                c.parent_id = Some(tid.clone());
            }
        }
        for eid in str_list(item.get("movedEntryIds")) {
            if let Some(e) = d.entries.iter_mut().find(|x| x.id == eid) {
                e.topic_id = Some(tid.clone());
            }
        }
    } else if let Some(mut e) = item.get("entry").and_then(|v| serde_json::from_value::<crate::model::Entry>(v.clone()).ok()) {
        if let Some(p) = e.topic_id.clone()
            && d.topic(&p).is_none()
        {
            match trash_topic_item(d, &p) {
                Some(pid) => restore_trash(d, &pid),
                None => e.topic_id = None,
            }
        }
        let tid = e.topic_id.clone();
        d.entries.push(e);
        unarchive_path(d, tid.as_deref());
    }
}

pub fn purge_trash(d: &mut MindpalaceData, trash_id: &str) {
    d.trash.retain(|x| x.get("id").and_then(Value::as_str) != Some(trash_id));
}

/// True when the folder (with subfolders) still has open tasks.
pub fn folder_has_open_tasks(d: &MindpalaceData, id: &str) -> bool {
    let ids = d.subtree_ids(id);
    d.entries.iter().any(|e| e.is_task() && !e.done && !e.archived && e.topic_id.as_ref().is_some_and(|t| ids.contains(t)))
}

/// What archiving a folder does (actions.ts archiveTopic): without open tasks the folder itself is archived,
/// otherwise only its thoughts and finished tasks.
pub enum ArchivePlan {
    Folder,
    Entries(Vec<String>),
}

pub fn archive_plan(d: &MindpalaceData, id: &str) -> ArchivePlan {
    if !folder_has_open_tasks(d, id) {
        return ArchivePlan::Folder;
    }
    let ids = d.subtree_ids(id);
    ArchivePlan::Entries(
        d.entries
            .iter()
            .filter(|e| e.topic_id.as_ref().is_some_and(|t| ids.contains(t)) && !e.archived && (!e.is_task() || e.done))
            .map(|e| e.id.clone())
            .collect(),
    )
}

pub fn archive_topic(d: &mut MindpalaceData, id: &str) {
    if let Some(t) = d.topics.iter_mut().find(|t| t.id == id) {
        t.archived = true;
        t.archived_at = Some(now_ms());
    }
}

pub fn unarchive_topic(d: &mut MindpalaceData, id: &str) {
    let ids = d.subtree_ids(id);
    unarchive_path(d, Some(id));
    for t in d.topics.iter_mut().filter(|t| ids.contains(&t.id)) {
        t.archived = false;
        t.archived_at = None;
    }
    for e in d.entries.iter_mut().filter(|e| e.archived && e.topic_id.as_ref().is_some_and(|t| ids.contains(t))) {
        e.archived = false;
        e.archived_at = None;
    }
}

/// actions.ts nextOrder: before the first entry of the folder (moved entries come first).
pub fn next_order(d: &MindpalaceData, topic_id: Option<&str>) -> f64 {
    d.entries.iter().filter(|e| e.topic_id.as_deref() == topic_id).map(|e| e.order).reduce(f64::min).map(|m| m - 1.).unwrap_or(0.)
}

pub fn move_entry(d: &mut MindpalaceData, id: &str, topic_id: Option<&str>) {
    let order = next_order(d, topic_id);
    if let Some(e) = d.entries.iter_mut().find(|e| e.id == id) {
        e.topic_id = topic_id.map(str::to_string);
        e.order = order;
        e.updated_at = now_ms();
    }
    unarchive_path(d, topic_id);
}

/// Drag & drop reordering: moves `id` into `topic_id` and puts it right before / after `anchor` among the
/// entries of the same kind (open tasks or thoughts) there. The whole sibling list is renumbered 0, 1, 2, …,
/// so ties in `order` cannot swallow the move.
pub fn place_entry(d: &mut MindpalaceData, id: &str, topic_id: Option<&str>, anchor: &str, before: bool) {
    if id == anchor {
        return;
    }
    let Some((task, done)) = d.entries.iter().find(|e| e.id == anchor).map(|e| (e.is_task(), e.done)) else {
        return move_entry(d, id, topic_id);
    };
    let mut sib: Vec<(f64, i64, String)> = d
        .entries
        .iter()
        .filter(|e| e.id != id && e.topic_id.as_deref() == topic_id && e.is_task() == task && e.done == done)
        .map(|e| (e.order, e.created_at, e.id.clone()))
        .collect();
    // the "custom" sort: order ascending, newer first on ties
    sib.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(b.1.cmp(&a.1)));
    let mut ids: Vec<String> = sib.into_iter().map(|s| s.2).collect();
    let at = ids.iter().position(|x| x == anchor).map(|i| if before { i } else { i + 1 }).unwrap_or(ids.len());
    ids.insert(at, id.to_string());
    for (i, x) in ids.iter().enumerate() {
        if let Some(e) = d.entries.iter_mut().find(|e| &e.id == x) {
            e.order = i as f64;
            if x == id {
                e.topic_id = topic_id.map(str::to_string);
                e.updated_at = now_ms();
            }
        }
    }
    unarchive_path(d, topic_id);
}

/// Topics with the same name in the same place, as they come together when two palaces are joined: (keep, merge in).
pub fn same_topics(d: &MindpalaceData) -> Vec<(String, String)> {
    let mut first: std::collections::HashMap<(Option<&str>, String), &Topic> = Default::default();
    let mut out = vec![];
    let mut topics: Vec<&Topic> = d.topics.iter().collect();
    topics.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    for t in topics {
        match first.entry((t.parent_id.as_deref(), crate::capture::norm(&t.name))) {
            std::collections::hash_map::Entry::Occupied(o) => out.push((o.get().id.clone(), t.id.clone())),
            std::collections::hash_map::Entry::Vacant(v) => drop(v.insert(t)),
        }
    }
    out
}

/// Moves everything from one topic into another and puts the emptied one into the trash.
pub fn merge_topics(d: &mut MindpalaceData, keep: &str, from: &str) {
    if keep == from || d.topic(keep).is_none() || d.topic(from).is_none() || is_ancestor(d, from, keep) {
        return;
    }
    let now = now_ms();
    for e in d.entries.iter_mut().filter(|e| e.topic_id.as_deref() == Some(from)) {
        e.topic_id = Some(keep.into());
        e.updated_at = now;
    }
    for t in d.topics.iter_mut().filter(|t| t.parent_id.as_deref() == Some(from)) {
        t.parent_id = Some(keep.into());
    }
    let moved = d.topics.iter().find(|t| t.id == from).map(|t| t.resources.clone()).unwrap_or_default();
    if let Some(t) = d.topics.iter_mut().find(|t| t.id == keep) {
        t.resources.extend(moved);
    }
    trash_topic(d, from);
}

/// actions.ts toggleDone: a recurring task checked off creates its next occurrence. The ids of the new task come
/// from the old one and the new due date: checked off offline on two devices, it still comes back once.
pub fn toggle_done(d: &mut MindpalaceData, id: &str, default_reminder_time: &str) {
    let now = now_ms();
    let Some(x) = d.entries.iter_mut().find(|e| e.id == id) else { return };
    let repeat = (!x.done && x.is_task())
        .then(|| x.recurrence.clone())
        .flatten()
        .map(|r| reminders::next_occurrence(x.due.as_deref(), &r.kind, r.interval, &crate::time::local_date_stamp()));
    x.done = !x.done;
    x.done_at = x.done.then_some(now);
    x.updated_at = now;
    let Some(next_due) = repeat else { return };
    let mut n = x.clone();
    n.id = stable_id(&["next", &x.id, &next_due]);
    for r in &mut n.resources {
        r.id = stable_id(&[&n.id, &r.id]);
    }
    n.done = false;
    n.done_at = None;
    n.remind_at = reminders::shift_reminder(x.remind_at, x.due.as_deref(), &next_due, default_reminder_time, now);
    n.due = Some(next_due);
    n.subtasks = x.subtasks.iter().map(|s| Subtask { id: stable_id(&[&n.id, &s.id]), text: s.text.clone(), done: false }).collect();
    n.pinned = false;
    n.created_at = now;
    n.updated_at = now;
    // the rule moves on to the new occurrence
    x.recurrence = None;
    if d.entries.iter().any(|e| e.id == n.id) {
        n.id = uid();
    }
    d.entries.push(n);
}

/// actions.ts trashEntry: the entry moves into the trash.
pub fn trash_entry(d: &mut MindpalaceData, id: &str) {
    if let Some(i) = d.entries.iter().position(|e| e.id == id) {
        let removed = d.entries.remove(i);
        d.trash.push(json!({ "id": uid(), "deletedAt": now_ms(), "type": "entry", "entry": removed }));
    }
}

/// Links two entries (symmetric).
pub fn link_entries(d: &mut MindpalaceData, a: &str, b: &str) {
    if a == b {
        return;
    }
    for (x, y) in [(a, b), (b, a)] {
        if let Some(e) = d.entries.iter_mut().find(|e| e.id == x)
            && !e.links.iter().any(|l| l == y)
        {
            e.links.push(y.to_string());
        }
    }
}

pub fn unlink_entries(d: &mut MindpalaceData, a: &str, b: &str) {
    for (x, y) in [(a, b), (b, a)] {
        if let Some(e) = d.entries.iter_mut().find(|e| e.id == x) {
            e.links.retain(|l| l != y);
        }
    }
}

pub fn add_subtask(d: &mut MindpalaceData, id: &str, text: &str) {
    if let Some(e) = d.entries.iter_mut().find(|e| e.id == id) {
        e.subtasks.push(crate::model::Subtask { id: uid(), text: text.trim().to_string(), done: false });
        e.updated_at = now_ms();
    }
}

pub fn update_subtask(d: &mut MindpalaceData, id: &str, sub: &str, text: &str) {
    if let Some(e) = d.entries.iter_mut().find(|e| e.id == id)
        && let Some(s) = e.subtasks.iter_mut().find(|s| s.id == sub)
    {
        s.text = text.trim().to_string();
        e.updated_at = now_ms();
    }
}

pub fn delete_subtask(d: &mut MindpalaceData, id: &str, sub: &str) {
    if let Some(e) = d.entries.iter_mut().find(|e| e.id == id) {
        e.subtasks.retain(|s| s.id != sub);
        e.updated_at = now_ms();
    }
}

pub fn toggle_subtask(d: &mut MindpalaceData, id: &str, sub: &str) {
    if let Some(e) = d.entries.iter_mut().find(|e| e.id == id)
        && let Some(s) = e.subtasks.iter_mut().find(|s| s.id == sub)
    {
        s.done = !s.done;
        e.updated_at = now_ms();
    }
}

/// Moves the item `is` right before / after the item `anchor`; nothing happens when either is missing or both are
/// the same one.
pub fn place_by<T>(list: &mut Vec<T>, is: impl Fn(&T) -> bool, anchor: impl Fn(&T) -> bool, before: bool) {
    let (Some(from), Some(to)) = (list.iter().position(is), list.iter().position(anchor)) else { return };
    if from == to {
        return;
    }
    let item = list.remove(from);
    let to = if from < to { to - 1 } else { to };
    list.insert(if before { to } else { to + 1 }, item);
}

/// Puts the subtask `sub` right before / after `anchor` (drag & drop).
pub fn place_subtask(d: &mut MindpalaceData, id: &str, sub: &str, anchor: &str, before: bool) {
    if let Some(e) = d.entries.iter_mut().find(|e| e.id == id) {
        place_by(&mut e.subtasks, |s| s.id == sub, |s| s.id == anchor, before);
        e.updated_at = now_ms();
    }
}

/// The editor's subtasks replace those it started with (`known`); ones added meanwhile (AI suggestions) stay at the
/// end. Lines without text are dropped.
pub fn set_subtasks(e: &mut crate::model::Entry, edited: Vec<crate::model::Subtask>, known: &[String]) {
    let added = std::mem::take(&mut e.subtasks).into_iter().filter(|s| !known.contains(&s.id));
    e.subtasks = edited.into_iter().filter(|s| !s.text.trim().is_empty()).chain(added).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recurring_task_comes_back_with_the_same_ids_everywhere() {
        let json = r#"{"entries":[{"id":"e","kind":"aufgabe","title":"T","due":"2026-01-05","recurrence":{"kind":"weekly"},
            "subtasks":[{"id":"s","text":"A","done":true}]}]}"#;
        let (mut a, mut b) = (MindpalaceData::from_json(json).unwrap(), MindpalaceData::from_json(json).unwrap());
        toggle_done(&mut a, "e", "09:00");
        toggle_done(&mut b, "e", "09:00");
        assert_eq!(a.entries.len(), 2);
        assert_eq!(a.entries[1].id, b.entries[1].id);
        assert_eq!(a.entries[1].subtasks[0].id, b.entries[1].subtasks[0].id);
        assert!(a.entries[0].done && a.entries[0].recurrence.is_none());
        assert!(!a.entries[1].done && !a.entries[1].subtasks[0].done && a.entries[1].recurrence.is_some());
        assert_ne!(a.entries[1].id, "e");
    }

    #[test]
    fn trashed_entry_comes_back() {
        let mut d = MindpalaceData::from_json(r#"{"entries":[{"id":"e","title":"T"}]}"#).unwrap();
        trash_entry(&mut d, "e");
        assert!(d.entries.is_empty());
        let t = d.trash[0]["id"].as_str().unwrap().to_string();
        restore_trash(&mut d, &t);
        assert_eq!((d.entries.len(), d.trash.len()), (1, 0));
    }

    use crate::model::Entry;

    fn data() -> MindpalaceData {
        let mut d = MindpalaceData::default();
        let a = create_topic(&mut d, "A", None);
        let b = create_topic(&mut d, "B", Some(&a));
        d.entries.push(Entry { id: "e1".into(), title: "x".into(), topic_id: Some(b.clone()), ..Default::default() });
        d
    }

    #[test]
    fn place_topic_reorders_siblings() {
        let mut d = MindpalaceData::default();
        let p = create_topic(&mut d, "P", None);
        let a = create_topic(&mut d, "a", Some(&p));
        let b = create_topic(&mut d, "b", Some(&p));
        let c = create_topic(&mut d, "c", Some(&p));
        let names = |d: &MindpalaceData| d.child_topics(Some(&p)).iter().map(|t| t.name.clone()).collect::<String>();
        assert_eq!(names(&d), "abc");
        place_topic(&mut d, &c, Some(&p), &a, true).unwrap();
        assert_eq!(names(&d), "cab");
        // a new topic without a position goes last
        create_topic(&mut d, "0", Some(&p));
        assert_eq!(names(&d), "cab0");
        assert!(place_topic(&mut d, &p, Some(&b), &a, true).is_err());
        let _ = b;
    }

    #[test]
    fn place_entry_reorders_and_moves() {
        let mut d = MindpalaceData::default();
        let a = create_topic(&mut d, "A", None);
        for (i, id) in ["x", "y", "z"].iter().enumerate() {
            d.entries.push(Entry { id: (*id).into(), topic_id: Some(a.clone()), order: i as f64, ..Default::default() });
        }
        d.entries.push(Entry { id: "w".into(), ..Default::default() });
        let seq = |d: &MindpalaceData| {
            let mut v: Vec<_> = d.entries.iter().filter(|e| e.topic_id.as_deref() == Some(a.as_str())).collect();
            v.sort_by(|p, q| p.order.partial_cmp(&q.order).unwrap());
            v.iter().map(|e| e.id.clone()).collect::<Vec<_>>().join("")
        };
        place_entry(&mut d, "z", Some(&a), "x", true);
        assert_eq!(seq(&d), "zxy");
        place_entry(&mut d, "z", Some(&a), "y", false);
        assert_eq!(seq(&d), "xyz");
        // from Unsortiert into A, between x and y
        place_entry(&mut d, "w", Some(&a), "x", false);
        assert_eq!(seq(&d), "xwyz");
    }

    #[test]
    fn subtasks_reorder_and_keep_late_additions() {
        use crate::model::Subtask;
        let sub = |id: &str| Subtask { id: id.into(), text: id.into(), done: false };
        let mut d = MindpalaceData::default();
        d.entries.push(Entry { id: "e".into(), subtasks: vec![sub("a"), sub("b"), sub("c")], ..Default::default() });
        let seq = |d: &MindpalaceData| d.entries[0].subtasks.iter().map(|s| s.id.clone()).collect::<String>();
        for (id, anchor, before, want) in [("a", "c", false, "bca"), ("a", "b", true, "abc"), ("a", "c", true, "bac"), ("c", "b", false, "bca"), ("a", "a", true, "bca"), ("a", "x", true, "bca")] {
            place_subtask(&mut d, "e", id, anchor, before);
            assert_eq!(seq(&d), want);
        }
        // "n" came in while the editor was open with a, b, c; the editor deleted b and left an empty line
        add_subtask(&mut d, "e", "n");
        let known = ["a", "b", "c"].map(String::from);
        set_subtasks(&mut d.entries[0], vec![sub("c"), Subtask { id: "leer".into(), ..Default::default() }, sub("a")], &known);
        assert_eq!(d.entries[0].subtasks.iter().map(|s| s.text.as_str()).collect::<String>(), "can");
    }

    #[test]
    fn trash_and_restore_topic_round_trips() {
        let mut d = data();
        let a = d.topics[0].id.clone();
        let b = d.topics[1].id.clone();
        assert_eq!(trash_topic(&mut d, &b), 1);
        assert_eq!(d.entries[0].topic_id.as_deref(), Some(a.as_str()));
        let tid = d.trash[0]["id"].as_str().unwrap().to_string();
        restore_trash(&mut d, &tid);
        assert!(d.trash.is_empty());
        assert_eq!(d.entries[0].topic_id.as_deref(), Some(b.as_str()));
        assert_eq!(d.topic(&b).unwrap().parent_id.as_deref(), Some(a.as_str()));
    }

    #[test]
    fn restoring_a_child_restores_its_trashed_parent() {
        let mut d = data();
        let a = d.topics[0].id.clone();
        let b = d.topics[1].id.clone();
        trash_topic(&mut d, &b);
        // now trash A as well, then restore B: its parent A comes back first
        trash_topic(&mut d, &a);
        let tb = d.trash.iter().find(|x| x["topic"]["id"] == b.as_str()).unwrap()["id"].as_str().unwrap().to_string();
        restore_trash(&mut d, &tb);
        assert!(d.trash.is_empty());
        assert_eq!(d.topic(&b).unwrap().parent_id.as_deref(), Some(a.as_str()));
    }

    #[test]
    fn links_are_symmetric_and_idempotent() {
        let mut d = data();
        d.entries.push(Entry { id: "e2".into(), ..Default::default() });
        link_entries(&mut d, "e1", "e2");
        link_entries(&mut d, "e2", "e1");
        assert_eq!(d.entries[0].links, vec!["e2"]);
        assert_eq!(d.entries[1].links, vec!["e1"]);
        unlink_entries(&mut d, "e1", "e2");
        assert!(d.entries[0].links.is_empty() && d.entries[1].links.is_empty());
    }

    #[test]
    fn move_into_own_subfolder_is_refused() {
        let mut d = data();
        let a = d.topics[0].id.clone();
        let b = d.topics[1].id.clone();
        assert!(move_topic(&mut d, &a, Some(&b)).unwrap_err().contains("eigenen Unterordner"));
        assert!(move_topic(&mut d, &b, None).is_ok());
        assert!(d.topic(&b).unwrap().parent_id.is_none());
    }

    #[test]
    fn archive_plan_keeps_folders_with_open_tasks() {
        let mut d = data();
        let a = d.topics[0].id.clone();
        d.entries[0].kind = crate::model::EntryKind::Aufgabe;
        assert!(matches!(archive_plan(&d, &a), ArchivePlan::Entries(ref v) if v.is_empty()));
        d.entries[0].done = true;
        assert!(matches!(archive_plan(&d, &a), ArchivePlan::Folder));
    }
}
