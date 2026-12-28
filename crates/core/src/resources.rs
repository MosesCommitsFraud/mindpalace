//! Previews of resources, which may ask the web or a cloud tool. The resources themselves are in
//! `mindpalace-palace`.

use anyhow::Result;

pub use mindpalace_palace::resources::*;

pub trait Preview {
    fn preview(&self) -> Result<String>;
}

impl Preview for Resource {
    fn preview(&self) -> Result<String> {
        if let Content::Web(url) = &self.content {
            return crate::resource_preview::web(url);
        }
        let bytes = self.bytes()?;
        if self.name.to_lowercase().ends_with(".msg") || self.name.to_lowercase().ends_with(".eml") {
            if let Ok(m) = crate::import::parse_import_file(&self.name, &bytes) {
                return Ok(format!("{}\n{}\n\n{}", m.subject, m.from, m.body));
            }
        }
        crate::resource_preview::text(&self.name, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        backup::backup_zip,
        import::parse_backup,
        model::{Entry, MindpalaceData, Topic, uid},
    };
    #[test]
    fn backup_preserves_bytes_and_entry_links() {
        let path = std::env::temp_dir().join(uid());
        std::fs::write(&path, [0, 255, 42]).unwrap();
        let copy = Resource::file(&path, true).unwrap();
        let reference = Resource::file(&path, false).unwrap();
        std::fs::write(&path, "FROM alpine\r\n").unwrap();
        assert_eq!(reference.preview().unwrap(), "FROM alpine\r\n");
        let docker = Resource::file(&path, true).unwrap();
        std::fs::remove_file(path).unwrap();
        let mut d = MindpalaceData::default();
        d.topics.push(Topic {
            resources: vec![copy, docker],
            ..Default::default()
        });
        d.entries.push(Entry {
            resources: vec![reference],
            ..Default::default()
        });
        let (_, zip) = backup_zip(&d).unwrap();
        let restored = parse_backup(&zip).unwrap().data;
        assert_eq!(restored.topics[0].resources[0].bytes().unwrap(), [0, 255, 42]);
        assert_eq!(restored.topics[0].resources[1].bytes().unwrap(), b"FROM alpine\r\n");
        assert!(restored.entries[0].resources[0].bytes().is_err());
    }
    #[test]
    fn original_email_survives_preview() {
        let raw = "From: Alex <alex@example.com>\r\nSubject: Docker\r\n\r\nDeploy today\r\n";
        let mut r = Resource::paste(raw.into(), false).unwrap();
        r.name = "message.eml".into();
        assert!(r.preview().unwrap().contains("Deploy today"));
        assert_eq!(r.bytes().unwrap(), raw.as_bytes());
    }
}
