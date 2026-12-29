//! Pairing this PC with a gateway and keeping its palace in step with the other devices.
//!
//! The palace itself stays with the app, on its own thread. What arrives from other devices is therefore handed over
//! as [`ToApp::Incoming`] and laid over the state on screen there ([`Devices::take_in`]), so that nothing typed in
//! the meantime is lost. What belongs to the pairing lies in the app's own folder, never in the data folder: that one
//! may be shared by several PCs.

pub mod keys;

use crate::model::{ChatsFile, MindpalaceData};
use crate::storage;
use crate::time::now_ms;
use crate::undo::History;
use keys::Secrets;
use mindpalace_link::proto::{ErrorCode, Event};
use mindpalace_link::sync::{Side, round};
use mindpalace_link::ticket::palace_id;
use mindpalace_link::{Gateway, Link, LinkError, Ticket, net};
use mindpalace_sync::{Change, PalaceKey, Replica, normalize};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

const PALACE_KEY: &str = "palace";
const DEVICE_KEY: &str = "device";
const PAIRING_FILE: &str = "pairing.json";
const REPLICA_FILE: &str = "replica.json";

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Status {
    /// Not paired.
    #[default]
    Off,
    /// The other device still has to agree.
    WaitingForApproval,
    Connecting,
    Current,
    Offline(String),
    /// Removed at the gateway, or the key does not fit: only pairing again helps.
    Lost(String),
    /// Unusually many entries are missing here; shall that go to the other devices?
    AskAboutLoss { gone: usize, total: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// ms
    pub seen: i64,
    pub waiting: bool,
    pub this: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct View {
    pub status: Status,
    /// ms; 0 = never
    pub last_sync: i64,
    pub devices: Vec<Device>,
    /// None without a connection, true without a detour over a relay.
    pub direct: Option<bool>,
    /// Changes not sent yet.
    pub pending: usize,
    pub save_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paired {
    /// First device of a new palace: show the recovery key now.
    First,
    /// Recovered with its key.
    Recovered,
    /// Has to be confirmed on the device that showed the code.
    Waiting,
}

/// What a pasted code is good for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeKind {
    /// From a device that is already paired: this PC joins its palace.
    Joins,
    /// An invitation or a team code: starts an area of one's own.
    Starts,
}

pub fn read_code(text: &str) -> Option<CodeKind> {
    Ticket::parse(text).map(|t| if t.key.is_some() { CodeKind::Joins } else { CodeKind::Starts })
}

/// A state of the palace on its way to the disk.
pub struct Snapshot {
    pub folder: PathBuf,
    pub data: MindpalaceData,
    pub chats: ChatsFile,
    pub mirror: bool,
    /// Which of two snapshots is newer.
    seq: u64,
    /// How often something from outside had been laid over the state by then.
    epoch: u64,
}

/// Changes of other devices, to be passed to [`Devices::take_in`].
pub struct Incoming {
    changes: Vec<Change>,
    cursor: u64,
    generation: u64,
    done: std::sync::mpsc::Sender<Snapshot>,
}

pub enum ToApp {
    /// `view()` has news.
    News,
    /// The state on screen has to be looked at: save it.
    Save,
    Incoming(Incoming),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Pairing {
    gateway: Option<Gateway>,
    /// The code still to be confirmed on the other device.
    waiting: Option<String>,
    device_name: String,
    last_sync: i64,
    /// The data folder the replica describes.
    folder: Option<PathBuf>,
}

#[derive(Default)]
struct Inner {
    pairing: Pairing,
    /// Only once the pairing is complete and a data folder is open.
    replica: Option<Replica>,
    /// The data folder that is open; None while there is none, or while its data could not be read.
    folder: Option<PathBuf>,
    view: View,
    ask: Option<(usize, usize)>,
    /// The user has agreed to an unusually large deletion.
    loss_agreed: bool,
    epoch: u64,
    /// Which replica this is: a round begun with another one must not touch it.
    generation: u64,
}

impl Inner {
    fn paired(&self) -> bool {
        self.pairing.gateway.is_some() && self.pairing.waiting.is_none()
    }

    /// Notes what the user has changed since the last look, for the other devices. Stops when so much is missing that
    /// the user should be asked first.
    fn observe(&mut self, data: &MindpalaceData, chats: &ChatsFile) {
        let Some(r) = &mut self.replica else { return };
        let loss = r.loss(data);
        if !self.loss_agreed && loss.is_unusual() {
            self.ask = Some((loss.gone, loss.total));
            return;
        }
        (self.ask, self.loss_agreed) = (None, false);
        r.observe(data, chats, &self.pairing.device_name, now_ms());
    }

    /// A different palace or pairing from here on.
    fn turn_over(&mut self) {
        self.epoch += 1;
        self.generation += 1;
        self.replica = None;
        self.ask = None;
    }
}

pub struct Devices {
    /// The app's own folder for the pairing.
    dir: PathBuf,
    this: Weak<Devices>,
    secrets: Arc<dyn Secrets>,
    inner: Mutex<Inner>,
    app: UnboundedSender<ToApp>,
    seq: AtomicU64,
    /// Held while writing to the data folder: the number of the newest state there.
    written: Mutex<u64>,
    link: tokio::sync::Mutex<Option<Arc<Link>>>,
    task: Mutex<Option<JoinHandle<()>>>,
    round: tokio::sync::Mutex<()>,
    local_change: tokio::sync::Notify,
}

fn runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("mindpalace-net").enable_all().build().expect("threads"))
}

fn current() -> &'static Mutex<Weak<Devices>> {
    static C: OnceLock<Mutex<Weak<Devices>>> = OnceLock::new();
    C.get_or_init(Mutex::default)
}

/// Runs network work on threads of its own, whoever calls and on whatever executor.
async fn on_net<T: Send + 'static>(f: impl Future<Output = Result<T, String>> + Send + 'static) -> Result<T, String> {
    runtime().spawn(f).await.map_err(|e| e.to_string())?
}

fn text(e: LinkError) -> String {
    e.to_string()
}

fn not_paired() -> String {
    tr!("Dieser PC ist nicht gekoppelt.", "This PC is not paired.").into()
}

/// Short and new for every start from scratch: two stamps of one name must never mean different values.
fn replica_name(secret: &[u8; 32]) -> String {
    let device: String = net::device_id(secret).chars().take(12).collect();
    format!("{device}-{}", crate::model::uid().chars().filter(char::is_ascii_alphanumeric).take(4).collect::<String>())
}

fn read_json<T: serde::de::DeserializeOwned>(file: &Path) -> Option<T> {
    let bytes = std::fs::read(file).ok()?;
    serde_json::from_slice(&bytes).map_err(|_| std::fs::rename(file, file.with_extension("damaged"))).ok()
}

/// The name other devices see for this PC unless the user chooses one.
pub fn computer_name() -> String {
    std::env::var("COMPUTERNAME").ok().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "PC".into())
}

impl Devices {
    /// `dir`: the folder for the pairing. The receiver belongs to the thread that owns the palace.
    pub fn open(dir: PathBuf, secrets: Arc<dyn Secrets>) -> (Arc<Self>, UnboundedReceiver<ToApp>) {
        let pairing: Pairing = read_json(&dir.join(PAIRING_FILE)).unwrap_or_default();
        let status = match &pairing {
            Pairing { gateway: None, .. } => Status::Off,
            Pairing { waiting: Some(_), .. } => Status::WaitingForApproval,
            _ => Status::Connecting,
        };
        let view = View { status, last_sync: pairing.last_sync, ..Default::default() };
        let (app, rx) = unbounded_channel();
        let this = Arc::new_cyclic(|this| Self {
            dir,
            this: this.clone(),
            secrets,
            inner: Mutex::new(Inner { pairing, view, ..Default::default() }),
            app,
            seq: AtomicU64::new(1),
            written: Mutex::default(),
            link: Default::default(),
            task: Mutex::default(),
            round: Default::default(),
            local_change: Default::default(),
        });
        this.make_current();
        (this, rx)
    }

    /// The pairing whose AI `ask_ai` uses; the one opened last unless said otherwise.
    pub fn make_current(&self) {
        *current().lock().unwrap_or_else(|e| e.into_inner()) = self.this.clone();
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn tell(&self, m: ToApp) -> bool {
        self.app.send(m).is_ok()
    }

    pub fn view(&self) -> View {
        let i = self.lock();
        View { last_sync: i.pairing.last_sync, pending: i.replica.as_ref().map_or(0, |r| r.outbox.len()), ..i.view.clone() }
    }

    /// Whether changes have to be recorded for other devices.
    pub fn is_paired(&self) -> bool {
        self.lock().paired()
    }

    // ---- the palace ----

    /// The app has opened a data folder and read it without an error. Starts syncing if this PC is paired.
    pub fn use_folder(&self, folder: &Path, data: &mut MindpalaceData) {
        self.stop();
        let paired = {
            let mut i = self.lock();
            i.turn_over();
            i.folder = Some(folder.to_path_buf());
            if i.paired() {
                normalize(data);
                // Another folder is another palace. Compared with what is known of the old one, everything would look
                // deleted; seen for the first time, both simply come together.
                if i.pairing.folder.as_deref() == Some(folder) {
                    i.replica = read_json(&self.dir.join(REPLICA_FILE));
                }
                self.fresh_replica(&mut i);
            }
            i.paired()
        };
        if paired {
            self.tell(ToApp::Save);
        }
        self.start();
    }

    /// No data folder, or one that could not be read: an empty screen must not reach the other devices.
    pub fn leave_folder(&self) {
        self.stop();
        let mut i = self.lock();
        i.turn_over();
        i.folder = None;
    }

    fn fresh_replica(&self, i: &mut Inner) {
        if i.replica.is_none()
            && let (Some(s), Some(f)) = (self.device_secret(), i.folder.clone())
        {
            i.replica = Some(Replica::new(replica_name(&s)));
            i.pairing.folder = Some(f);
            self.write_pairing(&i.pairing);
        }
    }

    fn write_pairing(&self, p: &Pairing) {
        let write = || -> anyhow::Result<()> {
            std::fs::create_dir_all(&self.dir)?;
            storage::write_atomic(&self.dir.join(PAIRING_FILE), &serde_json::to_vec_pretty(p)?)
        };
        if let Err(e) = write() {
            eprintln!("[devices] pairing not saved: {e:#}");
        }
    }

    /// The state on screen, to be saved with `save` on another thread.
    pub fn snapshot(&self, folder: PathBuf, data: &MindpalaceData, chats: &ChatsFile, mirror: bool) -> Snapshot {
        Snapshot { folder, data: data.clone(), chats: chats.clone(), mirror, seq: self.seq.fetch_add(1, Ordering::Relaxed), epoch: self.lock().epoch }
    }

    /// Writes a state to the data folder and notes for the other devices what has changed.
    pub fn save(&self, s: Snapshot) -> anyhow::Result<()> {
        let mut written = self.written.lock().unwrap_or_else(|e| e.into_inner());
        if s.seq < *written {
            return Ok(());
        }
        let (replica, asked) = {
            let mut i = self.lock();
            let here = i.folder.as_deref() == Some(&s.folder);
            if here && i.replica.is_some() && i.epoch != s.epoch {
                // Overtaken by changes from outside, which already contain it. Compared with those, this state would
                // look like taking them back.
                return Ok(());
            }
            let before = i.ask;
            if here {
                i.observe(&s.data, &s.chats);
            }
            (i.replica.clone().filter(|_| here), before != i.ask)
        };
        // The data first, then what is known about it: after a crash in between, the difference is found again. The
        // other way round, changes just received would look like deletions by the user.
        storage::save_all(&s.folder, &s.data, s.mirror)?;
        if let Some(r) = &replica {
            crate::chat::save_chats(&s.folder, &s.chats)?;
            storage::write_atomic(&self.dir.join(REPLICA_FILE), &serde_json::to_vec(r)?)?;
        }
        *written = s.seq;
        drop(written);
        if asked || replica.is_some_and(|r| !r.outbox.is_empty()) {
            self.local_change.notify_one();
        }
        Ok(())
    }

    /// Notes on disk what has been sent and fetched. Outside of a save the data there is never behind it.
    fn save_replica(&self) {
        let _one = self.written.lock().unwrap_or_else(|e| e.into_inner());
        let Some(r) = self.lock().replica.clone() else { return };
        let write = || -> anyhow::Result<()> { storage::write_atomic(&self.dir.join(REPLICA_FILE), &serde_json::to_vec(&r)?) };
        // without it the same is sent once more, which does no harm
        if let Err(e) = write() {
            eprintln!("[devices] sync state not saved: {e:#}");
        }
    }

    /// Chats on their own, for a PC that is not paired.
    pub fn save_chats(&self, folder: &Path, chats: &ChatsFile) -> anyhow::Result<()> {
        let _one = self.written.lock().unwrap_or_else(|e| e.into_inner());
        crate::chat::save_chats(folder, chats)
    }

    /// Lays changes of other devices over the palace, on the thread it belongs to. False when there is nothing to
    /// lay them over any more.
    pub fn take_in(&self, inc: Incoming, data: &mut MindpalaceData, chats: &mut ChatsFile, undo: &mut History, mirror: bool) -> bool {
        let snapshot = {
            let mut i = self.lock();
            let Some(folder) = i.folder.clone().filter(|_| i.replica.is_some() && i.generation == inc.generation) else { return false };
            normalize(data);
            // the user's latest edits have to be known before others are laid over them
            i.observe(data, chats);
            if i.ask.is_some() {
                return false;
            }
            i.epoch += 1;
            let Some(r) = &mut i.replica else { return false };
            r.apply(inc.changes, now_ms());
            r.cursor = inc.cursor;
            undo.outside_change(data);
            (*data, *chats) = r.data(data, chats);
            Snapshot { folder, data: data.clone(), chats: chats.clone(), mirror, seq: self.seq.fetch_add(1, Ordering::Relaxed), epoch: i.epoch }
        };
        inc.done.send(snapshot).is_ok()
    }

    /// Answers `AskAboutLoss` with no: the entries come back.
    pub fn bring_back(&self, data: &mut MindpalaceData, chats: &mut ChatsFile, undo: &mut History) {
        let mut i = self.lock();
        if let Some(r) = &i.replica {
            undo.outside_change(data);
            (*data, *chats) = r.data(data, chats);
        }
        i.ask = None;
        i.epoch += 1;
        drop(i);
        self.tell(ToApp::Save);
        self.local_change.notify_one();
    }

    /// Answers `AskAboutLoss` with yes: the deletions go to the other devices.
    pub fn agree_to_loss(&self) {
        self.lock().loss_agreed = true;
        self.tell(ToApp::Save);
    }

    // ---- pairing ----

    fn device_secret(&self) -> Option<[u8; 32]> {
        self.secrets.read(DEVICE_KEY)?.try_into().ok()
    }

    fn palace_key(&self) -> Option<PalaceKey> {
        PalaceKey::from_bytes(&self.secrets.read(PALACE_KEY)?)
    }

    /// Pairs with an invitation, a team code or the code of another device. `now`: the state on screen, of which a
    /// copy is set aside first. `recovery`: the recovery key, to get an existing palace back.
    pub async fn pair(self: &Arc<Self>, code: String, device_name: String, recovery: Option<String>, now: Snapshot) -> Result<Paired, String> {
        let this = self.clone();
        on_net(async move { this.pair_now(&code, &device_name, recovery, now).await }).await
    }

    async fn pair_now(&self, code: &str, device_name: &str, recovery: Option<String>, now: Snapshot) -> Result<Paired, String> {
        let t = Ticket::parse(code).ok_or(tr!("Der Code ist unvollständig oder kein Code von Mindpalace.", "The code is incomplete or not one of Mindpalace's."))?;
        // one at a time, and never while a round is running
        let _one = self.round.lock().await;
        {
            let i = self.lock();
            if i.pairing.gateway.is_some() {
                return Err(tr!("Dieser PC ist schon gekoppelt. Trenne ihn zuerst.", "This PC is already paired. Unpair it first.").into());
            }
            if i.folder.is_none() {
                return Err(tr!("Der Datenordner ist nicht geöffnet.", "The data folder is not open.").into());
            }
        }
        let recovery = recovery.filter(|r| !r.trim().is_empty());
        let (joins, recovers) = (t.key.is_some(), recovery.is_some());
        let key = match (t.key, recovery) {
            (Some(k), _) => k,
            (None, Some(r)) => PalaceKey::from_recovery_text(&r).ok_or(tr!("Der Wiederherstellungsschlüssel stimmt nicht. Bitte prüfe ihn auf Tippfehler.", "The recovery key is not correct. Please check it for typos."))?,
            (None, None) => PalaceKey::generate(),
        };
        self.keep_copy(now)?;
        let secret = net::new_secret();
        let name = Some(device_name.trim()).filter(|n| !n.is_empty()).map_or_else(computer_name, String::from);
        // stored before the gateway knows this PC: a key that cannot be kept must not start a palace
        if !self.secrets.write(DEVICE_KEY, Some(&secret)) || !self.secrets.write(PALACE_KEY, Some(key.bytes())) {
            self.forget_keys();
            return Err(tr!("Windows konnte die Schlüssel nicht geschützt ablegen.", "Windows could not store the keys safely.").into());
        }
        let connect = async {
            let link = Link::new(&secret, t.gateway.clone()).await?;
            let done = if joins {
                link.join(&t.code, &palace_id(&key), &name).await
            } else {
                link.redeem(&t.code, &palace_id(&key), &name).await.map(|()| true)
            };
            match done {
                Ok(d) => Ok((link, d)),
                Err(e) => {
                    link.close().await;
                    Err(e)
                }
            }
        };
        let (link, done) = connect.await.map_err(|e: LinkError| {
            self.forget_keys();
            text(e)
        })?;
        *self.link.lock().await = Some(Arc::new(link));
        {
            let mut i = self.lock();
            i.pairing = Pairing { gateway: Some(t.gateway), waiting: (!done).then_some(t.code), device_name: name, ..Default::default() };
            i.view = View { status: if done { Status::Connecting } else { Status::WaitingForApproval }, ..Default::default() };
            i.turn_over();
            self.write_pairing(&i.pairing);
            if done {
                self.fresh_replica(&mut i);
            }
        }
        self.tell(ToApp::Save);
        self.tell(ToApp::News);
        self.start();
        Ok(match (joins, recovers) {
            (true, _) => Paired::Waiting,
            (_, true) => Paired::Recovered,
            _ => Paired::First,
        })
    }

    fn forget_keys(&self) {
        self.secrets.write(PALACE_KEY, None);
        self.secrets.write(DEVICE_KEY, None);
    }

    /// Sets a copy of the palace aside before something large happens to it.
    fn keep_copy(&self, now: Snapshot) -> Result<(), String> {
        let (folder, chats, at) = (now.folder.clone(), now.chats.clone(), now_ms());
        let write = || -> anyhow::Result<()> {
            // creates the folder if need be
            self.save(now)?;
            self.save_chats(&folder, &chats)?;
            let backups = folder.join(storage::BACKUP_DIR);
            std::fs::create_dir_all(&backups)?;
            std::fs::copy(storage::data_file(&folder), backups.join(format!("before-pairing-{at}.json")))?;
            std::fs::copy(folder.join(storage::CHATS_FILE), backups.join(format!("before-pairing-{at}-chats.json")))?;
            Ok(())
        };
        write().map_err(|e| trf!("Die Sicherung vor dem Koppeln ist fehlgeschlagen: {e:#}", "The backup before pairing failed: {e:#}"))
    }

    /// To write down: whoever has it can read the palace, without it nobody can bring it back.
    pub fn recovery_key(&self) -> Option<String> {
        self.palace_key().map(|k| k.recovery_text())
    }

    /// A code for one more device and the seconds it is valid. It contains the key of the palace: whoever
    /// photographs it could read along.
    pub async fn new_device_code(self: &Arc<Self>) -> Result<(String, u64), String> {
        let this = self.clone();
        on_net(async move {
            let key = this.palace_key().ok_or_else(not_paired)?;
            let gateway = this.lock().pairing.gateway.clone().ok_or_else(not_paired)?;
            let (code, seconds) = this.link().await?.new_code().await.map_err(text)?;
            Ok((Ticket { gateway, code, key: Some(key) }.to_text(), seconds))
        })
        .await
    }

    pub async fn decide_device(self: &Arc<Self>, device: String, accept: bool) -> Result<(), String> {
        let this = self.clone();
        on_net(async move {
            this.link().await?.decide(&device, accept).await.map_err(text)?;
            this.refresh_devices().await
        })
        .await
    }

    pub async fn remove_device(self: &Arc<Self>, device: String) -> Result<(), String> {
        let this = self.clone();
        on_net(async move {
            this.link().await?.revoke(&device).await.map_err(text)?;
            this.refresh_devices().await
        })
        .await
    }

    /// After a device was lost: a new key for the palace. All other devices have to be paired again.
    pub async fn renew_key(self: &Arc<Self>) -> Result<(), String> {
        let this = self.clone();
        on_net(async move {
            let key = PalaceKey::generate();
            let link = this.link().await?;
            // nobody may write with the old key in between
            let _one = this.round.lock().await;
            link.rekey(&palace_id(&key)).await.map_err(text)?;
            if !this.secrets.write(PALACE_KEY, Some(key.bytes())) {
                return Err(tr!("Der neue Schlüssel lässt sich nicht speichern.", "The new key can't be stored.").into());
            }
            if let Some(r) = &mut this.lock().replica {
                r.outbox = r.snapshot();
                r.cursor = 0;
            }
            this.tell(ToApp::Save);
            this.local_change.notify_one();
            Ok(())
        })
        .await
    }

    /// Ends the pairing. The palace stays on this PC. `everywhere`: also deletes what the gateway holds, for all
    /// devices.
    pub async fn unpair(self: &Arc<Self>, everywhere: bool) -> Result<(), String> {
        let this = self.clone();
        on_net(async move {
            // first, or it would still report that the gateway has let this device go
            this.stop();
            if let Ok(link) = this.link().await {
                let me = this.device_secret().map(|s| net::device_id(&s)).unwrap_or_default();
                let res = if everywhere { link.forget().await } else { link.revoke(&me).await };
                // offline: it is enough that this device forgets its keys, unless the data was to be deleted
                if everywhere && let Err(e) = res {
                    this.start();
                    return Err(text(e));
                }
            } else if everywhere {
                this.start();
                return Err(tr!("Das Gateway ist nicht erreichbar.", "The gateway can't be reached.").into());
            }
            if let Some(l) = this.link.lock().await.take() {
                runtime().spawn(async move { l.close().await });
            }
            {
                let mut i = this.lock();
                *i = Inner { folder: i.folder.take(), epoch: i.epoch + 1, generation: i.generation + 1, ..Default::default() };
            }
            this.forget_keys();
            for f in [PAIRING_FILE, REPLICA_FILE] {
                std::fs::remove_file(this.dir.join(f)).ok();
            }
            this.tell(ToApp::News);
            Ok(())
        })
        .await
    }

    // ---- staying in step ----

    /// Stays connected while the app is open.
    pub fn start(&self) {
        {
            let i = self.lock();
            if i.pairing.gateway.is_none() || i.folder.is_none() {
                return;
            }
        }
        let mut t = self.task.lock().unwrap_or_else(|e| e.into_inner());
        if t.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        let this = self.this.clone();
        *t = Some(runtime().spawn(async move {
            if let Some(d) = this.upgrade() {
                d.stay_in_step().await;
            }
        }));
    }

    pub fn stop(&self) {
        if let Some(t) = self.task.lock().unwrap_or_else(|e| e.into_inner()).take() {
            t.abort();
        }
    }

    /// Tries right away instead of waiting for the next attempt.
    pub fn try_now(&self) {
        self.start();
        let this = self.this.clone();
        runtime().spawn(async move {
            let Some(d) = this.upgrade() else { return };
            let link = d.link.lock().await.clone();
            if let Some(l) = link {
                l.network_changed().await;
            }
            d.local_change.notify_one();
        });
    }

    async fn link(&self) -> Result<Arc<Link>, String> {
        let mut slot = self.link.lock().await;
        if let Some(l) = &*slot {
            return Ok(l.clone());
        }
        let gateway = self.lock().pairing.gateway.clone().ok_or_else(not_paired)?;
        let secret = self.device_secret().ok_or(tr!(
            "Der Schlüssel dieses PCs fehlt, etwa nach dem Wechsel des Windows-Kontos. Bitte neu koppeln.",
            "This PC's key is missing, for example after changing the Windows account. Please pair again."
        ))?;
        let l = Arc::new(Link::new(&secret, gateway).await.map_err(text)?);
        *slot = Some(l.clone());
        Ok(l)
    }

    fn set_status(&self, status: Status) {
        {
            let mut i = self.lock();
            // a last report can arrive after the pairing has ended
            if i.view.status == status || i.pairing.gateway.is_none() {
                return;
            }
            i.view.status = status;
        }
        self.tell(ToApp::News);
    }

    async fn refresh_devices(&self) -> Result<(), String> {
        let link = self.link().await?;
        let list = link.devices().await.map_err(text)?;
        let direct = link.is_direct().await;
        {
            let mut i = self.lock();
            if i.pairing.gateway.is_none() {
                return Ok(());
            }
            i.view.direct = direct;
            i.view.devices = list.into_iter().map(|d| Device { id: d.id, name: d.name, seen: d.seen * 1000, waiting: d.waiting, this: d.this }).collect();
        }
        self.tell(ToApp::News);
        Ok(())
    }

    /// Err(None): the user has to be asked first.
    async fn exchange(self: &Arc<Self>) -> Result<(), Option<LinkError>> {
        let _one = self.round.lock().await;
        let (ask, generation) = {
            let i = self.lock();
            (i.ask, i.generation)
        };
        if let Some((gone, total)) = ask {
            self.set_status(Status::AskAboutLoss { gone, total });
            return Err(None);
        }
        let key = self.palace_key().ok_or_else(|| LinkError::Key(tr!("Der Schlüssel deiner Daten fehlt auf diesem PC. Bitte neu koppeln.", "The key to your data is missing on this PC. Please pair again.").into()))?;
        let link = self.link().await.map_err(LinkError::Offline)?;
        round(&link, &key, &PcSide { devices: self.clone(), generation }).await?;
        {
            let mut i = self.lock();
            i.pairing.last_sync = now_ms();
            self.write_pairing(&i.pairing);
        }
        self.set_status(Status::Current);
        self.tell(ToApp::News);
        let this = self.clone();
        tokio::task::spawn_blocking(move || this.save_replica()).await.ok();
        Ok(())
    }

    /// Asks until the other device has decided. False when the pairing has failed.
    async fn wait_for_approval(&self) -> bool {
        loop {
            let (code, name) = {
                let i = self.lock();
                (i.pairing.waiting.clone(), i.pairing.device_name.clone())
            };
            let Some(code) = code else { return true };
            let (Some(key), Ok(link)) = (self.palace_key(), self.link().await) else {
                self.set_status(Status::Lost(not_paired()));
                return false;
            };
            match link.join(&code, &palace_id(&key), &name).await {
                Ok(true) => {
                    {
                        let mut i = self.lock();
                        i.pairing.waiting = None;
                        i.turn_over();
                        self.write_pairing(&i.pairing);
                        self.fresh_replica(&mut i);
                    }
                    self.tell(ToApp::Save);
                    return true;
                }
                Ok(false) => self.set_status(Status::WaitingForApproval),
                Err(LinkError::Refused { .. }) => {
                    self.set_status(Status::Lost(tr!("Die Kopplung wurde abgelehnt oder der Code ist abgelaufen.", "The pairing was declined or the code has expired.").into()));
                    return false;
                }
                Err(e) => self.set_status(Status::Offline(text(e))),
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    async fn stay_in_step(self: Arc<Self>) {
        if !self.wait_for_approval().await {
            return;
        }
        let mut pause = 1;
        loop {
            if !matches!(self.lock().view.status, Status::Offline(_)) {
                self.set_status(Status::Connecting);
            }
            let Err(e) = self.connected(&mut pause).await;
            match e {
                None => {
                    // the answer to the question comes in as a change
                    self.local_change.notified().await;
                    continue;
                }
                Some(LinkError::Key(reason)) => return self.set_status(Status::Lost(reason)),
                Some(e) if e.code() == Some(ErrorCode::NotPaired) => return self.set_status(Status::Lost(text(e))),
                Some(e) => {
                    self.lock().view.direct = None;
                    self.set_status(Status::Offline(text(e)));
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(pause)) => {}
                _ = self.local_change.notified() => {}
            }
            pause = (pause * 2).min(60);
        }
    }

    /// Exchanges, then listens for news from both sides until the connection breaks.
    async fn connected(self: &Arc<Self>, pause: &mut u64) -> Result<std::convert::Infallible, Option<LinkError>> {
        self.exchange().await?;
        *pause = 1;
        self.refresh_devices().await.ok();
        let link = self.link().await.map_err(LinkError::Offline)?;
        let (tx, mut rx) = unbounded_channel();
        let watch = link.watch(|e| {
            tx.send(e).ok();
        });
        tokio::pin!(watch);
        loop {
            tokio::select! {
                e = &mut watch => return Err(Some(e)),
                Some(e) = rx.recv() => match e {
                    Event::Changes(n) => {
                        let have = self.lock().replica.as_ref().map_or(0, |r| r.cursor);
                        if n > have {
                            self.exchange().await?;
                        }
                    }
                    Event::Devices => drop(self.refresh_devices().await),
                },
                _ = self.local_change.notified() => {
                    let due = {
                        let i = self.lock();
                        i.ask.is_some() || i.replica.as_ref().is_some_and(|r| !r.outbox.is_empty())
                    };
                    if due {
                        self.exchange().await?;
                    }
                }
            }
        }
    }

    // ---- AI ----

    /// The models the gateway offers; the first is its default. Err when it has no AI or cannot be reached.
    pub async fn ai_models(self: &Arc<Self>) -> Result<Vec<String>, String> {
        let this = self.clone();
        on_net(async move {
            let (ready, default, mut models) = this.link().await?.ai_info().await.map_err(text)?;
            if !ready {
                return Err(tr!("Am Gateway ist keine KI eingerichtet.", "No AI is set up at the gateway.").into());
            }
            if !default.is_empty() {
                models.retain(|m| *m != default);
                models.insert(0, default);
            }
            Ok(models)
        })
        .await
    }
}

fn here() -> Result<Arc<Devices>, String> {
    let d = current().lock().unwrap_or_else(|e| e.into_inner()).upgrade();
    d.filter(|d| d.is_paired()).ok_or_else(not_paired)
}

/// Asks the AI behind the gateway and waits for the answer. Not for the app's own thread.
pub fn ask_ai(task: &str, prompt: &str, schema: &Value, model: Option<&str>) -> Result<(Value, Option<String>), String> {
    let d = here()?;
    let (task, prompt, schema, model) = (task.to_string(), prompt.to_string(), schema.to_string(), model.map(String::from));
    runtime().block_on(on_net(async move {
        let (json, used) = d.link().await?.ai(&task, &prompt, &schema, model.as_deref()).await.map_err(text)?;
        let v = serde_json::from_str(&json).map_err(|_| tr!("Die KI des Gateways lieferte keine auswertbare Antwort.", "The gateway's AI did not return a usable response."))?;
        Ok((v, used))
    }))
}

/// `ai_models` for threads that may wait.
pub fn ai_models_now() -> Result<Vec<String>, String> {
    let d = here()?;
    runtime().block_on(d.ai_models())
}

/// The palace during one round.
struct PcSide {
    devices: Arc<Devices>,
    generation: u64,
}

impl PcSide {
    /// Nothing, once the replica is no longer the one the round began with; the round is being stopped then.
    fn with<R: Default>(&self, f: impl FnOnce(&mut Replica) -> R) -> R {
        let mut i = self.devices.lock();
        let same = i.generation == self.generation;
        i.replica.as_mut().filter(|_| same).map(f).unwrap_or_default()
    }
}

impl Side for PcSide {
    fn cursor(&self) -> u64 {
        self.with(|r| r.cursor)
    }
    fn outbox(&self, max: usize) -> Vec<Change> {
        self.with(|r| r.outbox.iter().take(max).cloned().collect())
    }
    fn confirm(&self, n: usize) {
        self.with(|r| r.confirm(n))
    }
    fn receive(&self, changes: Vec<Change>, cursor: u64) {
        if changes.is_empty() {
            return self.with(|r| r.cursor = cursor);
        }
        let d = &self.devices;
        let (done, saved) = std::sync::mpsc::channel();
        let sent = d.tell(ToApp::Incoming(Incoming { changes, cursor, generation: self.generation, done }));
        if let Some(s) = tokio::task::block_in_place(|| if sent { saved.recv().ok() } else { None }) {
            let error = d.save(s).err().map(|e| trf!("Speichern fehlgeschlagen: {e:#}", "Couldn't save: {e:#}"));
            d.lock().view.save_error = error;
            return;
        }
        // Not taken in: this round is over. Whoever has replaced the replica has also stopped it.
        let (same, ask) = {
            let i = d.lock();
            (i.generation == self.generation, i.ask.is_some())
        };
        if same {
            d.stop();
            if ask {
                // the next round begins with the question
                d.start();
            }
        }
    }
    fn everything(&self) -> Vec<Change> {
        self.with(|r| r.snapshot())
    }
    fn owner(&self) -> String {
        self.with(|r| r.owner())
    }
    fn start_over(&self) {
        self.with(|r| {
            r.outbox = r.snapshot();
            r.cursor = 0;
        })
    }
}
