//! What the app draws.

use crate::keep::{AiSettings, Phone};
use mindpalace_palace::lists::{self, Filter, Group, TopicFigures};
use mindpalace_palace::markdown::TopicIndex;
use mindpalace_palace::model::{ChatsFile, Entry, EntryKind, MindpalaceData, Recurrence, Topic};
use mindpalace_palace::resources::Content;
use mindpalace_palace::{chat, reminders, time};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// What the AI is doing with a captured note.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DraftState {
    None,
    /// Is being written up.
    Working,
    /// Will be written up as soon as the AI can be reached; says why it could not so far.
    Waiting { reason: String },
    /// Shows the AI's version; the entries in `added` came out of the same note.
    Proposed { added: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SubtaskView {
    pub id: String,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RepeatRule {
    /// "daily", "weekdays", "weekly", "monthly", "yearly" …
    pub kind: String,
    pub interval: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LinkView {
    pub id: String,
    pub name: String,
    /// Only a web address has one.
    pub url: Option<String>,
    /// Set for a file that stays on another device.
    pub device: Option<String>,
    /// Bytes; set for a file that can be opened.
    pub size: Option<u64>,
    /// The file lies on this phone, otherwise it is fetched first.
    pub here: bool,
}

/// A text another device had changed at the same time.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct VersionView {
    pub id: String,
    /// "title", "body" or "bullets"
    pub field: String,
    pub text: String,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EntryView {
    pub id: String,
    pub is_task: bool,
    pub title: String,
    pub body: String,
    pub bullets: Vec<String>,
    pub topic_id: Option<String>,
    /// "YYYY-MM-DD"
    pub due: Option<String>,
    /// 0 none … 4 urgent
    pub priority: u8,
    pub done: bool,
    pub subtasks: Vec<SubtaskView>,
    pub assignees: Vec<String>,
    pub pinned: bool,
    pub archived: bool,
    /// Archived itself or lying in an archived topic.
    pub in_archive: bool,
    pub repeat: Option<RepeatRule>,
    pub remind_at: Option<i64>,
    pub original: String,
    pub created_at: i64,
    pub links: Vec<String>,
    pub resources: Vec<LinkView>,
    pub versions: Vec<VersionView>,
    pub draft: DraftState,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TopicView {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub icon: Option<String>,
    /// "Kunden › Nordwind"
    pub path: String,
    pub depth: u32,
    pub archived: bool,
    pub default_assignee: Option<String>,
    pub summary: Option<String>,
    pub summary_at: Option<i64>,
    /// Figures include subtopics.
    pub open: u32,
    pub overdue: u32,
    pub soon: u32,
    pub thoughts: u32,
    pub next: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PersonView {
    pub code: String,
    pub name: String,
    pub aliases: String,
    pub me: bool,
    pub open: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrashView {
    pub id: String,
    pub is_topic: bool,
    pub title: String,
    pub deleted_at: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatView {
    pub id: String,
    pub from_user: bool,
    /// Without markup, for copying.
    pub text: String,
    /// What to draw; empty for the user's own messages and errors.
    pub blocks: Vec<ChatBlock>,
    /// Entries the answer rests on. `ChatRun::cite` counts from 1 through this list.
    pub citations: Vec<String>,
    pub failed: bool,
    pub at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct ChatRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
    pub cite: Option<u32>,
}

/// Lists are flat, with the depth of each item.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ChatBlock {
    Heading { runs: Vec<ChatRun> },
    Text { runs: Vec<ChatRun> },
    Item { depth: u32, marker: String, checked: Option<bool>, runs: Vec<ChatRun> },
    Quote { runs: Vec<ChatRun> },
    Code { text: String },
    /// The first row is the head.
    Table { rows: Vec<Vec<Vec<ChatRun>>> },
    Rule,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatInfo {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReminderView {
    pub entry: String,
    pub at: i64,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FilterCount {
    pub filter: ListFilter,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ListFilter {
    Open,
    Urgent,
    Soon,
    Overdue,
    Thoughts,
    Done,
}

impl From<ListFilter> for Filter {
    fn from(f: ListFilter) -> Self {
        match f {
            ListFilter::Open => Filter::Open,
            ListFilter::Urgent => Filter::Urgent,
            ListFilter::Soon => Filter::Soon,
            ListFilter::Overdue => Filter::Overdue,
            ListFilter::Thoughts => Filter::Thoughts,
            ListFilter::Done => Filter::Done,
        }
    }
}

const FILTERS: [ListFilter; 6] = [ListFilter::Open, ListFilter::Urgent, ListFilter::Soon, ListFilter::Overdue, ListFilter::Thoughts, ListFilter::Done];

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ListGroup {
    Fresh,
    Pinned,
    Overdue,
    Soon,
    Later,
    Undated,
    Thoughts,
    Done,
}

impl From<Group> for ListGroup {
    fn from(g: Group) -> Self {
        match g {
            Group::Fresh => ListGroup::Fresh,
            Group::Pinned => ListGroup::Pinned,
            Group::Overdue => ListGroup::Overdue,
            Group::Soon => ListGroup::Soon,
            Group::Later => ListGroup::Later,
            Group::Undated => ListGroup::Undated,
            Group::Thoughts => ListGroup::Thoughts,
            Group::Done => ListGroup::Done,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GroupView {
    pub group: ListGroup,
    pub entries: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Pair {
    pub a: String,
    pub b: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct State {
    pub entries: Vec<EntryView>,
    /// In the order of the tree.
    pub topics: Vec<TopicView>,
    /// The figures of entries without a topic.
    pub unsorted: TopicView,
    pub people: Vec<PersonView>,
    pub trash: Vec<TrashView>,
    pub counts: Vec<FilterCount>,
    pub chat: Vec<ChatView>,
    pub chats: Vec<ChatInfo>,
    pub chat_id: Option<String>,
    pub answering: bool,
    pub ai: AiSettings,
    /// Whether questions and notes can go to an AI: a way is chosen and, if they leave the device, agreed to.
    pub ai_ready: bool,
    pub can_undo: bool,
}

/// An entry as the user filled it in while capturing. Empty fields are left to the AI, if there is one.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Capture {
    pub title: String,
    pub body: String,
    pub is_task: Option<bool>,
    pub topic_id: Option<String>,
    pub priority: Option<u8>,
    pub due: Option<String>,
    pub repeat: Option<RepeatRule>,
    pub remind_at: Option<i64>,
    pub assignees: Vec<String>,
    pub subtasks: Vec<String>,
    pub files: Vec<crate::files::NewFile>,
    /// Let the AI write it up.
    pub use_ai: bool,
}

pub fn rule(r: &Recurrence) -> RepeatRule {
    RepeatRule { kind: r.kind.clone(), interval: r.interval }
}

pub fn recurrence(r: &RepeatRule) -> Recurrence {
    Recurrence { kind: r.kind.clone(), interval: r.interval }
}

fn versions(e: &Entry) -> Vec<VersionView> {
    let mut v: Vec<VersionView> = e
        .extra
        .get("versions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let text = match x.get("value")? {
                Value::String(s) => s.clone(),
                Value::Array(a) => a.iter().filter_map(Value::as_str).map(|b| format!("• {b}")).collect::<Vec<_>>().join("\n"),
                _ => return None,
            };
            Some(VersionView { id: x.get("id")?.as_str()?.into(), field: x.get("field")?.as_str()?.into(), text, at: x.get("at")?.as_i64()? })
        })
        .collect();
    v.sort_by_key(|v| std::cmp::Reverse(v.at));
    v
}

/// Turns the answer's Markdown into blocks. `cites` collects the entries in the order they are mentioned.
fn runs(text: &str, exists: &impl Fn(&str) -> bool, cites: &mut Vec<String>) -> Vec<ChatRun> {
    let mut out: Vec<ChatRun> = vec![];
    for s in chat::parse_inline(text) {
        let cite = match &s.cite {
            // the model made it up
            Some(id) if !exists(id) => continue,
            Some(id) => Some(match cites.iter().position(|c| c == id) {
                Some(i) => i + 1,
                None => {
                    cites.push(id.clone());
                    cites.len()
                }
            } as u32),
            None => None,
        };
        out.push(ChatRun { text: s.text, bold: s.bold, italic: s.italic, code: s.code, link: s.link, cite });
    }
    out
}

fn blocks(src: Vec<chat::Block>, depth: u32, exists: &impl Fn(&str) -> bool, cites: &mut Vec<String>, out: &mut Vec<ChatBlock>) {
    for b in src {
        match b {
            chat::Block::Heading(_, t) => out.push(ChatBlock::Heading { runs: runs(&t, exists, cites) }),
            chat::Block::Para(t) => out.push(ChatBlock::Text { runs: runs(&t, exists, cites) }),
            chat::Block::Code(text) => out.push(ChatBlock::Code { text }),
            chat::Block::Rule => out.push(ChatBlock::Rule),
            chat::Block::Quote(inner) => {
                let mut quoted = vec![];
                blocks(inner, 0, exists, cites, &mut quoted);
                out.extend(quoted.into_iter().map(|b| match b {
                    ChatBlock::Text { runs } => ChatBlock::Quote { runs },
                    b => b,
                }));
            }
            chat::Block::List { ordered, start, items } => {
                for (i, item) in items.into_iter().enumerate() {
                    let marker = if ordered { format!("{}.", start as usize + i) } else { "•".into() };
                    out.push(ChatBlock::Item { depth, marker, checked: item.checked, runs: runs(&item.text, exists, cites) });
                    blocks(item.children, depth + 1, exists, cites, out);
                }
            }
            chat::Block::Table { head, rows } => {
                let rows = std::iter::once(head).chain(rows).map(|r| r.iter().map(|c| runs(c, exists, cites)).collect()).collect();
                out.push(ChatBlock::Table { rows });
            }
        }
    }
}

fn message(m: &mindpalace_palace::model::ChatMessage, title: &impl Fn(&str) -> Option<String>) -> ChatView {
    let (from_user, failed) = (m.role == "user", m.error == Some(true));
    let exists = |id: &str| title(id).is_some();
    let (mut citations, mut drawn) = (vec![], vec![]);
    if !from_user && !failed {
        blocks(chat::parse_blocks(&m.text), 0, &exists, &mut citations, &mut drawn);
        for id in m.citations.iter().flatten().filter(|id| exists(id)) {
            if !citations.contains(id) {
                citations.push(id.clone());
            }
        }
    }
    let text = if from_user { m.text.clone() } else { chat::markdown_to_plain(&m.text, title) };
    ChatView { id: m.id.clone(), from_user, text, blocks: drawn, citations, failed, at: m.at }
}

pub fn entry(e: &Entry, phone: &Phone, working: Option<&str>, idx: &TopicIndex, files: &HashSet<String>) -> EntryView {
    let draft = if let Some(p) = phone.proposals.iter().find(|p| p.entry == e.id) {
        DraftState::Proposed { added: p.added.clone() }
    } else if let Some(n) = phone.notes.iter().find(|n| n.entry == e.id) {
        if working == Some(e.id.as_str()) { DraftState::Working } else { DraftState::Waiting { reason: n.error.clone().unwrap_or_default() } }
    } else {
        DraftState::None
    };
    EntryView {
        id: e.id.clone(),
        is_task: e.is_task(),
        title: e.title.clone(),
        body: e.body.clone(),
        bullets: e.bullets.clone(),
        topic_id: e.topic_id.clone().filter(|t| idx.by_id.contains_key(t.as_str())),
        due: e.due.clone().filter(|d| !d.is_empty()),
        priority: if e.urgent { 4 } else { e.priority.min(4) },
        done: e.done,
        subtasks: e.subtasks.iter().map(|s| SubtaskView { id: s.id.clone(), text: s.text.clone(), done: s.done }).collect(),
        assignees: e.who().to_vec(),
        pinned: e.pinned,
        archived: e.archived,
        in_archive: e.archived || idx.is_archived(e.topic_id.as_deref()),
        repeat: e.recurrence.as_ref().map(rule),
        remind_at: e.remind_at,
        original: e.original.clone(),
        created_at: e.created_at,
        links: e.links.clone(),
        resources: e
            .resources
            .iter()
            .map(|r| LinkView {
                id: r.id.clone(),
                name: r.name.clone(),
                url: if let Content::Web(u) = &r.content { Some(u.clone()) } else { None },
                device: if let Content::Elsewhere { device } = &r.content { Some(device.clone()) } else { None },
                size: if let Content::Stored { size, .. } = &r.content { Some(*size) } else { None },
                here: matches!(&r.content, Content::Stored { file, .. } if files.contains(file)),
            })
            .collect(),
        versions: versions(e),
        draft,
    }
}

fn topic(t: &Topic, depth: u32, idx: &TopicIndex, f: Option<&TopicFigures>) -> TopicView {
    let none = TopicFigures::default();
    let f = f.unwrap_or(&none);
    TopicView {
        id: t.id.clone(),
        name: t.name.clone(),
        parent_id: t.parent_id.clone().filter(|p| idx.by_id.contains_key(p.as_str())),
        icon: t.icon.clone(),
        path: idx.path(Some(&t.id)).iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(" › "),
        depth,
        archived: idx.is_archived(Some(&t.id)),
        default_assignee: t.default_assignee.clone(),
        summary: t.summary.as_ref().map(|s| s.text.clone()).filter(|s| !s.is_empty()),
        summary_at: t.summary.as_ref().map(|s| s.at),
        open: f.open,
        overdue: f.overdue,
        soon: f.soon,
        thoughts: f.thoughts,
        next: f.next.clone(),
    }
}

fn topics(d: &MindpalaceData, idx: &TopicIndex, f: &HashMap<Option<String>, TopicFigures>) -> Vec<TopicView> {
    fn walk(d: &MindpalaceData, idx: &TopicIndex, f: &HashMap<Option<String>, TopicFigures>, parent: Option<&str>, depth: u32, out: &mut Vec<TopicView>) {
        for t in d.child_topics(parent) {
            // a damaged file could contain a circle
            if out.iter().any(|x| x.id == t.id) {
                continue;
            }
            out.push(topic(t, depth, idx, f.get(&Some(t.id.clone()))));
            walk(d, idx, f, Some(&t.id), depth + 1, out);
        }
    }
    let mut out = vec![];
    walk(d, idx, f, None, 0, &mut out);
    out
}

fn trash(d: &MindpalaceData) -> Vec<TrashView> {
    let mut v: Vec<TrashView> = d
        .trash
        .iter()
        .filter_map(|x| {
            let is_topic = x.get("type").and_then(Value::as_str) == Some("topic");
            let title = if is_topic { x.pointer("/topic/name") } else { x.pointer("/entry/title") };
            Some(TrashView {
                id: x.get("id")?.as_str()?.into(),
                is_topic,
                title: title.and_then(Value::as_str).unwrap_or("").into(),
                deleted_at: x.get("deletedAt").and_then(Value::as_i64).unwrap_or(0),
            })
        })
        .collect();
    v.sort_by_key(|t| std::cmp::Reverse(t.deleted_at));
    v
}

#[allow(clippy::too_many_arguments)]
pub fn state(d: &MindpalaceData, chats: &ChatsFile, phone: &Phone, working: Option<&str>, answering: bool, ai_ready: bool, can_undo: bool, files: &HashSet<String>) -> State {
    let idx = TopicIndex::new(&d.topics);
    let figures = lists::figures(d);
    let live = lists::live(d);
    let open: Vec<&&Entry> = live.iter().filter(|e| e.is_task() && !e.done).collect();
    let current = phone.chat.as_ref().and_then(|id| chats.chats.iter().find(|c| &c.id == id));
    let title = |id: &str| d.entries.iter().find(|e| e.id == id).map(|e| e.title.clone());
    let unsorted = Topic { id: String::new(), ..Default::default() };
    State {
        entries: d.entries.iter().map(|e| entry(e, phone, working, &idx, files)).collect(),
        topics: topics(d, &idx, &figures),
        unsorted: TopicView { path: String::new(), ..topic(&unsorted, 0, &idx, figures.get(&None)) },
        people: d
            .assignees
            .iter()
            .map(|c| {
                let info = d.assignee_info.get(c);
                PersonView {
                    code: c.clone(),
                    name: info.map(|i| i.name.clone()).unwrap_or_default(),
                    aliases: info.map(|i| i.aliases.join(", ")).unwrap_or_default(),
                    me: d.me.as_ref() == Some(c),
                    open: open.iter().filter(|e| e.has_assignee(c)).count() as u32,
                }
            })
            .collect(),
        trash: trash(d),
        counts: FILTERS.iter().map(|f| FilterCount { filter: *f, count: live.iter().filter(|e| lists::matches(e, (*f).into())).count() as u32 }).collect(),
        chat: current
            .map(|c| c.messages.iter().map(|m| message(m, &title)).collect())
            .unwrap_or_default(),
        chats: chats.chats.iter().map(|c| ChatInfo { id: c.id.clone(), title: c.title.clone(), updated_at: c.updated_at }).collect(),
        chat_id: current.map(|c| c.id.clone()),
        answering,
        ai: phone.ai.clone(),
        ai_ready,
        can_undo,
    }
}

/// iOS keeps at most 64 local notifications per app; a few stay free.
pub fn reminders(d: &MindpalaceData) -> Vec<ReminderView> {
    let now = time::now_ms();
    let mut v: Vec<_> = reminders::build_schedule(d).into_iter().filter(|r| r.at > now).collect();
    v.sort_by_key(|r| r.at);
    v.truncate(60);
    v.into_iter().map(|r| ReminderView { entry: r.entry_id, at: r.at, title: r.title, body: r.body }).collect()
}

pub fn kind(is_task: bool) -> EntryKind {
    if is_task { EntryKind::Aufgabe } else { EntryKind::Gedanke }
}
