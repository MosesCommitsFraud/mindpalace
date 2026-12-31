//! What the operator sees and changes: who takes how much room, files by size and kind, settings. Contents and names
//! of files are encrypted with keys only the devices have, so there is nothing here that could show them.

use crate::store::{DAY, Store, clean, entries_size, now};
use anyhow::{Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const MB: u64 = 1024 * 1024;
const SETTINGS: &str = "settings";

/// Set on the administration page; `None` falls back to the environment or the default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub storage_limit_mb: Option<u64>,
    pub max_devices: Option<i64>,
    pub ai_per_hour: Option<usize>,
    /// What a new team code gets unless said otherwise; 0 days = no end.
    pub team_days: Option<i64>,
    pub team_people: Option<i64>,
}

pub const TEAM_DAYS: i64 = 365;
pub const TEAM_PEOPLE: i64 = 20;
pub const AI_PER_HOUR: usize = 300;
pub const MAX_DEVICES: i64 = 20;

impl Person {
    /// How to call them: the operator's note, their own name, or else the first device.
    pub fn called(&self) -> &str {
        [&self.label, &self.name].into_iter().find(|n| !n.is_empty()).or(self.devices.first().map(|d| &d.name)).map_or("(no name)", |n| n)
    }
}

impl Settings {
    fn check(&self) -> Result<()> {
        let within = |name: &str, v: Option<i64>, min: i64, max: i64| match v {
            Some(v) if !(min..=max).contains(&v) => bail!("{name} must be between {min} and {max}"),
            _ => Ok(()),
        };
        within("storage_limit_mb", self.storage_limit_mb.map(|v| v.min(i64::MAX as u64) as i64), 1, 100_000_000)?;
        within("max_devices", self.max_devices, 1, 1000)?;
        within("ai_per_hour", self.ai_per_hour.map(|v| v.min(i64::MAX as usize) as i64), 0, 1_000_000)?;
        within("team_days", self.team_days, 0, 3650)?;
        within("team_people", self.team_people, 1, 1000)
    }
}

/// One palace.
#[derive(Debug, Clone, Serialize)]
pub struct Person {
    pub id: String,
    /// What the operator noted; goes before `name`.
    pub label: String,
    /// Who the owner says to be: the person marked as "Ich" in their palace.
    pub name: String,
    /// Whether an app has said anything about the name; without a name it then says that nobody is marked as "Ich".
    pub asked: bool,
    /// The team code it was opened with.
    pub via: String,
    pub created: i64,
    pub seen: i64,
    pub entries: u64,
    pub files: u64,
    pub file_count: u64,
    /// Files the operator has deleted and devices still have in their entries.
    pub removed_count: u64,
    /// Its own limit; None = the one for everybody.
    pub limit_mb: Option<u64>,
    pub devices: Vec<PersonDevice>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PersonDevice {
    pub id: String,
    pub name: String,
    pub added: i64,
    pub seen: i64,
    pub waiting: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileRow {
    pub person: String,
    pub id: String,
    /// "pdf", "jpg", …; empty when the device has not said it.
    pub kind: String,
    /// "image", "document", …, see [`mindpalace_link::kind`]
    pub group: &'static str,
    pub size: u64,
    pub added: i64,
    /// "complete", "partial" or "removed"
    pub state: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Disk {
    pub size: u64,
    /// Inside the file, left over from what was deleted; new data goes there first.
    pub free: u64,
}

/// "PDF" → "pdf". Devices only say the kind, never the name; anything else is not kept.
pub fn kind(text: &str) -> String {
    let k = text.trim().trim_start_matches('.').to_ascii_lowercase();
    if (1..=12).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric()) { k } else { String::new() }
}

pub(crate) fn settings_of(c: &Connection) -> rusqlite::Result<Settings> {
    let s: Option<String> = c.query_row("SELECT v FROM meta WHERE k=?1", [SETTINGS], |r| r.get(0)).optional()?;
    Ok(s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
}

/// How many bytes a palace may take: its own limit, the one from the administration page, or the preset.
pub(crate) fn limit_of(c: &Connection, palace: &str, preset: u64) -> rusqlite::Result<u64> {
    let own: Option<Option<u64>> = c.query_row("SELECT limit_mb FROM palace_info WHERE palace=?1", [palace], |r| r.get(0)).optional()?;
    Ok(match own.flatten() {
        Some(mb) => mb.saturating_mul(MB),
        None => settings_of(c)?.storage_limit_mb.map_or(preset, |mb| mb.saturating_mul(MB)),
    })
}

fn known(c: &Connection, person: &str) -> Result<()> {
    if c.query_row("SELECT 1 FROM palaces WHERE id=?1", [person], |_| Ok(())).optional()?.is_none() {
        bail!("this person is no longer there");
    }
    Ok(())
}

impl Store {
    pub fn settings(&self) -> Result<Settings> {
        Ok(settings_of(&self.db())?)
    }

    pub fn set_settings(&self, s: &Settings) -> Result<()> {
        s.check()?;
        self.set_meta(SETTINGS, &serde_json::to_string(s)?)
    }

    pub fn disk(&self) -> Result<Disk> {
        let db = self.db();
        let n = |p: &str| db.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, i64>(0));
        let page = n("page_size")? as u64;
        Ok(Disk { size: n("page_count")? as u64 * page, free: n("freelist_count")? as u64 * page })
    }

    /// Gives the room of deleted data back to the disk. Devices wait meanwhile.
    pub fn compact(&self) -> Result<Disk> {
        self.db().execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        self.disk()
    }

    pub fn people(&self) -> Result<Vec<Person>> {
        let db = self.db();
        let mut devices: HashMap<String, Vec<PersonDevice>> = HashMap::new();
        let mut q = db.prepare("SELECT palace,id,name,added,seen,waiting FROM devices ORDER BY added,id")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, PersonDevice { id: r.get(1)?, name: r.get(2)?, added: r.get(3)?, seen: r.get(4)?, waiting: r.get(5)? })))?;
        for row in rows {
            let (p, d) = row?;
            devices.entry(p).or_default().push(d);
        }
        let mut q = db.prepare(
            "SELECT p.id, p.created, coalesce(i.label,''), coalesce(i.via,''), i.limit_mb,
                (SELECT count(*) FROM files WHERE palace=p.id), (SELECT coalesce(sum(length(data)),0) FROM pieces WHERE palace=p.id),
                (SELECT count(*) FROM file_info WHERE palace=p.id AND removed>0), coalesce(n.name,''), n.name IS NOT NULL
             FROM palaces p LEFT JOIN palace_info i ON i.palace=p.id LEFT JOIN palace_names n ON n.palace=p.id ORDER BY p.created, p.id",
        )?;
        let mut out: Vec<Person> = q
            .query_map([], |r| {
                let id: String = r.get(0)?;
                let devices = devices.remove(&id).unwrap_or_default();
                Ok(Person {
                    created: r.get(1)?,
                    label: r.get(2)?,
                    via: r.get(3)?,
                    limit_mb: r.get(4)?,
                    file_count: r.get::<_, i64>(5)? as u64,
                    files: r.get::<_, i64>(6)? as u64,
                    removed_count: r.get::<_, i64>(7)? as u64,
                    name: r.get(8)?,
                    asked: r.get(9)?,
                    entries: 0,
                    seen: devices.iter().map(|d| d.seen).max().unwrap_or(0),
                    devices,
                    id,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        for p in &mut out {
            p.entries = entries_size(&db, &p.id)? as u64;
        }
        Ok(out)
    }

    /// `label`: how the operator calls this person. `limit_mb`: Some(None) = as for everybody.
    pub fn set_person(&self, person: &str, label: Option<&str>, limit_mb: Option<Option<u64>>) -> Result<()> {
        if limit_mb.flatten().is_some_and(|l| !(1..=100_000_000).contains(&l)) {
            bail!("the limit must be at least 1 MB");
        }
        let db = self.db();
        known(&db, person)?;
        db.execute("INSERT OR IGNORE INTO palace_info(palace) VALUES(?1)", [person])?;
        if let Some(l) = label {
            db.execute("UPDATE palace_info SET label=?2 WHERE palace=?1", params![person, if l.trim().is_empty() { String::new() } else { clean(l) }])?;
        }
        if let Some(l) = limit_mb {
            db.execute("UPDATE palace_info SET limit_mb=?2 WHERE palace=?1", params![person, l])?;
        }
        Ok(())
    }

    /// Everything of a person at the gateway: entries, files, devices. What the devices have stays on them.
    pub fn delete_person(&self, person: &str) -> Result<()> {
        let db = self.db();
        known(&db, person)?;
        db.execute("DELETE FROM palaces WHERE id=?1", [person])?;
        Ok(())
    }

    /// The files of one person or of everybody, the largest first.
    pub fn files_of(&self, person: Option<&str>) -> Result<Vec<FileRow>> {
        let db = self.db();
        if let Some(p) = person {
            known(&db, p)?;
        }
        let mut q = db.prepare(
            "SELECT f.palace, f.id, coalesce(i.kind,''), coalesce(sum(length(p.data)),0), f.added, count(p.part)=f.parts FROM files f
                LEFT JOIN file_info i ON i.palace=f.palace AND i.id=f.id LEFT JOIN pieces p ON p.palace=f.palace AND p.file=f.id
                WHERE ?1 IS NULL OR f.palace=?1 GROUP BY f.palace, f.id
             UNION ALL SELECT palace, id, kind, size, added, NULL FROM file_info WHERE removed>0 AND (?1 IS NULL OR palace=?1)
             ORDER BY 4 DESC, 1, 2",
        )?;
        let rows = q.query_map([person], |r| {
            let state = match r.get::<_, Option<bool>>(5)? {
                Some(true) => "complete",
                Some(false) => "partial",
                None => "removed",
            };
            let kind: String = r.get(2)?;
            Ok(FileRow { person: r.get(0)?, id: r.get(1)?, group: mindpalace_link::kind::group(&kind), kind, size: r.get::<_, i64>(3)? as u64, added: r.get(4)?, state })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Deletes files and remembers that, or the next device that has them would bring them back. Returns the bytes.
    pub fn delete_files(&self, person: &str, files: &[String]) -> Result<u64> {
        let mut db = self.db();
        known(&db, person)?;
        let tx = db.transaction()?;
        let mut freed = 0;
        for f in files {
            let row: Option<(i64, i64, i64)> = tx
                .query_row(
                    "SELECT parts, added, (SELECT coalesce(sum(length(data)),0) FROM pieces WHERE palace=?1 AND file=?2) FROM files WHERE palace=?1 AND id=?2",
                    [person, f],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let Some((parts, added, size)) = row else { continue };
            tx.execute("DELETE FROM files WHERE palace=?1 AND id=?2", [person, f])?;
            tx.execute(
                "INSERT INTO file_info(palace,id,removed,parts,size,added) VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(palace,id) DO UPDATE SET removed=?3, parts=?4, size=?5, added=?6",
                params![person, f, now(), parts, size, added],
            )?;
            freed += size as u64;
        }
        tx.commit()?;
        Ok(freed)
    }

    /// Devices that still have the files may upload them again.
    pub fn allow_files(&self, person: &str, files: &[String]) -> Result<()> {
        let mut db = self.db();
        known(&db, person)?;
        let tx = db.transaction()?;
        for f in files {
            tx.execute("UPDATE file_info SET removed=0 WHERE palace=?1 AND id=?2", [person, f])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Changes a team code that is already with people: the code itself stays the same. `days` counts from today,
    /// 0 = no end.
    pub fn set_team_code(&self, id: &str, label: Option<&str>, people: Option<i64>, days: Option<i64>) -> Result<()> {
        if people.is_some_and(|p| !(1..=1000).contains(&p)) || days.is_some_and(|d| !(0..=3650).contains(&d)) {
            bail!("a team code is for 1 to 1000 people and valid for up to 3650 days, or without end (0)");
        }
        let n = self.db().execute(
            "UPDATE team_codes SET label=coalesce(?2,label), people=coalesce(?3,people), expires=coalesce(?4,expires) WHERE id=?1",
            params![id.trim().to_lowercase(), label.filter(|l| !l.trim().is_empty()).map(clean), people, days.map(ends)],
        )?;
        if n == 0 {
            bail!("there is no team code {id}");
        }
        Ok(())
    }
}

/// The end of the year 9999, for codes without one.
pub const NEVER: i64 = 253_402_300_799;

/// When something that is valid for so many days from now on ends.
pub fn ends(days: i64) -> i64 {
    if days == 0 { NEVER } else { now() + days * DAY }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mindpalace_link::proto::ErrorCode;

    const P: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAA";
    const Q: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBB";

    fn two(s: &Store) {
        let (c, _) = s.team_code("Vertrieb", 5, 0).unwrap();
        s.redeem("a", &c, P, "iPhone A").unwrap();
        s.redeem("b", &c, Q, "PC B").unwrap();
    }

    #[test]
    fn shows_who_takes_how_much_room() {
        let s = Store::in_memory().unwrap();
        two(&s);
        s.push("a", b"12345").unwrap();
        s.put_part("a", "f", 0, 1, b"abc", Some("PDF"), 99).unwrap();
        s.put_part("a", "g", 0, 2, b"abcd", Some("../x"), 99).unwrap();
        s.set_person(P, Some(" Anna "), None).unwrap();
        let l = s.people().unwrap();
        let a = l.iter().find(|p| p.id == P).unwrap();
        assert_eq!((a.label.as_str(), a.via.as_str(), a.entries, a.files, a.file_count, a.devices.len()), ("Anna", "Vertrieb", 5, 7, 2, 1));
        assert!(l.iter().any(|p| p.id == Q && p.files == 0 && p.devices[0].name == "PC B"));
        let f = s.files_of(Some(P)).unwrap();
        assert_eq!(f.iter().map(|f| (f.kind.as_str(), f.size, f.state)).collect::<Vec<_>>(), [("", 4, "partial"), ("pdf", 3, "complete")]);
        s.describe_files("b", &[("f".into(), "jpg".into())]).unwrap();
        s.describe_files("a", &[("g".into(), "mov".into()), ("none".into(), "mov".into())]).unwrap();
        let f = s.files_of(Some(P)).unwrap();
        assert_eq!(f.iter().map(|f| f.kind.as_str()).collect::<Vec<_>>(), ["mov", "pdf"]);
        assert!(s.files_of(Some("x")).is_err() && s.files_of(None).unwrap() == s.files_of(Some(P)).unwrap() && s.files_of(Some(Q)).unwrap().is_empty());
    }

    #[test]
    fn a_deleted_file_stays_away_until_it_is_allowed_again() {
        let s = Store::in_memory().unwrap();
        two(&s);
        s.put_part("a", "f", 0, 1, b"abc", Some("pdf"), 99).unwrap();
        assert_eq!(s.delete_files(Q, &["f".into()]).unwrap(), 0, "files belong to one person");
        assert_eq!(s.delete_files(P, &["f".into()]).unwrap(), 3);
        assert_eq!(s.files_of(Some(P)).unwrap()[0].state, "removed");
        assert_eq!((s.people().unwrap()[0].files, s.people().unwrap()[0].removed_count), (0, 1));
        // what an app that does not know `removed` concludes from it: nothing to upload, and not safe at the gateway either
        let l = s.storage("a", 99).unwrap();
        let f = &l.list[0];
        assert!(f.have >= f.parts && f.have != f.parts && f.removed && f.size == 3 && l.files == 0);
        assert_eq!(s.put_part("a", "f", 0, 1, b"abc", None, 99).unwrap_err().0, ErrorCode::Limit);
        assert!(s.part("a", "f", 0).unwrap().is_none());
        // a new key does not bring it back
        const N: &str = "NNNNNNNNNNNNNNNNNNNNNNNNNN";
        s.rekey("a", N).unwrap();
        assert!(s.storage("a", 99).unwrap().list[0].removed);
        s.rekey("a", P).unwrap();
        s.allow_files(P, &["f".into()]).unwrap();
        assert!(s.storage("a", 99).unwrap().list.is_empty());
        s.put_part("a", "f", 0, 1, b"abc", None, 99).unwrap();
        assert_eq!(s.files_of(Some(P)).unwrap()[0].kind, "pdf", "the kind is still known");
        // the entry is gone on the devices as well: nothing is left to remember
        s.delete_files(P, &["f".into()]).unwrap();
        s.drop_files("a", &["f".into()]).unwrap();
        assert!(s.files_of(Some(P)).unwrap().is_empty());
    }

    #[test]
    fn people_are_called_by_their_own_name() {
        let s = Store::in_memory().unwrap();
        two(&s);
        let called = || s.people().unwrap().iter().find(|p| p.id == P).unwrap().called().to_string();
        assert_eq!(called(), "iPhone A");
        s.introduce("a", " Anna\nBerg ").unwrap();
        assert_eq!(called(), "AnnaBerg");
        s.set_person(P, Some("Anna (Vertrieb)"), None).unwrap();
        assert_eq!(called(), "Anna (Vertrieb)");
        s.set_person(P, Some(""), None).unwrap();
        // a new key does not make a stranger of them
        const N: &str = "NNNNNNNNNNNNNNNNNNNNNNNNNN";
        s.rekey("a", N).unwrap();
        assert_eq!(s.people().unwrap().iter().find(|p| p.id == N).unwrap().name, "AnnaBerg");
        s.introduce("a", "").unwrap();
        // nobody is marked there, while the other app has never said anything
        assert!(s.people().unwrap().iter().all(|p| p.name.is_empty() && p.asked == (p.id == N)));
        assert_eq!(s.introduce("x", "X").unwrap_err().0, ErrorCode::NotPaired);
    }

    #[test]
    fn a_team_code_can_be_shown_again() {
        let s = Store::in_memory().unwrap();
        let (c, t) = s.team_code("Team", 5, 0).unwrap();
        assert_eq!(s.team_code_text(&t.id.to_uppercase()).unwrap(), (c, t.clone()));
        // from an older gateway
        s.db().execute("DELETE FROM team_code_texts", []).unwrap();
        assert!(!s.team_codes().unwrap()[0].kept && s.team_code_text(&t.id).unwrap_err().to_string().contains("0.5"));
        let (_, t) = s.team_code("Weg", 5, 0).unwrap();
        s.revoke_team_code(&t.id).unwrap();
        assert_eq!(s.db().query_row("SELECT count(*) FROM team_code_texts", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert!(s.team_code_text(&t.id).is_err());
    }

    #[test]
    fn limits_are_for_everybody_or_for_one() {
        let s = Store::in_memory().unwrap();
        two(&s);
        let limit = |d: &str| s.storage(d, 7).unwrap().limit;
        assert_eq!((limit("a"), limit("b")), (7, 7));
        s.set_settings(&Settings { storage_limit_mb: Some(3), max_devices: Some(1), ..Default::default() }).unwrap();
        s.set_person(P, None, Some(Some(5))).unwrap();
        assert_eq!((limit("a"), limit("b")), (5 * MB, 3 * MB));
        s.set_person(P, Some("A"), Some(None)).unwrap();
        assert_eq!(limit("a"), 3 * MB);
        assert!(s.set_settings(&Settings { storage_limit_mb: Some(0), ..Default::default() }).is_err());
        assert!(s.set_person(P, None, Some(Some(0))).is_err());
        let (c, _) = s.new_code("a").unwrap();
        assert_eq!(s.join("z", &c, P, "Z").unwrap_err().0, ErrorCode::Limit);
    }

    #[test]
    fn a_person_can_be_deleted_and_a_code_extended() {
        let s = Store::in_memory().unwrap();
        two(&s);
        s.put_part("a", "f", 0, 1, b"abc", Some("pdf"), 99).unwrap();
        s.set_person(P, Some("A"), Some(Some(1))).unwrap();
        s.delete_files(P, &["f".into()]).unwrap();
        s.delete_person(P).unwrap();
        assert!(s.delete_person(P).is_err());
        assert_eq!(s.pull("a", 0).unwrap_err().0, ErrorCode::NotPaired);
        assert_eq!(s.people().unwrap().len(), 1);
        let left: i64 = s.db().query_row("SELECT (SELECT count(*) FROM file_info)+(SELECT count(*) FROM palace_info WHERE palace=?1)", [P], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);

        let (c, t) = s.team_code("Kurz", 1, 1).unwrap();
        s.db().execute("UPDATE team_codes SET expires=5 WHERE id=?1", [&t.id]).unwrap();
        assert!(s.redeem("c", &c, P, "C").is_err());
        s.set_team_code(&t.id, None, Some(2), Some(0)).unwrap();
        s.redeem("c", &c, P, "C").unwrap();
        let l = s.team_codes().unwrap();
        let t = l.iter().find(|x| x.id == t.id).unwrap();
        assert_eq!((t.label.as_str(), t.people, t.used, t.expires), ("Kurz", 2, 1, NEVER));
        assert!(s.set_team_code("zzz", None, None, None).is_err() && s.set_team_code(&t.id, None, Some(0), None).is_err());
    }

    #[test]
    fn room_goes_back_to_the_disk() {
        let dir = std::env::temp_dir().join(format!("mindpalace-gateway-disk-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let s = Store::open(&dir).unwrap();
        two(&s);
        s.put_part("a", "f", 0, 1, &vec![7; 1_000_000], None, 9_000_000).unwrap();
        let full = s.disk().unwrap();
        s.delete_files(P, &["f".into()]).unwrap();
        let empty = s.disk().unwrap();
        assert!(full.size > 1_000_000 && empty.free > 900_000);
        let after = s.compact().unwrap();
        assert!(after.size < 300_000 && after.free == 0);
        drop(s);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn only_a_kind_is_kept() {
        assert_eq!((kind(".PDF"), kind("jpeg"), kind("Vertrag Müller.pdf"), kind("")), ("pdf".into(), "jpeg".into(), String::new(), String::new()));
    }
}
