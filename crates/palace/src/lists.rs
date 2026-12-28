//! The lists of the phone: filters, groups, order and the figures of a topic.

use crate::markdown::TopicIndex;
use crate::model::{Entry, MindpalaceData};
use crate::search::fold;
use crate::time::days_until;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Filter {
    Open,
    Urgent,
    Soon,
    Overdue,
    Thoughts,
    Done,
}

pub const FILTERS: [Filter; 6] = [Filter::Open, Filter::Urgent, Filter::Soon, Filter::Overdue, Filter::Thoughts, Filter::Done];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    /// Just captured and not sorted yet.
    Fresh,
    Pinned,
    Overdue,
    /// Today and tomorrow.
    Soon,
    Later,
    Undated,
    Thoughts,
    Done,
}

/// A note just captured stays in sight for this long.
const FRESH_MS: i64 = 10 * 60 * 1000;

pub fn matches(e: &Entry, f: Filter) -> bool {
    let open = e.is_task() && !e.done;
    let days = e.due.as_deref().and_then(days_until);
    match f {
        Filter::Open => !e.done,
        Filter::Urgent => open && (e.priority == 4 || e.urgent),
        Filter::Soon => open && days.is_some_and(|d| (0..=7).contains(&d)),
        Filter::Overdue => open && days.is_some_and(|d| d < 0),
        Filter::Thoughts => !e.is_task(),
        Filter::Done => e.done,
    }
}

/// Entries that are neither archived themselves nor in an archived topic.
pub fn live(d: &MindpalaceData) -> Vec<&Entry> {
    let idx = TopicIndex::new(&d.topics);
    d.entries.iter().filter(|e| !e.archived && !idx.is_archived(e.topic_id.as_deref())).collect()
}

pub fn sort(list: &mut [&Entry]) {
    list.sort_by(|a, b| {
        let due = |e: &Entry| e.due.clone().filter(|d| !d.is_empty()).unwrap_or_else(|| "9999".into());
        let level = |e: &Entry| if e.urgent { 4 } else { e.priority };
        a.done
            .cmp(&b.done)
            .then_with(|| if a.done { b.done_at.cmp(&a.done_at) } else { std::cmp::Ordering::Equal })
            .then(b.is_task().cmp(&a.is_task()))
            .then(level(b).cmp(&level(a)))
            .then_with(|| due(a).cmp(&due(b)))
            .then(b.created_at.cmp(&a.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// `busy`: entries the AI still works on or whose proposal waits for an answer.
pub fn group_of(e: &Entry, busy: bool, now: i64) -> Group {
    if e.done {
        return Group::Done;
    }
    if busy || (e.topic_id.is_none() && now - e.created_at < FRESH_MS) {
        return Group::Fresh;
    }
    if e.pinned {
        return Group::Pinned;
    }
    if !e.is_task() {
        return Group::Thoughts;
    }
    match e.due.as_deref().and_then(days_until) {
        None => Group::Undated,
        Some(d) if d < 0 => Group::Overdue,
        Some(d) if d < 2 => Group::Soon,
        Some(_) => Group::Later,
    }
}

pub fn grouped(mut list: Vec<&Entry>, busy: &HashSet<&str>, now: i64) -> Vec<(Group, Vec<String>)> {
    sort(&mut list);
    let mut map: std::collections::BTreeMap<Group, Vec<String>> = Default::default();
    for e in list {
        map.entry(group_of(e, busy.contains(e.id.as_str()), now)).or_default().push(e.id.clone());
    }
    map.into_iter().collect()
}

/// Every word has to occur somewhere in the entry, its topic path, people or subtasks.
pub fn find<'a>(d: &'a MindpalaceData, query: &str, archive: bool) -> Vec<&'a Entry> {
    let q = fold(query);
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() {
        return vec![];
    }
    let idx = TopicIndex::new(&d.topics);
    let mut hits: Vec<&Entry> = d
        .entries
        .iter()
        .filter(|e| archive || (!e.archived && !idx.is_archived(e.topic_id.as_deref())))
        .filter(|e| {
            let mut text = format!("{} {} {} {}", e.title, e.body, e.bullets.join(" "), idx.path_label(e.topic_id.as_deref()));
            for s in &e.subtasks {
                text.push(' ');
                text.push_str(&s.text);
            }
            for c in e.who() {
                text.push(' ');
                text.push_str(c);
                text.push(' ');
                text.push_str(d.assignee_info.get(c).map_or("", |i| &i.name));
            }
            for r in &e.resources {
                text.push(' ');
                text.push_str(&r.name);
            }
            let text = fold(&text);
            words.iter().all(|w| text.contains(w))
        })
        .collect();
    sort(&mut hits);
    // a hit in the title counts most
    hits.sort_by_key(|e| !words.iter().all(|w| fold(&e.title).contains(w)));
    hits
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TopicFigures {
    pub open: u32,
    pub overdue: u32,
    /// Due today or tomorrow.
    pub soon: u32,
    pub thoughts: u32,
    /// What comes up next, the most pressing first.
    pub next: Vec<String>,
}

/// The figures of every topic including its subtopics. The key None stands for entries without a topic.
pub fn figures(d: &MindpalaceData) -> HashMap<Option<String>, TopicFigures> {
    let parent: HashMap<&str, Option<&str>> = d.topics.iter().map(|t| (t.id.as_str(), t.parent_id.as_deref())).collect();
    let mut list = live(d);
    list.retain(|e| !e.done);
    // most pressing: overdue, then by date, then by priority
    list.sort_by_key(|e| {
        let days = e.due.as_deref().and_then(days_until).unwrap_or(i64::MAX);
        (!e.is_task(), days, std::cmp::Reverse(if e.urgent { 4 } else { e.priority }), std::cmp::Reverse(e.created_at))
    });
    let mut out: HashMap<Option<String>, TopicFigures> = HashMap::new();
    for e in list {
        let mut up: Vec<Option<&str>> = vec![];
        let mut cur = e.topic_id.as_deref().filter(|t| parent.contains_key(t));
        if cur.is_none() {
            up.push(None);
        }
        while let Some(t) = cur.filter(|t| !up.contains(&Some(t))) {
            up.push(Some(t));
            cur = parent.get(t).copied().flatten();
        }
        for key in up {
            let f = out.entry(key.map(String::from)).or_default();
            if !e.is_task() {
                f.thoughts += 1;
                continue;
            }
            f.open += 1;
            match e.due.as_deref().and_then(days_until) {
                Some(n) if n < 0 => f.overdue += 1,
                Some(0..=1) => f.soon += 1,
                _ => {}
            }
            if f.next.len() < 3 {
                f.next.push(e.id.clone());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: i64) -> String {
        (chrono::Local::now().date_naive() + chrono::Duration::days(n)).to_string()
    }

    fn data() -> MindpalaceData {
        let e = |id: &str, topic: &str, due: i64, prio: u8| format!(r#"{{"id":"{id}","kind":"aufgabe","title":"Titel {id}","topicId":"{topic}","due":"{}","priority":{prio}}}"#, day(due));
        MindpalaceData::from_json(&format!(
            r#"{{"topics":[{{"id":"a","name":"Büro"}},{{"id":"b","name":"Müller","parentId":"a"}},{{"id":"z","name":"Alt","archived":true}}],
            "entries":[{},{},{},{},{{"id":"g","title":"Gedanke","topicId":"a"}},{{"id":"u","kind":"aufgabe","title":"Ohne Thema","urgent":true}}]}}"#,
            e("spät", "b", -3, 0), e("bald", "a", 1, 2), e("später", "b", 5, 4), e("weg", "z", -9, 4)
        ))
        .unwrap()
    }

    #[test]
    fn filters_and_groups() {
        let d = data();
        let n = |f| live(&d).into_iter().filter(|e| matches(e, f)).count();
        assert_eq!(FILTERS.map(n), [5, 2, 2, 1, 1, 0]);
        let g = grouped(live(&d), &HashSet::from(["g"]), crate::time::now_ms());
        assert_eq!(g.iter().map(|(g, l)| (*g, l.len())).collect::<Vec<_>>(), [(Group::Fresh, 1), (Group::Overdue, 1), (Group::Soon, 1), (Group::Later, 1), (Group::Undated, 1)]);
    }

    #[test]
    fn figures_include_subtopics_but_not_the_archive() {
        let d = data();
        let f = figures(&d);
        let a = &f[&Some("a".to_string())];
        assert_eq!((a.open, a.overdue, a.soon, a.thoughts), (3, 1, 1, 1));
        assert_eq!(a.next, ["spät", "bald", "später"]);
        assert_eq!(f[&Some("b".to_string())].open, 2);
        assert_eq!(f[&None].next, ["u"]);
        assert!(!f.contains_key(&Some("z".to_string())));
    }

    #[test]
    fn search_ignores_spelling_and_looks_everywhere() {
        let d = data();
        assert_eq!(find(&d, "MUELLER titel", false).len(), 2);
        assert_eq!(find(&d, "alt", false).len(), 0);
        assert_eq!(find(&d, "alt", true).len(), 1);
        assert!(find(&d, "  ", true).is_empty());
    }

    #[test]
    fn topics_of_the_same_name_come_together() {
        let mut d = data();
        d.topics.push(crate::model::Topic { id: "a2".into(), name: "büro".into(), created_at: 5, ..Default::default() });
        d.entries.push(Entry { id: "n".into(), topic_id: Some("a2".into()), ..Default::default() });
        assert_eq!(crate::ops::same_topics(&d), [("a".to_string(), "a2".to_string())]);
        crate::ops::merge_topics(&mut d, "a", "a2");
        assert_eq!(d.entries.last().unwrap().topic_id.as_deref(), Some("a"));
        assert!(d.topic("a2").is_none() && d.trash.len() == 1);
    }
}
