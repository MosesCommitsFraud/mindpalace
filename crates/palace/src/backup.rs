//! markdown.ts buildBackupZip: the Markdown mirror plus mindpalace.json in one ZIP ("Mindpalace 2026-12-08.zip").

use crate::model::MindpalaceData;
use std::io::{Read, Write};

pub fn backup_zip(data: &MindpalaceData) -> anyhow::Result<(String, Vec<u8>)> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (path, content) in crate::markdown::build_markdown_files(data) {
            zip.start_file(path, opts)?;
            zip.write_all(content.as_bytes())?;
        }
        zip.start_file("mindpalace.json", opts)?;
        zip.write_all(serde_json::to_string_pretty(data)?.as_bytes())?;
        zip.finish()?;
    }
    Ok((format!("Mindpalace {}.zip", crate::time::local_date_stamp()), buf.into_inner()))
}

/// Largest mindpalace.json accepted from a backup, against a file that expands without end.
const MAX_JSON: u64 = 512 * 1024 * 1024;

/// The palace in an exported file: the ZIP or the bare JSON.
pub fn read_backup(bytes: &[u8]) -> Result<MindpalaceData, String> {
    let invalid = || tr!("Die Datei ist keine Sicherung von Mindpalace (ZIP oder JSON).", "The file is not a Mindpalace backup (ZIP or JSON).").to_string();
    let text = if bytes.starts_with(b"PK") {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| invalid())?;
        let mut t = String::new();
        z.by_name("mindpalace.json").map_err(|_| invalid())?.take(MAX_JSON).read_to_string(&mut t).map_err(|_| invalid())?;
        t
    } else {
        String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_string()
    };
    let raw: serde_json::Value = serde_json::from_str(&text).map_err(|_| invalid())?;
    if !raw.get("entries").is_some_and(|e| e.is_array()) || !raw.get("topics").is_some_and(|t| t.is_array()) {
        return Err(invalid());
    }
    let data = MindpalaceData::from_json(&text).map_err(|_| invalid())?;
    if data.topics.is_empty() && data.entries.is_empty() {
        return Err(tr!("In der Datei wurden keine Themen oder Einträge gefunden.", "No topics or entries were found in the file.").into());
    }
    Ok(data)
}

/// Incoming topics and entries replace those with the same id, people are added.
pub fn merge_backup(cur: &mut MindpalaceData, inc: &MindpalaceData) {
    let t_ids: std::collections::HashSet<&str> = inc.topics.iter().map(|t| t.id.as_str()).collect();
    let e_ids: std::collections::HashSet<&str> = inc.entries.iter().map(|e| e.id.as_str()).collect();
    cur.topics.retain(|t| !t_ids.contains(t.id.as_str()));
    cur.topics.extend(inc.topics.iter().cloned());
    cur.entries.retain(|e| !e_ids.contains(e.id.as_str()));
    cur.entries.extend(inc.entries.iter().cloned());
    for a in &inc.assignees {
        if !cur.assignees.contains(a) {
            cur.assignees.push(a.clone());
        }
    }
    for (code, info) in &inc.assignee_info {
        cur.assignee_info.entry(code.clone()).or_insert_with(|| info.clone());
    }
    for (code, color) in &inc.assignee_colors {
        cur.assignee_colors.entry(code.clone()).or_insert_with(|| color.clone());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn zip_contains_json_and_markdown() {
        let mut d = crate::model::MindpalaceData::default();
        d.topics.push(crate::model::Topic { id: "t".into(), name: "Nordwind".into(), ..Default::default() });
        let (name, bytes) = super::backup_zip(&d).unwrap();
        assert_eq!(super::read_backup(&bytes).unwrap().topics[0].name, "Nordwind");
        assert!(super::read_backup(b"{}").is_err() && super::read_backup(b"PK..").is_err());
        assert!(name.starts_with("Mindpalace ") && name.ends_with(".zip"));
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        assert!(names.contains(&"mindpalace.json".to_string()) && names.contains(&"Themen/Nordwind.md".to_string()), "{names:?}");
    }
}
