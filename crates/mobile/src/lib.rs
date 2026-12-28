//! The core of the iPhone app: keeps the palace, applies every change, asks the AI and syncs. The app only draws
//! what [`Palace::state`] returns and calls the functions here; it has no rules of its own.
#[macro_use]
extern crate mindpalace_palace;

uniffi::setup_scaffolding!();

mod actions;
mod ai;
mod keep;
mod palace;
mod sync;
mod view;

pub use actions::Exported;
pub use ai::ServerCheck;
pub use keep::{AiRoute, AiSettings};
pub use palace::{Observer, OnDeviceModel, Palace, PalaceError, Secrets};
pub use sync::{CodeInfo, DeviceView, Paired, PairingCode, SyncStatus, SyncView};
pub use view::{
    Capture, ChatInfo, ChatView, DraftState, EntryView, FilterCount, GroupView, LinkView, ListFilter, ListGroup, Pair, PersonView, ReminderView, RepeatRule, State, SubtaskView, TopicView, TrashView,
    VersionView,
};
