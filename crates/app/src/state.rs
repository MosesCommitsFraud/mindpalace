//! What the window shows: selection and the UI preferences that the Electron app kept in localStorage.

use mindpalace_core::model::{Entry, MindpalaceData};
use mindpalace_core::settings::user_data_dir;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The list filter (segmented control in the toolbar, rows of the details card).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Filter {
    #[default]
    All,
    Thoughts,
    Open,
    Done,
    /// Only from the details card; the toolbar shows them as a chip of their own.
    Urgent,
    DueSoon,
    Overdue,
}

impl Filter {
    /// The details card counts with this too, so a number there is exactly what a click on it lists.
    pub fn matches(self, e: &Entry) -> bool {
        let open = e.is_task() && !e.done;
        let due = || e.due.as_deref().and_then(mindpalace_core::time::days_until);
        match self {
            Filter::All => true,
            Filter::Thoughts => !e.is_task(),
            Filter::Open => open,
            Filter::Done => e.is_task() && e.done,
            Filter::Urgent => open && (e.urgent || e.priority == 4),
            Filter::DueSoon => open && due().is_some_and(|d| (0..7).contains(&d)),
            Filter::Overdue => open && due().is_some_and(|d| d < 0),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Selection {
    All,
    Topic(String),
    Unsorted,
    People,
    Archive(Option<String>),
    Trash,
}

/// Persisted in %APPDATA%\Mindpalace\ui-native.json.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UiPrefs {
    /// Expanded sidebar rows: topic ids, "e:<entry id>", "a:<archived topic id>".
    pub tree_open: BTreeSet<String>,
    pub archive_open: bool,
    pub sidebar_width: f32,
    /// Picked subfolder chip per folder section.
    pub folder_pick: BTreeMap<String, String>,
    /// Expanded folder sections in the entry list (topic ids).
    pub group_open: BTreeSet<String>,
    pub done_open: bool,
    /// Sidebar folded away (Strg+B / the panel button), wide windows only.
    pub sidebar_collapsed: bool,
    /// model.ts TaskSort / ThoughtSort: "due" | "newest" | "oldest" | "edited" | "alpha" | "custom".
    #[serde(default = "default_task_sort")]
    pub task_sort: String,
    #[serde(default = "default_thought_sort")]
    pub thought_sort: String,
    /// "Gedanken seit über N Tagen unverändert" (store.ts ui.staleDays).
    #[serde(default = "default_stale_days")]
    pub stale_days: u32,
    /// Settings › Provider › Modelle: model slugs hidden from the chat's model picker, per provider
    /// (modelPreferences.ts, localStorage in Electron).
    pub hidden_models: BTreeMap<String, Vec<String>>,
    /// Settings › Darstellung › Größe: root font size in px (store.ts uiSize).
    #[serde(default = "default_ui_size")]
    pub ui_size: u32,
    /// Settings › Nutzung: providers left out of the page (usagePagePreferences hiddenProviders).
    pub usage_hidden: Vec<String>,
    /// Settings › Nutzung: "limits", "cost" or "tokens" (usagePagePreferences metric).
    #[serde(default = "default_usage_metric")]
    pub usage_metric: String,
    /// Settings › Nutzung: 1, 7, 30 or 90 days (usagePagePreferences windowDays).
    #[serde(default = "default_usage_days")]
    pub usage_days: u32,
    /// Settings › Darstellung › Punktmatrix-Stil: Hex's dot-matrix look (bars, loaders, title icons). Off: plain
    /// Linear-like bars, spinners and line icons (crate::dotscope::enabled).
    pub dot_style: bool,
}

fn default_usage_metric() -> String {
    "limits".into()
}

fn default_usage_days() -> u32 {
    30
}


fn default_stale_days() -> u32 {
    60
}

/// store.ts UI_SIZES: root font size in px and its name.
pub fn ui_sizes() -> [(u32, &'static str); 5] {
    [(15, tr!("Kompakt", "Compact")), (16, tr!("Klein", "Small")), (17, tr!("Standard", "Default")), (18, tr!("Groß", "Large")), (19, tr!("Sehr groß", "Extra large"))]
}

pub fn default_ui_size() -> u32 {
    17
}

fn default_task_sort() -> String {
    "due".into()
}
fn default_thought_sort() -> String {
    "newest".into()
}

pub fn thought_sorts() -> [(&'static str, &'static str); 5] {
    [
        ("newest", tr!("Neueste zuerst", "Newest first")),
        ("oldest", tr!("Älteste zuerst", "Oldest first")),
        ("edited", tr!("Zuletzt bearbeitet", "Recently edited")),
        ("alpha", "A–Z"),
        ("custom", tr!("Eigene Reihenfolge", "Custom order")),
    ]
}

pub fn sort_label(key: &str) -> &'static str {
    if key == "due" {
        return tr!("Fälligkeit", "Due date");
    }
    thought_sorts().into_iter().find(|(k, _)| *k == key).map(|(_, l)| l).unwrap_or(tr!("Fälligkeit", "Due date"))
}

/// model.ts baseCompare.
pub fn base_compare(sort: &str, a: &Entry, b: &Entry) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    match sort {
        "newest" => b.created_at.cmp(&a.created_at),
        "oldest" => a.created_at.cmp(&b.created_at),
        "edited" => b.updated_at.cmp(&a.updated_at),
        "alpha" => mindpalace_core::markdown::de_key(&a.title).cmp(&mindpalace_core::markdown::de_key(&b.title)),
        "custom" => a.order.partial_cmp(&b.order).unwrap_or(Equal).then(b.created_at.cmp(&a.created_at)),
        _ => match (&a.due, &b.due) {
            (Some(x), Some(y)) => x.cmp(y).then(b.created_at.cmp(&a.created_at)),
            (Some(_), None) => Less,
            (None, Some(_)) => Greater,
            (None, None) => b.created_at.cmp(&a.created_at),
        },
    }
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self { tree_open: BTreeSet::new(), archive_open: false, sidebar_width: DEFAULT_SIDEBAR, folder_pick: BTreeMap::new(), group_open: BTreeSet::new(), done_open: false, sidebar_collapsed: false, task_sort: default_task_sort(), thought_sort: default_thought_sort(), stale_days: default_stale_days(), hidden_models: BTreeMap::new(), ui_size: default_ui_size(), usage_hidden: vec![], usage_metric: default_usage_metric(), usage_days: default_usage_days(), dot_style: false }
    }
}

/// Narrowest sidebar in rem (it grows with the interface size): the footer with "Fragen" and its three buttons
/// just fits. The widest is 60 % of the window.
pub const MIN_SIDEBAR: f32 = 14.;

/// DEFAULT_SIDEBAR (264) scaled with the interface size 17/16, as the Electron app does for an untouched width.
pub const DEFAULT_SIDEBAR: f32 = 280.5;

impl UiPrefs {
    fn file() -> std::path::PathBuf {
        user_data_dir().join("ui-native.json")
    }
    pub fn load() -> Self {
        std::fs::read_to_string(Self::file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::create_dir_all(user_data_dir());
            let _ = mindpalace_core::storage::write_atomic(&Self::file(), t.as_bytes());
        }
    }
}

pub fn is_open_task(e: &Entry) -> bool {
    e.is_task() && !e.done && !e.archived
}

/// Per topic: open tasks and urgent open tasks in its subtree (derive.ts `agg`).
#[derive(Default, Clone, Copy)]
pub struct Agg {
    pub open: usize,
    pub urgent: usize,
}

pub struct Derived {
    pub agg: HashMap<String, Agg>,
    /// Active entries: not archived, not in an archived topic.
    pub archived_topics: BTreeSet<String>,
    /// Per topic: its own open tasks, as positions in `data.entries`.
    pub open_tasks: HashMap<String, Vec<usize>>,
}

impl Derived {
    pub fn new(data: &MindpalaceData) -> Self {
        // topics archived themselves or below an archived one
        let mut archived_topics = BTreeSet::new();
        for t in &data.topics {
            let mut cur = Some(t);
            let mut guard = 0;
            while let Some(c) = cur {
                if c.archived {
                    archived_topics.insert(t.id.clone());
                    break;
                }
                cur = c.parent_id.as_deref().and_then(|p| data.topic(p));
                guard += 1;
                if guard > 64 {
                    break;
                }
            }
        }
        let mut open_tasks: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, e) in data.entries.iter().enumerate().filter(|(_, e)| is_open_task(e)) {
            let Some(tid) = e.topic_id.as_deref() else { continue };
            match open_tasks.get_mut(tid) {
                Some(v) => v.push(i),
                None => _ = open_tasks.insert(tid.to_string(), vec![i]),
            }
        }
        let mut agg: HashMap<String, Agg> = HashMap::new();
        for (tid, tasks) in &open_tasks {
            if archived_topics.contains(tid) {
                continue;
            }
            let urgent = tasks.iter().filter(|i| data.entries[**i].priority == 4).count();
            // count for the topic and all its ancestors
            let mut cur = data.topic(tid);
            let mut guard = 0;
            while let Some(t) = cur {
                let a = agg.entry(t.id.clone()).or_default();
                a.open += tasks.len();
                a.urgent += urgent;
                cur = t.parent_id.as_deref().and_then(|p| data.topic(p));
                guard += 1;
                if guard > 64 {
                    break;
                }
            }
        }
        Self { agg, archived_topics, open_tasks }
    }

    pub fn is_active(&self, e: &Entry) -> bool {
        !e.archived && e.topic_id.as_ref().is_none_or(|t| !self.archived_topics.contains(t))
    }

    /// Root topic id of a topic (for its hue).
    pub fn root_of<'a>(data: &'a MindpalaceData, id: &'a str) -> &'a str {
        let mut cur = data.topic(id);
        let mut root = id;
        let mut guard = 0;
        while let Some(t) = cur {
            root = &t.id;
            cur = t.parent_id.as_deref().and_then(|p| data.topic(p));
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        root
    }
}
