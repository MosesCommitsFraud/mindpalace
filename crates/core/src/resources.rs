use crate::model::uid;
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path, sync::Arc};

const LIMIT: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Resource {
    pub id: String,
    pub name: String,
    pub content: Content,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Content {
    Web(String),
    Path { path: String, modified: Option<u64>, folder: bool },
    Text(Arc<str>),
    Binary(Arc<str>),
}

pub fn provider(link: &str) -> Option<String> {
    let url = url::Url::parse(link).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let host = url.host_str()?;
    for (domain, label) in [
        ("sharepoint.com", "SharePoint"),
        ("1drv.ms", "OneDrive"),
        ("onedrive.live.com", "OneDrive"),
        ("outlook.office.com", "Outlook"),
        ("outlook.office365.com", "Outlook"),
        ("outlook.live.com", "Outlook"),
        ("teams.microsoft.com", "Teams"),
        ("mail.google.com", "Gmail"),
        ("drive.google.com", "Google Drive"),
        ("docs.google.com", "Google Docs"),
        ("dropbox.com", "Dropbox"),
        ("icloud.com", "iCloud"),
        ("box.com", "Box"),
        ("drive.proton.me", "Proton Drive"),
        ("pcloud.com", "pCloud"),
        ("github.com", "GitHub"),
        ("gitlab.com", "GitLab"),
        ("bitbucket.org", "Bitbucket"),
        ("dev.azure.com", "Azure DevOps"),
        ("slack.com", "Slack"),
        ("notion.so", "Notion"),
        ("atlassian.net", "Atlassian"),
        ("figma.com", "Figma"),
        ("youtube.com", "YouTube"),
    ] {
        if host == domain || host.ends_with(&format!(".{domain}")) {
            return Some(label.into());
        }
    }
    Some(host.to_owned())
}
pub fn modified(path: &Path) -> Option<u64> {
    Some(
        path.metadata()
            .ok()?
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis() as u64,
    )
}
pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    ensure!(path.is_file(), "{}", tr!("Keine Datei", "Not a file"));
    let mut buf = Vec::new();
    std::fs::File::open(path)?.take(LIMIT as u64 + 1).read_to_end(&mut buf)?;
    ensure!(
        buf.len() <= LIMIT,
        "{}",
        tr!("Über 8 MiB – bitte verknüpfen", "Over 8 MiB – please link instead")
    );
    Ok(buf)
}
impl Resource {
    pub fn paste(text: String, link: bool) -> Result<Self> {
        ensure!(
            !text.trim().is_empty() && text.len() <= LIMIT,
            "{}",
            tr!("Zwischenablage leer oder zu groß", "Clipboard empty or too large")
        );
        let (name, content) = if link {
            let s = text.trim();
            ensure!(
                provider(s).is_some() && !s.contains(char::is_whitespace),
                "{}",
                tr!("HTTP(S)-Link kopieren", "Copy an HTTP(S) link")
            );
            (s.to_string(), Content::Web(s.to_string()))
        } else {
            (
                text.trim().lines().next().unwrap().chars().take(80).collect(),
                Content::Text(text.into()),
            )
        };
        Ok(Self { id: uid(), name, content })
    }
    pub fn file(path: &Path, copy: bool) -> Result<Self> {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().to_string();
        let folder = path.metadata()?.is_dir();
        let content = if !copy || folder {
            Content::Path {
                path: path.to_string_lossy().into(),
                modified: modified(path),
                folder,
            }
        } else {
            let bytes = read_file(path)?;
            match std::str::from_utf8(&bytes) {
                Ok(s) if !s.contains('\0') => Content::Text(s.into()),
                _ => Content::Binary(STANDARD.encode(bytes).into()),
            }
        };
        Ok(Self { id: uid(), name, content })
    }
    pub fn bytes(&self) -> Result<Vec<u8>> {
        Ok(match &self.content {
            Content::Binary(s) => STANDARD.decode(s.as_bytes())?,
            Content::Text(s) => s.as_bytes().to_vec(),
            Content::Web(s) => s.as_bytes().to_vec(),
            Content::Path { path, .. } => read_file(Path::new(path))?,
        })
    }
    pub fn preview(&self) -> Result<String> {
        let bytes = self.bytes()?;
        if self.name.to_lowercase().ends_with(".msg") || self.name.to_lowercase().ends_with(".eml") {
            if let Ok(m) = crate::import::parse_import_file(&self.name, &bytes) {
                return Ok(format!("{}\n{}\n\n{}", m.subject, m.from, m.body));
            }
        }
        let s = std::str::from_utf8(&bytes)
            .ok()
            .filter(|s| !s.contains('\0'))
            .ok_or_else(|| anyhow::anyhow!("{}", tr!("Keine Textvorschau verfügbar", "No text preview available")))?;
        Ok(s.into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        backup::backup_zip,
        import::parse_backup,
        model::{Entry, MindpalaceData, Topic},
    };
    #[test]
    fn provider_respects_domain_boundaries() {
        assert_eq!(provider("https://tenant.sharepoint.com/a").as_deref(), Some("SharePoint"));
        assert_eq!(provider("https://mail.google.com/mail/u/0/").as_deref(), Some("Gmail"));
        assert_ne!(provider("https://notgithub.com").as_deref(), Some("GitHub"));
        for bad in [
            "file:///C:/test",
            "javascript:alert(1)",
            "https://github.com@other.example",
            "data:text/plain,x",
        ] {
            assert!(Resource::paste(bad.into(), true).is_err())
        }
    }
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
    fn old_data_has_no_attachments() {
        let d = MindpalaceData::from_json(r#"{"topics":[{"id":"a"}],"entries":[{"id":"b"}]}"#).unwrap();
        assert!(d.topics[0].resources.is_empty() && d.entries[0].resources.is_empty());
        assert!(!d.to_json().unwrap().contains("resources"));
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
