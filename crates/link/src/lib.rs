//! Connects a device with its gateway and, through it, with the other devices of a palace.
//!
//! The gateway only stores what [`mindpalace_sync::seal`] has encrypted. Questions to an AI are the one thing it
//! reads: whoever runs the model sees them anyway.
#[macro_use]
extern crate mindpalace_palace;

pub mod ai;
pub mod client;
pub mod kind;
pub mod net;
pub mod proto;
pub mod sync;
pub mod ticket;

pub use client::{Link, LinkError};
pub use net::{Gateway, Reach};
pub use ticket::Ticket;
