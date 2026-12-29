//! The palace as a table of single fields: record ("e/<id>") → field ("title") → value.
//!
//! Lists whose items change on their own are taken apart as well: "subtasks/<id>/done", "who/<code>", "links/<id>".
//! Fields this version does not know travel along unchanged.

use mindpalace_palace::model::{ChatThread, ChatsFile, Entry, MindpalaceData, Topic, uid};
use mindpalace_palace::resources::{Content, Resource};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub type Fields = BTreeMap<String, Value>;
pub type Flat = BTreeMap<String, Fields>;

/// The field that says a record exists.
pub const ALIVE: &str = "";
/// Settings of the whole palace that belong to no record.
const GLOBAL: &str = "m";

/// Fields every version knows: their empty values need not be stored or sent.
const KNOWN: [&str; 28] = [
    "title", "body", "bullets", "topicId", "due", "priority", "urgent", "done", "doneAt", "pinned", "archived", "archivedAt", "original", "createdAt",
    "updatedAt", "remindAt", "recurrence", "source", "name", "parentId", "defaultAssignee", "summary", "icon", "provider", "model", "effort",
    "assigneeAdoptionDismissed", "me",
];

fn is_empty(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) => true,
        Value::Number(n) => n.as_f64() == Some(0.),
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::Bool(true) => false,
    }
}

fn put(f: &mut Fields, key: impl Into<String>, v: Value) {
    let key = key.into();
    if !v.is_null() && !(is_empty(&v) && KNOWN.contains(&key.as_str())) {
        f.insert(key, v);
    }
}

fn object<T: serde::Serialize>(v: &T) -> Map<String, Value> {
    match serde_json::to_value(v) {
        Ok(Value::Object(o)) => o,
        _ => Map::new(),
    }
}

/// A resource as other devices see it: links in full, of files only name and place.
fn shared_resource(r: &Resource, device: &str) -> Value {
    let content = match &r.content {
        c @ (Content::Web(_) | Content::Elsewhere { .. } | Content::Stored { .. }) => c.clone(),
        Content::Path { .. } | Content::Text(_) | Content::Binary(_) => Content::Elsewhere { device: device.to_string() },
    };
    json!(Resource { id: r.id.clone(), name: r.name.clone(), content })
}

/// A trash item without file contents.
fn shared_trash(item: &Value, device: &str) -> Value {
    let mut item = item.clone();
    for kind in ["entry", "topic"] {
        if let Some(list) = item.get_mut(kind).and_then(|x| x.get_mut("resources")).and_then(Value::as_array_mut) {
            for r in list {
                if let Ok(full) = serde_json::from_value::<Resource>(r.clone()) {
                    *r = shared_resource(&full, device);
                }
            }
        }
    }
    item
}

/// Gives every record and subtask an id of its own. Files from very old versions can lack one, and without it two
/// items would be taken for one.
pub fn normalize(d: &mut MindpalaceData) {
    fn own<'a>(ids: impl Iterator<Item = &'a mut String>) {
        let mut seen = HashSet::new();
        for id in ids {
            if id.is_empty() || !seen.insert(id.clone()) {
                *id = uid();
                seen.insert(id.clone());
            }
        }
    }
    own(d.entries.iter_mut().map(|e| &mut e.id));
    own(d.topics.iter_mut().map(|t| &mut t.id));
    for e in &mut d.entries {
        own(e.subtasks.iter_mut().map(|s| &mut s.id));
        own(e.resources.iter_mut().map(|r| &mut r.id));
    }
    for t in &mut d.topics {
        own(t.resources.iter_mut().map(|r| &mut r.id));
    }
    for t in &mut d.trash {
        if t.get("id").and_then(Value::as_str).is_none_or(str::is_empty)
            && let Some(o) = t.as_object_mut()
        {
            o.insert("id".into(), uid().into());
        }
    }
}

/// Takes the palace apart. `device` is the name other devices show for files that stay here.
pub fn flatten(d: &MindpalaceData, chats: &ChatsFile, device: &str) -> Flat {
    let mut out = Flat::new();
    for e in &d.entries {
        let mut f = Fields::new();
        f.insert(ALIVE.into(), true.into());
        for (k, v) in object(e) {
            match k.as_str() {
                "id" | "assignee" | "assignees" | "subtasks" | "links" | "resources" => {}
                "versions" => {
                    for x in v.as_array().into_iter().flatten() {
                        if let Some(id) = x.get("id").and_then(Value::as_str) {
                            f.insert(format!("versions/{id}"), x.clone());
                        }
                    }
                }
                _ => put(&mut f, k, v),
            }
        }
        for (i, s) in e.subtasks.iter().enumerate() {
            f.insert(format!("subtasks/{}/pos", s.id), i.into());
            f.insert(format!("subtasks/{}/text", s.id), s.text.clone().into());
            f.insert(format!("subtasks/{}/done", s.id), s.done.into());
        }
        for (i, c) in e.who().iter().enumerate() {
            f.insert(format!("who/{c}"), i.into());
        }
        for l in &e.links {
            f.insert(format!("links/{l}"), true.into());
        }
        for r in &e.resources {
            f.insert(format!("resources/{}", r.id), shared_resource(r, device));
        }
        out.insert(format!("e/{}", e.id), f);
    }
    for t in &d.topics {
        let mut f = Fields::new();
        f.insert(ALIVE.into(), true.into());
        for (k, v) in object(t) {
            if !matches!(k.as_str(), "id" | "resources") {
                put(&mut f, k, v);
            }
        }
        for r in &t.resources {
            f.insert(format!("resources/{}", r.id), shared_resource(r, device));
        }
        out.insert(format!("t/{}", t.id), f);
    }
    for x in &d.trash {
        if let Some(id) = x.get("id").and_then(Value::as_str) {
            out.insert(format!("x/{id}"), Fields::from([("item".into(), shared_trash(x, device))]));
        }
    }
    for (i, code) in d.assignees.iter().enumerate() {
        let f = out.entry(format!("p/{code}")).or_default();
        f.insert("pos".into(), i.into());
    }
    for (code, c) in &d.assignee_colors {
        put(out.entry(format!("p/{code}")).or_default(), "color", c.clone());
    }
    for (code, i) in &d.assignee_info {
        put(out.entry(format!("p/{code}")).or_default(), "info", json!(i));
    }
    for c in &chats.chats {
        let mut f = Fields::new();
        f.insert(ALIVE.into(), true.into());
        for (k, v) in object(c) {
            if !matches!(k.as_str(), "id" | "messages") {
                put(&mut f, k, v);
            }
        }
        for m in &c.messages {
            f.insert(format!("messages/{}", m.id), json!(m));
        }
        out.insert(format!("c/{}", c.id), f);
    }
    let mut g = Fields::new();
    for (k, v) in &d.snoozed_stale_hint {
        g.insert(format!("snoozedStaleHint/{k}"), (*v).into());
    }
    for (k, v) in &d.view_summaries {
        g.insert(format!("viewSummaries/{k}"), json!(v));
    }
    for k in &d.ignored_duplicates {
        g.insert(format!("ignoredDuplicates/{k}"), true.into());
    }
    put(&mut g, "assigneeAdoptionDismissed", d.assignee_adoption_dismissed.into());
    put(&mut g, "me", json!(d.me));
    for (k, v) in &d.extra {
        put(&mut g, format!("extra/{k}"), v.clone());
    }
    out.insert(GLOBAL.into(), g);
    out.retain(|_, f| !f.is_empty());
    out
}

/// "subtasks/<id>/text" fields as id → (name → value).
fn grouped<'a>(f: &'a Fields, prefix: &str) -> BTreeMap<&'a str, HashMap<&'a str, &'a Value>> {
    let mut out: BTreeMap<&str, HashMap<&str, &Value>> = BTreeMap::new();
    for (k, v) in f {
        if let Some((id, name)) = k.strip_prefix(prefix).and_then(|r| r.rsplit_once('/')) {
            out.entry(id).or_default().insert(name, v);
        }
    }
    out
}

fn members<'a>(f: &'a Fields, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a Value)> {
    f.iter().filter_map(move |(k, v)| k.strip_prefix(prefix).map(|id| (id, v)))
}

/// Contents of the files on this device, by resource id.
fn contents(d: &MindpalaceData) -> HashMap<String, Content> {
    let mut out = HashMap::new();
    let mut add = |list: &[Resource]| {
        for r in list {
            if !matches!(r.content, Content::Web(_) | Content::Elsewhere { .. } | Content::Stored { .. }) {
                out.insert(r.id.clone(), r.content.clone());
            }
        }
    };
    d.entries.iter().for_each(|e| add(&e.resources));
    d.topics.iter().for_each(|t| add(&t.resources));
    for x in &d.trash {
        for kind in ["entry", "topic"] {
            if let Some(list) = x.get(kind).and_then(|x| x.get("resources"))
                && let Ok(list) = serde_json::from_value::<Vec<Resource>>(list.clone())
            {
                add(&list);
            }
        }
    }
    out
}

fn local_resource(v: &Value, here: &HashMap<String, Content>) -> Option<Resource> {
    let mut r: Resource = serde_json::from_value(v.clone()).ok()?;
    if let Some(c) = here.get(&r.id) {
        r.content = c.clone();
    }
    Some(r)
}

fn plain(f: &Fields, id: &str) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("id".into(), id.into());
    for (k, v) in f {
        if k != ALIVE && !k.contains('/') {
            o.insert(k.clone(), v.clone());
        }
    }
    o
}

/// Puts records into the order they have on this device; new ones follow at the end.
fn keep_order<T>(list: &mut [T], id: impl Fn(&T) -> &str, before: impl Iterator<Item = String>, tie: impl Fn(&T) -> i64) {
    let pos: HashMap<String, usize> = before.enumerate().map(|(i, id)| (id, i)).collect();
    list.sort_by_key(|x| (pos.get(id(x)).copied().unwrap_or(usize::MAX), tie(x)));
}

/// Puts the palace together again. What only this device knows (file contents, the order in the file) comes from
/// `local`. A record that cannot be read is left out here but stays in the table it came from.
pub fn unflatten(flat: &Flat, local: &MindpalaceData, local_chats: &ChatsFile) -> (MindpalaceData, ChatsFile) {
    let here = contents(local);
    let mut d = MindpalaceData { version: local.version, ..Default::default() };
    let mut chats = ChatsFile { version: local_chats.version, chats: vec![], extra: local_chats.extra.clone() };
    let mut people: Vec<(i64, String)> = vec![];
    for (rec, f) in flat {
        let (kind, id) = rec.split_once('/').unwrap_or((rec, ""));
        match kind {
            "e" => {
                let mut o = plain(f, id);
                let versions: Vec<Value> = members(f, "versions/").map(|(_, v)| v.clone()).collect();
                if !versions.is_empty() {
                    o.insert("versions".into(), versions.into());
                }
                let Ok(mut e) = serde_json::from_value::<Entry>(Value::Object(o)) else { continue };
                let mut subs: Vec<(i64, Value)> = grouped(f, "subtasks/")
                    .into_iter()
                    .filter(|(_, s)| s.contains_key("text") && s.contains_key("pos"))
                    .map(|(id, s)| (s["pos"].as_i64().unwrap_or(0), json!({ "id": id, "text": s["text"], "done": s.get("done").and_then(|v| v.as_bool()).unwrap_or(false) })))
                    .collect();
                subs.sort_by_key(|s| s.0);
                e.subtasks = subs.into_iter().filter_map(|(_, s)| serde_json::from_value(s).ok()).collect();
                let mut who: Vec<(i64, &str)> = members(f, "who/").map(|(c, p)| (p.as_i64().unwrap_or(0), c)).collect();
                who.sort();
                e.set_who(who.into_iter().map(|(_, c)| c.to_string()));
                e.links = members(f, "links/").map(|(l, _)| l.to_string()).collect();
                e.resources = members(f, "resources/").filter_map(|(_, v)| local_resource(v, &here)).collect();
                d.entries.push(e);
            }
            "t" => {
                let Ok(mut t) = serde_json::from_value::<Topic>(Value::Object(plain(f, id))) else { continue };
                t.resources = members(f, "resources/").filter_map(|(_, v)| local_resource(v, &here)).collect();
                d.topics.push(t);
            }
            "x" => {
                let Some(mut x) = f.get("item").cloned() else { continue };
                for kind in ["entry", "topic"] {
                    if let Some(list) = x.get_mut(kind).and_then(|x| x.get_mut("resources")).and_then(Value::as_array_mut) {
                        for r in list {
                            if let Some(full) = local_resource(r, &here) {
                                *r = json!(full);
                            }
                        }
                    }
                }
                d.trash.push(x);
            }
            "p" => {
                if let Some(p) = f.get("pos") {
                    people.push((p.as_i64().unwrap_or(0), id.to_string()));
                }
                if let Some(c) = f.get("color") {
                    d.assignee_colors.insert(id.into(), c.clone());
                }
                if let Some(i) = f.get("info").and_then(|i| serde_json::from_value(i.clone()).ok()) {
                    d.assignee_info.insert(id.into(), i);
                }
            }
            "c" => {
                let Ok(mut c) = serde_json::from_value::<ChatThread>(Value::Object(plain(f, id))) else { continue };
                c.messages = members(f, "messages/").filter_map(|(_, v)| serde_json::from_value(v.clone()).ok()).collect();
                // a question and its answer can carry the same time
                c.messages.sort_by_key(|m| (m.at, m.role != "user"));
                chats.chats.push(c);
            }
            GLOBAL => {
                d.snoozed_stale_hint = members(f, "snoozedStaleHint/").filter_map(|(k, v)| Some((k.to_string(), v.as_i64()?))).collect();
                d.view_summaries = members(f, "viewSummaries/").filter_map(|(k, v)| Some((k.to_string(), serde_json::from_value(v.clone()).ok()?))).collect();
                d.ignored_duplicates = members(f, "ignoredDuplicates/").map(|(k, _)| k.to_string()).collect();
                d.assignee_adoption_dismissed = f.get("assigneeAdoptionDismissed").and_then(Value::as_bool).unwrap_or(false);
                d.me = f.get("me").and_then(Value::as_str).map(str::to_string);
                d.extra = members(f, "extra/").map(|(k, v)| (k.to_string(), v.clone())).collect();
            }
            _ => {}
        }
    }
    people.sort();
    d.assignees = people.into_iter().map(|(_, c)| c).collect();
    keep_order(&mut d.entries, |e| &e.id, local.entries.iter().map(|e| e.id.clone()), |e| e.created_at);
    keep_order(&mut d.topics, |t| &t.id, local.topics.iter().map(|t| t.id.clone()), |t| t.created_at);
    let trash_id = |x: &Value| x.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let pos: HashMap<String, usize> = local.trash.iter().enumerate().map(|(i, x)| (trash_id(x), i)).collect();
    d.trash.sort_by_key(|x| (pos.get(&trash_id(x)).copied().unwrap_or(usize::MAX), x.get("deletedAt").and_then(Value::as_i64).unwrap_or(0)));
    chats.chats.sort_by_key(|c| std::cmp::Reverse(c.updated_at));
    (d, chats)
}

/// One step of the user as the fields it changed, with their values before and after. Taking it back touches only
/// these fields, so changes that arrived from another device in between survive.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step(Vec<(String, String, Value, Value)>);

impl Step {
    pub fn between(before: &Flat, after: &Flat) -> Self {
        let none = Fields::new();
        let mut out = vec![];
        let recs: std::collections::BTreeSet<&String> = before.keys().chain(after.keys()).collect();
        for rec in recs {
            let (b, a) = (before.get(rec).unwrap_or(&none), after.get(rec).unwrap_or(&none));
            let fields: std::collections::BTreeSet<&String> = b.keys().chain(a.keys()).collect();
            for f in fields {
                let (old, new) = (b.get(f).cloned().unwrap_or(Value::Null), a.get(f).cloned().unwrap_or(Value::Null));
                if old != new {
                    out.push((rec.clone(), f.clone(), old, new));
                }
            }
        }
        Self(out)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Adds a later step to this one, so that both are taken back together (typing, letter by letter).
    pub fn extend(&mut self, later: Step) {
        for (rec, field, old, new) in later.0 {
            match self.0.iter_mut().find(|c| c.0 == rec && c.1 == field) {
                Some(c) => c.3 = new,
                None => self.0.push((rec, field, old, new)),
            }
        }
        self.0.retain(|c| c.2 != c.3);
    }

    /// Puts the old values back wherever the step's own value still stands. "updatedAt" does not count as a change of
    /// its own. Returns false when nothing was left to take back.
    pub fn revert(&self, flat: &mut Flat) -> bool {
        let mut any = false;
        for (rec, field, old, new) in &self.0 {
            let current = flat.get(rec).and_then(|f| f.get(field)).unwrap_or(&Value::Null);
            if current != new && field != "updatedAt" {
                continue;
            }
            any |= field != "updatedAt";
            if old.is_null() {
                if let Some(f) = flat.get_mut(rec) {
                    f.remove(field);
                }
            } else {
                flat.entry(rec.clone()).or_default().insert(field.clone(), old.clone());
            }
        }
        // a record the step had created is gone with its mark, whatever else is left of it
        for (rec, field, old, _) in &self.0 {
            if field == ALIVE && old.is_null() {
                flat.remove(rec);
            }
        }
        flat.retain(|_, f| !f.is_empty());
        any
    }
}
