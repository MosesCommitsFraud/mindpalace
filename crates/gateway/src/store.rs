//! The database: who may do what, and the encrypted changes. Every access checks the device anew, so that a removal
//! from another process (`gateway revoke`) takes effect at once.

use anyhow::{Context, Result};
use mindpalace_link::proto::{Changes, Device, ErrorCode, Sealed};
use mindpalace_sync::seal::to_text;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_DEVICES: i64 = 20;
/// Encrypted data per palace.
pub const MAX_STORED: i64 = 256 * 1024 * 1024;
/// How much one answer to `Pull` carries.
const PORTION: usize = 8 * 1024 * 1024;
const INVITATION_SECS: i64 = 60 * 60;
const CODE_SECS: i64 = 10 * 60;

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
fn clean(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).take(60).collect();
    if n.trim().is_empty() { "?".into() } else { n.trim().into() }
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
             CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);",
        )?;
        Ok(Self(Mutex::new(c)))
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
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
        let used = tx.execute("DELETE FROM codes WHERE hash=?1 AND palace IS NULL AND expires>=?2", params![hash(code), now()])?;
        if used == 0 {
            return refuse(ErrorCode::BadCode, "");
        }
        if palace.len() != 26 {
            return refuse(ErrorCode::Internal, "palace id");
        }
        tx.execute("INSERT OR IGNORE INTO palaces(id,created) VALUES(?1,?2)", params![palace, now()])?;
        tx.execute("INSERT OR REPLACE INTO devices VALUES(?1,?2,?3,0,?4,?4)", params![device, palace, clean(name), now()])?;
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
        if n >= MAX_DEVICES {
            return refuse(ErrorCode::Limit, "20 devices");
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
        tx.execute("UPDATE palaces SET id=?2, seq=0, snap_seq=0, snap=NULL WHERE id=?1", [&palace, new])?;
        tx.commit()?;
        Ok(())
    }

    pub fn push(&self, by: &str, data: &[u8]) -> Result<(String, u64), Refused> {
        let palace = self.palace_of(by)?;
        let mut db = self.db();
        let tx = db.transaction()?;
        let stored: i64 = tx.query_row(
            "SELECT coalesce(length(snap),0) + (SELECT coalesce(sum(length(data)),0) FROM batches WHERE palace=?1) FROM palaces WHERE id=?1",
            [&palace],
            |r| r.get(0),
        )?;
        if stored + data.len() as i64 > MAX_STORED {
            return refuse(ErrorCode::Limit, "256 MB");
        }
        let seq: i64 = tx.query_row("UPDATE palaces SET seq=seq+1 WHERE id=?1 RETURNING seq", [&palace], |r| r.get(0))?;
        tx.execute("INSERT INTO batches VALUES(?1,?2,?3)", params![palace, seq, data])?;
        tx.commit()?;
        Ok((palace, seq as u64))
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
