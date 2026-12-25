//! markdown.ts buildBackupZip: the Markdown mirror plus mindpalace.json in one ZIP ("Mindpalace 2026-12-08.zip").

use crate::model::MindpalaceData;
use std::io::Write;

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

#[cfg(test)]
mod tests {
    #[test]
    fn zip_contains_json_and_markdown() {
        let mut d = crate::model::MindpalaceData::default();
        d.topics.push(crate::model::Topic { id: "t".into(), name: "Nordwind".into(), ..Default::default() });
        let (name, bytes) = super::backup_zip(&d).unwrap();
        assert!(name.starts_with("Mindpalace ") && name.ends_with(".zip"));
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        assert!(names.contains(&"mindpalace.json".to_string()) && names.contains(&"Themen/Nordwind.md".to_string()), "{names:?}");
    }
}
