//! Connects a device with the server. Everything on the way is encrypted from one end to the other, also over a relay.

pub mod ai;
pub mod client;
mod llm;
pub mod net;
pub mod proto;
pub mod ticket;

pub use client::{Link, LinkError};
pub use net::{Address, Reach};
pub use ticket::Ticket;
