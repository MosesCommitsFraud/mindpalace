//! This device's copy of the shared table, with the time of every value.

use crate::flat::{ALIVE, Fields, Flat, flatten, unflatten};
use mindpalace_palace::model::{ChatsFile, MindpalaceData, stable_id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

/// A hybrid logical clock: wall time as far as it goes, a counter when it stands still or runs behind what this
/// device has already seen. The device name settles what remains.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
pub struct Stamp(pub u64, pub u32, pub String);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    #[serde(rename = "r")]
    pub rec: String,
    #[serde(rename = "f")]
    pub field: String,
    /// Null = removed.
    #[serde(rename = "v")]
    pub value: Value,
    #[serde(rename = "t")]
    pub at: Stamp,
    /// The time of the value the author saw before.
    #[serde(rename = "s", default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Stamp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Reg {
    v: Value,
    t: Stamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    s: Option<Stamp>,
}

/// Texts whose losing version is kept when two devices changed them without knowing of each other.
const KEPT: [&str; 3] = ["title", "body", "bullets"];

/// Changes that do not bring a deleted record back: they come from moving or sorting, not from working on it.
fn revives(field: &str) -> bool {
    !matches!(field, ALIVE | "topicId" | "parentId" | "order" | "updatedAt") && !field.starts_with("links/")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Replica {
    /// Short name of this device in time stamps; unique among the devices of a palace.
    pub device: String,
    clock: (u64, u32),
    regs: BTreeMap<String, BTreeMap<String, Reg>>,
    /// Own changes the gateway has not confirmed yet, oldest first.
    pub outbox: Vec<Change>,
    /// Number of the last message fetched from the gateway.
    pub cursor: u64,
}

/// How many entries a set of changes would remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loss {
    pub gone: usize,
    pub total: usize,
}

impl Loss {
    /// More than a person deletes by hand: worth a question before it reaches the other devices.
    pub fn is_unusual(self) -> bool {
        self.gone >= 20 && self.gone * 3 > self.total
    }
}

impl Replica {
    pub fn new(device: impl Into<String>) -> Self {
        Self { device: device.into(), ..Default::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.regs.is_empty()
    }

    /// Whose palace it is: the name of the person marked as "Ich", or their initials; empty when nobody is marked.
    pub fn owner(&self) -> String {
        let Some(code) = self.value("m", "me").as_str().filter(|c| !c.is_empty()) else { return String::new() };
        let name = self.value(&format!("p/{code}"), "info").get("name").and_then(Value::as_str).unwrap_or("").trim();
        if name.is_empty() { code } else { name }.into()
    }

    fn tick(&mut self, now_ms: i64) -> Stamp {
        let now = now_ms.max(0) as u64;
        self.clock = if now > self.clock.0 { (now, 0) } else { (self.clock.0, self.clock.1 + 1) };
        Stamp(self.clock.0, self.clock.1, self.device.clone())
    }

    fn value(&self, rec: &str, field: &str) -> &Value {
        self.regs.get(rec).and_then(|f| f.get(field)).map(|r| &r.v).unwrap_or(&Value::Null)
    }

    fn has_mark(rec: &str) -> bool {
        rec.starts_with("e/") || rec.starts_with("t/") || rec.starts_with("c/")
    }

    /// Whether a record exists: marked as such, or worked on after somebody else deleted it.
    fn alive(&self, rec: &str) -> bool {
        let Some(f) = self.regs.get(rec) else { return false };
        match f.get(ALIVE) {
            Some(m) if m.v == Value::Bool(true) => true,
            Some(m) => f.iter().any(|(k, r)| revives(k) && !r.v.is_null() && r.t > m.t),
            // parts of a record whose beginning has not arrived yet
            None => false,
        }
    }

    fn set(&mut self, rec: &str, field: &str, value: Value, now_ms: i64) {
        let at = self.tick(now_ms);
        let fields = self.regs.entry(rec.to_string()).or_default();
        let seen = fields.get(field).map(|r| r.t.clone());
        fields.insert(field.to_string(), Reg { v: value.clone(), t: at.clone(), s: seen.clone() });
        self.outbox.push(Change { rec: rec.into(), field: field.into(), value, at, seen });
    }

    /// Entries that would disappear for everybody if the current data were taken over.
    pub fn loss(&self, d: &MindpalaceData) -> Loss {
        let kept: HashSet<&str> = d.entries.iter().map(|e| e.id.as_str()).chain(d.trash.iter().filter_map(|x| x.pointer("/entry/id")?.as_str())).collect();
        let known: Vec<&str> = self.regs.keys().filter(|r| self.alive(r)).filter_map(|r| r.strip_prefix("e/")).collect();
        Loss { gone: known.iter().filter(|id| !kept.contains(*id)).count(), total: known.len() }
    }

    /// Compares the data with what was last known and queues every difference as a change of this device. This also
    /// finds changes made by an older version or by a restored backup.
    pub fn observe(&mut self, d: &MindpalaceData, chats: &ChatsFile, device_name: &str, now_ms: i64) {
        let flat = flatten(d, chats, device_name);
        if self.regs.is_empty() { self.seed(&flat, now_ms) } else { self.observe_flat(&flat, now_ms) }
    }

    /// The first look at a palace that was used on its own so far. Its items keep the time they were last worked on:
    /// when the other device has the same ones (an exported and imported palace), the newer state wins, not the
    /// device that happened to join last.
    fn seed(&mut self, flat: &Flat, now_ms: i64) {
        for (rec, f) in flat {
            let time = |k: &str| f.get(k).and_then(Value::as_i64);
            let at = time("updatedAt").or(time("createdAt")).or_else(|| f.get("item")?.get("deletedAt")?.as_i64()).unwrap_or(0).clamp(1, now_ms.max(1)) as u64;
            for (field, v) in f {
                let at = Stamp(at, 0, self.device.clone());
                self.clock = self.clock.max((at.0, at.1));
                self.regs.entry(rec.clone()).or_default().insert(field.clone(), Reg { v: v.clone(), t: at.clone(), s: None });
                self.outbox.push(Change { rec: rec.clone(), field: field.clone(), value: v.clone(), at, seen: None });
            }
        }
    }

    fn observe_flat(&mut self, flat: &Flat, now_ms: i64) {
        let none = Fields::new();
        // Compared with what was shown, not with what is stored: a place put right by `repair` is no change of the
        // user's, and writing it down would destroy the real place while messages are still on their way.
        let shown = self.flat();
        let recs: Vec<String> = self.regs.keys().chain(flat.keys()).cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for rec in recs {
            let marked = Self::has_mark(&rec);
            let now = flat.get(&rec);
            if marked && now.is_none() {
                if self.alive(&rec) {
                    self.set(&rec, ALIVE, false.into(), now_ms);
                }
                continue;
            }
            let was_alive = !marked || self.alive(&rec);
            let now = now.unwrap_or(&none);
            let fields: std::collections::BTreeSet<String> = self.regs.get(&rec).into_iter().flat_map(|f| f.keys()).chain(now.keys()).cloned().collect();
            let mut purged = None;
            for f in fields {
                if marked && f == ALIVE {
                    continue;
                }
                let new = now.get(&f).unwrap_or(&Value::Null);
                // a record that comes back is compared with what is stored: it was not shown at all
                let old = match shown.get(&rec) {
                    Some(s) => s.get(&f).unwrap_or(&Value::Null),
                    None => self.value(&rec, &f),
                };
                if old != new {
                    if rec.starts_with("x/") && new.is_null() {
                        purged = old.pointer("/entry/id").and_then(Value::as_str).map(|id| format!("e/{id}"));
                    }
                    self.set(&rec, &f, new.clone(), now_ms);
                }
            }
            if !was_alive {
                self.set(&rec, ALIVE, true.into(), now_ms);
            }
            // removed from the trash for good: its text goes as well
            if let Some(gone) = purged.filter(|r| !flat.contains_key(r)) {
                self.wipe(&gone, now_ms);
            }
        }
    }

    fn wipe(&mut self, rec: &str, now_ms: i64) {
        let fields: Vec<String> = self.regs.get(rec).into_iter().flatten().filter(|(k, r)| *k != ALIVE && !r.v.is_null()).map(|(k, _)| k.clone()).collect();
        for f in fields {
            self.set(rec, &f, Value::Null, now_ms);
        }
        self.set(rec, ALIVE, false.into(), now_ms);
    }

    /// Takes over changes of other devices. The order does not matter, nor does receiving one twice.
    pub fn apply(&mut self, changes: impl IntoIterator<Item = Change>, now_ms: i64) {
        let mut lost: Vec<(String, String, Value, Stamp)> = vec![];
        for c in changes {
            self.clock = self.clock.max((c.at.0, c.at.1));
            let fields = self.regs.entry(c.rec.clone()).or_default();
            let keep = |rec: &str, field: &str, loser: &Value, at: &Stamp, winner: &Value| {
                (rec.starts_with("e/") && KEPT.contains(&field) && loser != winner && !loser.is_null()).then(|| (rec.to_string(), field.to_string(), loser.clone(), at.clone()))
            };
            match fields.get(&c.field) {
                Some(r) if r.t == c.at => {}
                Some(r) if r.t > c.at => {
                    if r.s.as_ref() < Some(&c.at) {
                        lost.extend(keep(&c.rec, &c.field, &c.value, &c.at, &r.v));
                    }
                }
                Some(r) => {
                    if c.seen.as_ref() < Some(&r.t) {
                        lost.extend(keep(&c.rec, &c.field, &r.v, &r.t, &c.value));
                    }
                    fields.insert(c.field, Reg { v: c.value, t: c.at, s: c.seen });
                }
                None => {
                    fields.insert(c.field, Reg { v: c.value, t: c.at, s: c.seen });
                }
            }
        }
        for (rec, field, value, at) in lost {
            if !self.alive(&rec) {
                continue;
            }
            let id = stable_id(&[&field, &at.0.to_string(), &at.1.to_string(), &at.2]);
            let key = format!("versions/{id}");
            if self.regs.get(&rec).is_some_and(|f| f.contains_key(&key)) {
                continue;
            }
            self.set(&rec, &key, json!({ "id": id, "field": field, "value": value, "at": at.0 }), now_ms);
        }
    }

    /// The shared table as it reads now: living records only, with places that no longer exist put right.
    pub fn flat(&self) -> Flat {
        let mut out = Flat::new();
        for (rec, f) in &self.regs {
            if Self::has_mark(rec) && !self.alive(rec) {
                continue;
            }
            let mut fields: Fields = f.iter().filter(|(_, r)| !r.v.is_null()).map(|(k, r)| (k.clone(), r.v.clone())).collect();
            if Self::has_mark(rec) {
                fields.insert(ALIVE.into(), true.into());
            }
            if !fields.is_empty() {
                out.insert(rec.clone(), fields);
            }
        }
        self.repair(&mut out);
        out
    }

    /// The nearest place at or above `topic` that still exists.
    fn living(&self, flat: &Flat, topic: &str) -> Option<String> {
        let mut seen = HashSet::new();
        let mut cur = topic.to_string();
        while seen.insert(cur.clone()) {
            if flat.contains_key(&format!("t/{cur}")) {
                return Some(cur);
            }
            cur = self.value(&format!("t/{cur}"), "parentId").as_str()?.to_string();
        }
        None
    }

    fn repair(&self, out: &mut Flat) {
        for (prefix, field) in [("e/", "topicId"), ("t/", "parentId")] {
            let lost: Vec<(String, String)> = out
                .iter()
                .filter(|(r, _)| r.starts_with(prefix))
                .filter_map(|(r, f)| Some((r.clone(), f.get(field)?.as_str()?.to_string())))
                .filter(|(_, t)| !out.contains_key(&format!("t/{t}")))
                .collect();
            for (rec, t) in lost {
                let to = self.living(out, &t).filter(|t| format!("t/{t}") != rec);
                let fields = out.get_mut(&rec).unwrap();
                match to {
                    Some(t) => fields.insert(field.into(), t.into()),
                    None => fields.remove(field),
                };
            }
        }
        // two devices moved topics into each other: the last move is undone
        let topics: Vec<String> = out.keys().filter(|r| r.starts_with("t/")).cloned().collect();
        for start in topics {
            let mut path = vec![start.clone()];
            while let Some(p) = out[path.last().unwrap()].get("parentId").and_then(Value::as_str).map(|p| format!("t/{p}")) {
                if let Some(i) = path.iter().position(|r| *r == p) {
                    let last = path[i..].iter().max_by_key(|r| self.regs[*r].get("parentId").map(|x| x.t.clone())).unwrap().clone();
                    out.get_mut(&last).unwrap().remove("parentId");
                    break;
                }
                if !out.contains_key(&p) {
                    break;
                }
                path.push(p);
            }
        }
        // back in the list, so no longer in the trash
        let double: Vec<String> = out
            .iter()
            .filter(|(r, _)| r.starts_with("x/"))
            .filter(|(_, f)| {
                let id = |kind: &str| f.get("item").and_then(|x| x.get(kind)?.get("id")?.as_str());
                id("entry").is_some_and(|i| out.contains_key(&format!("e/{i}"))) || id("topic").is_some_and(|i| out.contains_key(&format!("t/{i}")))
            })
            .map(|(r, _)| r.clone())
            .collect();
        for r in double {
            out.remove(&r);
        }
    }

    /// The merged palace for this device.
    pub fn data(&self, local: &MindpalaceData, local_chats: &ChatsFile) -> (MindpalaceData, ChatsFile) {
        unflatten(&self.flat(), local, local_chats)
    }

    /// Everything as changes: what a new device needs to catch up at once.
    pub fn snapshot(&self) -> Vec<Change> {
        self.regs
            .iter()
            .flat_map(|(rec, f)| f.iter().map(move |(field, r)| Change { rec: rec.clone(), field: field.clone(), value: r.v.clone(), at: r.t.clone(), seen: r.s.clone() }))
            .collect()
    }

    /// The first `n` queued changes have arrived.
    pub fn confirm(&mut self, n: usize) {
        self.outbox.drain(..n.min(self.outbox.len()));
    }
}
