//! The core of the iPhone app: keeps the palace, applies every change, asks the AI and syncs. The app only draws
//! what [`Palace::state`] returns and calls the functions here; it has no rules of its own.
#[macro_use]
extern crate mindpalace_palace;

uniffi::setup_scaffolding!();

/// "de" or "en": the language of every text the core writes.
#[uniffi::export]
pub fn set_language(code: String) {
    use mindpalace_palace::i18n::{Lang, set_lang};
    set_lang(Lang::parse(&code).unwrap_or(Lang::En));
}

mod actions;
mod ai;
mod files;
mod keep;
mod palace;
mod sync;
mod view;

pub use actions::Exported;
pub use ai::ServerCheck;
pub use files::{FileView, NewFile, ServerStorage, StorageView};
pub use keep::{AiRoute, AiSettings};
pub use palace::{Observer, OnDeviceModel, Palace, PalaceError, Secrets};
pub use sync::{CodeInfo, DeviceView, Paired, PairingCode, SyncStatus, SyncView};
pub use view::{
    Capture, ChatBlock, ChatInfo, ChatRun, ChatView, DraftState, EntryView, FilterCount, GroupView, LinkView, ListFilter, ListGroup, Pair, PersonView, ReminderView, RepeatRule, State, SubtaskView, TopicView, TrashView,
    VersionView,
};
