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
    pub note: Option<String>,
}

pub fn catalog() -> &'static [SpeechModel] {
    static C: OnceLock<Vec<SpeechModel>> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("speech_models.json")).expect("speech model catalog"))
}

pub fn models_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| crate::settings::user_data_dir()).join("Mindpalace").join("models")
}

impl SpeechModel {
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
            v.push(format!("{} % Fehlerrate", w.to_string().replace('.', ",")));
        }
        v.push(format!("{} Echtzeit", self.realtime));
        v.join(", ")
    }
}

/// DictationSettings.tsx formatSize: "740 MB", "2,4 GB".
pub fn format_size(bytes: u64) -> String {
    if bytes as f64 >= 1e9 { format!("{:.1} GB", bytes as f64 / 1e9).replace('.', ",") } else { format!("{} MB", (bytes as f64 / 1e6).round()) }
}

/// German language names (Intl.DisplayNames "de") for the codes in the catalog.
pub fn language_name(code: &str) -> String {
    match code {
        "de" => "Deutsch", "en" => "Englisch", "fr" => "Französisch", "es" => "Spanisch", "it" => "Italienisch", "pt" => "Portugiesisch",
        "nl" => "Niederländisch", "pl" => "Polnisch", "cs" => "Tschechisch", "da" => "Dänisch", "sv" => "Schwedisch", "fi" => "Finnisch",
        "el" => "Griechisch", "hu" => "Ungarisch", "ro" => "Rumänisch", "ru" => "Russisch", "uk" => "Ukrainisch", "bg" => "Bulgarisch",
        "hr" => "Kroatisch", "sk" => "Slowakisch", "sl" => "Slowenisch", "et" => "Estnisch", "lv" => "Lettisch", "lt" => "Litauisch",
        "mt" => "Maltesisch", "zh" => "Chinesisch", "ja" => "Japanisch", "ko" => "Koreanisch", "ar" => "Arabisch", "tr" => "Türkisch",
        "hi" => "Hindi", "vi" => "Vietnamesisch", "th" => "Thailändisch", "id" => "Indonesisch", "ms" => "Malaiisch", "fa" => "Persisch",
        "fil" => "Filipino", "mk" => "Mazedonisch", "yue" => "Kantonesisch",
        other => return other.to_string(),
    }
    .to_string()
}

/// "Fast alle Sprachen" | "Englisch" | "Deutsch, Englisch +23".
pub fn language_summary(langs: &[String]) -> String {
    if langs.iter().any(|l| l == "*") {
        return "Fast alle Sprachen".into();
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
            "Ctrl" | "Control" => "Strg".to_string(),
            "Shift" => "Umschalt".to_string(),
            "Meta" | "Super" | "Win" => "Win".to_string(),
            "Space" => "Leertaste".to_string(),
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
