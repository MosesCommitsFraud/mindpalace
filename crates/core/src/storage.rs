//! `mindpalace.json` in the data folder: load, atomic save, daily backups (same layout as the Electron app).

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

fn list_markdown(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            list_markdown(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")) {
            out.push(p);
        }
    }
}

fn remove_empty_dirs(d: &Path, is_root: bool) {
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                remove_empty_dirs(&e.path(), false);
            }
        }
    }
    if !is_root && std::fs::read_dir(d).is_ok_and(|mut r| r.next().is_none()) {
        let _ = std::fs::remove_dir(d);
    }
}

/// Writes the Markdown mirror (storage.ts writeMirror): changed files only; .md files under Themen/ that no longer
/// belong to a topic go to the recycle bin.
pub fn write_mirror(dir: &Path, files: &std::collections::BTreeMap<String, String>) -> Result<()> {
    let mut wanted = std::collections::HashSet::new();
    for (rel, content) in files {
        if rel.contains("..") || Path::new(rel).is_absolute() {
            continue;
        }
        // join segment by segment: "Themen/X.md" on a Windows path must use one separator, or the orphan check
        // below would not recognise the file and move it to the recycle bin
        let full = rel.split('/').fold(dir.to_path_buf(), |p, seg| p.join(seg));
        wanted.insert(full.to_string_lossy().to_lowercase());
        if std::fs::read_to_string(&full).is_ok_and(|c| c == *content) {
            continue;
        }
        if let Some(p) = full.parent() {
            std::fs::create_dir_all(p)?;
        }
        write_atomic(&full, content.as_bytes())?;
    }
    let root = dir.join("Themen");
    let mut existing = vec![];
    list_markdown(&root, &mut existing);
    for f in existing {
        if !wanted.contains(&f.to_string_lossy().to_lowercase())
            && let Err(e) = trash::delete(&f)
        {
            eprintln!("[storage] could not trash {}: {e}", f.display());
        }
    }
    remove_empty_dirs(&root, true);
    Ok(())
}

/// storage.ts save: daily backup, mindpalace.json, then the Markdown mirror when enabled.
pub fn save_all(dir: &Path, data: &MindpalaceData, mirror: bool) -> Result<()> {
    save(dir, data)?;
    if mirror && let Err(e) = write_mirror(dir, &crate::markdown::build_markdown_files(data)) {
        eprintln!("[storage] markdown mirror failed: {e:#}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_all_writes_json_and_mirror() {
        let dir = std::env::temp_dir().join(format!("mp-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let data = MindpalaceData::from_json(r#"{"topics":[{"id":"t","name":"Nordwind"}],"entries":[{"id":"e","kind":"aufgabe","title":"A","topicId":"t","order":3}]}"#).unwrap();
        save_all(&dir, &data, true).unwrap();
        let json = std::fs::read_to_string(dir.join(DATA_FILE)).unwrap();
        assert!(json.contains("\"order\": 3,"), "{json}");
        let md = std::fs::read_to_string(dir.join("Themen").join("Nordwind.md")).unwrap();
        assert!(md.starts_with("# Nordwind"), "{md}");
        std::fs::remove_dir_all(dir).ok();
    }
}
