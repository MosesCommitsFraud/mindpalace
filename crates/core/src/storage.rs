//! The data folder on the PC: the shared part (`mindpalace.json`, backups, chats) plus the Markdown mirror.

use crate::model::MindpalaceData;
use anyhow::Result;
pub use mindpalace_palace::storage::*;
use std::path::{Path, PathBuf};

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
