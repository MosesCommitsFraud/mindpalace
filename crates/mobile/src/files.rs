//! Files of entries and topics. They lie beside the data, one file each, and go to the other devices in encrypted
//! pieces. A device fetches a file when it is opened, not before.

use crate::palace::{Palace, PalaceError, runtime};
use crate::sync::{not_paired, on_net};
use mindpalace_link::proto::{ErrorCode, MAX_PARTS, PIECE};
use mindpalace_link::{Link, LinkError, kind};
use mindpalace_palace::model::{MindpalaceData, uid};
use mindpalace_palace::resources::{Content, Resource};
use mindpalace_palace::time::now_ms;
use mindpalace_sync::PalaceKey;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

const FILES_DIR: &str = "files";
const MAX_FILE: u64 = PIECE as u64 * MAX_PARTS as u64;
/// What nothing refers to any more is kept for a while: undoing may bring it back, and another device may have sent
/// the file before the entry it belongs to.
const GRACE: Duration = Duration::from_secs(24 * 60 * 60);
/// The PC reads files inside a backup up to this size.
const MAX_INLINE: u64 = 8 * 1024 * 1024;
/// All of them together, as a backup is put together in memory.
const MAX_INLINE_SUM: u64 = 48 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FileView {
    pub resource: String,
    /// The entry or topic it belongs to.
    pub owner: String,
    pub name: String,
    pub size: u64,
    /// Lies on this phone.
    pub here: bool,
    /// Lies completely at the gateway.
    pub on_server: bool,
    /// Whoever runs the gateway has deleted it there. It is not sent again.
    pub removed: bool,
}

/// A file to be copied into the palace.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NewFile {
    pub name: String,
    pub path: String,
}

/// Bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, uniffi::Record)]
pub struct ServerStorage {
    pub entries: u64,
    pub files: u64,
    pub limit: u64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StorageView {
    /// On this phone, in bytes: entries with everything around them, and files.
    pub entries: u64,
    pub files: u64,
    /// None without a gateway or before it has answered.
    pub server: Option<ServerStorage>,
    /// Why files do not get to the other devices.
    pub problem: Option<String>,
    /// The largest first.
    pub list: Vec<FileView>,
}

/// What is known about the files at the gateway.
#[derive(Default)]
pub(crate) struct Remote {
    pub storage: Option<ServerStorage>,
    pub complete: HashSet<String>,
    /// Deleted there by whoever runs it.
    pub removed: HashSet<String>,
    pub problem: Option<String>,
    /// The files that were in step at the last exchange over this connection.
    pub settled: Option<BTreeSet<String>>,
    /// The gateway does not take the kinds of files that lie there already; not asked again over this connection.
    pub no_kinds: bool,
}

/// What the gateway gets to know about a file: how large it is, and its kind from a fixed list.
#[derive(Clone, Copy)]
struct Wanted {
    size: u64,
    kind: &'static str,
}

/// Names come from other devices and become file names.
fn is_id(file: &str) -> bool {
    (1..=64).contains(&file.len()) && file.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn new_id() -> String {
    // several times the usual length: these names are seen by the gateway and must never meet
    [uid(), uid(), uid()].concat()
}

fn parts(size: u64) -> u32 {
    (size.div_ceil(PIECE as u64) as u32).max(1)
}

pub(crate) fn path(dir: &Path, file: &str) -> PathBuf {
    dir.join(FILES_DIR).join(file)
}

/// Every file the palace refers to, the trash included.
fn referenced(d: &MindpalaceData) -> BTreeMap<String, Wanted> {
    let mut out = BTreeMap::new();
    let mut add = |list: &[Resource]| {
        for r in list {
            if let Content::Stored { file, size } = &r.content
                && is_id(file)
            {
                out.insert(file.clone(), Wanted { size: *size, kind: kind::of(&r.name) });
            }
        }
    };
    d.entries.iter().for_each(|e| add(&e.resources));
    d.topics.iter().for_each(|t| add(&t.resources));
    for list in d.trash.iter().flat_map(|x| ["entry", "topic"].map(|k| x.get(k).and_then(|x| x.get("resources")))).flatten() {
        if let Value::Array(list) = list {
            add(&list.iter().filter_map(|r| serde_json::from_value(r.clone()).ok()).collect::<Vec<_>>());
        }
    }
    out
}

fn resources_mut(d: &mut MindpalaceData) -> impl Iterator<Item = &mut Resource> {
    d.entries.iter_mut().flat_map(|e| e.resources.iter_mut()).chain(d.topics.iter_mut().flat_map(|t| t.resources.iter_mut()))
}

fn write_new(dir: &Path, bytes: &[u8]) -> std::io::Result<String> {
    std::fs::create_dir_all(dir.join(FILES_DIR))?;
    let id = new_id();
    std::fs::write(path(dir, &id), bytes)?;
    Ok(id)
}

/// Takes file contents that lie inside the data (from a backup of the PC) out of it. Returns the new files.
pub(crate) fn take_out(dir: &Path, d: &mut MindpalaceData) -> Vec<String> {
    let mut new = vec![];
    for r in resources_mut(d).filter(|r| matches!(r.content, Content::Text(_) | Content::Binary(_))) {
        if let Ok(bytes) = r.bytes()
            && let Ok(file) = write_new(dir, &bytes)
        {
            new.push(file.clone());
            r.content = Content::Stored { file, size: bytes.len() as u64 };
        }
    }
    new
}

/// The palace for a backup: files go into the data, as the PC expects them. Returns how many had to stay out.
pub(crate) fn put_in(dir: &Path, d: &mut MindpalaceData, device: &str) -> u32 {
    let (mut sum, mut left) = (0, 0);
    for r in resources_mut(d) {
        let Content::Stored { file, size } = &r.content else { continue };
        let fits = *size <= MAX_INLINE && sum + size <= MAX_INLINE_SUM;
        r.content = match std::fs::read(path(dir, file)).ok().filter(|_| fits) {
            Some(bytes) => {
                sum += bytes.len() as u64;
                Content::inline(bytes)
            }
            None => {
                left += 1;
                Content::Elsewhere { device: device.into() }
            }
        };
    }
    left
}

/// A backup knows less about files than the palace it goes into: what is here already stays.
pub(crate) fn keep_known(inc: &mut MindpalaceData, cur: &MindpalaceData) {
    let known: HashMap<&str, &Content> = cur
        .entries
        .iter()
        .flat_map(|e| &e.resources)
        .chain(cur.topics.iter().flat_map(|t| &t.resources))
        .filter(|r| matches!(r.content, Content::Stored { .. }))
        .map(|r| (r.id.as_str(), &r.content))
        .collect();
    for r in resources_mut(inc) {
        if let Some(c) = known.get(r.id.as_str()) {
            r.content = (*c).clone();
        }
    }
}

/// The files on this phone. Removes what nothing refers to any more.
pub(crate) fn look_around(dir: &Path, d: &MindpalaceData) -> HashSet<String> {
    let known = referenced(d);
    let mut here = HashSet::new();
    for f in std::fs::read_dir(dir.join(FILES_DIR)).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if known.contains_key(&name) {
            here.insert(name);
        } else if f.metadata().and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|a| a > GRACE)) {
            std::fs::remove_file(f.path()).ok();
        } else {
            // may come back with an undo
            here.insert(name);
        }
    }
    here
}

fn size_of(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| match f.metadata() {
            Ok(m) if m.is_dir() => size_of(&f.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// A name another app can show and that cannot lead out of its folder.
fn display_name(name: &str, bytes: &Path) -> String {
    let n: String = name.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':') { '-' } else { c }).take(120).collect();
    let n = n.trim().trim_start_matches('.').to_string();
    let n = if n.is_empty() { tr!("Datei", "File").to_string() } else { n };
    if Path::new(&n).extension().is_some_and(|e| (1..=5).contains(&e.len()) && e.to_str().is_some_and(|e| e.bytes().all(|b| b.is_ascii_alphanumeric()))) {
        return n;
    }
    // pasted text from the PC is named after its first line
    let mut start = vec![];
    File::open(bytes).and_then(|f| f.take(4096).read_to_end(&mut start)).ok();
    let text = match std::str::from_utf8(&start) {
        Ok(s) => !s.contains('\0'),
        Err(e) => e.error_len().is_none() && !start.contains(&0),
    };
    if text { format!("{n}.txt") } else { n }
}

#[uniffi::export(async_runtime = "tokio")]
impl Palace {
    /// Copies a file into the palace and attaches it to an entry or topic.
    pub fn add_file(&self, owner: String, name: String, from: String) -> Result<(), PalaceError> {
        let r = self.take_in(&NewFile { name, path: from })?;
        self.commit(tr!("Datei hinzugefügt", "File added"), None, |d| crate::actions::attach(d, &owner, r));
        Ok(())
    }

    /// Gets a file from the gateway if it is not here, and returns the path of a copy that carries its real name.
    pub async fn open_file(&self, resource: String) -> Result<String, PalaceError> {
        let found = {
            let mut i = self.lock();
            let i = &mut *i;
            resources_mut(&mut i.data).find(|r| r.id == resource).map(|r| (r.name.clone(), r.content.clone()))
        };
        let Some((name, Content::Stored { file, size })) = found.filter(|(_, c)| matches!(c, Content::Stored { file, .. } if is_id(file))) else {
            return Err(PalaceError::new(tr!("Die Datei gibt es nicht mehr.", "The file no longer exists.")));
        };
        self.fetch(&file, size).await?;
        let from = path(&self.dir, &file);
        let fail = |e: std::io::Error| PalaceError::new(trf!("Die Datei lässt sich nicht öffnen: {e}", "The file can't be opened: {e}"));
        let dir = std::env::temp_dir().join("mindpalace-open").join(&file);
        std::fs::create_dir_all(&dir).map_err(fail)?;
        let to = dir.join(display_name(&name, &from));
        if !to.exists() {
            std::fs::copy(&from, &to).map_err(fail)?;
        }
        Ok(to.to_string_lossy().into_owned())
    }

    pub fn storage_view(&self) -> StorageView {
        let files = size_of(&self.dir.join(FILES_DIR));
        let entries = size_of(&self.dir).saturating_sub(files);
        let i = self.lock();
        let owned = i.data.entries.iter().map(|e| (&e.id, &e.resources)).chain(i.data.topics.iter().map(|t| (&t.id, &t.resources)));
        let mut list: Vec<FileView> = owned
            .flat_map(|(id, l)| l.iter().map(move |r| (id, r)))
            .filter_map(|(owner, r)| {
                let Content::Stored { file, size } = &r.content else { return None };
                Some(FileView { resource: r.id.clone(), owner: owner.clone(), name: r.name.clone(), size: *size, here: i.files_here.contains(file), on_server: i.remote.complete.contains(file), removed: i.remote.removed.contains(file) })
            })
            .collect();
        list.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        StorageView { entries, files, server: i.remote.storage, problem: i.remote.problem.clone(), list }
    }

    /// Asks the gateway how much is taken.
    pub async fn refresh_storage(&self) -> Result<(), PalaceError> {
        let Some(p) = self.this.upgrade() else { return Ok(()) };
        on_net(async move { p.look_at_gateway().await.map(drop) }).await
    }

    /// Removes files from this phone that lie at the gateway; they are fetched again when they are opened. Returns
    /// how many bytes that freed.
    pub async fn free_space(&self) -> Result<u64, PalaceError> {
        self.refresh_storage().await?;
        let _one = self.fetching.lock().await;
        let gone: Vec<String> = {
            let i = self.lock();
            i.files_here.intersection(&i.remote.complete).cloned().collect()
        };
        let mut freed = 0;
        for f in gone {
            let p = path(&self.dir, &f);
            let size = std::fs::metadata(&p).map_or(0, |m| m.len());
            if std::fs::remove_file(&p).is_ok() {
                freed += size;
                self.lock().files_here.remove(&f);
            }
        }
        std::fs::remove_dir_all(std::env::temp_dir().join("mindpalace-open")).ok();
        self.observer.changed();
        Ok(freed)
    }
}

impl Palace {
    /// Copies a file to the others; it belongs to nothing yet.
    pub(crate) fn take_in(&self, f: &NewFile) -> Result<Resource, PalaceError> {
        let NewFile { name, path: from } = f;
        let fail = |e: std::io::Error| PalaceError::new(trf!("Die Datei lässt sich nicht übernehmen: {e}", "The file can't be added: {e}"));
        let size = std::fs::metadata(from).and_then(|m| if m.is_file() { Ok(m.len()) } else { Err(std::io::ErrorKind::IsADirectory.into()) }).map_err(fail)?;
        if size > MAX_FILE {
            return Err(PalaceError::new(trf!("„{name}“ ist größer als 100 MB.", "“{name}” is larger than 100 MB.")));
        }
        let file = new_id();
        std::fs::create_dir_all(self.dir.join(FILES_DIR)).map_err(fail)?;
        let size = std::fs::copy(from, path(&self.dir, &file)).map_err(fail)?;
        self.lock().files_here.insert(file.clone());
        let name = if name.trim().is_empty() { tr!("Datei", "File").into() } else { name.trim().to_string() };
        Ok(Resource { id: uid(), name, content: Content::Stored { file, size } })
    }

    async fn fetch(&self, file: &str, size: u64) -> Result<(), PalaceError> {
        // one after the other: the second asker finds the file here
        let _one = self.fetching.lock().await;
        let to = path(&self.dir, file);
        if to.exists() {
            return Ok(());
        }
        let removed = self.lock().remote.removed.contains(file);
        let missing = || PalaceError::new(if removed {
            tr!("Die Datei wurde auf dem Server gelöscht. Es gibt sie höchstens noch auf einem anderen Gerät.", "The file was deleted on the server. At most, another device still has it.")
        } else {
            tr!("Die Datei ist noch nicht angekommen. Öffne Mindpalace auf dem Gerät, auf dem du sie hinzugefügt hast.", "The file has not arrived yet. Open Mindpalace on the device you added it on.")
        });
        let key = self.palace_key().ok_or_else(missing)?;
        let link = self.link().await?;
        std::fs::create_dir_all(self.dir.join(FILES_DIR)).ok();
        let (id, part) = (file.to_string(), to.with_extension("part"));
        let tmp = part.clone();
        let complete = on_net(async move { download(&link, &key, &id, size, &tmp).await }).await;
        if !matches!(complete, Ok(true)) {
            std::fs::remove_file(&part).ok();
        }
        if !complete? {
            return Err(missing());
        }
        std::fs::rename(&part, &to).map_err(|e| PalaceError::new(e.to_string()))?;
        self.lock().files_here.insert(file.into());
        self.observer.changed();
        Ok(())
    }

    /// Gets everything that lies only at the gateway, before this phone or the gateway forgets it. What the gateway
    /// does not have either is not lost by it.
    pub(crate) async fn fetch_all(&self) -> Result<(), PalaceError> {
        let need = |p: &Palace| -> Vec<(String, u64)> {
            let i = p.lock();
            referenced(&i.data).into_iter().filter(|(f, _)| !i.files_here.contains(f)).map(|(f, w)| (f, w.size)).collect()
        };
        if need(self).is_empty() {
            return Ok(());
        }
        self.refresh_storage().await?;
        for (f, size) in need(self) {
            if self.lock().remote.complete.contains(&f) {
                self.fetch(&f, size).await?;
            }
        }
        Ok(())
    }

    /// Sends new files in the background.
    pub(crate) fn work_on_files(&self) {
        self.files_wanted.store(true, Ordering::Relaxed);
        let mut t = self.file_task.lock().unwrap_or_else(|e| e.into_inner());
        if t.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        let this = self.this.clone();
        *t = Some(runtime().spawn(async move {
            let Some(p) = this.upgrade() else { return };
            while p.files_wanted.swap(false, Ordering::Relaxed) {
                p.exchange_files().await;
            }
        }));
    }

    /// Sends the files the gateway lacks and removes there what nobody needs. Only on the core's own threads.
    pub(crate) async fn exchange_files(self: &Arc<Self>) {
        let _one = self.filing.lock().await;
        let want = referenced(&self.lock().data);
        let ids: BTreeSet<String> = want.keys().cloned().collect();
        if self.lock().remote.settled.as_ref() == Some(&ids) {
            return;
        }
        let res = self.send_files(&want).await;
        {
            let mut i = self.lock();
            match res {
                Ok(()) => {
                    i.remote.problem = None;
                    i.remote.settled = Some(ids);
                }
                // no connection: the next exchange tries again
                Err(LinkError::Offline(_)) => {}
                // an older gateway is only a problem once there is a file
                Err(e) if e.code() == Some(ErrorCode::Version) => {
                    let text = tr!("Dein Gateway ist zu alt für Dateien. Bitte aktualisiere es.", "Your gateway is too old for files. Please update it.");
                    i.remote.problem = (!ids.is_empty()).then(|| text.into());
                    i.remote.settled = Some(ids);
                }
                Err(e) => {
                    i.remote.problem = Some(e.to_string());
                    i.remote.settled = None;
                }
            }
        }
        self.observer.sync_changed();
    }

    async fn look_at_gateway(&self) -> Result<mindpalace_link::proto::Storage, LinkError> {
        let link = self.link().await.map_err(|e| LinkError::Offline(e.to_string()))?;
        let s = link.storage().await?;
        {
            let mut i = self.lock();
            i.remote.storage = Some(ServerStorage { entries: s.entries, files: s.files, limit: s.limit });
            i.remote.complete = s.list.iter().filter(|f| f.have == f.parts && !f.removed).map(|f| f.id.clone()).collect();
            i.remote.removed = s.list.iter().filter(|f| f.removed).map(|f| f.id.clone()).collect();
        }
        self.observer.sync_changed();
        Ok(s)
    }

    async fn send_files(&self, want: &BTreeMap<String, Wanted>) -> Result<(), LinkError> {
        let key = self.palace_key().ok_or_else(|| LinkError::Offline(not_paired().to_string()))?;
        let link = self.link().await.map_err(|e| LinkError::Offline(e.to_string()))?;
        let s = self.look_at_gateway().await?;
        // only when nothing is under way that could still refer to them
        let quiet = {
            let i = self.lock();
            i.replica.as_ref().is_some_and(|r| r.outbox.is_empty() && !r.loss(&i.data).is_unusual())
        };
        let there: HashMap<&str, _> = s.list.iter().map(|f| (f.id.as_str(), f)).collect();
        // each piece grows by nonce and seal
        let missing = |id: &String, size: u64| (size + 40 * parts(size) as u64).saturating_sub(there.get(id.as_str()).map_or(0, |f| f.size));
        let new: u64 = {
            let i = self.lock();
            want.iter().filter(|(id, _)| i.files_here.contains(*id)).map(|(id, w)| missing(id, w.size)).sum()
        };
        let mut free = s.limit.saturating_sub(s.entries + s.files);
        let old = now_ms() / 1000 - if new > free { 0 } else { GRACE.as_secs() as i64 };
        let gone: Vec<_> = s.list.iter().filter(|f| quiet && !want.contains_key(&f.id) && f.added < old).collect();
        let mut changed = !gone.is_empty();
        if changed {
            free += gone.iter().map(|f| f.size).sum::<u64>();
            link.drop_files(gone.iter().map(|f| f.id.clone()).collect()).await?;
        }
        self.tell_kinds(&link, &s, want).await?;
        let mut full = None;
        for (id, &Wanted { size, kind }) in want {
            let n = parts(size);
            // continues where a broken connection has stopped it
            let have = there.get(id.as_str()).map_or(0, |f| f.have);
            if have >= n || there.get(id.as_str()).is_some_and(|f| f.removed) || !self.lock().files_here.contains(id) {
                continue;
            }
            // asked beforehand, or half a file would lie there and take the room
            let needs = missing(id, size);
            if needs > free {
                full = Some(s.limit / (1024 * 1024));
                continue;
            }
            free -= needs;
            if upload(&link, &key, &path(&self.dir, id), id, kind, have, n).await? {
                self.lock().remote.complete.insert(id.clone());
                changed = true;
            }
        }
        if changed {
            self.look_at_gateway().await?;
        }
        match full {
            None => Ok(()),
            Some(mb) => Err(LinkError::Refused {
                code: ErrorCode::Limit,
                text: trf!("Auf dem Server ist kein Platz mehr für alle Dateien (Grenze {mb} MB). Sie bleiben auf diesem iPhone.", "The server has no room left for all files (limit {mb} MB). They stay on this iPhone."),
            }),
        }
    }

    /// Says what the files are that were sent before gateways asked for it. Nothing depends on it, so a refusal is no
    /// problem to show.
    async fn tell_kinds(&self, link: &Link, s: &mindpalace_link::proto::Storage, want: &BTreeMap<String, Wanted>) -> Result<(), LinkError> {
        let kinds: Vec<_> = s.list.iter().filter(|f| f.kind.is_empty() && !f.removed).filter_map(|f| Some((f.id.clone(), want.get(&f.id)?.kind.to_string()))).collect();
        if kinds.is_empty() || self.lock().remote.no_kinds {
            return Ok(());
        }
        match link.describe_files(kinds).await {
            Err(e @ LinkError::Offline(_)) => Err(e),
            Err(_) => {
                self.lock().remote.no_kinds = true;
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }
}

/// False when the file cannot be read here.
async fn upload(link: &Link, key: &PalaceKey, from: &Path, id: &str, kind: &str, have: u32, n: u32) -> Result<bool, LinkError> {
    let Ok(mut f) = File::open(from) else { return Ok(false) };
    if f.seek(SeekFrom::Start(have as u64 * PIECE as u64)).is_err() {
        return Ok(false);
    }
    for part in have..n {
        let mut piece = vec![];
        if (&mut f).take(PIECE as u64).read_to_end(&mut piece).is_err() {
            return Ok(false);
        }
        link.put_part(id, part, n, key.seal_part(id, part, n, &piece), Some(kind)).await?;
    }
    Ok(true)
}

/// False when the gateway does not have the whole file.
async fn download(link: &Link, key: &PalaceKey, id: &str, size: u64, to: &Path) -> Result<bool, LinkError> {
    let disk = |e: std::io::Error| LinkError::Key(trf!("Speichern fehlgeschlagen: {e}", "Saving failed: {e}"));
    let mut f = File::create(to).map_err(disk)?;
    let n = parts(size);
    for part in 0..n {
        let Some((sealed, _)) = link.get_part(id, part).await? else { return Ok(false) };
        let plain = key.open_part(id, part, n, &sealed).ok_or_else(|| LinkError::Key(tr!("Die Datei ist beschädigt angekommen.", "The file has arrived damaged.").into()))?;
        f.write_all(&plain).map_err(disk)?;
    }
    f.sync_all().map_err(disk)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_harmless_and_keep_their_ending() {
        let p = std::env::temp_dir().join(format!("mindpalace-name-{}", std::process::id()));
        std::fs::write(&p, "Text").unwrap();
        assert_eq!(display_name("Vertrag 2.pdf", &p), "Vertrag 2.pdf");
        assert_eq!(display_name("../../a/b.png", &p), "-..-a-b.png");
        assert_eq!(display_name("Erste Zeile. Und mehr", &p), "Erste Zeile. Und mehr.txt");
        std::fs::write(&p, [0u8, 1, 2]).unwrap();
        assert_eq!(display_name("  ", &p), "Datei");
        std::fs::remove_file(p).ok();
        assert!(is_id(&new_id()) && !is_id("../x") && !is_id(""));
        assert_eq!((parts(0), parts(PIECE as u64), parts(PIECE as u64 + 1), parts(MAX_FILE)), (1, 1, 2, MAX_PARTS));
    }
}
