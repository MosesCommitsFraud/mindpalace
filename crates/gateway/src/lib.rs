//! The gateway: keeps the encrypted palaces of its devices and passes questions on to the operator's own AI.
//!
//! It needs no open port. Devices reach it by its key (iroh), and only those that redeemed an invitation or were
//! let in by a paired device get anything at all.
pub mod admin;
pub mod config;
pub mod mcp;
pub mod server;
pub mod store;
