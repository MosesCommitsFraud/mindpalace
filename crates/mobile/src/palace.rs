//! The object behind the app: data in memory, saved shortly after every change.

use crate::files::{self, Remote};
use crate::keep::{self, Phone};
use crate::sync::SyncState;
use crate::view::{self, GroupView, ListFilter, ReminderView, State};
use mindpalace_link::Link;
use mindpalace_palace::model::{ChatsFile, MindpalaceData};
use mindpalace_palace::{lists, storage, time};
use mindpalace_sync::{Flat, Replica, Step, flatten, normalize, unflatten};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

#[derive(Debug, Clone, PartialEq, thiserror::Error, uniffi::Error)]
pub enum PalaceError {
    #[error("{text}")]
    Message { text: String },
}

impl PalaceError {
    pub fn new(text: impl Into<String>) -> Self {
        PalaceError::Message { text: text.into() }
    }
}

impl From<mindpalace_link::LinkError> for PalaceError {
    fn from(e: mindpalace_link::LinkError) -> Self {
        Self::new(e.to_string())
    }
}

/// Told after every change, whoever made it: read `state()` again.
#[uniffi::export(with_foreign)]
pub trait Observer: Send + Sync {
    fn changed(&self);
    fn sync_changed(&self);
}

/// The keychain. Names: "palace-key", "device-key", "ai-key".
#[uniffi::export(with_foreign)]
pub trait Secrets: Send + Sync {
    fn read(&self, name: String) -> Option<Vec<u8>>;
    /// None deletes. False when it could not be stored.
    fn write(&self, name: String, value: Option<Vec<u8>>) -> bool;
}

/// The model on the device.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait OnDeviceModel: Send + Sync {
    /// Why it cannot be used; None when it can.
    fn unavailable(&self) -> Option<String>;
    /// Answers with JSON that follows the schema.
    async fn ask(&self, prompt: String, schema: String) -> Result<String, PalaceError>;
}

pub(crate) struct Undo {
    pub label: String,
    /// Consecutive edits of the same thing form one step.
    pub group: Option<String>,
    pub at: i64,
    pub step: Step,
}

pub(crate) struct Inner {
    pub data: MindpalaceData,
    pub chats: ChatsFile,
    pub phone: Phone,
    /// Only on a paired device.
    pub replica: Option<Replica>,
    pub undo: Vec<Undo>,
    pub sync: SyncState,
    pub answering: bool,
    /// The entry the AI is writing up right now.
    pub working: Option<String>,
    /// The user has agreed to an unusually large deletion.
    pub loss_agreed: bool,
    /// Names of the files that lie on this phone.
    pub files_here: HashSet<String>,
    pub remote: Remote,
}

#[derive(uniffi::Object)]
pub struct Palace {
    pub(crate) dir: PathBuf,
    pub(crate) this: Weak<Palace>,
    inner: Mutex<Inner>,
    /// Only one writer at a time, so that an older state never replaces a newer one.
    writing: Mutex<()>,
    save_timer: Mutex<Option<JoinHandle<()>>>,
    pub(crate) observer: Arc<dyn Observer>,
    pub(crate) secrets: Arc<dyn Secrets>,
    pub(crate) apple: Arc<dyn OnDeviceModel>,
    pub(crate) link: tokio::sync::Mutex<Option<Arc<Link>>>,
    pub(crate) sync_task: Mutex<Option<JoinHandle<()>>>,
    pub(crate) round: tokio::sync::Mutex<()>,
    pub(crate) local_change: tokio::sync::Notify,
    pub(crate) queue: tokio::sync::Mutex<()>,
    pub(crate) stop_answer: tokio::sync::Notify,
    /// One exchange of files at a time, and one download.
    pub(crate) filing: tokio::sync::Mutex<()>,
    pub(crate) fetching: tokio::sync::Mutex<()>,
    pub(crate) files_wanted: AtomicBool,
    pub(crate) file_task: Mutex<Option<JoinHandle<()>>>,
}

pub(crate) fn runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("threads"))
}

const UNDO_STEPS: usize = 50;
/// Typing within this time is taken back at once.
const TYPING_MS: i64 = 60_000;

#[uniffi::export]
impl Palace {
    /// Opens the palace in a folder or starts an empty one.
    #[uniffi::constructor]
    pub fn open(folder: String, observer: Arc<dyn Observer>, secrets: Arc<dyn Secrets>, apple: Arc<dyn OnDeviceModel>) -> Result<Arc<Self>, PalaceError> {
        let dir = PathBuf::from(folder);
        let fail = |e: anyhow::Error| PalaceError::new(trf!("Der Palace lässt sich nicht öffnen: {e:#}", "The palace can't be opened: {e:#}"));
        std::fs::create_dir_all(&dir).map_err(|e| fail(e.into()))?;
        let loaded = storage::load(&dir).map_err(fail)?;
        let known = loaded.is_some();
        let mut data = loaded.unwrap_or_default();
        normalize(&mut data);
        files::take_out(&dir, &mut data);
        // without a data file nothing is known about the files, so none may be tidied away
        let files_here = if known { files::look_around(&dir, &data) } else { HashSet::new() };
        let phone: Phone = keep::read(&dir, keep::PHONE_FILE).unwrap_or_default();
        let paired = phone.pairing.gateway.is_some() && phone.pairing.waiting.is_none();
        let replica = if paired { keep::read_replica(&dir) } else { None };
        let sync = SyncState::at_start(&phone);
        let inner = Inner { data, chats: storage::load_chats(&dir), phone, replica, undo: vec![], sync, answering: false, working: None, loss_agreed: false, files_here, remote: Remote::default() };
        Ok(Arc::new_cyclic(|this| Self {
            dir,
            this: this.clone(),
            inner: Mutex::new(inner),
            writing: Mutex::default(),
            save_timer: Mutex::default(),
            observer,
            secrets,
            apple,
            link: Default::default(),
            sync_task: Mutex::default(),
            round: Default::default(),
            local_change: Default::default(),
            queue: Default::default(),
            stop_answer: Default::default(),
            filing: Default::default(),
            fetching: Default::default(),
            files_wanted: Default::default(),
            file_task: Mutex::default(),
        }))
    }

    pub fn state(&self) -> State {
        let ready = self.ai_ready();
        let i = self.lock();
        view::state(&i.data, &i.chats, &i.phone, i.working.as_deref(), i.answering, ready, !i.undo.is_empty(), &i.files_here)
    }

    /// The ids of a list, grouped and in order.
    pub fn groups(&self, filter: ListFilter, person: Option<String>) -> Vec<GroupView> {
        let i = self.lock();
        let list = lists::live(&i.data).into_iter().filter(|e| lists::matches(e, filter.into())).filter(|e| person.as_ref().is_none_or(|p| e.has_assignee(p))).collect();
        i.group(list)
    }

    /// The entries of a topic itself (None = without a topic). With a filter: the matching ones including those of
    /// its subtopics, as the topic's figures count them.
    pub fn topic_groups(&self, topic: Option<String>, filter: Option<ListFilter>) -> Vec<GroupView> {
        let i = self.lock();
        if let Some(f) = filter {
            let inside: Option<HashSet<String>> = topic.as_deref().map(|t| i.data.subtree_ids(t).into_iter().collect());
            let list = lists::live(&i.data)
                .into_iter()
                .filter(|e| lists::matches(e, f.into()))
                .filter(|e| match (&inside, &e.topic_id) {
                    (Some(ids), Some(t)) => ids.contains(t),
                    (None, t) => t.as_ref().is_none_or(|t| i.data.topic(t).is_none()),
                    _ => false,
                })
                .collect();
            return i.group(list);
        }
        let known: HashSet<&str> = i.data.topics.iter().map(|t| t.id.as_str()).collect();
        let list = i
            .data
            .entries
            .iter()
            .filter(|e| !e.archived)
            .filter(|e| e.topic_id.as_deref().filter(|t| known.contains(t)) == topic.as_deref())
            .collect();
        i.group(list)
    }

    pub fn search(&self, query: String, archive: bool) -> Vec<String> {
        lists::find(&self.lock().data, &query, archive).into_iter().map(|e| e.id.clone()).collect()
    }

    pub fn reminders(&self) -> Vec<ReminderView> {
        view::reminders(&self.lock().data)
    }

    /// Takes back the last step and says which one it was.
    pub fn undo(&self) -> Option<String> {
        let label = {
            let mut i = self.lock();
            let i = &mut *i;
            loop {
                let u = i.undo.pop()?;
                let mut flat = flatten(&i.data, &i.chats, DEVICE);
                if u.step.revert(&mut flat) {
                    (i.data, i.chats) = unflatten(&flat, &i.data, &i.chats);
                    // a proposal for an entry that is gone or back in its old form has no meaning any more
                    let Inner { phone, data, .. } = i;
                    phone.proposals.retain(|p| data.entries.iter().any(|e| e.id == p.entry && e.updated_at != p.before.updated_at));
                    break u.label;
                }
            }
        };
        self.after_change();
        Some(label)
    }

    /// Writes everything to disk at once; for the moment the app is left.
    pub fn flush(&self) {
        if let Some(t) = self.save_timer.lock().unwrap_or_else(|e| e.into_inner()).take() {
            t.abort();
        }
        self.save();
    }

    pub fn reminder_time(&self) -> String {
        self.lock().reminder_time()
    }

    pub fn set_reminder_time(&self, time: String) {
        self.lock().phone.reminder_time = Some(time);
        self.after_change();
    }
}

/// The name for resources of this device in the undo steps; other devices see the name from the pairing.
const DEVICE: &str = "iPhone";

impl Inner {
    fn group(&self, list: Vec<&mindpalace_palace::model::Entry>) -> Vec<GroupView> {
        let busy: HashSet<&str> = self.phone.notes.iter().map(|n| n.entry.as_str()).chain(self.phone.proposals.iter().map(|p| p.entry.as_str())).collect();
        lists::grouped(list, &busy, time::now_ms()).into_iter().map(|(g, entries)| GroupView { group: g.into(), entries }).collect()
    }

    pub fn reminder_time(&self) -> String {
        self.phone.reminder_time.clone().unwrap_or_else(|| "09:00".into())
    }

    pub fn device_name(&self) -> String {
        if self.phone.pairing.device_name.is_empty() { DEVICE.into() } else { self.phone.pairing.device_name.clone() }
    }

    /// Notes the changes since the last look for the other devices. False when so much is missing that the user
    /// should be asked first.
    pub fn observe(&mut self) -> bool {
        let name = self.device_name();
        let Some(r) = &mut self.replica else { return true };
        if !self.loss_agreed && r.loss(&self.data).is_unusual() {
            return false;
        }
        self.loss_agreed = false;
        r.observe(&self.data, &self.chats, &name, time::now_ms());
        true
    }
}

impl Palace {
    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn flat(i: &Inner) -> Flat {
        flatten(&i.data, &i.chats, DEVICE)
    }

    /// Applies a change as one step that can be taken back. `group`: joins it with the previous step of the same
    /// group. Returns whether anything changed.
    pub(crate) fn commit<R>(&self, label: &str, group: Option<String>, f: impl FnOnce(&mut MindpalaceData) -> R) -> R {
        let r = {
            let mut i = self.lock();
            let before = Self::flat(&i);
            let r = f(&mut i.data);
            let step = Step::between(&before, &Self::flat(&i));
            if step.is_empty() {
                return r;
            }
            let now = time::now_ms();
            match i.undo.last_mut().filter(|u| group.is_some() && u.group == group && now - u.at < TYPING_MS) {
                Some(u) => {
                    u.step.extend(step);
                    u.at = now;
                }
                None => i.undo.push(Undo { label: label.into(), group, at: now, step }),
            }
            let over = i.undo.len().saturating_sub(UNDO_STEPS);
            i.undo.drain(..over);
            r
        };
        self.after_change();
        r
    }

    /// Something in memory is new: tell the app, save soon, send it to the other devices.
    pub(crate) fn after_change(&self) {
        self.observer.changed();
        let this = self.this.clone();
        let mut t = self.save_timer.lock().unwrap_or_else(|e| e.into_inner());
        // a running timer will save this change as well
        if t.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        *t = Some(runtime().spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if let Some(p) = this.upgrade() {
                // from here on a new change needs a new timer
                p.save_timer.lock().unwrap_or_else(|e| e.into_inner()).take();
                tokio::task::spawn_blocking(move || p.save()).await.ok();
            }
        }));
    }

    pub(crate) fn save(&self) {
        let _one = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let (known, data, chats, phone, replica) = {
            let mut i = self.lock();
            let known = i.observe();
            (known, i.data.clone(), i.chats.clone(), i.phone.clone(), i.replica.clone())
        };
        let write = || -> anyhow::Result<()> {
            // The data first, then what is known about it: after a crash in between, the difference is found again.
            // The other way round, changes just received would look like deletions by the user.
            storage::save(&self.dir, &data)?;
            // All of them: what is missing after a start counts as deleted, on every device.
            storage::write_atomic(&self.dir.join(storage::CHATS_FILE), &serde_json::to_vec(&chats)?)?;
            keep::write(&self.dir, keep::PHONE_FILE, &phone)?;
            if let Some(r) = &replica {
                keep::write(&self.dir, keep::SYNC_FILE, r)?;
            }
            Ok(())
        };
        let failed = write().err().map(|e| trf!("Speichern fehlgeschlagen: {e:#}", "Saving failed: {e:#}"));
        let changed = {
            let mut i = self.lock();
            let changed = i.sync.save_error != failed;
            i.sync.save_error = failed;
            changed
        };
        if changed {
            self.observer.sync_changed();
        }
        if !known || replica.is_some_and(|r| !r.outbox.is_empty()) {
            self.local_change.notify_one();
        }
    }
}
