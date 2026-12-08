//! What the window shows: selection and the UI preferences that the Electron app kept in localStorage.

use mindpalace_core::model::{Entry, MindpalaceData};
use mindpalace_core::settings::user_data_dir;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The list filter (segmented control in the toolbar).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Filter {
    #[default]
    All,
    Thoughts,
    Open,
    Done,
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
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self { tree_open: BTreeSet::new(), archive_open: false, sidebar_width: DEFAULT_SIDEBAR, folder_pick: BTreeMap::new(), group_open: BTreeSet::new(), done_open: false, sidebar_collapsed: false }
    }
}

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
        let mut agg: HashMap<String, Agg> = HashMap::new();
        for e in &data.entries {
            if !is_open_task(e) {
                continue;
            }
            let Some(tid) = e.topic_id.as_deref() else { continue };
            if archived_topics.contains(tid) {
                continue;
            }
            // count for the topic and all its ancestors
            let mut cur = data.topic(tid);
            let mut guard = 0;
            while let Some(t) = cur {
                let a = agg.entry(t.id.clone()).or_default();
                a.open += 1;
                if e.priority == 4 {
                    a.urgent += 1;
                }
                cur = t.parent_id.as_deref().and_then(|p| data.topic(p));
                guard += 1;
                if guard > 64 {
                    break;
                }
            }
        }
        Self { agg, archived_topics }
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
