//! The server: keeps the valid state of all receipts and lets every device see exactly what its person may see.
//!
//! It needs no open port. Devices reach it by its key (iroh), and only those an admin has let in get anything at all.

pub mod ask;
pub mod backup;
pub mod config;
pub mod mcp;
pub mod reading;
pub mod server;
pub mod store;
