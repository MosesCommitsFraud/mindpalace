//! `mindpalace.json` in the data folder: load, atomic save, daily backups. The same layout on every platform.

use crate::model::MindpalaceData;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub const DATA_FILE: &str = "mindpalace.json";
pub const BACKUP_DIR: &str = ".backups";

pub fn data_file(dir: &Path) -> PathBuf {
    dir.join(DATA_FILE)
}

/// None when the folder has no data file yet.
pub fn load(dir: &Path) -> Result<Option<MindpalaceData>> {
    let file = data_file(dir);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| trf!("{} konnte nicht gelesen werden", "{} could not be read", file.display())),
    };
    MindpalaceData::from_json(&text)
        .map(Some)
        .with_context(|| trf!("{DATA_FILE} ist beschädigt und konnte nicht gelesen werden. Eine Sicherung liegt im Ordner {BACKUP_DIR}.", "{DATA_FILE} is corrupted and could not be read. You'll find a backup in the {BACKUP_DIR} folder."))
}

/// Writes via a temp file + rename, retrying briefly when a scanner or sync client holds the file.
pub fn write_atomic(file: &Path, content: &[u8]) -> Result<()> {
    use std::io::Write;
    let tmp = file.with_extension(format!("json.{}.tmp", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(content)?;
        f.sync_all()?;
    }
    let mut attempt = 0;
    loop {
        match std::fs::rename(&tmp, file) {
            Ok(()) => return Ok(()),
            Err(e) if attempt < 5 && e.kind() == std::io::ErrorKind::PermissionDenied => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(100 * attempt));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e.into());
            }
        }
    }
}

pub fn save(dir: &Path, data: &MindpalaceData) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let file = data_file(dir);
    daily_backup(dir, &file)?;
    write_atomic(&file, data.to_json()?.as_bytes())
}

fn daily_backup(dir: &Path, file: &Path) -> Result<()> {
    if !file.exists() {
        return Ok(());
    }
    let backups = dir.join(BACKUP_DIR);
    let target = backups.join(format!("mindpalace-{}.json", crate::time::local_date_stamp()));
    if target.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(&backups)?;
    std::fs::copy(file, &target)?;
    // keep the newest 14
    let mut names: Vec<String> = std::fs::read_dir(&backups)?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("mindpalace-") && n.ends_with(".json"))
        .collect();
    names.sort();
    if names.len() > 14 {
        for n in &names[..names.len() - 14] {
            let _ = std::fs::remove_file(backups.join(n));
        }
    }
    Ok(())
}

pub const CHATS_FILE: &str = "chats.json";

/// chats.json next to mindpalace.json; missing or unreadable = no chats.
pub fn load_chats(dir: &Path) -> crate::model::ChatsFile {
    std::fs::read_to_string(dir.join(CHATS_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}
