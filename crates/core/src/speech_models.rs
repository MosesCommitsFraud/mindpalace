//! Catalog of local speech models (Hex's pinned GGUF files, exported from electron/localModels.ts) and the
//! helpers the settings page needs. Files live in %LOCALAPPDATA%\Mindpalace\models.

use serde::Deserialize;
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechModel {
    pub id: String,
    pub name: String,
    pub repository: String,
    pub revision: String,
    pub filename: String,
    #[serde(default)]
    pub stored_as: Option<String>,
    pub bytes: u64,
    pub sha256: String,
    pub languages: Vec<String>,
    pub accepts_language_hint: bool,
    pub detects_language: bool,
    pub wer: Option<f64>,
    pub realtime: String,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    note_en: Option<String>,
}

pub fn catalog() -> &'static [SpeechModel] {
    static C: OnceLock<Vec<SpeechModel>> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("speech_models.json")).expect("speech model catalog"))
}

pub fn models_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| crate::settings::user_data_dir()).join("Mindpalace").join("models")
}

impl SpeechModel {
    pub fn note(&self) -> Option<&str> {
        tr!(&self.note, &self.note_en).as_deref()
    }
    pub fn path(&self) -> PathBuf {
        models_dir().join(self.stored_as.as_deref().unwrap_or(&self.filename))
    }
    pub fn installed(&self) -> bool {
        std::fs::metadata(self.path()).is_ok_and(|m| m.len() == self.bytes)
    }
    pub fn supports(&self, language: &str) -> bool {
        if language.is_empty() || language == "auto" {
            return self.detects_language;
        }
        self.languages.iter().any(|l| l == "*" || l == language)
    }
    /// "Deutsch, Englisch +23, 740 MB, 1,94 % Fehlerrate, ~33x Echtzeit"
    pub fn facts(&self) -> String {
        let mut v = vec![language_summary(&self.languages), format_size(self.bytes)];
        if let Some(w) = self.wer {
            v.push(trf!("{} % Fehlerrate", "{}% error rate", crate::i18n::decimal(w)));
        }
        v.push(trf!("{} Echtzeit", "{} real time", self.realtime));
        v.join(", ")
    }
}

/// DictationSettings.tsx formatSize: "740 MB", "2,4 GB".
pub fn format_size(bytes: u64) -> String {
    if bytes as f64 >= 1e9 { crate::i18n::decimal(format!("{:.1} GB", bytes as f64 / 1e9)) } else { format!("{} MB", (bytes as f64 / 1e6).round()) }
}

/// German language names (Intl.DisplayNames "de") for the codes in the catalog.
pub fn language_name(code: &str) -> String {
    match code {
        "de" => tr!("Deutsch", "German"), "en" => tr!("Englisch", "English"), "fr" => tr!("Französisch", "French"), "es" => tr!("Spanisch", "Spanish"), "it" => tr!("Italienisch", "Italian"), "pt" => tr!("Portugiesisch", "Portuguese"),
        "nl" => tr!("Niederländisch", "Dutch"), "pl" => tr!("Polnisch", "Polish"), "cs" => tr!("Tschechisch", "Czech"), "da" => tr!("Dänisch", "Danish"), "sv" => tr!("Schwedisch", "Swedish"), "fi" => tr!("Finnisch", "Finnish"),
        "el" => tr!("Griechisch", "Greek"), "hu" => tr!("Ungarisch", "Hungarian"), "ro" => tr!("Rumänisch", "Romanian"), "ru" => tr!("Russisch", "Russian"), "uk" => tr!("Ukrainisch", "Ukrainian"), "bg" => tr!("Bulgarisch", "Bulgarian"),
        "hr" => tr!("Kroatisch", "Croatian"), "sk" => tr!("Slowakisch", "Slovak"), "sl" => tr!("Slowenisch", "Slovenian"), "et" => tr!("Estnisch", "Estonian"), "lv" => tr!("Lettisch", "Latvian"), "lt" => tr!("Litauisch", "Lithuanian"),
        "mt" => tr!("Maltesisch", "Maltese"), "zh" => tr!("Chinesisch", "Chinese"), "ja" => tr!("Japanisch", "Japanese"), "ko" => tr!("Koreanisch", "Korean"), "ar" => tr!("Arabisch", "Arabic"), "tr" => tr!("Türkisch", "Turkish"),
        "hi" => "Hindi", "vi" => tr!("Vietnamesisch", "Vietnamese"), "th" => tr!("Thailändisch", "Thai"), "id" => tr!("Indonesisch", "Indonesian"), "ms" => tr!("Malaiisch", "Malay"), "fa" => tr!("Persisch", "Persian"),
        "fil" => "Filipino", "mk" => tr!("Mazedonisch", "Macedonian"), "yue" => tr!("Kantonesisch", "Cantonese"),
        other => return other.to_string(),
    }
    .to_string()
}

/// "Fast alle Sprachen" | "Englisch" | "Deutsch, Englisch +23".
pub fn language_summary(langs: &[String]) -> String {
    if langs.iter().any(|l| l == "*") {
        return tr!("Fast alle Sprachen", "Almost all languages").into();
    }
    let mut first: Vec<&str> = ["de", "en"].into_iter().filter(|c| langs.iter().any(|l| l == c)).collect();
    first.extend(langs.iter().map(String::as_str).filter(|c| *c != "de" && *c != "en"));
    if first.len() <= 3 {
        first.iter().map(|c| language_name(c)).collect::<Vec<_>>().join(", ")
    } else {
        format!("{} +{}", first[..2].iter().map(|c| language_name(c)).collect::<Vec<_>>().join(", "), first.len() - 2)
    }
}

/// dictationText.ts keyLabel: "Ctrl+Space" → "Strg+Leertaste".
pub fn key_label(spec: &str) -> String {
    spec.split('+')
        .map(|p| match p {
            "Ctrl" | "Control" => tr!("Strg", "Ctrl").to_string(),
            "Shift" => tr!("Umschalt", "Shift").to_string(),
            "Meta" | "Super" | "Win" => "Win".to_string(),
            "Space" => tr!("Leertaste", "Space").to_string(),
            k => k.trim_start_matches("Key").trim_start_matches("Digit").to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_and_labels() {
        let p = catalog().iter().find(|m| m.id == "parakeet_v3").unwrap();
        assert_eq!(p.facts(), "Deutsch, Englisch +23, 740 MB, 1,94 % Fehlerrate, ~33x Echtzeit");
        let c = catalog().iter().find(|m| m.id == "cohere_transcribe").unwrap();
        assert_eq!(c.facts(), "Deutsch, Englisch +12, 2,4 GB, 1,27 % Fehlerrate, 73x Echtzeit");
        assert_eq!(key_label("Ctrl+Space"), "Strg+Leertaste");
    }
}
