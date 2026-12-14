//! Local speech models (electron/localStt.ts): download from Hugging Face with resume and retries, SHA-256 check,
//! a `<file>.verified.json` marker (same format as the Electron app, so both share the models folder).

use mindpalace_core::speech_models::{SpeechModel, catalog};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const DEFAULT_MODEL: &str = "parakeet_v3";
const MAX_ATTEMPTS: u32 = 8;
const STALL: Duration = Duration::from_secs(30);
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressState {
    Downloading,
    Verifying,
    Done,
    Error,
    Cancelled,
    Removed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelProgress {
    pub id: String,
    pub state: ProgressState,
    pub received: u64,
    pub total: u64,
    /// Error text, or a note while retrying.
    pub message: Option<String>,
}

pub fn find(id: &str) -> Option<&'static SpeechModel> {
    catalog().iter().find(|m| m.id == id)
}

/// The configured model, or the default when the id is unknown.
pub fn model_or_default(id: &str) -> &'static SpeechModel {
    find(id).or_else(|| find(DEFAULT_MODEL)).expect("default speech model in the catalog")
}

/// %LOCALAPPDATA%\Mindpalace\models, or MINDPALACE_MODELS_DIR (tests).
pub fn models_dir() -> PathBuf {
    std::env::var_os("MINDPALACE_MODELS_DIR").map(PathBuf::from).unwrap_or_else(mindpalace_core::speech_models::models_dir)
}

pub fn file_path(m: &SpeechModel) -> PathBuf {
    models_dir().join(m.stored_as.as_deref().unwrap_or(&m.filename))
}

fn marker_path(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".verified.json");
    PathBuf::from(s)
}

fn part_path(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// Installed = the file has the catalog size and was verified once (marker with matching size and hash).
pub fn is_installed(m: &SpeechModel) -> bool {
    let file = file_path(m);
    if fs::metadata(&file).map(|x| x.len()).ok() != Some(m.bytes) {
        return false;
    }
    let Ok(text) = fs::read_to_string(marker_path(&file)) else { return false };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
    v.get("bytes").and_then(|b| b.as_u64()) == Some(m.bytes) && v.get("sha256").and_then(|s| s.as_str()) == Some(m.sha256.as_str())
}

/// localModels.ts languageHint: the language to pass to the model, if any.
pub fn language_hint(m: &SpeechModel, language: &str) -> Option<String> {
    if language.is_empty() || language == "auto" || !m.accepts_language_hint {
        // single-language models without detection still need their language
        if m.accepts_language_hint && !m.detects_language && m.languages.len() == 1 && m.languages[0] != "*" {
            return Some(m.languages[0].clone());
        }
        return None;
    }
    Some(match (m.id.as_str(), language) {
        ("whisper_large_v3_turbo", "nb") => "no".into(),
        ("whisper_large_v3_turbo", "fil") => "tl".into(),
        ("nemotron_3_5_asr", l) => nemotron_locale(l).unwrap_or(l).to_string(),
        (_, l) => l.to_string(),
    })
}

fn nemotron_locale(l: &str) -> Option<&'static str> {
    const M: [(&str, &str); 27] = [
        ("en", "en-US"), ("es", "es-ES"), ("fr", "fr-FR"), ("de", "de-DE"), ("it", "it-IT"), ("pt", "pt-BR"), ("nl", "nl-NL"), ("tr", "tr-TR"), ("ru", "ru-RU"),
        ("uk", "uk-UA"), ("pl", "pl-PL"), ("cs", "cs-CZ"), ("sk", "sk-SK"), ("bg", "bg-BG"), ("hr", "hr-HR"), ("ro", "ro-RO"), ("hu", "hu-HU"), ("sv", "sv-SE"),
        ("da", "da-DK"), ("fi", "fi-FI"), ("et", "et-EE"), ("ar", "ar-AR"), ("hi", "hi-IN"), ("ja", "ja-JP"), ("ko", "ko-KR"), ("zh", "zh-CN"), ("vi", "vi-VN"),
    ];
    M.iter().find(|(k, _)| *k == l).map(|(_, v)| *v)
}

fn endpoint() -> String {
    std::env::var("HF_ENDPOINT").ok().map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "https://huggingface.co".into())
}

pub fn download_url(m: &SpeechModel) -> String {
    format!("{}/{}/resolve/{}/{}", endpoint(), m.repository, m.revision, m.filename)
}

enum Attempt {
    /// worth another try (network, stall, 5xx, short read)
    Retry(String),
    Fatal(String),
}

/// Downloads (resuming a partial file), verifies the SHA-256 and moves it into place. Blocking; call it on a
/// background thread. `cancel` aborts; `progress` gets updates (throttled).
pub fn download(id: &str, cancel: &Arc<AtomicBool>, progress: &mut dyn FnMut(ModelProgress)) -> Result<(), String> {
    let m = find(id).ok_or_else(|| trf!("Unbekanntes Modell: {id}", "Unknown model: {id}"))?;
    if is_installed(m) {
        return Ok(());
    }
    let file = file_path(m);
    let part = part_path(&file);
    let mut emit = |state: ProgressState, received: u64, message: Option<String>| progress(ModelProgress { id: id.to_string(), state, received, total: m.bytes, message });
    fs::create_dir_all(models_dir()).map_err(|e| trf!("Modellordner nicht anlegbar: {e}", "Could not create the model folder: {e}"))?;
    let mut attempt = 1;
    let sha = loop {
        match fetch_part(m, &part, cancel, &mut emit) {
            Ok(sha) => break sha,
            Err(_) if cancel.load(Ordering::Relaxed) => {
                emit(ProgressState::Cancelled, 0, None);
                return Err(tr!("Download abgebrochen.", "Download cancelled.").into());
            }
            Err(Attempt::Retry(msg)) if attempt < MAX_ATTEMPTS => {
                attempt += 1;
                emit(ProgressState::Downloading, fs::metadata(&part).map(|x| x.len()).unwrap_or(0), Some(trf!("Verbindung unterbrochen – setze fort (Versuch {attempt} von {MAX_ATTEMPTS}) …", "Connection lost, resuming (attempt {attempt} of {MAX_ATTEMPTS}) …")));
                let _ = msg;
                let wait = Duration::from_millis((1000u64 << (attempt - 2)).min(15_000));
                let until = Instant::now() + wait;
                while Instant::now() < until && !cancel.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            Err(Attempt::Retry(msg) | Attempt::Fatal(msg)) => {
                emit(ProgressState::Error, 0, Some(msg.clone()));
                return Err(msg);
            }
        }
    };
    emit(ProgressState::Verifying, m.bytes, None);
    if sha != m.sha256 {
        let _ = fs::remove_file(&part);
        let msg = tr!("Prüfsumme stimmt nicht – die Datei wurde verworfen. Bitte erneut laden.", "The checksum does not match, the file was discarded. Please download it again.").to_string();
        emit(ProgressState::Error, 0, Some(msg.clone()));
        return Err(msg);
    }
    let _ = fs::remove_file(&file);
    fs::rename(&part, &file).map_err(|e| trf!("Modell nicht ablegbar: {e}", "Could not save the model: {e}"))?;
    let marker = serde_json::json!({ "bytes": m.bytes, "sha256": m.sha256, "verifiedAt": now_iso() });
    fs::write(marker_path(&file), marker.to_string()).map_err(|e| e.to_string())?;
    emit(ProgressState::Done, m.bytes, None);
    Ok(())
}

fn now_iso() -> String {
    chrono_like_now()
}

/// UTC timestamp "2026-12-08T03:04:05Z" without pulling in chrono.
fn chrono_like_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // civil-from-days (Howard Hinnant)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    format!("{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// One attempt: hashes what is already on disk, requests the rest (Range) and appends it. Returns the SHA-256.
fn fetch_part(m: &SpeechModel, part: &Path, cancel: &AtomicBool, emit: &mut dyn FnMut(ProgressState, u64, Option<String>)) -> Result<String, Attempt> {
    let mut hash = Sha256::new();
    let mut have = fs::metadata(part).map(|x| x.len()).unwrap_or(0);
    if have > m.bytes {
        let _ = fs::remove_file(part);
        have = 0;
    }
    if have > 0 {
        emit(ProgressState::Downloading, have, None);
        let mut f = fs::File::open(part).map_err(|e| Attempt::Fatal(e.to_string()))?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = f.read(&mut buf).map_err(|e| Attempt::Fatal(e.to_string()))?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
    }
    if have == m.bytes {
        return Ok(hex(&hash.finalize()));
    }
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(STALL).redirects(8).build();
    let mut req = agent.get(&download_url(m));
    if have > 0 {
        req = req.set("Range", &format!("bytes={have}-"));
    }
    let res = match req.call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, _)) => {
            let msg = match code {
                404 => tr!("Modelldatei nicht gefunden (HTTP 404).", "Model file not found (HTTP 404).").to_string(),
                401 | 403 => trf!("Zugriff verweigert (HTTP {code}).", "Access denied (HTTP {code})."),
                c => trf!("Download fehlgeschlagen (HTTP {c}).", "Download failed (HTTP {c})."),
            };
            return Err(if code >= 500 || code == 429 || code == 408 { Attempt::Retry(msg) } else { Attempt::Fatal(msg) });
        }
        Err(e) => return Err(Attempt::Retry(trf!("Hugging Face ist nicht erreichbar – Internetverbindung prüfen. ({e})", "Couldn't reach Hugging Face. Check your internet connection. ({e})"))),
    };
    if res.status() == 200 && have > 0 {
        // the server ignored the range: start over
        let _ = fs::remove_file(part);
        return Err(Attempt::Retry(tr!("Server unterstützt kein Fortsetzen – starte neu.", "The server doesn't support resuming, starting over.").into()));
    }
    let mut out = fs::OpenOptions::new().create(true).append(have > 0).write(true).truncate(have == 0).open(part).map_err(|e| Attempt::Fatal(e.to_string()))?;
    let mut reader = res.into_reader();
    let mut buf = vec![0u8; 256 * 1024];
    let mut received = have;
    let mut last = Instant::now();
    emit(ProgressState::Downloading, received, None);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Attempt::Fatal(tr!("Download abgebrochen.", "Download cancelled.").into()));
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => return Err(Attempt::Retry(e.to_string())),
        };
        hash.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| {
            if e.raw_os_error() == Some(112) { Attempt::Fatal(tr!("Nicht genug Speicherplatz.", "Not enough disk space.").into()) } else { Attempt::Fatal(e.to_string()) }
        })?;
        received += n as u64;
        if last.elapsed() >= PROGRESS_EVERY {
            last = Instant::now();
            emit(ProgressState::Downloading, received, None);
        }
    }
    out.flush().map_err(|e| Attempt::Fatal(e.to_string()))?;
    emit(ProgressState::Downloading, received, None);
    if received != m.bytes {
        return Err(Attempt::Retry(trf!("Download unvollständig ({received} von {} Bytes).", "Incomplete download ({received} of {} bytes).", m.bytes)));
    }
    Ok(hex(&hash.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Deletes the model file, its marker and a partial download.
pub fn remove(id: &str) {
    let Some(m) = find(id) else { return };
    let file = file_path(m);
    for f in [marker_path(&file), part_path(&file), file] {
        let _ = fs::remove_file(f);
    }
}

/// Bytes of a partial download on disk (for "fortsetzen" after a restart).
pub fn partial_bytes(m: &SpeechModel) -> u64 {
    fs::metadata(part_path(&file_path(m))).map(|x| x.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_hints() {
        let parakeet = find("parakeet_v3").unwrap();
        assert_eq!(language_hint(parakeet, "de"), None, "parakeet takes no hint");
        let cohere = find("cohere_transcribe").unwrap();
        assert_eq!(language_hint(cohere, "de").as_deref(), Some("de"));
        let nemo = find("nemotron_3_5_asr").unwrap();
        assert_eq!(language_hint(nemo, "de").as_deref(), Some("de-DE"));
        let kb = find("kb_whisper_medium").unwrap();
        assert_eq!(language_hint(kb, "auto").as_deref(), Some("sv"));
        assert!(download_url(parakeet).starts_with("https://huggingface.co/"));
        assert_eq!(model_or_default("nope").id, DEFAULT_MODEL);
        assert_eq!(chrono_like_now().len(), 20);
    }
}
