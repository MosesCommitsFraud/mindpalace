//! Imports (port of electron/importParse.ts, electron/zip.ts, lib/importer.ts and ImportDialog.tsx):
//! - messages (Outlook .msg, .eml, pasted text, Teams messages, links) that go through the formulate flow,
//! - backups (Mindpalace or the old Gedankenbuch artifact, as ZIP or JSON) that are merged in one step.

pub mod gedankenbuch;
pub mod mime;
pub mod msg;
pub mod zip;

use crate::model::MindpalaceData;
use chrono::{DateTime, Datelike, Local};
use serde_json::Value;

pub use mime::parse_text_import;

/// Bodies are cut to this many characters before they go to the AI.
pub const MAX_BODY: usize = 8000;

pub(crate) fn clip(s: &str) -> String {
    if s.chars().count() > MAX_BODY { format!("{} …", s.chars().take(MAX_BODY).collect::<String>()) } else { s.to_string() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Outlook,
    Mail,
    Teams,
    Text,
    Web,
}

impl Source {
    /// The value stored in entry.source.
    pub fn key(self) -> &'static str {
        match self {
            Source::Outlook => "outlook",
            Source::Mail => "mail",
            Source::Teams => "teams",
            Source::Text => "text",
            Source::Web => "web",
        }
    }
    /// importer.ts SOURCE_LABEL.
    pub fn label(self) -> &'static str {
        match self {
            Source::Outlook => "Outlook",
            Source::Mail => tr!("E-Mail", "Email"),
            Source::Teams => "Teams",
            Source::Text => "Text",
            Source::Web => "Link",
        }
    }
    /// ai.ts IMPORT_LABEL.
    fn prompt_label(self) -> &'static str {
        match self {
            Source::Outlook => tr!("Outlook-Mail", "Outlook email"),
            Source::Mail => tr!("E-Mail", "Email"),
            Source::Teams => tr!("Teams-Nachricht", "Teams message"),
            Source::Text => "Text",
            Source::Web => "Link",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedMessage {
    pub source: Source,
    pub subject: String,
    pub from: String,
    /// ISO 8601 (UTC) or None.
    pub date: Option<String>,
    pub body: String,
    pub file_name: Option<String>,
}

fn local_date(iso: &str) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(iso).ok().map(|d| d.with_timezone(&Local))
}

/// "05.12.2026, 14:03" (de-DE dateStyle medium, timeStyle short).
fn de_date_time(d: &DateTime<Local>) -> String {
    d.format("%d.%m.%Y, %H:%M").to_string()
}

/// importer.ts sourceLine: short reference kept in entry.original ("Outlook, Von X, Betreff Y, 05.12.2026, 14:03").
pub fn source_line(m: &ImportedMessage) -> String {
    let name = regex::Regex::new(r"\s*<[^>]*>\s*$").unwrap().replace(&m.from, "").trim().to_string();
    let name = if name.is_empty() { m.from.clone() } else { name };
    let subject = if !m.subject.is_empty() && m.source != Source::Web {
        format!("Betreff {}", m.subject)
    } else if m.source == Source::Web {
        m.subject.clone()
    } else {
        String::new()
    };
    let date = m.date.as_deref().and_then(local_date).map(|d| de_date_time(&d)).unwrap_or_default();
    let file = if m.subject.is_empty() { m.file_name.clone().unwrap_or_default() } else { String::new() };
    [m.source.label().to_string(), if name.is_empty() { String::new() } else { trf!("Von {name}", "From {name}") }, subject, date, file]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

const WEEKDAYS: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];

/// ai.ts buildImportPrompt: mail / Teams message / pasted text → tasks and thoughts (formulate schema).
pub fn build_import_prompt(m: &ImportedMessage, data: &MindpalaceData, topic_id: Option<&str>) -> String {
    let label = m.source.prompt_label();
    let mut meta = vec![format!("Quelle: {label}")];
    if !m.from.is_empty() {
        meta.push(format!("Absender: {}", m.from));
    }
    if let Some(d) = m.date.as_deref().and_then(local_date) {
        meta.push(format!("Datum: {}, {}", WEEKDAYS[d.weekday().num_days_from_monday() as usize], de_date_time(&d)));
    }
    if !m.subject.is_empty() {
        meta.push(format!("Betreff: {}", m.subject));
    }
    let intro = format!(
        "Du bist der Assistent einer persönlichen Notiz-App („Mindpalace“). Der Nutzer hat eine {label} importiert. Deine Aufgabe: daraus die Einträge ableiten, die der Nutzer behalten will.
- Aufgaben: alles, worum der Nutzer gebeten wird, was er zugesagt hat oder was mit Frist erledigt werden muss. Allgemein formuliert (siehe Formulierungsregeln), Absender oder Kunde gern im Titel nennen (z. B. „Angebot an Müller schicken“).
- Gedanken: wichtige Informationen, Entscheidungen oder Termine ohne To-do.
- Ignoriere Grußformeln, Signaturen, Disclaimer, Werbung und zitierte ältere Nachrichten (unter „Von: … Gesendet: …“), außer sie werden für den Kontext gebraucht.
- Relative Fristen („bis Freitag“, „nächste Woche“) beziehen sich auf das Datum der Nachricht.
- Höchstens 5 Einträge; lieber eine Aufgabe mit Unteraufgaben als viele kleine Einträge.

{}",
        meta.join("\n")
    );
    let subject_line = if !m.subject.is_empty() && !m.body.contains(&m.subject) { format!("Betreff: {}", m.subject) } else { String::new() };
    let body = [subject_line, m.body.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n");
    let note = if body.is_empty() { m.subject.clone() } else { body };
    crate::ai::build_formulate_prompt_with(&note, data, topic_id, crate::time::Captured::now(), Some(&intro), Some("Nachricht"))
}

/// importParse.ts parseImportFile: a dropped / picked file → message; on failure the error and a fallback
/// message named after the file.
pub fn parse_import_file(name: &str, bytes: &[u8]) -> Result<ImportedMessage, (String, ImportedMessage)> {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
    let fallback = ImportedMessage {
        source: if ext == "msg" { Source::Outlook } else { Source::Mail },
        subject: stem.to_string(),
        from: String::new(),
        date: None,
        body: String::new(),
        file_name: Some(name.to_string()),
    };
    let is_cfb = bytes.len() >= 8 && bytes[..8] == msg::CFB_SIG;
    let parsed = if ext == "msg" || is_cfb {
        msg::parse_msg(bytes)
    } else if matches!(ext.as_str(), "eml" | "mht" | "mhtml") {
        mime::parse_eml(bytes)
    } else if matches!(ext.as_str(), "txt" | "md") {
        parse_text_import(&mime::decode_charset(bytes, Some("utf-8")), None).ok_or_else(|| tr!("Datei ist leer", "The file is empty").to_string())
    } else if matches!(ext.as_str(), "html" | "htm") {
        parse_text_import("", Some(&mime::decode_charset(bytes, Some("utf-8")))).ok_or_else(|| tr!("Datei ist leer", "The file is empty").to_string())
    } else {
        Err(tr!("Nur .msg, .eml, .txt und .html werden unterstützt", "Only .msg, .eml, .txt and .html are supported").into())
    };
    match parsed {
        Ok(mut m) => {
            m.file_name = Some(name.to_string());
            Ok(m)
        }
        Err(e) => Err((e, fallback)),
    }
}

/// Files the message import accepts (importer.ts FILE_RE).
pub fn is_importable_file(name: &str) -> bool {
    let l = name.to_lowercase();
    [".msg", ".eml", ".mht", ".mhtml", ".txt", ".html", ".htm"].iter().any(|e| l.ends_with(e))
}

/* ---------------- backups ---------------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupSource {
    Gedankenbuch,
    Mindpalace,
}

#[derive(Debug)]
pub struct Backup {
    pub source: BackupSource,
    pub data: MindpalaceData,
}

/// storage.importJson + ImportDialog.importBackup: a picked .zip / .json → the recognised data.
pub fn parse_backup(bytes: &[u8]) -> Result<Backup, String> {
    let text = if zip::is_zip(bytes) {
        zip::backup_json_from_zip(bytes)?.ok_or(tr!("In der ZIP-Datei liegt keine mindpalace.json oder gedankenbuch.json.", "The ZIP file contains no mindpalace.json or gedankenbuch.json."))?
    } else {
        String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_string()
    };
    let invalid = tr!("Die Datei ist keine gültige Sicherung (Mindpalace oder Gedankenbuch, als ZIP oder JSON).", "The file is not a valid backup (Mindpalace or Gedankenbuch, as ZIP or JSON).");
    let raw: Value = serde_json::from_str(&text).map_err(|_| invalid.to_string())?;
    let (source, data) = if gedankenbuch::is_gedankenbuch_backup(&raw) {
        (BackupSource::Gedankenbuch, gedankenbuch::from_gedankenbuch(&raw, &[]))
    } else {
        (BackupSource::Mindpalace, MindpalaceData::from_json(&text).map_err(|_| invalid.to_string())?)
    };
    if data.topics.is_empty() && data.entries.is_empty() {
        return Err(tr!("In der Datei wurden keine Themen oder Einträge gefunden.", "No topics or entries were found in the file.").into());
    }
    Ok(Backup { source, data })
}

/// ImportDialog apply: incoming topics / entries replace those with the same id, people are added.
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
}

/// The undo label / toast of a backup import.
pub fn backup_label(b: &Backup) -> String {
    trf!("{} Einträge und {} Themen {}", "{} entries and {} topics {}",
        b.data.entries.len(),
        b.data.topics.len(),
        if b.source == BackupSource::Gedankenbuch { tr!("aus dem Gedankenbuch übernommen", "imported from Gedankenbuch") } else { tr!("importiert", "imported") }
    )
}

#[cfg(test)]
mod tests;
