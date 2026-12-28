//! Keeps the palace the same on several devices that are rarely online together.
//!
//! The data is taken apart into single fields ([`flat`]). Every field carries the time of its last change, the newer
//! change wins ([`replica`]). Changes and full states leave a device encrypted only ([`seal`]).
pub mod flat;
pub mod replica;
pub mod seal;

pub use flat::{Flat, Step, flatten, normalize, unflatten};
pub use replica::{Change, Replica, Stamp};
pub use seal::PalaceKey;
