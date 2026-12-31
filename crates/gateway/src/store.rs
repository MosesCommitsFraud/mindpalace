//! The database: who may do what, and the encrypted changes. Every access checks the device anew, so that a removal
//! from another process (`gateway revoke`) takes effect at once.

use crate::admin;
use anyhow::{Context, Result};
use mindpalace_link::proto::{Changes, Device, ErrorCode, MAX_PART, MAX_PARTS, Sealed, Storage, StoredFile};
use mindpalace_sync::seal::to_text;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// Encrypted entries per palace; files have the limit from the settings.
pub const MAX_STORED: i64 = 256 * 1024 * 1024;
/// How much one answer to `Pull` carries.
const PORTION: usize = 8 * 1024 * 1024;
const INVITATION_SECS: i64 = 60 * 60;
const CODE_SECS: i64 = 10 * 60;
/// How many files one palace may have.
const MAX_FILES: i64 = 5000;
pub(crate) const DAY: i64 = 24 * 60 * 60;

pub struct Store(Mutex<Connection>);

#[derive(Debug)]
pub struct Refused(pub ErrorCode, pub String);

impl<E: std::error::Error> From<E> for Refused {
    fn from(e: E) -> Self {
        Refused(ErrorCode::Internal, e.to_string())
    }
}

fn refuse<T>(code: ErrorCode, text: &str) -> Result<T, Refused> {
    Err(Refused(code, text.into()))
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn hash(code: &str) -> String {
    to_text(&Sha256::digest(code.as_bytes()))
}

/// Names come from the devices: no control characters, not endlessly long.
pub(crate) fn clean(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).take(60).collect();
    if n.trim().is_empty() { "?".into() } else { n.trim().into() }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TeamCode {
    pub id: String,
    pub label: String,
    /// How many may use it, and how many have.
    pub people: i64,
    pub used: i64,
    pub created: i64,
    pub expires: i64,
    /// Whether the code can be shown again; not one from before gateway 0.5.
    pub kept: bool,
}

pub(crate) fn entries_size(c: &Connection, palace: &str) -> rusqlite::Result<i64> {
    c.query_row("SELECT coalesce(length(snap),0) + (SELECT coalesce(sum(length(data)),0) FROM batches WHERE palace=?1) FROM palaces WHERE id=?1", [palace], |r| r.get(0))
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        Self::with(Connection::open(dir.join("gateway.db"))?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory()?)
    }

    fn with(c: Connection) -> Result<Self> {
        // Newer information has tables of its own, so that an older gateway can still work with the same file.
        c.busy_timeout(std::time::Duration::from_secs(10))?;
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS palaces(id TEXT PRIMARY KEY, created INTEGER NOT NULL, seq INTEGER NOT NULL DEFAULT 0,
                snap_seq INTEGER NOT NULL DEFAULT 0, snap BLOB);
             CREATE TABLE IF NOT EXISTS devices(id TEXT PRIMARY KEY, palace TEXT NOT NULL REFERENCES palaces(id) ON DELETE CASCADE ON UPDATE CASCADE,
                name TEXT NOT NULL, waiting INTEGER NOT NULL, added INTEGER NOT NULL, seen INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS batches(palace TEXT NOT NULL REFERENCES palaces(id) ON DELETE CASCADE ON UPDATE CASCADE, seq INTEGER NOT NULL,
                data BLOB NOT NULL, PRIMARY KEY(palace, seq)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS codes(hash TEXT PRIMARY KEY, palace TEXT REFERENCES palaces(id) ON DELETE CASCADE ON UPDATE CASCADE, expires INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS team_codes(id TEXT PRIMARY KEY, hash TEXT NOT NULL UNIQUE, label TEXT NOT NULL, people INTEGER NOT NULL,
                used INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, expires INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS files(palace TEXT NOT NULL REFERENCES palaces(id) ON DELETE CASCADE ON UPDATE CASCADE, id TEXT NOT NULL,
                parts INTEGER NOT NULL, added INTEGER NOT NULL, PRIMARY KEY(palace, id)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS pieces(palace TEXT NOT NULL, file TEXT NOT NULL, part INTEGER NOT NULL, data BLOB NOT NULL,
                PRIMARY KEY(palace, file, part), FOREIGN KEY(palace, file) REFERENCES files(palace, id) ON DELETE CASCADE ON UPDATE CASCADE);
             CREATE TABLE IF NOT EXISTS palace_info(palace TEXT PRIMARY KEY REFERENCES palaces(id) ON DELETE CASCADE ON UPDATE CASCADE,
                label TEXT NOT NULL DEFAULT '', via TEXT NOT NULL DEFAULT '', limit_mb INTEGER);
             CREATE TABLE IF NOT EXISTS file_info(palace TEXT NOT NULL REFERENCES palaces(id) ON DELETE CASCADE ON UPDATE CASCADE, id TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT '', removed INTEGER NOT NULL DEFAULT 0, parts INTEGER NOT NULL DEFAULT 0, size INTEGER NOT NULL DEFAULT 0,
                added INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(palace, id)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS palace_names(palace TEXT PRIMARY KEY REFERENCES palaces(id) ON DELETE CASCADE ON UPDATE CASCADE, name TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS team_code_texts(id TEXT PRIMARY KEY REFERENCES team_codes(id) ON DELETE CASCADE, code TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);",
        )?;
        Ok(Self(Mutex::new(c)))
    }

    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn meta(&self, k: &str) -> Result<Option<String>> {
        Ok(self.db().query_row("SELECT v FROM meta WHERE k=?1", [k], |r| r.get(0)).optional()?)
    }

    pub fn set_meta(&self, k: &str, v: &str) -> Result<()> {
        self.db().execute("INSERT INTO meta VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", [k, v])?;
        Ok(())
    }

    fn code(&self, palace: Option<&str>, secs: i64) -> Result<(String, i64)> {
        let mut b = [0; 10];
        getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
        let code = to_text(&b);
        let db = self.db();
        db.execute("DELETE FROM codes WHERE expires<?1", [now()])?;
        db.execute("INSERT INTO codes VALUES(?1,?2,?3)", params![hash(&code), palace, now() + secs])?;
        Ok((code, secs))
    }

    /// The operator's code for the first device of a palace.
    pub fn invitation(&self) -> Result<(String, i64)> {
        self.code(None, INVITATION_SECS)
    }

    /// A code several people can use, each for a palace of their own. It is kept, so that the operator can give it to those who
    /// come later: all it opens are new, empty palaces. 0 days = no end.
    pub fn team_code(&self, label: &str, people: i64, days: i64) -> Result<(String, TeamCode)> {
        if !(1..=1000).contains(&people) || !(0..=3650).contains(&days) {
            anyhow::bail!("a team code is for 1 to 1000 people and valid for up to 3650 days, or without end (0)");
        }
        let mut b = [0; 14];
        getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
        let (code, id) = (to_text(&b[..10]), to_text(&b[10..]).to_lowercase());
        let label = if label.trim().is_empty() { "Team".into() } else { clean(label) };
        let t = TeamCode { id, label, people, used: 0, created: now(), expires: admin::ends(days), kept: true };
        let mut db = self.db();
        let tx = db.transaction()?;
        // what ran out long ago only clutters the list
        tx.execute("DELETE FROM team_codes WHERE expires<?1", [now() - 30 * DAY])?;
        tx.execute("INSERT INTO team_codes(id,hash,label,people,created,expires) VALUES(?1,?2,?3,?4,?5,?6)", params![t.id, hash(&code), t.label, people, t.created, t.expires])?;
        tx.execute("INSERT INTO team_code_texts VALUES(?1,?2)", [&t.id, &code])?;
        tx.commit()?;
        Ok((code, t))
    }

    /// The code itself, to pass it on once more.
    pub fn team_code_text(&self, id: &str) -> Result<(String, TeamCode)> {
        let id = id.trim().to_lowercase();
        let Some(t) = self.team_codes()?.into_iter().find(|t| t.id == id) else { anyhow::bail!("there is no team code {id}; list_team_codes shows the ids") };
        let code = self.db().query_row("SELECT code FROM team_code_texts WHERE id=?1", [&id], |r| r.get(0)).optional()?;
        Ok((code.context("this code was created before gateway 0.5, which only kept a check value; create a new one")?, t))
    }

    /// Whose palace it is, in the words of its owner. Empty = nobody is marked there; that is noted as well, to tell it
    /// from an app that does not say anything yet.
    pub fn introduce(&self, by: &str, name: &str) -> Result<(), Refused> {
        let palace = self.palace_of(by)?;
        let name = if name.trim().is_empty() { String::new() } else { clean(name) };
        self.db().execute("INSERT INTO palace_names VALUES(?1,?2) ON CONFLICT(palace) DO UPDATE SET name=?2", [palace, name])?;
        Ok(())
    }

    pub fn team_codes(&self) -> Result<Vec<TeamCode>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,label,people,used,created,expires,EXISTS(SELECT 1 FROM team_code_texts x WHERE x.id=team_codes.id) FROM team_codes ORDER BY created, id")?;
        let l = q.query_map([], |r| Ok(TeamCode { id: r.get(0)?, label: r.get(1)?, people: r.get(2)?, used: r.get(3)?, created: r.get(4)?, expires: r.get(5)?, kept: r.get(6)? }))?;
        Ok(l.collect::<rusqlite::Result<_>>()?)
    }

    /// Nobody else gets in with it. Devices that are in already stay.
    pub fn revoke_team_code(&self, id: &str) -> Result<bool> {
        Ok(self.db().execute("DELETE FROM team_codes WHERE id=?1", [id.trim().to_lowercase()])? > 0)
    }

    /// The palace of a paired device.
    pub fn palace_of(&self, device: &str) -> Result<String, Refused> {
        let p: Option<String> = self.db().query_row("SELECT palace FROM devices WHERE id=?1 AND waiting=0", [device], |r| r.get(0)).optional()?;
        p.ok_or(Refused(ErrorCode::NotPaired, String::new()))
    }

    pub fn seen(&self, device: &str) {
        self.db().execute("UPDATE devices SET seen=?2 WHERE id=?1", params![device, now()]).ok();
    }

    pub fn redeem(&self, device: &str, code: &str, palace: &str, name: &str) -> Result<(), Refused> {
        let mut db = self.db();
        let tx = db.transaction()?;
        // the answer got lost on the way: it is in already
        let known: Option<String> = tx.query_row("SELECT palace FROM devices WHERE id=?1 AND waiting=0", [device], |r| r.get(0)).optional()?;
        if known.as_deref() == Some(palace) {
            return Ok(());
        }
        let mut via = None;
        let mut used = tx.execute("DELETE FROM codes WHERE hash=?1 AND palace IS NULL AND expires>=?2", params![hash(code), now()])?;
        if used == 0 {
            // A team code stays valid for long. It must not let a device back in that was removed from a palace, so it
            // only opens new ones; bringing a palace back takes an invitation.
            used = tx.execute(
                "UPDATE team_codes SET used=used+1 WHERE hash=?1 AND expires>=?2 AND used<people AND NOT EXISTS(SELECT 1 FROM devices WHERE palace=?3)",
                params![hash(code), now(), palace],
            )?;
            if used > 0 {
                via = tx.query_row("SELECT label FROM team_codes WHERE hash=?1", [hash(code)], |r| r.get::<_, String>(0)).optional()?;
            }
        }
        if used == 0 {
            return refuse(ErrorCode::BadCode, "");
        }
        if palace.len() != 26 {
            return refuse(ErrorCode::Internal, "palace id");
        }
        tx.execute("INSERT OR IGNORE INTO palaces(id,created) VALUES(?1,?2)", params![palace, now()])?;
        tx.execute("INSERT OR REPLACE INTO devices VALUES(?1,?2,?3,0,?4,?4)", params![device, palace, clean(name), now()])?;
        if let Some(v) = via {
            tx.execute("INSERT INTO palace_info(palace,via) VALUES(?1,?2) ON CONFLICT(palace) DO UPDATE SET via=?2", [palace, &v])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// True = let in, false = a paired device still has to agree.
    pub fn join(&self, device: &str, code: &str, palace: &str, name: &str) -> Result<bool, Refused> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let state: Option<(String, bool)> = tx.query_row("SELECT palace, waiting FROM devices WHERE id=?1", [device], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        if let Some((p, waiting)) = state
            && p == palace
        {
            return Ok(!waiting);
        }
        let used = tx.execute("DELETE FROM codes WHERE hash=?1 AND palace=?2 AND expires>=?3", params![hash(code), palace, now()])?;
        if used == 0 {
            return refuse(ErrorCode::BadCode, "");
        }
        let n: i64 = tx.query_row("SELECT count(*) FROM devices WHERE palace=?1", [palace], |r| r.get(0))?;
        let most = admin::settings_of(&tx)?.max_devices.unwrap_or(admin::MAX_DEVICES);
        if n >= most {
            return refuse(ErrorCode::Limit, &format!("{most} devices"));
        }
        tx.execute("INSERT OR REPLACE INTO devices VALUES(?1,?2,?3,1,?4,?4)", params![device, palace, clean(name), now()])?;
        tx.commit()?;
        Ok(false)
    }

    pub fn new_code(&self, device: &str) -> Result<(String, i64), Refused> {
        let palace = self.palace_of(device)?;
        self.code(Some(&palace), CODE_SECS).map_err(|e| Refused(ErrorCode::Internal, e.to_string()))
    }

    pub fn decide(&self, by: &str, device: &str, accept: bool) -> Result<(), Refused> {
        let palace = self.palace_of(by)?;
        let sql = if accept { "UPDATE devices SET waiting=0 WHERE id=?1 AND palace=?2 AND waiting=1" } else { "DELETE FROM devices WHERE id=?1 AND palace=?2 AND waiting=1" };
        self.db().execute(sql, [device, &palace])?;
        Ok(())
    }

    fn list(&self, palace: Option<&str>, this: &str) -> rusqlite::Result<Vec<Device>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,name,added,seen,waiting FROM devices WHERE ?1 IS NULL OR palace=?1 ORDER BY added, id")?;
        q.query_map([palace], |r| {
            let id: String = r.get(0)?;
            Ok(Device { this: id == this, id, name: r.get(1)?, added: r.get(2)?, seen: r.get(3)?, waiting: r.get(4)? })
        })?
        .collect()
    }

    pub fn devices(&self, by: &str) -> Result<Vec<Device>, Refused> {
        let palace = self.palace_of(by)?;
        Ok(self.list(Some(&palace), by)?)
    }

    /// For the operator: every device.
    pub fn all_devices(&self) -> Result<Vec<Device>> {
        Ok(self.list(None, "")?)
    }

    pub fn revoke(&self, by: &str, device: &str) -> Result<(), Refused> {
        let palace = self.palace_of(by)?;
        self.db().execute("DELETE FROM devices WHERE id=?1 AND palace=?2", [device, &palace])?;
        Ok(())
    }

    /// For the operator. The id may be shortened as long as it is unambiguous.
    pub fn remove(&self, prefix: &str) -> Result<Option<Device>> {
        if prefix.len() < 6 {
            anyhow::bail!("please give at least 6 characters of the device id");
        }
        let mut hits: Vec<Device> = self.all_devices()?.into_iter().filter(|d| d.id.starts_with(prefix)).collect();
        if hits.len() > 1 {
            anyhow::bail!("several devices start with {prefix}");
        }
        let Some(d) = hits.pop() else { return Ok(None) };
        self.db().execute("DELETE FROM devices WHERE id=?1", [&d.id])?;
        Ok(Some(d))
    }

    pub fn forget(&self, by: &str) -> Result<(), Refused> {
        let palace = self.palace_of(by)?;
        self.db().execute("DELETE FROM palaces WHERE id=?1", [&palace])?;
        Ok(())
    }

    pub fn rekey(&self, by: &str, new: &str) -> Result<(), Refused> {
        let palace = self.palace_of(by)?;
        if new.len() != 26 {
            return refuse(ErrorCode::Internal, "palace id");
        }
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM devices WHERE palace=?1 AND id<>?2", [&palace, by])?;
        tx.execute("DELETE FROM batches WHERE palace=?1", [&palace])?;
        tx.execute("DELETE FROM codes WHERE palace=?1", [&palace])?;
        // encrypted with the old key: nobody could open them any more
        tx.execute("DELETE FROM files WHERE palace=?1", [&palace])?;
        // what the operator has deleted stays deleted: the ids are the same with the new key
        tx.execute("DELETE FROM file_info WHERE palace=?1 AND removed=0", [&palace])?;
        tx.execute("UPDATE palaces SET id=?2, seq=0, snap_seq=0, snap=NULL WHERE id=?1", [&palace, new])?;
        tx.commit()?;
        Ok(())
    }

    pub fn push(&self, by: &str, data: &[u8]) -> Result<(String, u64), Refused> {
        let palace = self.palace_of(by)?;
        let mut db = self.db();
        let tx = db.transaction()?;
        let stored = entries_size(&tx, &palace)?;
        if stored + data.len() as i64 > MAX_STORED {
            return refuse(ErrorCode::Limit, "256 MB");
        }
        let seq: i64 = tx.query_row("UPDATE palaces SET seq=seq+1 WHERE id=?1 RETURNING seq", [&palace], |r| r.get(0))?;
        tx.execute("INSERT INTO batches VALUES(?1,?2,?3)", params![palace, seq, data])?;
        tx.commit()?;
        Ok((palace, seq as u64))
    }

    /// `preset`: how much entries and files of one palace may take together, unless the operator has set it.
    pub fn storage(&self, by: &str, preset: u64) -> Result<Storage, Refused> {
        let palace = self.palace_of(by)?;
        let db = self.db();
        let mut q = db.prepare(
            // A file the operator has deleted has one piece more than there are: for apps that do not know the last column that is neither
            // missing (they would upload it again) nor complete (they would delete their own copy).
            "SELECT f.id, f.parts, f.added, count(p.part), coalesce(sum(length(p.data)),0), coalesce(i.kind,''), 0 FROM files f
             LEFT JOIN file_info i ON i.palace=f.palace AND i.id=f.id
             LEFT JOIN pieces p ON p.palace=f.palace AND p.file=f.id WHERE f.palace=?1 GROUP BY f.id
             UNION ALL SELECT id, parts, added, parts+1, size, kind, 1 FROM file_info WHERE palace=?1 AND removed>0 ORDER BY 3, 1",
        )?;
        let list: Vec<StoredFile> = q
            .query_map([&palace], |r| Ok(StoredFile { id: r.get(0)?, parts: r.get(1)?, added: r.get(2)?, have: r.get(3)?, size: r.get::<_, i64>(4)? as u64, kind: r.get(5)?, removed: r.get(6)? }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Storage { entries: entries_size(&db, &palace)? as u64, files: list.iter().filter(|f| !f.removed).map(|f| f.size).sum(), limit: admin::limit_of(&db, &palace, preset)?, list })
    }

    pub fn put_part(&self, by: &str, file: &str, part: u32, parts: u32, data: &[u8], kind: Option<&str>, preset: u64) -> Result<(), Refused> {
        let palace = self.palace_of(by)?;
        if parts == 0 || parts > MAX_PARTS || data.len() > MAX_PART {
            return refuse(ErrorCode::Limit, "100 MB");
        }
        if part >= parts || file.is_empty() || file.len() > 64 {
            return refuse(ErrorCode::Internal, "part");
        }
        let mut db = self.db();
        let tx = db.transaction()?;
        let limit = admin::limit_of(&tx, &palace, preset)?;
        if tx.query_row("SELECT 1 FROM file_info WHERE palace=?1 AND id=?2 AND removed>0", [palace.as_str(), file], |_| Ok(())).optional()?.is_some() {
            return refuse(ErrorCode::Limit, "removed by the operator");
        }
        let known: Option<u32> = tx.query_row("SELECT parts FROM files WHERE palace=?1 AND id=?2", [palace.as_str(), file], |r| r.get(0)).optional()?;
        match known {
            Some(n) if n == parts => {}
            Some(_) => return refuse(ErrorCode::Internal, "part"),
            None => {
                let n: i64 = tx.query_row("SELECT count(*) FROM files WHERE palace=?1", [&palace], |r| r.get(0))?;
                if n >= MAX_FILES {
                    return refuse(ErrorCode::Limit, "5000 files");
                }
                tx.execute("INSERT INTO files VALUES(?1,?2,?3,?4)", params![palace, file, parts, now()])?;
            }
        }
        let files: i64 = tx.query_row("SELECT coalesce(sum(length(data)),0) FROM pieces WHERE palace=?1 AND NOT (file=?2 AND part=?3)", params![palace, file, part], |r| r.get(0))?;
        if (entries_size(&tx, &palace)? + files) as u64 + data.len() as u64 > limit {
            return refuse(ErrorCode::Limit, &format!("{} MB", limit / (1024 * 1024)));
        }
        tx.execute("INSERT OR REPLACE INTO pieces VALUES(?1,?2,?3,?4)", params![palace, file, part, data])?;
        if let Some(k) = kind.map(admin::kind).filter(|k| !k.is_empty()) {
            tx.execute("INSERT INTO file_info(palace,id,kind) VALUES(?1,?2,?3) ON CONFLICT(palace,id) DO UPDATE SET kind=?3", params![palace, file, k])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The piece and the number of pieces; None while the file is not here completely.
    pub fn part(&self, by: &str, file: &str, part: u32) -> Result<Option<(u32, Vec<u8>)>, Refused> {
        let palace = self.palace_of(by)?;
        let sql = "SELECT f.parts, p.data FROM files f JOIN pieces p ON p.palace=f.palace AND p.file=f.id AND p.part=?3
                   WHERE f.palace=?1 AND f.id=?2 AND f.parts=(SELECT count(*) FROM pieces WHERE palace=?1 AND file=?2)";
        Ok(self.db().query_row(sql, params![palace, file, part], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    /// The kinds of files that were uploaded before devices said them.
    pub fn describe_files(&self, by: &str, files: &[(String, String)]) -> Result<(), Refused> {
        let palace = self.palace_of(by)?;
        let mut db = self.db();
        let tx = db.transaction()?;
        for (f, k) in files.iter().take(MAX_FILES as usize) {
            tx.execute(
                "INSERT INTO file_info(palace,id,kind) SELECT palace,id,?3 FROM files WHERE palace=?1 AND id=?2 ON CONFLICT(palace,id) DO UPDATE SET kind=?3",
                params![palace, f, admin::kind(k)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn drop_files(&self, by: &str, files: &[String]) -> Result<(), Refused> {
        let palace = self.palace_of(by)?;
        let mut db = self.db();
        let tx = db.transaction()?;
        for f in files {
            tx.execute("DELETE FROM files WHERE palace=?1 AND id=?2", [&palace, f])?;
            tx.execute("DELETE FROM file_info WHERE palace=?1 AND id=?2", [&palace, f])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn latest(&self, by: &str) -> Result<(String, u64), Refused> {
        let palace = self.palace_of(by)?;
        let seq: i64 = self.db().query_row("SELECT seq FROM palaces WHERE id=?1", [&palace], |r| r.get(0))?;
        Ok((palace, seq as u64))
    }

    pub fn pull(&self, by: &str, after: u64) -> Result<Changes, Refused> {
        let palace = self.palace_of(by)?;
        // one read transaction: a snapshot stored meanwhile must not leave a gap
        let mut db = self.db();
        let tx = db.transaction()?;
        let (latest, snap_seq): (i64, i64) = tx.query_row("SELECT seq,snap_seq FROM palaces WHERE id=?1", [&palace], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut out = Changes { latest: latest as u64, loose: (latest - snap_seq) as u64, ..Default::default() };
        let after = after.min(i64::MAX as u64) as i64;
        if after < snap_seq {
            let data = tx.query_row("SELECT snap FROM palaces WHERE id=?1", [&palace], |r| r.get(0))?;
            out.snapshot = Some(Sealed { seq: snap_seq as u64, data });
            return Ok(out);
        }
        let mut q = tx.prepare("SELECT seq,data FROM batches WHERE palace=?1 AND seq>?2 ORDER BY seq")?;
        let mut rows = q.query(params![palace, after])?;
        let mut size = 0;
        while let Some(r) = rows.next()? {
            let data: Vec<u8> = r.get(1)?;
            size += data.len();
            if size > PORTION && !out.batches.is_empty() {
                break;
            }
            out.batches.push(Sealed { seq: r.get::<_, i64>(0)? as u64, data });
        }
        Ok(out)
    }

    /// Stores the whole state and only then drops what it contains.
    pub fn snapshot(&self, by: &str, upto: u64, data: &[u8]) -> Result<(), Refused> {
        let palace = self.palace_of(by)?;
        let mut db = self.db();
        let tx = db.transaction()?;
        let n = tx.execute("UPDATE palaces SET snap=?3, snap_seq=?2 WHERE id=?1 AND snap_seq<?2 AND seq>=?2", params![palace, upto as i64, data])?;
        // another device was faster: nothing to do
        if n == 1 {
            tx.execute("DELETE FROM batches WHERE palace=?1 AND seq<=?2", params![palace, upto as i64])?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAA";
    const Q: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBB";

    fn code<T: std::fmt::Debug>(r: Result<T, Refused>) -> ErrorCode {
        r.unwrap_err().0
    }

    #[test]
    fn codes_work_once_and_only_for_their_purpose() {
        let s = Store::in_memory().unwrap();
        assert_eq!(code(s.push("a", b"x")), ErrorCode::NotPaired);
        let (inv, _) = s.invitation().unwrap();
        assert_eq!(code(s.join("a", &inv, P, "A")), ErrorCode::BadCode);
        s.redeem("a", &inv, P, "A\n\u{7}").unwrap();
        s.redeem("a", &inv, P, "A").unwrap();
        assert_eq!(code(s.redeem("b", &inv, P, "B")), ErrorCode::BadCode);
        assert_eq!(s.devices("a").unwrap()[0].name, "A");

        let (c, _) = s.new_code("a").unwrap();
        assert_eq!(code(s.redeem("b", &c, Q, "B")), ErrorCode::BadCode);
        assert_eq!(code(s.join("b", &c, Q, "B")), ErrorCode::BadCode);
        assert!(!s.join("b", &c, P, "B").unwrap());
        assert_eq!(code(s.pull("b", 0)), ErrorCode::NotPaired, "waiting devices get nothing");
        assert_eq!(code(s.join("c", &c, P, "C")), ErrorCode::BadCode);
        s.decide("a", "b", true).unwrap();
        assert!(s.join("b", "", P, "B").unwrap());
        s.revoke("b", "a").unwrap();
        assert_eq!(code(s.pull("a", 0)), ErrorCode::NotPaired);

        s.db().execute("INSERT INTO codes VALUES(?1,NULL,?2)", params![hash("OLD"), now() - 1]).unwrap();
        assert_eq!(code(s.redeem("d", "OLD", P, "D")), ErrorCode::BadCode);
    }

    #[test]
    fn a_team_code_opens_a_palace_for_each_person() {
        let s = Store::in_memory().unwrap();
        assert!(s.team_code("", 0, 30).is_err() && s.team_code("", 5, 4000).is_err());
        let (c, t) = s.team_code(" Vertrieb ", 2, 30).unwrap();
        s.redeem("a", &c, P, "A").unwrap();
        s.redeem("a", &c, P, "A").unwrap();
        assert_eq!(code(s.redeem("x", &c, P, "X")), ErrorCode::BadCode, "nobody joins a palace with it");
        assert_eq!(code(s.join("x", &c, P, "X")), ErrorCode::BadCode);
        s.redeem("b", &c, Q, "B").unwrap();
        assert_eq!(code(s.redeem("c", &c, "CCCCCCCCCCCCCCCCCCCCCCCCCC", "C")), ErrorCode::BadCode, "used up");
        let l = s.team_codes().unwrap();
        assert_eq!((l[0].label.as_str(), l[0].used, l[0].people), ("Vertrieb", 2, 2));

        let (c, _) = s.team_code("", 5, 1).unwrap();
        s.db().execute("UPDATE team_codes SET expires=?1 WHERE label='Team'", [now() - 1]).unwrap();
        assert_eq!(code(s.redeem("d", &c, "DDDDDDDDDDDDDDDDDDDDDDDDDD", "D")), ErrorCode::BadCode);
        let (c, other) = s.team_code("Weg", 5, 1).unwrap();
        assert!(s.revoke_team_code(&other.id.to_uppercase()).unwrap() && !s.revoke_team_code(&other.id).unwrap());
        assert_eq!(code(s.redeem("d", &c, "DDDDDDDDDDDDDDDDDDDDDDDDDD", "D")), ErrorCode::BadCode);
        assert!(s.pull("a", 0).is_ok() && t.expires > now() + 29 * DAY);
    }

    #[test]
    fn files_have_a_limit_and_belong_to_one_palace() {
        let s = Store::in_memory().unwrap();
        for (d, p) in [("a", P), ("b", Q)] {
            let (i, _) = s.invitation().unwrap();
            s.redeem(d, &i, p, d).unwrap();
        }
        s.push("a", b"12345").unwrap();
        s.put_part("a", "f", 0, 2, b"abc", None, 11).unwrap();
        assert!(s.part("a", "f", 0).unwrap().is_none(), "half a file is none");
        assert_eq!(code(s.put_part("a", "f", 1, 2, b"defg", None, 11)), ErrorCode::Limit);
        s.put_part("a", "f", 1, 2, b"def", None, 11).unwrap();
        s.put_part("a", "f", 1, 2, b"DEF", None, 11).unwrap();
        assert_eq!(s.part("a", "f", 1).unwrap(), Some((2, b"DEF".to_vec())));
        assert!(s.part("b", "f", 1).unwrap().is_none());
        assert_eq!(code(s.put_part("a", "g", 0, MAX_PARTS + 1, b"", None, 99)), ErrorCode::Limit);
        let u = s.storage("a", 11).unwrap();
        assert_eq!((u.entries, u.files, u.list.len(), u.list[0].have), (5, 6, 1, 2));
        s.drop_files("b", &["f".into()]).unwrap();
        assert_eq!(s.storage("a", 11).unwrap().files, 6);
        s.drop_files("a", &["f".into()]).unwrap();
        assert_eq!(s.storage("a", 11).unwrap().files, 0);
        s.put_part("a", "h", 0, 1, b"x", None, 99).unwrap();
        s.rekey("a", "CCCCCCCCCCCCCCCCCCCCCCCCCC").unwrap();
        assert!(s.storage("a", 11).unwrap().list.is_empty());
    }

    #[test]
    fn palaces_are_separate_and_snapshots_replace_changes() {
        let s = Store::in_memory().unwrap();
        for (d, p) in [("a", P), ("b", Q)] {
            let (i, _) = s.invitation().unwrap();
            s.redeem(d, &i, p, d).unwrap();
        }
        for i in 0..5u8 {
            s.push("a", &[i]).unwrap();
        }
        assert_eq!(s.pull("b", 0).unwrap().latest, 0);
        s.revoke("b", "a").unwrap();
        s.decide("b", "a", false).unwrap();
        assert_eq!(s.devices("a").unwrap().len(), 1, "others cannot touch it");
        s.snapshot("a", 9, b"too far").unwrap();
        s.snapshot("a", 3, b"snap").unwrap();
        s.snapshot("a", 2, b"late").unwrap();
        let c = s.pull("a", 1).unwrap();
        assert_eq!((c.snapshot.unwrap(), c.batches.len()), (Sealed { seq: 3, data: b"snap".to_vec() }, 0));
        let c = s.pull("a", 3).unwrap();
        assert_eq!((c.snapshot, c.batches.len(), c.latest, c.loose), (None, 2, 5, 2));
        s.rekey("a", "CCCCCCCCCCCCCCCCCCCCCCCCCC").unwrap();
        assert_eq!(s.pull("a", 0).unwrap(), Changes::default());
        s.forget("a").unwrap();
        assert_eq!(code(s.pull("a", 0)), ErrorCode::NotPaired);
        assert_eq!(s.all_devices().unwrap().len(), 1);
        assert!(s.remove("b").is_err());
    }
}
