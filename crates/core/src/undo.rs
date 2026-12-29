//! Undo and redo. A step remembers the whole state it goes back to. As long as nothing arrived from another device
//! since then, that state is simply restored. Otherwise only the fields the step had changed are put back, and only
//! where its own value still stands, so that the work of the other devices survives.

use crate::model::{ChatsFile, MindpalaceData};
use crate::resources::{Content, Resource};
use mindpalace_sync::{Flat, Step, flatten, unflatten};
use std::collections::{HashMap, HashSet};

const MAX_STEPS: usize = 40;

struct Entry {
    label: String,
    /// The state this step leads to.
    to: MindpalaceData,
    /// The state it leads away from, when that is no longer exactly the current one.
    from: Option<MindpalaceData>,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
}

impl History {
    /// Notes a change: `before` is the state from just before it.
    pub fn push(&mut self, label: String, before: MindpalaceData) {
        self.undo.push(Entry { label, to: before, from: None });
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Something from another device is about to change `now`, which is no step of the user's.
    pub fn outside_change(&mut self, now: &MindpalaceData) {
        for top in [self.undo.last_mut(), self.redo.last_mut()].into_iter().flatten() {
            top.from.get_or_insert_with(|| now.clone());
        }
    }

    /// Takes the last step back and returns its label. Steps of which nothing is left are skipped.
    pub fn undo(&mut self, data: &mut MindpalaceData) -> Option<String> {
        go(&mut self.undo, &mut self.redo, data)
    }

    pub fn redo(&mut self, data: &mut MindpalaceData) -> Option<String> {
        go(&mut self.redo, &mut self.undo, data)
    }

    /// Takes the last step back without a trace if it is called `label`.
    pub fn drop_last(&mut self, label: &str, data: &mut MindpalaceData) -> bool {
        self.next_undo() == Some(label) && {
            let done = self.undo(data).is_some();
            if done {
                self.redo.pop();
            }
            done
        }
    }

    pub fn next_undo(&self) -> Option<&str> {
        self.undo.last().map(|e| e.label.as_str())
    }

    pub fn next_redo(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

fn go(stack: &mut Vec<Entry>, other: &mut Vec<Entry>, data: &mut MindpalaceData) -> Option<String> {
    loop {
        let e = stack.pop()?;
        let Some(from) = e.from else {
            let current = std::mem::replace(data, e.to);
            other.push(Entry { label: e.label.clone(), to: current, from: None });
            return Some(e.label);
        };
        // the neighbours were made for exactly these two states
        if let Some(next) = stack.last_mut() {
            next.from.get_or_insert_with(|| e.to.clone());
        }
        if let Some(next) = other.last_mut() {
            next.from.get_or_insert_with(|| from.clone());
        }
        if let Some(changed) = put_back(data, &from, &e.to) {
            *data = changed;
            other.push(Entry { label: e.label.clone(), to: from, from: Some(e.to) });
            return Some(e.label);
        }
    }
}

fn flat(d: &MindpalaceData) -> Flat {
    flatten(d, &ChatsFile::default(), "")
}

/// `now` with the way from `from` to `to` applied to it; None when none of it is left.
fn put_back(now: &MindpalaceData, from: &MindpalaceData, to: &MindpalaceData) -> Option<MindpalaceData> {
    let mut table = flat(now);
    let moved = Step::between(&flat(to), &flat(from)).revert(&mut table);
    // file contents are not part of the table
    let (old, new, current) = (files(from), files(to), files(now));
    let swapped: HashMap<&str, &Content> =
        new.iter().filter(|(id, c)| old.get(*id).is_some_and(|o| o != *c && current.get(*id) == Some(o))).map(|(id, c)| (id.as_str(), c)).collect();
    if !moved && swapped.is_empty() {
        return None;
    }
    // what comes back needs its files and its place in the list
    let mut local = now.clone();
    let there: HashSet<&str> = now.entries.iter().map(|e| e.id.as_str()).collect();
    local.entries.extend(to.entries.iter().filter(|e| !there.contains(e.id.as_str())).cloned());
    let there: HashSet<&str> = now.topics.iter().map(|t| t.id.as_str()).collect();
    local.topics.extend(to.topics.iter().filter(|t| !there.contains(t.id.as_str())).cloned());
    let (mut data, _) = unflatten(&table, &local, &ChatsFile::default());
    // single files of entries that were there all along
    each_resource(&mut data, |r| {
        if let Some(c) = swapped.get(r.id.as_str()) {
            r.content = (*c).clone();
        } else if matches!(r.content, Content::Elsewhere { .. })
            && let Some(c) = current.get(&r.id).or_else(|| new.get(&r.id))
        {
            r.content = c.clone();
        }
    });
    Some(data)
}

fn each_resource(d: &mut MindpalaceData, mut f: impl FnMut(&mut Resource)) {
    d.entries.iter_mut().flat_map(|e| &mut e.resources).for_each(&mut f);
    d.topics.iter_mut().flat_map(|t| &mut t.resources).for_each(&mut f);
    for x in &mut d.trash {
        for kind in ["entry", "topic"] {
            let Some(list) = x.get_mut(kind).and_then(|x| x.get_mut("resources")).and_then(|l| l.as_array_mut()) else { continue };
            for v in list {
                if let Ok(mut r) = serde_json::from_value::<Resource>(v.clone()) {
                    f(&mut r);
                    *v = serde_json::json!(r);
                }
            }
        }
    }
}

fn files(d: &MindpalaceData) -> HashMap<String, Content> {
    let mut out = HashMap::new();
    let mut add = |r: &Resource| {
        if !matches!(r.content, Content::Elsewhere { .. }) {
            out.insert(r.id.clone(), r.content.clone());
        }
    };
    d.entries.iter().flat_map(|e| &e.resources).for_each(&mut add);
    d.topics.iter().flat_map(|t| &t.resources).for_each(&mut add);
    for x in &d.trash {
        for kind in ["entry", "topic"] {
            if let Some(list) = x.get(kind).and_then(|x| x.get("resources"))
                && let Ok(list) = serde_json::from_value::<Vec<Resource>>(list.clone())
            {
                list.iter().for_each(&mut add);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Entry as Note;
    use crate::ops;

    fn palace() -> MindpalaceData {
        let mut d = MindpalaceData::default();
        for (id, title) in [("a", "Angebot"), ("b", "Bericht")] {
            d.entries.push(Note { id: id.into(), title: title.into(), created_at: 1, ..Default::default() });
        }
        d.entries[0].resources.push(Resource { id: "f".into(), name: "Plan.txt".into(), content: Content::Text("Inhalt".into()) });
        d
    }

    fn step(h: &mut History, d: &mut MindpalaceData, label: &str, f: impl FnOnce(&mut MindpalaceData)) {
        let before = d.clone();
        f(d);
        h.push(label.into(), before);
    }

    fn remote(h: &mut History, d: &mut MindpalaceData, f: impl FnOnce(&mut MindpalaceData)) {
        h.outside_change(d);
        f(d);
    }

    fn title<'a>(d: &'a MindpalaceData, id: &str) -> &'a str {
        d.entries.iter().find(|e| e.id == id).map_or("", |e| &e.title)
    }

    #[test]
    fn alone_the_old_state_comes_back_exactly() {
        let (mut h, mut d) = (History::default(), palace());
        let start = d.to_json().unwrap();
        step(&mut h, &mut d, "eins", |d| d.entries[0].title = "A1".into());
        let one = d.to_json().unwrap();
        step(&mut h, &mut d, "zwei", |d| ops::trash_entry(d, "a"));
        assert_eq!(h.undo(&mut d).as_deref(), Some("zwei"));
        assert_eq!(d.to_json().unwrap(), one);
        assert_eq!(h.undo(&mut d).as_deref(), Some("eins"));
        assert_eq!(d.to_json().unwrap(), start);
        assert!(h.undo(&mut d).is_none());
        assert_eq!(h.redo(&mut d).as_deref(), Some("eins"));
        assert_eq!(d.to_json().unwrap(), one);
        assert_eq!((h.next_undo(), h.next_redo()), (Some("eins"), Some("zwei")));
    }

    #[test]
    fn work_from_other_devices_survives_all_the_way_down_and_up() {
        let (mut h, mut d) = (History::default(), palace());
        step(&mut h, &mut d, "eins", |d| d.entries[0].title = "A1".into());
        step(&mut h, &mut d, "zwei", |d| d.entries[0].priority = 3);
        remote(&mut h, &mut d, |d| {
            d.entries[1].title = "Von fern".into();
            d.entries.push(Note { id: "c".into(), title: "Neu".into(), ..Default::default() });
        });
        step(&mut h, &mut d, "drei", |d| d.entries[0].body = "Text".into());
        remote(&mut h, &mut d, |d| d.entries[1].body = "auch fern".into());

        for want in ["drei", "zwei", "eins"] {
            assert_eq!(h.undo(&mut d).as_deref(), Some(want));
            assert_eq!((title(&d, "b"), title(&d, "c"), d.entries[1].body.as_str()), ("Von fern", "Neu", "auch fern"), "{want}");
        }
        assert_eq!((title(&d, "a"), d.entries[0].priority, d.entries[0].body.as_str()), ("Angebot", 0, ""));
        remote(&mut h, &mut d, |d| d.entries[1].priority = 2);
        for want in ["eins", "zwei", "drei"] {
            assert_eq!(h.redo(&mut d).as_deref(), Some(want));
        }
        assert_eq!((title(&d, "a"), d.entries[0].priority, d.entries[0].body.as_str()), ("A1", 3, "Text"));
        assert_eq!((title(&d, "b"), title(&d, "c"), d.entries[1].priority), ("Von fern", "Neu", 2));
        assert!(h.redo(&mut d).is_none());
        assert_eq!(h.undo(&mut d).as_deref(), Some("drei"));
        assert_eq!((title(&d, "a"), d.entries[0].body.as_str(), d.entries[1].priority), ("A1", "", 2));
    }

    #[test]
    fn a_value_changed_elsewhere_is_left_alone() {
        let (mut h, mut d) = (History::default(), palace());
        step(&mut h, &mut d, "eins", |d| d.entries[1].priority = 1);
        step(&mut h, &mut d, "zwei", |d| d.entries[0].title = "Meins".into());
        remote(&mut h, &mut d, |d| d.entries[0].title = "Deins".into());
        // nothing of "zwei" is left to take back
        assert_eq!(h.undo(&mut d).as_deref(), Some("eins"));
        assert_eq!((title(&d, "a"), d.entries[1].priority), ("Deins", 0));
    }

    #[test]
    fn a_deleted_entry_comes_back_with_its_file() {
        let (mut h, mut d) = (History::default(), palace());
        step(&mut h, &mut d, "weg", |d| d.entries.retain(|e| e.id != "a"));
        remote(&mut h, &mut d, |d| d.entries[0].title = "Von fern".into());
        h.undo(&mut d).unwrap();
        let a = d.entries.iter().find(|e| e.id == "a").unwrap();
        assert_eq!(a.resources[0].content, Content::Text("Inhalt".into()));
        assert_eq!(title(&d, "b"), "Von fern");

        step(&mut h, &mut d, "Datei weg", |d| d.entries.iter_mut().for_each(|e| e.resources.clear()));
        remote(&mut h, &mut d, |d| d.entries[0].priority = 1);
        h.undo(&mut d).unwrap();
        assert_eq!(d.entries.iter().find(|e| e.id == "a").unwrap().resources[0].content, Content::Text("Inhalt".into()));

        // a new version of a file is a change as well, though other devices do not see it
        let set = |d: &mut MindpalaceData, t: &str| each_resource(d, |r| r.content = Content::Text(t.into()));
        step(&mut h, &mut d, "ersetzt", |d| set(d, "Neu"));
        remote(&mut h, &mut d, |d| d.entries[0].priority = 2);
        assert_eq!(h.undo(&mut d).as_deref(), Some("ersetzt"));
        assert_eq!(files(&d)["f"], Content::Text("Inhalt".into()));
        assert!(d.entries.iter().any(|e| e.priority == 2));
    }

    #[test]
    fn a_double_click_leaves_no_trace() {
        let (mut h, mut d) = (History::default(), palace());
        step(&mut h, &mut d, "Haken", |d| d.entries[0].done = true);
        assert!(!h.drop_last("anderes", &mut d));
        assert!(h.drop_last("Haken", &mut d));
        assert!(!d.entries[0].done && h.next_undo().is_none() && h.next_redo().is_none());
    }
}
