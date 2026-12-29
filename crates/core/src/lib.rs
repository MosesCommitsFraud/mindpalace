//! Mindpalace core of the PC app: storage, settings, AI providers and everything else that needs files, processes or
//! the network, without any UI. The platform-neutral part lives in `mindpalace-palace` and is re-exported here, so
//! the app keeps using `mindpalace_core::model`, `mindpalace_core::ops` and so on.
#[macro_use]
extern crate mindpalace_palace;

pub use mindpalace_palace::{ai, backup, capture, hints, i18n, icons, markdown, model, ops, people, search, share, time};
pub use mindpalace_palace::{tr, trf};

pub mod chat;
pub mod cli_manager;
pub mod cloud;
pub mod devices;
pub mod edits;
pub mod http;
pub mod import;
pub mod local_caps;
pub mod local_model;
pub mod model_catalog;
pub mod model_icons;
pub mod proc;
pub mod provider_status;
pub mod providers;
pub mod reminders;
mod resource_preview;
pub mod resources;
pub mod run_ai;
pub mod settings;
pub mod speech_models;
pub mod storage;
pub mod undo;
pub mod updater;
pub mod usage_history;
pub mod usage_limits;
