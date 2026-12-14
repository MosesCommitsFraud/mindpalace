//! Dictation without a UI (port of electron/localStt.ts, electron/dictation.ts, src/renderer/lib/dictation.ts and
//! dictationText.ts): Hex's pinned GGUF speech models (download, resume, SHA-256 check), microphone capture with
//! cpal (16 kHz mono), transcription in-process with transcribe.cpp, or an OpenAI-compatible server.

#[macro_use(tr, trf)]
extern crate mindpalace_core;

pub mod capture;
pub mod engine;
pub mod models;
pub mod server;
pub mod text;
pub mod wav;

pub use capture::{Recorder, level_of, warm_up};
pub use engine::Engine;
pub use models::{ModelProgress, ProgressState};

/// Recordings shorter than this are thrown away (dictation.ts MIN_MS).
pub const MIN_MS: u64 = 350;
/// A recording stops by itself after five minutes (dictation.ts MAX_MS).
pub const MAX_MS: u64 = 5 * 60_000;
pub const SAMPLE_RATE: u32 = 16_000;
