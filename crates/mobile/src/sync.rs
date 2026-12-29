//! Pairing and keeping in step with the other devices.

use crate::keep::{AiRoute, Pairing, Phone};
use crate::palace::{Palace, PalaceError, runtime};
use mindpalace_link::proto::{ErrorCode, Event};
use mindpalace_link::sync::{Side, round};
use mindpalace_link::ticket::palace_id;
use mindpalace_link::{Link, LinkError, Ticket, net};
use mindpalace_palace::time::now_ms;
use mindpalace_sync::{Change, PalaceKey, Replica};
use std::sync::Arc;
use std::time::Duration;

const PALACE_KEY: &str = "palace-key";
const DEVICE_KEY: &str = "device-key";

#[derive(Debug, Clone, PartialEq, Default, uniffi::Enum)]
pub enum SyncStatus {
    /// Not paired.
    #[default]
    Off,
    /// The other device still has to agree.
    WaitingForApproval,
    Connecting,
    Current,
    Offline { reason: String },
    /// Removed at the gateway, or the key does not fit: only pairing again helps.
    Lost { reason: String },
    /// Unusually many entries are missing here; shall that go to the other devices?
    AskAboutLoss { gone: u32, total: u32 },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    /// ms
    pub seen: i64,
    pub waiting: bool,
    pub this: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SyncView {
    pub status: SyncStatus,
    pub last_sync: i64,
    pub devices: Vec<DeviceView>,
    /// None without a connection, true without a detour over a relay.
    pub direct: Option<bool>,
    /// Changes not sent yet.
    pub pending: u32,
    pub save_error: Option<String>,
    /// Why files do not get to the other devices.
    pub files_problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PairingCode {
    pub text: String,
    pub seconds: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Paired {
    /// First device of a new palace: show the recovery key now.
    First,
    /// Recovered with its key.
    Recovered,
    /// Has to be confirmed on the device that showed the code.
    Waiting,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CodeInfo {
    /// The code of a paired device; false for an operator's invitation.
    pub joins: bool,
}

#[derive(Default)]
pub(crate) struct SyncState {
    status: SyncStatus,
    devices: Vec<DeviceView>,
    direct: Option<bool>,
    pub save_error: Option<String>,
}

impl SyncState {
    pub fn at_start(phone: &Phone) -> Self {
        let status = match &phone.pairing {
            Pairing { gateway: None, .. } => SyncStatus::Off,
            Pairing { waiting: Some(_), .. } => SyncStatus::WaitingForApproval,
            _ => SyncStatus::Connecting,
        };
        Self { status, ..Default::default() }
    }
}

struct PhoneSide(Arc<Palace>);

impl Side for PhoneSide {
    fn cursor(&self) -> u64 {
        self.0.lock().replica.as_ref().map_or(0, |r| r.cursor)
    }
    fn outbox(&self, max: usize) -> Vec<Change> {
        self.0.lock().replica.as_ref().map_or(vec![], |r| r.outbox.iter().take(max).cloned().collect())
    }
    fn confirm(&self, n: usize) {
        if let Some(r) = &mut self.0.lock().replica {
            r.confirm(n);
        }
    }
    fn receive(&self, changes: Vec<Change>, cursor: u64) {
        let any = !changes.is_empty();
        {
            let mut i = self.0.lock();
            // the user's latest edits have to be known before others are laid over them
            i.observe();
            let i = &mut *i;
            let Some(r) = &mut i.replica else { return };
            r.apply(changes, now_ms());
            r.cursor = cursor;
            if any {
                (i.data, i.chats) = r.data(&i.data, &i.chats);
            }
        }
        if any {
            self.0.save();
            self.0.observer.changed();
        }
    }
    fn everything(&self) -> Vec<Change> {
        self.0.lock().replica.as_ref().map_or(vec![], Replica::snapshot)
    }
    fn owner(&self) -> String {
        self.0.lock().replica.as_ref().map(Replica::owner).unwrap_or_default()
    }
    fn start_over(&self) {
        if let Some(r) = &mut self.0.lock().replica {
            r.outbox = r.snapshot();
            r.cursor = 0;
        }
    }
}

pub(crate) fn not_paired() -> PalaceError {
    PalaceError::new(tr!("Dieses iPhone ist nicht gekoppelt.", "This iPhone is not paired."))
}

/// Runs network work on the core's own threads, whoever calls.
pub(crate) async fn on_net<T: Send + 'static>(f: impl Future<Output = Result<T, LinkError>> + Send + 'static) -> Result<T, PalaceError> {
    runtime().spawn(f).await.map_err(|e| PalaceError::new(e.to_string()))?.map_err(Into::into)
}

#[uniffi::export(async_runtime = "tokio")]
impl Palace {
    pub fn sync_view(&self) -> SyncView {
        let i = self.lock();
        SyncView {
            status: i.sync.status.clone(),
            last_sync: i.phone.pairing.last_sync,
            devices: i.sync.devices.clone(),
            direct: i.sync.direct,
            pending: i.replica.as_ref().map_or(0, |r| r.outbox.len() as u32),
            save_error: i.sync.save_error.clone(),
            files_problem: i.remote.problem.clone(),
        }
    }

    /// What a scanned or pasted text is; None when it is not a complete pairing code.
    pub fn read_code(&self, text: String) -> Option<CodeInfo> {
        Ticket::parse(&text).map(|t| CodeInfo { joins: t.key.is_some() })
    }

    /// Pairs with the code of the gateway's operator or of another device. `recovery`: the recovery key, to get an
    /// existing palace back with a new invitation.
    pub async fn pair(&self, code: String, device_name: String, recovery: Option<String>) -> Result<Paired, PalaceError> {
        let t = Ticket::parse(&code).ok_or_else(|| PalaceError::new(tr!("Der Code ist unvollständig oder kein Code von Mindpalace.", "The code is incomplete or not one of Mindpalace's.")))?;
        if self.lock().phone.pairing.gateway.is_some() {
            return Err(PalaceError::new(tr!("Dieses iPhone ist schon gekoppelt. Trenne es zuerst.", "This iPhone is already paired. Unpair it first.")));
        }
        let recovery = recovery.filter(|r| !r.trim().is_empty());
        let recovers = recovery.is_some();
        let joins = t.key.is_some();
        let key = match (t.key, recovery) {
            (Some(k), _) => k,
            (None, Some(r)) => PalaceKey::from_recovery_text(&r).ok_or_else(|| PalaceError::new(tr!("Der Wiederherstellungsschlüssel stimmt nicht. Bitte prüfe ihn auf Tippfehler.", "The recovery key is not correct. Please check it for typos.")))?,
            (None, None) => PalaceKey::generate(),
        };
        let secret = net::new_secret();
        let name = if device_name.trim().is_empty() { "iPhone".to_string() } else { device_name.trim().to_string() };
        let (gateway, id, n) = (t.gateway.clone(), palace_id(&key), name.clone());
        let ticket_code = t.code.clone();
        let (link, done) = on_net(async move {
            let link = Link::new(&secret, gateway).await?;
            let done = if joins {
                link.join(&t.code, &id, &n).await?
            } else {
                link.redeem(&t.code, &id, &n).await?;
                true
            };
            Ok((link, done))
        })
        .await?;
        if !self.secrets.write(DEVICE_KEY.into(), Some(secret.to_vec())) || !self.secrets.write(PALACE_KEY.into(), Some(key.bytes().to_vec())) {
            return Err(PalaceError::new(tr!("Die Schlüssel lassen sich nicht im Schlüsselbund speichern.", "The keys can't be stored in the keychain.")));
        }
        *self.link.lock().await = Some(Arc::new(link));
        self.keep_copy("before-pairing");
        {
            let mut i = self.lock();
            i.phone.pairing = Pairing { gateway: Some(t.gateway), waiting: (!done).then_some(ticket_code), device_name: name, ..Default::default() };
            i.sync = SyncState::at_start(&i.phone);
            if done {
                i.replica = Some(Replica::new(replica_name(&secret)));
            }
        }
        self.after_change();
        self.start_sync();
        Ok(match (joins, recovers) {
            (true, _) => Paired::Waiting,
            (_, true) => Paired::Recovered,
            _ => Paired::First,
        })
    }

    /// To write down: whoever has it can read the palace, without it nobody can bring it back.
    pub fn recovery_key(&self) -> Option<String> {
        self.palace_key().map(|k| k.recovery_text())
    }

    /// A code for one more device. It contains the key of the palace: whoever photographs it could read along.
    pub async fn new_device_code(&self) -> Result<PairingCode, PalaceError> {
        let key = self.palace_key().ok_or_else(not_paired)?;
        let gateway = self.lock().phone.pairing.gateway.clone().ok_or_else(not_paired)?;
        let link = self.link().await?;
        let (code, seconds) = on_net(async move { link.new_code().await }).await?;
        Ok(PairingCode { text: Ticket { gateway, code, key: Some(key) }.to_text(), seconds })
    }

    pub async fn decide_device(&self, device: String, accept: bool) -> Result<(), PalaceError> {
        let link = self.link().await?;
        on_net(async move { link.decide(&device, accept).await }).await?;
        self.refresh_devices().await
    }

    pub async fn remove_device(&self, device: String) -> Result<(), PalaceError> {
        let link = self.link().await?;
        on_net(async move { link.revoke(&device).await }).await?;
        self.refresh_devices().await
    }

    /// After a device was lost: a new key for the palace. All other devices have to be paired again.
    pub async fn renew_key(&self) -> Result<(), PalaceError> {
        let key = PalaceKey::generate();
        let id = palace_id(&key);
        let link = self.link().await?;
        // the gateway drops everything written with the old key
        self.fetch_all().await?;
        let _files = self.filing.lock().await;
        // nobody may write with the old key in between
        let _one = self.round.lock().await;
        on_net(async move { link.rekey(&id).await }).await?;
        if !self.secrets.write(PALACE_KEY.into(), Some(key.bytes().to_vec())) {
            return Err(PalaceError::new(tr!("Der neue Schlüssel lässt sich nicht im Schlüsselbund speichern.", "The new key can't be stored in the keychain.")));
        }
        if let Some(r) = &mut self.lock().replica {
            r.outbox = r.snapshot();
            r.cursor = 0;
        }
        self.lock().remote = Default::default();
        self.after_change();
        self.local_change.notify_one();
        Ok(())
    }

    /// Ends the pairing. The palace stays on this iPhone. `everywhere`: also deletes what the gateway holds, for all
    /// devices.
    pub async fn unpair(&self, everywhere: bool) -> Result<(), PalaceError> {
        // first, or it would still report that the gateway has let this device go
        self.stop_sync();
        // the palace stays here as a whole, so what lies only at the gateway comes along
        if let Err(e) = self.fetch_all().await
            && everywhere
        {
            self.start_sync();
            return Err(e);
        }
        if let Ok(link) = self.link().await {
            let me = self.secrets.read(DEVICE_KEY.into()).and_then(|s| Some(net::device_id(&s.try_into().ok()?))).unwrap_or_default();
            let res = on_net(async move { if everywhere { link.forget().await } else { link.revoke(&me).await } }).await;
            // offline: it is enough that this device forgets its keys, unless the data was to be deleted
            if everywhere && let Err(e) = res {
                self.start_sync();
                return Err(e);
            }
        }
        if let Some(l) = self.link.lock().await.take() {
            runtime().spawn(async move { l.close().await });
        }
        {
            let mut i = self.lock();
            i.phone.pairing = Pairing::default();
            i.replica = None;
            i.sync = SyncState::default();
            i.remote = Default::default();
            if i.phone.ai.route == AiRoute::Gateway {
                i.phone.ai.route = AiRoute::Off;
            }
        }
        self.secrets.write(PALACE_KEY.into(), None);
        self.secrets.write(DEVICE_KEY.into(), None);
        std::fs::remove_file(self.dir.join(crate::keep::SYNC_FILE)).ok();
        self.after_change();
        self.observer.sync_changed();
        Ok(())
    }

    /// Answers `AskAboutLoss`: passes the deletions on, or brings the entries back.
    pub fn answer_loss(&self, pass_on: bool) {
        {
            let mut i = self.lock();
            let i = &mut *i;
            if pass_on {
                i.loss_agreed = true;
            } else if let Some(r) = &i.replica {
                (i.data, i.chats) = r.data(&i.data, &i.chats);
                i.undo.clear();
            }
        }
        self.after_change();
        self.local_change.notify_one();
    }

    /// Stays connected while the app is open.
    pub fn start_sync(&self) {
        if self.lock().phone.pairing.gateway.is_none() {
            return;
        }
        let mut t = self.sync_task.lock().unwrap_or_else(|e| e.into_inner());
        if t.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        let this = self.this.clone();
        *t = Some(runtime().spawn(async move {
            if let Some(p) = this.upgrade() {
                p.stay_in_step().await;
            }
        }));
    }

    pub fn stop_sync(&self) {
        if let Some(t) = self.sync_task.lock().unwrap_or_else(|e| e.into_inner()).take() {
            t.abort();
        }
        if let Some(t) = self.file_task.lock().unwrap_or_else(|e| e.into_inner()).take() {
            t.abort();
        }
    }

    /// One exchange, for the background and for the last moment before the app is left. True when it worked.
    pub async fn sync_once(&self) -> bool {
        let Some(p) = self.this.upgrade() else { return false };
        if p.lock().replica.is_none() {
            return false;
        }
        runtime()
            .spawn(async move {
                let ok = p.exchange().await.is_ok();
                if ok {
                    p.exchange_files().await;
                }
                ok
            })
            .await
            .unwrap_or(false)
    }

    /// The phone has changed networks or was unlocked.
    pub async fn network_changed(&self) {
        let link = self.link.lock().await.clone();
        if let Some(l) = link {
            runtime().spawn(async move { l.network_changed().await }).await.ok();
        }
        self.local_change.notify_one();
        self.work_on_notes();
    }
}

/// Short, unique per pairing: two phones restored from one backup must not share it.
fn replica_name(secret: &[u8; 32]) -> String {
    net::device_id(secret).chars().take(12).collect()
}

impl Palace {
    pub(crate) fn palace_key(&self) -> Option<PalaceKey> {
        PalaceKey::from_bytes(&self.secrets.read(PALACE_KEY.into())?)
    }

    pub(crate) async fn link(&self) -> Result<Arc<Link>, PalaceError> {
        let mut slot = self.link.lock().await;
        if let Some(l) = &*slot {
            return Ok(l.clone());
        }
        let gateway = self.lock().phone.pairing.gateway.clone().ok_or_else(not_paired)?;
        let secret: [u8; 32] = self.secrets.read(DEVICE_KEY.into()).and_then(|s| s.try_into().ok()).ok_or_else(|| {
            PalaceError::new(tr!("Der Schlüssel dieses iPhones fehlt, etwa nach einer Wiederherstellung aus dem Backup. Bitte neu koppeln.", "This iPhone's key is missing, for example after restoring a backup. Please pair again."))
        })?;
        let l = Arc::new(on_net(async move { Link::new(&secret, gateway).await }).await?);
        *slot = Some(l.clone());
        Ok(l)
    }

    fn set_status(&self, status: SyncStatus) {
        {
            let mut i = self.lock();
            // a last report of the sync can arrive after the pairing has ended
            if i.sync.status == status || i.phone.pairing.gateway.is_none() {
                return;
            }
            i.sync.status = status;
        }
        self.observer.sync_changed();
    }

    async fn refresh_devices(&self) -> Result<(), PalaceError> {
        let link = self.link().await?;
        let (list, direct) = on_net(async move { Ok((link.devices().await?, link.is_direct().await)) }).await?;
        {
            let mut i = self.lock();
            i.sync.direct = direct;
            i.sync.devices = list.into_iter().map(|d| DeviceView { id: d.id, name: d.name, seen: d.seen * 1000, waiting: d.waiting, this: d.this }).collect();
        }
        self.observer.sync_changed();
        Ok(())
    }

    async fn check_dictation(&self) {
        let Ok(link) = self.link().await else { return };
        let ready = match link.dictation_ready().await {
            Ok(r) => r,
            // a gateway that is too old for it
            Err(e) if e.code() == Some(ErrorCode::Version) => false,
            Err(_) => return,
        };
        let changed = {
            let p = &mut self.lock().phone.pairing;
            std::mem::replace(&mut p.dictation, ready) != ready
        };
        if changed {
            self.save();
            self.observer.sync_changed();
        }
    }

    /// Err(None): the user has to be asked first.
    async fn exchange(self: &Arc<Self>) -> Result<(), Option<LinkError>> {
        let _one = self.round.lock().await;
        let ok = self.lock().observe();
        if !ok {
            let loss = {
                let i = self.lock();
                i.replica.as_ref().map(|r| r.loss(&i.data))
            };
            if let Some(l) = loss {
                self.set_status(SyncStatus::AskAboutLoss { gone: l.gone as u32, total: l.total as u32 });
            }
            return Err(None);
        }
        let key = self.palace_key().ok_or_else(|| LinkError::Key(tr!("Der Schlüssel des Palace fehlt. Bitte neu koppeln.", "The palace's key is missing. Please pair again.").into()))?;
        let link = self.link().await.map_err(|e| LinkError::Offline(e.to_string()))?;
        round(&link, &key, &PhoneSide(self.clone())).await?;
        self.lock().phone.pairing.last_sync = now_ms();
        self.save();
        self.set_status(SyncStatus::Current);
        self.observer.sync_changed();
        self.work_on_files();
        Ok(())
    }

    /// Asks until the other device has decided. False when the pairing has failed.
    async fn wait_for_approval(self: &Arc<Self>) -> bool {
        loop {
            let Some(code) = self.lock().phone.pairing.waiting.clone() else { return true };
            let (Some(key), Ok(link)) = (self.palace_key(), self.link().await) else {
                self.set_status(SyncStatus::Lost { reason: not_paired().to_string() });
                return false;
            };
            let name = self.lock().device_name();
            match link.join(&code, &palace_id(&key), &name).await {
                Ok(true) => {
                    let secret: Option<[u8; 32]> = self.secrets.read(DEVICE_KEY.into()).and_then(|s| s.try_into().ok());
                    let mut i = self.lock();
                    i.phone.pairing.waiting = None;
                    i.replica = secret.map(|s| Replica::new(replica_name(&s)));
                    return true;
                }
                Ok(false) => self.set_status(SyncStatus::WaitingForApproval),
                Err(LinkError::Refused { .. }) => {
                    self.set_status(SyncStatus::Lost { reason: tr!("Die Kopplung wurde abgelehnt oder der Code ist abgelaufen.", "The pairing was declined or the code has expired.").into() });
                    return false;
                }
                Err(e) => self.set_status(SyncStatus::Offline { reason: e.to_string() }),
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
            if !matches!(self.lock().sync.status, SyncStatus::Offline { .. }) {
                self.set_status(SyncStatus::Connecting);
            }
            let Err(e) = self.connected(&mut pause).await;
            match e {
                None => {
                    // the answer to the question comes in as a change
                    self.local_change.notified().await;
                    continue;
                }
                Some(LinkError::Key(reason)) => return self.set_status(SyncStatus::Lost { reason }),
                Some(e) if e.code() == Some(ErrorCode::NotPaired) => return self.set_status(SyncStatus::Lost { reason: e.to_string() }),
                Some(e) => {
                    self.lock().sync.direct = None;
                    self.set_status(SyncStatus::Offline { reason: e.to_string() });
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
        {
            let r = &mut self.lock().remote;
            r.settled = None;
            // it may have been updated in the meantime
            r.no_kinds = false;
        }
        self.exchange().await?;
        *pause = 1;
        self.refresh_devices().await.ok();
        self.check_dictation().await;
        self.work_on_notes();
        let link = self.link().await.map_err(|e| LinkError::Offline(e.to_string()))?;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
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
                    let (pending, ask) = {
                        let i = self.lock();
                        i.replica.as_ref().map_or((false, false), |r| (!r.outbox.is_empty(), r.loss(&i.data).is_unusual()))
                    };
                    if pending || ask {
                        self.exchange().await?;
                    }
                }
            }
        }
    }
}
