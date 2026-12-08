//! `settings.json` in %APPDATA%\Mindpalace (the Electron app's userData), shared with the Electron version.
//! Typed access to the fields the Rust app uses so far; the whole document is kept as JSON so nothing is lost.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Settings {
    raw: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

#[derive(Debug, Clone, Default)]
pub struct ProviderSettings {
    pub enabled: bool,
    pub binary_path: String,
    pub model_quick: String,
    pub model_default: String,
    pub effort_quick: String,
    pub effort_default: String,
}

/// %APPDATA%\Mindpalace – same folder as the Electron app.
pub fn user_data_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("Mindpalace")
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            raw: json!({
                "dataDir": null,
                "theme": "system",
                "activeProvider": "claude",
                "providers": {
                    "claude": { "enabled": true, "binaryPath": "", "modelQuick": "haiku", "modelDefault": "sonnet", "effortQuick": "", "effortDefault": "" },
                    "codex": { "enabled": true, "binaryPath": "", "modelQuick": "", "modelDefault": "", "effortQuick": "low", "effortDefault": "medium" }
                }
            }),
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::load_from(&user_data_dir().join("settings.json"))
    }

    pub fn load_from(file: &Path) -> Self {
        let mut s = Self::default();
        if let Ok(text) = std::fs::read_to_string(file)
            && let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
        {
            merge(&mut s.raw, v);
        }
        s
    }

    fn str(&self, ptr: &str) -> &str {
        self.raw.pointer(ptr).and_then(Value::as_str).unwrap_or("")
    }

    pub fn data_dir(&self) -> Option<PathBuf> {
        let d = self.str("/dataDir");
        (!d.is_empty()).then(|| PathBuf::from(d))
    }

    pub fn theme(&self) -> ThemeMode {
        match self.str("/theme") {
            "light" => ThemeMode::Light,
            "dark" => ThemeMode::Dark,
            _ => ThemeMode::System,
        }
    }

    pub fn active_provider(&self) -> &str {
        self.str("/activeProvider")
    }

    /// providers.local.model (configured model id, "" = first served).
    pub fn local_model(&self) -> &str {
        self.str("/providers/local/model")
    }

    /// providers.local.displayName ("Talos"), "" = none.
    pub fn local_display_name(&self) -> String {
        self.str("/providers/local/displayName").trim().to_string()
    }

    /// Fallback provider when the active one fails; None = no fallback.
    pub fn fallback_provider(&self) -> Option<String> {
        let f = self.str("/fallbackProvider");
        (!f.is_empty()).then(|| f.to_string())
    }

    /// Model the fallback provider uses; "" = its own configured model.
    pub fn fallback_model(&self) -> &str {
        self.str("/fallbackModel")
    }

    /// DevBench theme id ("default", "grove", ...).
    pub fn theme_id(&self) -> &str {
        let t = self.str("/themeId");
        if t.is_empty() { "default" } else { t }
    }

    /// Per-appearance theme overrides (light, dark).
    pub fn theme_halves(&self) -> (Option<String>, Option<String>) {
        let g = |k: &str| {
            let v = self.str(&format!("/themeHalves/{k}"));
            (!v.is_empty()).then(|| v.to_string())
        };
        (g("light"), g("dark"))
    }

    /// dictation.engine: "off" | "server" | "local"
    pub fn dictation_engine(&self) -> &str {
        let e = self.str("/dictation/engine");
        if e.is_empty() { "local" } else { e }
    }
    pub fn dictation_language(&self) -> &str {
        let l = self.str("/dictation/language");
        if l.is_empty() { "de" } else { l }
    }
    pub fn dictation_local_model(&self) -> &str {
        let m = self.str("/dictation/localModel");
        if m.is_empty() { "parakeet_v3" } else { m }
    }
    pub fn dictation_hold_key(&self) -> &str {
        self.str("/dictation/holdKey")
    }
    pub fn dictation_auto_formulate(&self) -> bool {
        self.raw.pointer("/dictation/autoFormulate").and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn global_hotkey(&self) -> &str {
        self.str("/globalHotkey")
    }

    pub fn local_api_key(&self) -> &str {
        self.str("/providers/local/apiKey")
    }
    pub fn codex_home(&self) -> &str {
        self.str("/providers/codex/homePath")
    }

    pub fn auto_check_updates(&self) -> bool {
        self.raw.pointer("/autoCheckUpdates").and_then(Value::as_bool).unwrap_or(true)
    }

    /// "latest" | "beta"
    pub fn update_channel(&self) -> &str {
        let c = self.str("/updateChannel");
        if c.is_empty() { "latest" } else { c }
    }

    pub fn notifications_enabled(&self) -> bool {
        self.raw.pointer("/notifications/enabled").and_then(Value::as_bool).unwrap_or(true)
    }

    /// "HH:MM" default reminder on the due day, "" = off.
    pub fn default_reminder_time(&self) -> &str {
        self.str("/notifications/defaultReminderTime")
    }

    pub fn markdown_mirror(&self) -> bool {
        self.raw.pointer("/markdownMirror").and_then(Value::as_bool).unwrap_or(true)
    }

    pub fn local_base_url(&self) -> &str {
        self.str("/providers/local/baseUrl")
    }

    pub fn provider(&self, id: &str) -> ProviderSettings {
        let p = |k: &str| self.str(&format!("/providers/{id}/{k}")).to_string();
        ProviderSettings {
            enabled: self.raw.pointer(&format!("/providers/{id}/enabled")).and_then(Value::as_bool).unwrap_or(true),
            binary_path: p("binaryPath"),
            model_quick: p("modelQuick"),
            model_default: p("modelDefault"),
            effort_quick: p("effortQuick"),
            effort_default: p("effortDefault"),
        }
    }
}

/// Deep merge: objects merge key by key, everything else replaces.
fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                merge(b.entry(k).or_insert(Value::Null), v);
            }
        }
        (b, p) => *b = p,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_values_override_defaults() {
        let dir = std::env::temp_dir().join(format!("mp-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("settings.json");
        std::fs::write(&f, r#"{"dataDir":"C:\\Daten","theme":"dark","providers":{"claude":{"modelQuick":"opus"}}}"#).unwrap();
        let s = Settings::load_from(&f);
        assert_eq!(s.data_dir(), Some(PathBuf::from("C:\\Daten")));
        assert_eq!(s.theme(), ThemeMode::Dark);
        assert_eq!(s.provider("claude").model_quick, "opus");
        assert_eq!(s.provider("claude").model_default, "sonnet");
        std::fs::remove_dir_all(dir).ok();
    }
}
