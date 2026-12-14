//! The in-process engine (localStt.ts prepare / transcribe): one loaded transcribe.cpp model at a time.
//! Blocking; the app keeps it behind a mutex and calls it from background threads.

use crate::models;
use std::time::{Duration, Instant};

/// Free the model's memory when nobody dictated for this long (localStt.ts IDLE_UNLOAD_MS).
pub const IDLE_UNLOAD: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub struct Engine {
    loaded: Option<(String, transcribe_cpp::Session)>,
    last_used: Option<Instant>,
}

impl Engine {
    pub fn loaded_model(&self) -> Option<&str> {
        self.loaded.as_ref().map(|(id, _)| id.as_str())
    }

    /// Loads the model into memory. Never downloads.
    pub fn prepare(&mut self, id: &str) -> Result<(), String> {
        self.last_used = Some(Instant::now());
        if self.loaded_model() == Some(id) {
            return Ok(());
        }
        let m = models::find(id).ok_or_else(|| trf!("Unbekanntes Modell: {id}", "Unknown model: {id}"))?;
        if !models::is_installed(m) {
            return Err(trf!("„{}“ ist noch nicht heruntergeladen. Bitte in den Einstellungen unter Diktieren laden.", "“{}” has not been downloaded yet. Please download it under Settings › Dictation.", m.name));
        }
        self.loaded = None;
        // transcribe.cpp prints every step to stderr; route it into `log` (silent without a logger)
        static QUIET: std::sync::Once = std::sync::Once::new();
        QUIET.call_once(transcribe_cpp::init_logging);
        let model = transcribe_cpp::Model::load(models::file_path(m)).map_err(|e| trf!("Die Spracherkennung konnte nicht geladen werden: {e}", "Speech recognition could not be loaded: {e}"))?;
        let session = model.session().map_err(|e| trf!("Die Spracherkennung konnte nicht gestartet werden: {e}", "Speech recognition could not be started: {e}"))?;
        self.loaded = Some((id.to_string(), session));
        Ok(())
    }

    /// 16 kHz mono samples in [-1, 1] → text.
    pub fn transcribe(&mut self, id: &str, language: &str, pcm: &[f32]) -> Result<String, String> {
        self.prepare(id)?;
        let m = models::model_or_default(id);
        let options = transcribe_cpp::RunOptions { language: models::language_hint(m, language), ..Default::default() };
        let (_, session) = self.loaded.as_mut().expect("prepared");
        let result = session.run(pcm, &options).map_err(|e| trf!("Transkription fehlgeschlagen: {e}", "Transcription failed: {e}"))?;
        self.last_used = Some(Instant::now());
        Ok(crate::text::clean_text(&result.text))
    }

    /// Unloads after IDLE_UNLOAD without use; call now and then.
    pub fn unload_if_idle(&mut self) {
        if self.loaded.is_some() && self.last_used.is_some_and(|t| t.elapsed() >= IDLE_UNLOAD) {
            self.unload();
        }
    }

    pub fn unload(&mut self) {
        self.loaded = None;
    }
}

/// "Vulkan · NVIDIA …" or "CPU": where transcribe.cpp computes.
pub fn device_label() -> String {
    "CPU".into()
}
