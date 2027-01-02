//! What a receipt, a trip and a person are, and the rules about them.
//!
//! The server applies [`Action`]s with [`rules`] and its result is the valid one. A device applies the same rules to
//! its copy, so that a change is visible at once, and replaces the copy with what the server says.

pub mod action;
pub mod allowance;
pub mod format;
pub mod id;
pub mod overview;
pub mod payout;
pub mod people;
pub mod policy;
pub mod rates;
pub mod receipt;
pub mod rules;
pub mod settlement;
pub mod trip;

pub use action::{Action, NewReceipt, Op, Outcome};
pub use allowance::Allowance;
pub use id::{file_id, new_id};
pub use payout::Payout;
pub use people::{Access, CostCenter, Item, Lists, Person};
pub use policy::{Deletable, Policy};
pub use receipt::{Change, Field, Fields, FileRef, Hint, HintKind, Mark, Page, Paid, Payment, Reading, Receipt, Source, Status, Tax};
pub use rules::{Actor, LogLine, Refusal};
pub use settlement::{Settlement, settlement};
pub use trip::{Day, Rate, Trip};
