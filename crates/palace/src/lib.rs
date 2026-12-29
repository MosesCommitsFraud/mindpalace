//! The platform-neutral part of Mindpalace: data model, changes to it, prompts and their evaluation, search,
//! reminders and texts. Runs on Windows, macOS, Linux and iOS; `mindpalace-core` re-exports all of it for the PC app.
#[macro_use]
pub mod i18n;
pub mod ai;
pub mod backup;
pub mod capture;
pub mod chat;
pub mod hints;
pub mod icons;
pub mod lists;
pub mod llm;
pub mod markdown;
pub mod model;
pub mod ops;
pub mod people;
pub mod reminders;
pub mod resources;
pub mod search;
pub mod share;
pub mod storage;
pub mod time;
