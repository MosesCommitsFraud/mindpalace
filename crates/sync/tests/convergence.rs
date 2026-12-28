//! Random work on several devices, delivered late, out of order and twice: in the end all of them read the same.

use mindpalace_palace::model::{ChatsFile, Entry, EntryKind, MindpalaceData, Recurrence, Subtask, TopicSummary, stable_id};
use mindpalace_palace::ops;
use mindpalace_sync::{Change, Flat, Replica, Step, flatten, unflatten};
use serde_json::{Value, json};

struct Rng(u64);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }
}

struct Device {
    name: String,
    data: MindpalaceData,
    chats: ChatsFile,
    replica: Replica,
    clock_error: i64,
    ids: usize,
}

impl Device {
    fn new(i: usize) -> Self {
        let name = format!("d{i}");
        Self { replica: Replica::new(&name), name, data: Default::default(), chats: Default::default(), clock_error: i as i64 * 7919 - 9000, ids: 0 }
    }
    fn now(&self, t: i64) -> i64 {
        1_800_000_000_000 + t * 1000 + self.clock_error
    }
    fn id(&mut self) -> String {
        self.ids += 1;
        format!("{}-{}", self.name, self.ids)
    }
    fn work(&mut self, r: &mut Rng, t: i64) {
        let pick = |r: &mut Rng, d: &MindpalaceData| (!d.entries.is_empty()).then(|| d.entries[r.next(d.entries.len())].id.clone());
        let topic = |r: &mut Rng, d: &MindpalaceData| (!d.topics.is_empty()).then(|| d.topics[r.next(d.topics.len())].id.clone());
        match r.next(17) {
            0..=2 => {
                let (id, to) = (self.id(), topic(r, &self.data));
                self.data.entries.push(Entry { title: format!("T{t}"), kind: EntryKind::Aufgabe, topic_id: to, created_at: t, id, ..Default::default() });
            }
            3 => {
                let (id, p) = (self.id(), topic(r, &self.data));
                self.data.topics.push(mindpalace_palace::model::Topic { id, name: format!("Thema {t}"), parent_id: p, created_at: t, ..Default::default() });
            }
            4 => {
                if let (Some(a), b) = (topic(r, &self.data), topic(r, &self.data)) {
                    let _ = ops::move_topic(&mut self.data, &a, b.as_deref());
                }
            }
            5 => {
                if let Some(a) = topic(r, &self.data) {
                    ops::trash_topic(&mut self.data, &a);
                }
            }
            6 => {
                if let Some(a) = pick(r, &self.data) {
                    ops::trash_entry(&mut self.data, &a);
                }
            }
            7 if !self.data.trash.is_empty() => {
                let id = self.data.trash[r.next(self.data.trash.len())]["id"].as_str().unwrap().to_string();
                if r.next(2) == 0 { ops::restore_trash(&mut self.data, &id) } else { ops::purge_trash(&mut self.data, &id) }
            }
            8 => {
                if let (Some(a), Some(b)) = (pick(r, &self.data), pick(r, &self.data)) {
                    if r.next(3) > 0 { ops::link_entries(&mut self.data, &a, &b) } else { ops::unlink_entries(&mut self.data, &a, &b) }
                }
            }
            9 => {
                if let Some(a) = pick(r, &self.data) {
                    ops::toggle_done(&mut self.data, &a, "09:00");
                }
            }
            10 => {
                let code = ["TB", "EM", "KP"][r.next(3)];
                if r.next(4) == 0 {
                    mindpalace_palace::people::remove_assignee(&mut self.data, code, true);
                } else {
                    mindpalace_palace::people::add_assignee(&mut self.data, code);
                    mindpalace_palace::people::set_assignee_info(&mut self.data, code, &format!("Name {t}"), "");
                }
            }
            11 => {
                self.data.view_summaries.insert("all".into(), TopicSummary { text: format!("{t}"), at: t });
                self.data.extra.insert("future".into(), json!({ "t": t }));
            }
            _ => {
                let sub = self.id();
                let Some(id) = pick(r, &self.data) else { return };
                let to = topic(r, &self.data);
                let e = self.data.entries.iter_mut().find(|e| e.id == id).unwrap();
                match r.next(8) {
                    0 => e.title = format!("Titel {t} {}", self.name),
                    1 => e.body = format!("Text {t} {}", self.name),
                    2 => e.subtasks.push(Subtask { id: sub, text: format!("Schritt {t}"), done: false }),
                    3 if !e.subtasks.is_empty() => {
                        let i = r.next(e.subtasks.len());
                        if r.next(2) == 0 { e.subtasks[i].done ^= true } else { drop(e.subtasks.remove(i)) }
                    }
                    4 => e.set_who([["TB", "EM", "KP"][r.next(3)].to_string(), ["TB", "EM", "KP"][r.next(3)].to_string()]),
                    5 => e.recurrence = Some(Recurrence { kind: "weekly".into(), interval: None }),
                    6 => e.topic_id = to,
                    _ => drop(e.extra.insert("future".into(), json!(t))),
                }
            }
        }
    }
    fn save(&mut self, t: i64) {
        let now = self.now(t);
        self.replica.observe(&self.data, &self.chats, &self.name, now);
    }
    fn receive(&mut self, c: Vec<Change>, t: i64) {
        self.save(t);
        let now = self.now(t);
        self.replica.apply(c, now);
        (self.data, self.chats) = self.replica.data(&self.data, &self.chats);
    }
}

fn picture(d: &Device) -> Flat {
    flatten(&d.data, &d.chats, "x")
}

#[test]
fn all_devices_end_up_the_same() {
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8)) as u64;
    std::thread::scope(|s| {
        for first in 1..=threads {
            s.spawn(move || (first..=300).step_by(threads as usize).for_each(one_run));
        }
    });
}

fn one_run(seed: u64) {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let n = 2 + r.next(3);
    let mut dev: Vec<Device> = (0..n).map(Device::new).collect();
    // every message ever sent; each device takes them in its own order and some of them twice
    let mut log: Vec<Vec<Change>> = vec![];
    let mut todo: Vec<Vec<usize>> = vec![vec![]; n];
    for t in 0..120 {
        let i = r.next(n);
        dev[i].work(&mut r, t);
        if r.next(3) > 0 {
            dev[i].save(t);
        }
        if r.next(4) == 0 {
            dev[i].save(t);
            let out = std::mem::take(&mut dev[i].replica.outbox);
            if !out.is_empty() {
                log.push(out);
                for q in &mut todo {
                    q.push(log.len() - 1);
                }
            }
        }
        if r.next(3) == 0 && !todo[i].is_empty() {
            let k = r.next(todo[i].len());
            let m = if r.next(5) == 0 { todo[i][k] } else { todo[i].remove(k) };
            let c = log[m].clone();
            dev[i].receive(c, t);
        }
    }
    // quiet: deliver until nobody has anything new to say
    for round in 0.. {
        assert!(round < 20, "seed {seed}: the devices keep answering each other");
        let mut news = false;
        for i in 0..n {
            dev[i].save(1000 + round);
            let out = std::mem::take(&mut dev[i].replica.outbox);
            if !out.is_empty() {
                news = true;
                log.push(out);
                for q in &mut todo {
                    q.push(log.len() - 1);
                }
            }
        }
        for i in 0..n {
            while !todo[i].is_empty() {
                let k = r.next(todo[i].len());
                let c = log[todo[i].remove(k)].clone();
                dev[i].receive(c, 1000 + round);
            }
        }
        if !news {
            break;
        }
    }
    let first = picture(&dev[0]);
    for d in &dev[1..] {
        let p = picture(d);
        for rec in p.keys().chain(first.keys()) {
            assert_eq!(p.get(rec), first.get(rec), "seed {seed}, {rec}, {} and d0", d.name);
        }
    }
    // no topic is its own ancestor, nothing points nowhere
    for t in &dev[0].data.topics {
        assert!(t.parent_id.as_ref().is_none_or(|p| dev[0].data.topic(p).is_some() && !ops::is_ancestor(&dev[0].data, &t.id, p)), "seed {seed}");
    }
    assert!(dev[0].data.entries.iter().all(|e| e.topic_id.as_ref().is_none_or(|t| dev[0].data.topic(t).is_some())), "seed {seed}");
    // a device that joins later and reads only the full state sees the same
    let mut late = Device::new(9);
    late.receive(dev[1].replica.snapshot(), 2000);
    assert_eq!(picture(&late), first, "seed {seed}");
    assert!(late.replica.outbox.is_empty(), "seed {seed}: reading alone must not change anything");
}

fn pair() -> (Device, Device) {
    let (mut a, mut b) = (Device::new(1), Device::new(2));
    (a.clock_error, b.clock_error) = (0, 0);
    a.data = MindpalaceData::from_json(
        r#"{"entries":[{"id":"e","kind":"aufgabe","title":"T","body":"alt","due":"2026-01-05","recurrence":{"kind":"weekly"},"newThing":{"x":1}}],"somethingNew":false}"#,
    )
    .unwrap();
    a.save(0);
    let c = std::mem::take(&mut a.replica.outbox);
    b.receive(c, 0);
    (a, b)
}

fn exchange(a: &mut Device, b: &mut Device, t: i64) {
    for _ in 0..3 {
        a.save(t);
        b.save(t);
        let (x, y) = (std::mem::take(&mut a.replica.outbox), std::mem::take(&mut b.replica.outbox));
        a.receive(y, t);
        b.receive(x, t);
    }
}

#[test]
fn different_fields_both_survive_and_unknown_ones_stay() {
    let (mut a, mut b) = pair();
    assert_eq!(b.data.entries[0].extra["newThing"]["x"], 1);
    assert_eq!(b.data.extra["somethingNew"], Value::Bool(false));
    a.data.entries[0].title = "Neu".into();
    b.data.entries[0].priority = 3;
    exchange(&mut a, &mut b, 1);
    for d in [&a, &b] {
        assert_eq!((d.data.entries[0].title.as_str(), d.data.entries[0].priority), ("Neu", 3));
        assert!(!d.data.entries[0].extra.contains_key("versions"));
    }
}

#[test]
fn the_losing_text_is_kept_as_a_version() {
    let (mut a, mut b) = pair();
    a.data.entries[0].body = "von A".into();
    a.save(1);
    b.data.entries[0].body = "von B".into();
    b.save(2);
    exchange(&mut a, &mut b, 3);
    for d in [&a, &b] {
        assert_eq!(d.data.entries[0].body, "von B");
        assert_eq!(d.data.entries[0].extra["versions"][0]["value"], "von A");
        assert_eq!(d.data.entries[0].extra["versions"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn the_later_of_deleting_and_editing_wins() {
    for edit_last in [true, false] {
        let (mut a, mut b) = pair();
        ops::trash_entry(&mut a.data, "e");
        a.save(if edit_last { 1 } else { 2 });
        b.data.entries[0].title = "Bearbeitet".into();
        b.save(if edit_last { 2 } else { 1 });
        exchange(&mut a, &mut b, 3);
        for d in [&a, &b] {
            assert_eq!((d.data.entries.len(), d.data.trash.len()), if edit_last { (1, 0) } else { (0, 1) });
        }
    }
}

#[test]
fn a_repeating_task_checked_off_twice_comes_back_once() {
    let (mut a, mut b) = pair();
    ops::toggle_done(&mut a.data, "e", "09:00");
    ops::toggle_done(&mut b.data, "e", "09:00");
    exchange(&mut a, &mut b, 1);
    for d in [&a, &b] {
        assert_eq!(d.data.entries.len(), 2);
        assert_eq!(d.data.entries.iter().filter(|e| !e.done).count(), 1);
    }
}

#[test]
fn emptied_trash_leaves_no_text_behind() {
    let (mut a, mut b) = pair();
    a.data.entries[0].body = "sehr geheim".into();
    exchange(&mut a, &mut b, 1);
    ops::trash_entry(&mut a.data, "e");
    exchange(&mut a, &mut b, 2);
    b.data.trash.clear();
    exchange(&mut a, &mut b, 3);
    for d in [&a, &b] {
        assert!(d.data.trash.is_empty() && d.data.entries.is_empty());
        assert!(!serde_json::to_string(&d.replica.snapshot()).unwrap().contains("sehr geheim"));
    }
}

#[test]
fn files_stay_where_they_are() {
    use mindpalace_palace::resources::{Content, Resource};
    let (mut a, mut b) = pair();
    a.data.entries[0].resources = vec![
        Resource { id: "f".into(), name: "plan.txt".into(), content: Content::Text("Inhalt".into()) },
        Resource { id: "w".into(), name: "Seite".into(), content: Content::Web("https://example.org".into()) },
    ];
    exchange(&mut a, &mut b, 1);
    let r = &b.data.entries[0].resources;
    assert_eq!(r[0].content, Content::Elsewhere { device: "d1".into() });
    assert_eq!(r[1].content, Content::Web("https://example.org".into()));
    b.data.entries[0].resources[0].name = "Plan".into();
    exchange(&mut a, &mut b, 2);
    assert_eq!(a.data.entries[0].resources[0].name, "Plan");
    assert_eq!(a.data.entries[0].resources[0].content, Content::Text("Inhalt".into()));
    assert!(!serde_json::to_string(&b.replica.snapshot()).unwrap().contains("Inhalt"));
}

#[test]
fn undo_leaves_foreign_changes_alone() {
    let (mut a, mut b) = pair();
    let before = flatten(&a.data, &a.chats, "a");
    a.data.entries[0].title = "Vertippt".into();
    ops::add_subtask(&mut a.data, "e", "Schritt");
    let step = Step::between(&before, &flatten(&a.data, &a.chats, "a"));
    b.data.entries[0].body = "vom anderen Gerät".into();
    exchange(&mut a, &mut b, 1);
    let mut flat = flatten(&a.data, &a.chats, "a");
    assert!(step.revert(&mut flat));
    (a.data, a.chats) = unflatten(&flat, &a.data, &a.chats);
    let e = &a.data.entries[0];
    assert_eq!((e.title.as_str(), e.body.as_str(), e.subtasks.len()), ("T", "vom anderen Gerät", 0));
    assert!(!step.revert(&mut flat), "nothing left to take back");
}

#[test]
fn an_unusual_loss_is_noticed() {
    let mut a = Device::new(1);
    for i in 0..60 {
        a.data.entries.push(Entry { id: stable_id(&[&i.to_string()]), title: "x".into(), ..Default::default() });
    }
    a.save(0);
    assert!(!a.replica.loss(&a.data).is_unusual());
    let id = a.data.entries[0].id.clone();
    ops::trash_entry(&mut a.data, &id);
    assert_eq!(a.replica.loss(&a.data).gone, 0);
    a.data.entries.truncate(5);
    assert!(a.replica.loss(&a.data).is_unusual());
}

#[test]
fn joining_with_an_older_copy_does_not_undo_newer_work() {
    let copy = r#"{"entries":[{"id":"e","title":"Alt","body":"x","updatedAt":1000},{"id":"f","title":"Gleich","updatedAt":1000}],"topics":[{"id":"t","name":"A"}]}"#;
    let (mut a, mut b) = (Device::new(1), Device::new(2));
    a.data = MindpalaceData::from_json(copy).unwrap();
    b.data = MindpalaceData::from_json(copy).unwrap();
    a.data.entries[0].title = "Neu".into();
    a.data.entries[0].updated_at = 5000;
    b.data.entries.push(Entry { id: "nur-b".into(), title: "B".into(), ..Default::default() });
    a.save(1);
    b.save(9);
    exchange(&mut a, &mut b, 10);
    for d in [&a, &b] {
        assert_eq!(d.data.entries.iter().find(|e| e.id == "e").unwrap().title, "Neu");
        assert_eq!((d.data.entries.len(), d.data.topics.len()), (3, 1));
        assert!(!d.data.entries.iter().find(|e| e.id == "f").unwrap().extra.contains_key("versions"));
    }
}
