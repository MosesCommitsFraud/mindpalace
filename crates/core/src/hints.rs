//! Hints above the entry list (MainView.tsx Hints) and the operations behind their buttons: stale thoughts,
//! long thoughts to structure, assignees to adopt from folder names, likely duplicates with merge
//! (ports of derive.ts isStale, ai.ts isLongThought, actions.ts adoptableAssignees / applyMerge /
//! ignoreDuplicates, search.ts findDuplicatePairs and merge.ts mergePatch). Pure functions on the data.

use crate::markdown::TopicIndex;
use crate::model::{Entry, EntryKind, MindpalaceData, Subtask, uid};
use crate::search::{fold, tokenize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

const DAY_MS: i64 = 86_400_000;

/// "Gedanken seit über N Tagen unverändert": the choices of the hint's select (store default 60).
pub const STALE_DAY_CHOICES: [u32; 4] = [30, 60, 90, 180];

/// derive.ts isStale: an unpinned, active thought not edited for more than `days`.
pub fn is_stale(e: &Entry, days: u32, now: i64) -> bool {
    e.kind == EntryKind::Gedanke && !e.pinned && !e.archived && now - e.updated_at > days as i64 * DAY_MS
}

/// ai.ts isLongThought: prose (no bullets) over ~280 characters.
pub fn is_long_thought(e: &Entry) -> bool {
    e.kind == EntryKind::Gedanke && e.bullets.is_empty() && e.body.chars().count() > 280
}

/// actions.ts snoozeStaleHint: the stale hint of a view (topic id or view key) stays away for `days`.
pub fn snooze_stale_hint(d: &mut MindpalaceData, key: &str, days: i64, now: i64) {
    d.snoozed_stale_hint.insert(key.to_string(), now + days * DAY_MS);
}

pub fn stale_snoozed(d: &MindpalaceData, key: &str, now: i64) -> bool {
    d.snoozed_stale_hint.get(key).is_some_and(|&until| until > now)
}

/// actions.ts folderOnlyArchived: an active folder whose entries are all archived (and that has some).
pub fn folder_only_archived(d: &MindpalaceData, id: &str) -> bool {
    let idx = TopicIndex::new(&d.topics);
    if idx.is_archived(Some(id)) {
        return false;
    }
    let ids = d.subtree_ids(id);
    let mut inside = d.entries.iter().filter(|e| e.topic_id.as_ref().is_some_and(|t| ids.contains(t))).peekable();
    inside.peek().is_some() && inside.all(|e| e.archived)
}

/// actions.ts adoptableAssignees: tasks without assignee in a folder with a default assignee or named like a code.
pub fn adoptable_assignees(d: &MindpalaceData) -> Vec<(String, String)> {
    if d.assignee_adoption_dismissed {
        return vec![];
    }
    // this runs on every frame: one index for all, and each topic is looked up once
    let idx = TopicIndex::new(&d.topics);
    let mut by_topic: HashMap<Option<&str>, Option<String>> = HashMap::new();
    d.entries
        .iter()
        .filter(|e| e.is_task() && e.assignee.is_none() && !e.archived)
        .filter_map(|e| {
            let topic = e.topic_id.as_deref();
            by_topic.entry(topic).or_insert_with(|| crate::capture::inherited_assignee_in(&idx, d, topic)).clone().map(|c| (e.id.clone(), c))
        })
        .collect()
}

/// actions.ts adoptAssignees: sets them all and hides the hint for good. Returns how many were set.
pub fn adopt_assignees(d: &mut MindpalaceData) -> usize {
    let list = adoptable_assignees(d);
    for (id, code) in &list {
        if let Some(e) = d.entries.iter_mut().find(|e| &e.id == id) {
            e.set_who([code.clone()]);
        }
    }
    d.assignee_adoption_dismissed = true;
    list.len()
}

/* ---------------- duplicates ---------------- */

/// search.ts pairKey: order-independent key of two entry ids.
pub fn pair_key(a: &str, b: &str) -> String {
    if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") }
}

/// actions.ts ignoreDuplicates: remembered in the data file.
pub fn ignore_duplicates(d: &mut MindpalaceData, keys: &[String]) {
    for k in keys {
        if !d.ignored_duplicates.contains(k) {
            d.ignored_duplicates.push(k.clone());
        }
    }
}

struct Features {
    grams: HashSet<String>,
    tokens: HashMap<String, f64>,
    title_tokens: HashSet<String>,
}

fn trigrams(text: &str) -> HashSet<String> {
    let f = fold(text);
    let cleaned: String = f.chars().map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() { c } else { ' ' }).collect();
    let s = format!(" {} ", cleaned.split_whitespace().collect::<Vec<_>>().join(" "));
    let b = s.as_bytes();
    (0..b.len().saturating_sub(2)).map(|i| s[i..i + 3].to_string()).collect()
}

fn dice(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.;
    }
    let inter = a.iter().filter(|x| b.contains(*x)).count();
    2. * inter as f64 / (a.len() + b.len()) as f64
}

fn features(e: &Entry) -> Features {
    let title = tokenize(&e.title);
    let rest = std::iter::once(e.body.as_str()).chain(e.bullets.iter().map(String::as_str)).chain(e.subtasks.iter().map(|s| s.text.as_str())).flat_map(tokenize);
    let mut tokens: HashMap<String, f64> = HashMap::new();
    for t in title.iter().cloned().chain(title.iter().cloned()).chain(rest) {
        *tokens.entry(t).or_default() += 1.;
    }
    Features { grams: trigrams(&e.title), tokens, title_tokens: title.into_iter().collect() }
}

#[derive(Default)]
struct Corpus {
    df: HashMap<String, f64>,
    n: f64,
}

impl Corpus {
    fn add(&mut self, f: &Features) {
        self.n += 1.;
        for t in f.tokens.keys() {
            *self.df.entry(t.clone()).or_default() += 1.;
        }
    }
    fn idf(&self, t: &str) -> f64 {
        (1. + (self.n + 1.) / (self.df.get(t).copied().unwrap_or(0.) + 0.5)).ln()
    }
    fn cosine(&self, a: &HashMap<String, f64>, b: &HashMap<String, f64>) -> f64 {
        let (mut dot, mut na, mut nb) = (0., 0., 0.);
        for (t, c) in a {
            let w = c * self.idf(t);
            na += w * w;
            if let Some(cb) = b.get(t) {
                dot += w * cb * self.idf(t);
            }
        }
        for (t, c) in b {
            let w = c * self.idf(t);
            nb += w * w;
        }
        if na > 0. && nb > 0. { dot / (na * nb).sqrt() } else { 0. }
    }
    /// IDF-weighted share of a's title words that also occur in b.
    fn coverage(&self, a: &Features, b: &Features) -> f64 {
        let (mut all, mut hit) = (0., 0.);
        for t in &a.title_tokens {
            let w = self.idf(t);
            all += w;
            if b.tokens.contains_key(t) {
                hit += w;
            }
        }
        if all > 0. { hit / all } else { 0. }
    }
}

fn pair_score(c: &Corpus, a: &Features, b: &Features) -> f64 {
    // titles must share at least one content word
    if !a.title_tokens.iter().any(|t| b.title_tokens.contains(t)) {
        return 0.;
    }
    let cov = c.coverage(a, b).min(c.coverage(b, a));
    0.35 * dice(&a.grams, &b.grams) + 0.3 * c.cosine(&a.tokens, &b.tokens) + 0.35 * cov
}

/// Stricter threshold for the list hint (pairs among existing entries).
pub const DUPLICATE_PAIR_THRESHOLD: f64 = 0.55;
const MAX_PAIR_ENTRIES: usize = 600;

#[derive(Debug, Clone)]
pub struct DuplicatePair {
    pub a: String,
    pub b: String,
    pub score: f64,
}

impl DuplicatePair {
    pub fn key(&self) -> String {
        pair_key(&self.a, &self.b)
    }
}

/// search.ts findDuplicatePairs: likely duplicate pairs within a list (the current view), ignored and linked pairs
/// excluded, best first, at most `limit`.
pub fn find_duplicate_pairs(entries: &[&Entry], d: &MindpalaceData, limit: usize) -> Vec<DuplicatePair> {
    compare_pairs(&pair_entries(entries), d, limit)
}

/// `find_duplicate_pairs` for a view that asks on every frame: compares the entries again only when something the
/// result depends on has changed.
#[derive(Default)]
pub struct DuplicateCache(Option<(u64, Vec<DuplicatePair>)>);

impl DuplicateCache {
    pub fn pairs(&mut self, entries: &[&Entry], d: &MindpalaceData, limit: usize) -> Vec<DuplicatePair> {
        let list = pair_entries(entries);
        let mut h = DefaultHasher::new();
        limit.hash(&mut h);
        d.ignored_duplicates.hash(&mut h);
        for t in &d.topics {
            (&t.id, &t.parent_id).hash(&mut h);
        }
        for e in &list {
            (&e.id, &e.title, &e.body, &e.bullets, &e.topic_id, &e.links, e.subtasks.len()).hash(&mut h);
            e.subtasks.iter().for_each(|s| s.text.hash(&mut h));
        }
        let key = h.finish();
        match &self.0 {
            Some((k, pairs)) if *k == key => pairs.clone(),
            _ => {
                let pairs = compare_pairs(&list, d, limit);
                self.0 = Some((key, pairs.clone()));
                pairs
            }
        }
    }
}

/// The entries that are compared with each other: open ones, the most recently changed first.
fn pair_entries<'a>(entries: &[&'a Entry]) -> Vec<&'a Entry> {
    let mut list: Vec<&Entry> = entries.iter().copied().filter(|e| !e.archived && !(e.is_task() && e.done)).collect();
    list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    list.truncate(MAX_PAIR_ENTRIES);
    list
}

fn compare_pairs(list: &[&Entry], d: &MindpalaceData, limit: usize) -> Vec<DuplicatePair> {
    let ignored: HashSet<&str> = d.ignored_duplicates.iter().map(String::as_str).collect();
    let idx = TopicIndex::new(&d.topics);
    let root = |id: Option<&str>| idx.path(id).first().map(|t| t.id.clone());
    let mut corpus = Corpus::default();
    let fs: Vec<Features> = list.iter().map(|e| features(e)).collect();
    for f in &fs {
        corpus.add(f);
    }
    let roots: Vec<Option<String>> = list.iter().map(|e| root(e.topic_id.as_deref())).collect();
    let mut out = vec![];
    for i in 0..list.len() {
        for j in i + 1..list.len() {
            let (a, b) = (list[i], list[j]);
            if ignored.contains(pair_key(&a.id, &b.id).as_str()) || a.links.contains(&b.id) {
                continue;
            }
            let same_tree = a.topic_id.is_some() && roots[i] == roots[j];
            let score = pair_score(&corpus, &fs[i], &fs[j]) + if same_tree { 0.03 } else { 0. };
            if score >= DUPLICATE_PAIR_THRESHOLD {
                out.push(DuplicatePair { a: a.id.clone(), b: b.id.clone(), score });
            }
        }
    }
    out.sort_by(|x, y| y.score.partial_cmp(&x.score).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(limit);
    out
}

/* ---------------- merge ---------------- */

/// What the AI returns for a merge (MERGE_SCHEMA).
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct MergeAiResult {
    pub title: String,
    pub body: String,
    pub bullets: Vec<String>,
    pub subtasks: Vec<String>,
}

fn merge_key(s: &str) -> String {
    let f = fold(s);
    f.chars().map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn unique_texts<'a>(list: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = vec![];
    for t in list.into_iter().map(str::trim).filter(|t| !t.is_empty()) {
        if seen.insert(merge_key(t)) {
            out.push(t.to_string());
        }
    }
    out
}

fn sim(a: &str, b: &str) -> f64 {
    let g = |s: &str| {
        let t = format!(" {} ", merge_key(s));
        (0..t.len().saturating_sub(2)).map(|i| t[i..i + 3].to_string()).collect::<HashSet<_>>()
    };
    let (x, y) = (g(a), g(b));
    let i = x.iter().filter(|v| y.contains(*v)).count();
    if x.len() + y.len() > 0 { 2. * i as f64 / (x.len() + y.len()) as f64 } else { 0. }
}

/// merge.ts mergePatch: `target` after merging `source` into it (AI text when given, else a deterministic union).
/// Subtasks keep id and done state when their text matches; done work is never lost. The newer due date and the
/// higher priority win; links are united.
pub fn merge_patch(target: &Entry, source: &Entry, ai: Option<&MergeAiResult>, now: i64) -> Entry {
    let (newer, older) = if source.created_at >= target.created_at { (source, target) } else { (target, source) };
    let mut out = target.clone();
    out.body = match ai.map(|a| a.body.trim()).filter(|b| !b.is_empty()) {
        Some(b) => b.to_string(),
        None => unique_texts([target.body.as_str(), source.body.as_str()]).join("\n\n"),
    };
    let task = target.is_task();
    out.bullets = if task {
        vec![]
    } else if let Some(ai) = ai {
        unique_texts(ai.bullets.iter().map(String::as_str))
    } else {
        unique_texts(target.bullets.iter().chain(&source.bullets).map(String::as_str))
    };
    out.subtasks = vec![];
    if task {
        let existing: Vec<Subtask> = target.subtasks.iter().cloned().chain(source.subtasks.iter().map(|s| Subtask { id: uid(), text: s.text.clone(), done: s.done })).collect();
        let wanted = match ai {
            Some(ai) => unique_texts(ai.subtasks.iter().map(String::as_str)),
            None => unique_texts(existing.iter().map(|s| s.text.as_str())),
        };
        let mut used: BTreeSet<usize> = BTreeSet::new();
        for text in wanted {
            let mut best: Option<(usize, f64)> = None;
            for (i, s) in existing.iter().enumerate() {
                if used.contains(&i) {
                    continue;
                }
                let sc = if merge_key(&s.text) == merge_key(&text) { 1. } else { sim(&s.text, &text) };
                if best.is_none_or(|(_, b)| sc > b) {
                    best = Some((i, sc));
                }
            }
            match best {
                Some((i, sc)) if sc >= 0.6 => {
                    used.insert(i);
                    out.subtasks.push(Subtask { text, ..existing[i].clone() });
                }
                _ => out.subtasks.push(Subtask { id: uid(), text, done: false }),
            }
        }
        for (i, s) in existing.iter().enumerate() {
            if s.done && !used.contains(&i) && !out.subtasks.iter().any(|x| merge_key(&x.text) == merge_key(&s.text)) {
                out.subtasks.push(s.clone());
            }
        }
    }
    let mut links: Vec<String> = vec![];
    for l in target.links.iter().chain(&source.links) {
        if l != &target.id && l != &source.id && !links.contains(l) {
            links.push(l.clone());
        }
    }
    out.links = links;
    if let Some(t) = ai.map(|a| a.title.trim()).filter(|t| !t.is_empty()) {
        out.title = t.to_string();
    }
    out.due = if task { newer.due.clone().or_else(|| older.due.clone()) } else { None };
    let prio = |e: &Entry| if e.priority > 0 { e.priority } else if e.urgent { 4 } else { 0 };
    out.priority = if task { prio(target).max(prio(source)) } else { 0 };
    out.urgent = out.priority == 4;
    let who: Vec<String> = if task { target.who().iter().chain(source.who()).cloned().collect() } else { vec![] };
    out.set_who(who);
    out.original = unique_texts([target.original.as_str(), source.original.as_str()]).join("\n---\n");
    out.updated_at = now;
    out
}

/// actions.ts applyMerge: writes the merged entry, trashes the source and moves links pointing at it to the target.
pub fn apply_merge(d: &mut MindpalaceData, merged: Entry, source_id: &str, now: i64) {
    let target_id = merged.id.clone();
    for a in merged.who() {
        if !d.assignees.contains(a) {
            d.assignees.push(a.clone());
        }
    }
    let Some(ti) = d.entries.iter().position(|e| e.id == target_id) else { return };
    d.entries[ti] = merged;
    if let Some(i) = d.entries.iter().position(|e| e.id == source_id) {
        let removed = d.entries.remove(i);
        d.trash.push(serde_json::json!({ "id": uid(), "deletedAt": now, "type": "entry", "entry": removed }));
    }
    let mut back: Vec<String> = vec![];
    for e in d.entries.iter_mut() {
        if !e.links.iter().any(|l| l == source_id) {
            continue;
        }
        e.links.retain(|l| l != source_id);
        if e.id != target_id && !e.links.contains(&target_id) {
            e.links.push(target_id.clone());
            back.push(e.id.clone());
        }
    }
    if let Some(x) = d.entries.iter_mut().find(|e| e.id == target_id) {
        for b in back {
            if !x.links.contains(&b) {
                x.links.push(b);
            }
        }
        x.links.retain(|l| l != source_id && l != &target_id);
    }
    d.ignored_duplicates.retain(|k| !k.split('|').any(|p| p == source_id));
}

/// The older entry of a pair stays (keeps its id, links, history); the newer one is merged in. (target, source)
pub fn merge_order<'a>(a: &'a Entry, b: &'a Entry) -> (&'a Entry, &'a Entry) {
    if a.created_at <= b.created_at { (a, b) } else { (b, a) }
}

/* ---------------- AI results ---------------- */

/// EntryRow.tsx suggestSteps: the new steps of a STEPS_SCHEMA answer (trimmed, without ones that already exist).
pub fn new_steps(result: &serde_json::Value, e: &Entry) -> Vec<String> {
    let existing: HashSet<String> = e.subtasks.iter().map(|s| s.text.to_lowercase()).collect();
    let mut out: Vec<String> = vec![];
    for s in result.get("steps").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()) {
        let s = s.trim();
        if !s.is_empty() && !existing.contains(&s.to_lowercase()) && !out.iter().any(|o| o.to_lowercase() == s.to_lowercase()) {
            out.push(s.to_string());
        }
    }
    out
}

/// A STRUCTURE_SCHEMA answer: (title, core, bullets).
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct Structured {
    pub title: String,
    pub core: String,
    pub bullets: Vec<String>,
}

/// EntryRow.tsx structure: title (when given), core sentence as body, bullets.
pub fn apply_structure(e: &mut Entry, r: &Structured, now: i64) {
    if !r.title.trim().is_empty() {
        e.title = r.title.trim().to_string();
    }
    e.body = r.core.trim().to_string();
    e.bullets = r.bullets.iter().map(|b| b.trim().to_string()).filter(|b| !b.is_empty()).collect();
    e.updated_at = now;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Topic;

    fn e(id: &str, kind: EntryKind, title: &str) -> Entry {
        Entry { id: id.into(), kind, title: title.into(), created_at: 1, updated_at: 1, ..Default::default() }
    }

    #[test]
    fn stale_and_long() {
        let now = 100 * DAY_MS;
        let mut t = e("1", EntryKind::Gedanke, "x");
        t.updated_at = now - 61 * DAY_MS;
        assert!(is_stale(&t, 60, now));
        assert!(!is_stale(&t, 90, now));
        t.pinned = true;
        assert!(!is_stale(&t, 60, now));
        let task = Entry { updated_at: 0, ..e("2", EntryKind::Aufgabe, "y") };
        assert!(!is_stale(&task, 60, now));
        let mut long = e("3", EntryKind::Gedanke, "z");
        long.body = "a".repeat(281);
        assert!(is_long_thought(&long));
        long.bullets = vec!["b".into()];
        assert!(!is_long_thought(&long));
    }

    #[test]
    fn snooze_hides_until_time() {
        let mut d = MindpalaceData::default();
        snooze_stale_hint(&mut d, "all", 14, 0);
        assert!(stale_snoozed(&d, "all", 13 * DAY_MS));
        assert!(!stale_snoozed(&d, "all", 15 * DAY_MS));
    }

    #[test]
    fn adoption_from_folder_names() {
        let mut d = MindpalaceData { assignees: vec!["TB".into()], ..Default::default() };
        d.topics.push(Topic { id: "t".into(), name: "tb".into(), ..Default::default() });
        d.topics.push(Topic { id: "u".into(), name: "Sub".into(), parent_id: Some("t".into()), ..Default::default() });
        d.entries.push(Entry { topic_id: Some("u".into()), ..e("1", EntryKind::Aufgabe, "A") });
        d.entries.push(Entry { topic_id: Some("u".into()), ..e("2", EntryKind::Gedanke, "B") });
        d.entries.push(Entry { topic_id: Some("u".into()), assignee: Some("EM".into()), ..e("3", EntryKind::Aufgabe, "C") });
        assert_eq!(adoptable_assignees(&d), vec![("1".to_string(), "TB".to_string())]);
        assert_eq!(adopt_assignees(&mut d), 1);
        assert_eq!(d.entries[0].assignee.as_deref(), Some("TB"));
        assert!(d.assignee_adoption_dismissed && adoptable_assignees(&d).is_empty());
    }

    #[test]
    fn folder_only_archived_needs_entries() {
        let mut d = MindpalaceData::default();
        d.topics.push(Topic { id: "t".into(), name: "T".into(), ..Default::default() });
        assert!(!folder_only_archived(&d, "t"));
        d.entries.push(Entry { topic_id: Some("t".into()), archived: true, ..e("1", EntryKind::Gedanke, "A") });
        assert!(folder_only_archived(&d, "t"));
        d.entries.push(Entry { topic_id: Some("t".into()), ..e("2", EntryKind::Gedanke, "B") });
        assert!(!folder_only_archived(&d, "t"));
    }

    #[test]
    fn duplicates_found_ignored_and_linked() {
        let mut d = MindpalaceData::default();
        d.entries.push(Entry { body: "Das Angebot muss bis Freitag raus.".into(), ..e("a", EntryKind::Aufgabe, "Angebot an Müller schicken") });
        d.entries.push(Entry { body: "Angebot für Müller fertig machen und schicken".into(), ..e("b", EntryKind::Aufgabe, "Angebot an Müller senden") });
        d.entries.push(e("c", EntryKind::Gedanke, "Urlaubsplanung Sommer"));
        d.entries.push(e("x", EntryKind::Aufgabe, "Angebot an Schulz schicken"));
        let list: Vec<&Entry> = d.entries.iter().collect();
        let pairs = find_duplicate_pairs(&list, &d, 10);
        let mut cache = DuplicateCache::default();
        for _ in 0..2 {
            assert_eq!(cache.pairs(&list, &d, 10).iter().map(DuplicatePair::key).collect::<Vec<_>>(), pairs.iter().map(DuplicatePair::key).collect::<Vec<_>>());
        }
        assert!(pairs.iter().any(|p| p.key() == pair_key("a", "b")), "{pairs:?}");
        assert!(!pairs.iter().any(|p| p.a == "c" || p.b == "c"));
        ignore_duplicates(&mut d, &[pair_key("b", "a")]);
        let list: Vec<&Entry> = d.entries.iter().collect();
        assert!(!find_duplicate_pairs(&list, &d, 10).iter().any(|p| p.key() == pair_key("a", "b")));
        d.ignored_duplicates.clear();
        crate::ops::link_entries(&mut d, "a", "b");
        let list: Vec<&Entry> = d.entries.iter().collect();
        assert!(!find_duplicate_pairs(&list, &d, 10).iter().any(|p| p.key() == pair_key("a", "b")));
    }

    #[test]
    fn merge_keeps_done_work_and_moves_links() {
        let mut d = MindpalaceData::default();
        let mut t = e("t", EntryKind::Aufgabe, "Angebot schicken");
        t.subtasks = vec![Subtask { id: "s1".into(), text: "Preise prüfen".into(), done: true }];
        t.priority = 2;
        t.links = vec!["o".into()];
        let mut s = e("s", EntryKind::Aufgabe, "Angebot senden");
        s.created_at = 5;
        s.due = Some("2026-12-24".into());
        s.priority = 4;
        s.subtasks = vec![Subtask { id: "s2".into(), text: "Preise prüfen".into(), done: false }, Subtask { id: "s3".into(), text: "PDF erstellen".into(), done: false }];
        let o = Entry { links: vec!["s".into(), "t".into()], ..e("o", EntryKind::Gedanke, "Other") };
        let q = Entry { links: vec!["s".into()], ..e("q", EntryKind::Gedanke, "Q") };
        d.entries = vec![t.clone(), s.clone(), o, q];
        d.ignored_duplicates = vec![pair_key("s", "o"), pair_key("t", "o")];
        let merged = merge_patch(&t, &s, None, 9);
        assert_eq!(merged.subtasks.len(), 2);
        assert!(merged.subtasks.iter().any(|x| x.id == "s1" && x.done));
        assert_eq!(merged.due.as_deref(), Some("2026-12-24"));
        assert_eq!(merged.priority, 4);
        assert!(merged.urgent);
        apply_merge(&mut d, merged, "s", 9);
        assert!(d.entries.iter().all(|e| e.id != "s"));
        assert_eq!(d.trash.len(), 1);
        let q = d.entries.iter().find(|e| e.id == "q").unwrap();
        assert_eq!(q.links, vec!["t"]);
        let t = d.entries.iter().find(|e| e.id == "t").unwrap();
        assert!(t.links.contains(&"o".to_string()) && t.links.contains(&"q".to_string()));
        assert_eq!(d.ignored_duplicates, vec![pair_key("t", "o")]);
    }

    #[test]
    fn merge_with_ai_text() {
        let t = Entry { bullets: vec!["Stand: alt".into()], ..e("t", EntryKind::Gedanke, "A") };
        let s = e("s", EntryKind::Gedanke, "B");
        let ai = MergeAiResult { title: "Neu".into(), body: "Kern".into(), bullets: vec!["X: 1".into(), "x: 1".into()], subtasks: vec![] };
        let m = merge_patch(&t, &s, Some(&ai), 0);
        assert_eq!((m.title.as_str(), m.body.as_str()), ("Neu", "Kern"));
        assert_eq!(m.bullets, vec!["X: 1"]);
    }

    #[test]
    fn steps_and_structure_results() {
        let mut t = e("t", EntryKind::Aufgabe, "A");
        t.subtasks = vec![Subtask { id: "1".into(), text: "PDF erstellen".into(), done: false }];
        let v = serde_json::json!({ "steps": ["  pdf erstellen", "Mail schreiben", "", "mail schreiben"] });
        assert_eq!(new_steps(&v, &t), vec!["Mail schreiben"]);
        let mut g = e("g", EntryKind::Gedanke, "Alt");
        let r: Structured = serde_json::from_value(serde_json::json!({ "title": "", "core": "Kern.", "bullets": ["Stand: x", " "] })).unwrap();
        apply_structure(&mut g, &r, 7);
        assert_eq!((g.title.as_str(), g.body.as_str(), g.bullets.len(), g.updated_at), ("Alt", "Kern.", 1, 7));
    }
}
