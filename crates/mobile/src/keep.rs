//! What the phone keeps besides the palace itself: settings, notes the AI has not seen yet, proposals not yet
//! answered. Stays on this device. Keys are not in here but in the keychain.

use mindpalace_link::Gateway;
use mindpalace_palace::capture::Draft;
use mindpalace_palace::model::{Entry, EntryKind, Recurrence};
use mindpalace_palace::storage::write_atomic;
use mindpalace_sync::Replica;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const PHONE_FILE: &str = "phone.json";
pub const SYNC_FILE: &str = "sync.json";

/// What the user set by hand while capturing. The AI does not get to change it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Chosen {
    pub kind: Option<EntryKind>,
    pub topic: Option<String>,
    pub priority: Option<u8>,
    pub due: Option<String>,
    pub recurrence: Option<Recurrence>,
    pub remind_at: Option<i64>,
    pub assignees: Vec<String>,
    pub subtasks: Vec<String>,
}

impl Chosen {
    pub fn is_task(&self) -> bool {
        self.kind == Some(EntryKind::Aufgabe)
            || self.kind.is_none() && (self.priority.is_some() || self.due.is_some() || self.recurrence.is_some() || !self.assignees.is_empty() || !self.subtasks.is_empty())
    }

    pub fn wanted_kind(&self) -> Option<EntryKind> {
        if self.is_task() { Some(EntryKind::Aufgabe) } else { self.kind }
    }

    /// Lays the user's settings over a draft.
    pub fn over(&self, d: &mut Draft) {
        if let Some(k) = self.wanted_kind() {
            d.kind = k;
        }
        if let Some(due) = &self.due {
            d.due = due.clone();
        }
        if let Some(p) = self.priority {
            d.priority = p;
            d.urgent = p == 4;
        }
        if self.recurrence.is_some() {
            d.recurrence = self.recurrence.clone();
        }
        if !self.assignees.is_empty() {
            d.assignees = self.assignees.clone();
        }
        if !self.subtasks.is_empty() {
            d.subtasks = self.subtasks.clone();
        }
    }
}

/// A note waiting for the AI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub entry: String,
    pub text: String,
    pub chosen: Chosen,
    /// "Tomorrow" counts from here, however late the AI answers.
    pub captured_ms: i64,
    pub utc_offset: i32,
    /// `updated_at` of the entry after it was stored; a later one means the user has edited it.
    pub saved_at: i64,
    pub error: Option<String>,
}

/// The AI's version of a note, shown until the user has agreed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Proposal {
    pub entry: String,
    /// The entry as it was typed.
    pub before: Entry,
    /// Further entries the AI made of the same note.
    pub added: Vec<String>,
    /// Topics that did not exist before. Those still empty in the end go away again.
    pub new_topics: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, uniffi::Enum)]
pub enum AiRoute {
    #[default]
    Off,
    /// The model on the device.
    Apple,
    /// An address the phone reaches itself.
    Server,
    /// Through the paired gateway.
    Gateway,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(default)]
pub struct AiSettings {
    pub route: AiRoute,
    pub address: String,
    pub name: String,
    pub model: String,
    pub gateway_model: String,
    pub schema_in_prompt: bool,
}

impl AiSettings {
    /// Who gets to read the notes; the user agrees to exactly this.
    pub fn recipient(&self) -> Option<String> {
        match self.route {
            AiRoute::Off | AiRoute::Apple => None,
            AiRoute::Server => Some(mindpalace_palace::llm::normalize_base_url(&self.address)),
            AiRoute::Gateway => Some("gateway".into()),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pairing {
    pub gateway: Option<Gateway>,
    /// The code still to be confirmed on the other device.
    pub waiting: Option<String>,
    pub device_name: String,
    pub last_sync: i64,
    /// The gateway turns speech into text; as it said last.
    pub dictation: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Phone {
    pub notes: Vec<Note>,
    pub proposals: Vec<Proposal>,
    pub ai: AiSettings,
    /// Recipients the user has agreed to.
    pub agreed: Vec<String>,
    pub reminder_time: Option<String>,
    pub chat: Option<String>,
    pub pairing: Pairing,
}

/// A file that cannot be read is set aside, never overwritten.
pub fn read<T: serde::de::DeserializeOwned>(dir: &Path, name: &str) -> Option<T> {
    let path = dir.join(name);
    let bytes = std::fs::read(&path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(v) => Some(v),
        Err(_) => {
            std::fs::rename(&path, dir.join(format!("{name}.damaged"))).ok();
            None
        }
    }
}

pub fn write<T: Serialize>(dir: &Path, name: &str, v: &T) -> anyhow::Result<()> {
    write_atomic(&dir.join(name), &serde_json::to_vec(v)?)
}

pub fn read_replica(dir: &Path) -> Option<Replica> {
    read(dir, SYNC_FILE)
}
