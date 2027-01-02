//! From "a receipt with files has arrived" to "these are its values, and these are doubtful".

pub mod rates;
mod apart;
mod ask;
mod check;
mod hints;
mod pdf;
mod picture;
mod read;
mod spoken;
pub mod talk;
mod text;
mod till;
mod xml;

#[cfg(test)]
extern crate self as groschen_reading;
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;
#[cfg(test)]
mod wrong;

use chrono::NaiveDate;
use groschen_link::ai::AiServer;
use groschen_model::rules::Found;
use groschen_model::{Lists, Receipt, Trip};
pub use apart::isolate;
pub use rates::{Rates, fetch_rates};

/// Where the originals and the pictures of their pages are.
pub trait Files: Send + Sync {
    fn load(&self, id: &str) -> Option<Vec<u8>>;
}

/// What is known besides the receipt. Build it with `..Default::default()`: fields may be added.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub lists: Lists,
    pub trips: Vec<Trip>,
    /// Of this person, newest first.
    pub earlier: Vec<Receipt>,
    /// Somebody has handed in the same file already.
    pub same_files: bool,
    /// Name of who spent it.
    pub person: String,
    pub today: NaiveDate,
    /// For other currencies; empty = the worth in euros stays open.
    pub rates: Rates,
    /// The person does not want the AI to see it. Whoever calls [`read`] has to leave it out.
    pub without_ai: bool,
    /// In place of the model in the settings; empty = that one.
    pub model: String,
}

/// Why there are no values. The texts are for the person.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// The AI cannot be reached: try again.
    Later(String),
    /// Trying again will not help.
    Never(String),
}

/// Reads a receipt. At most three questions to the AI, one after the other.
pub async fn read(receipt: &Receipt, files: &dyn Files, ctx: &Context, ai: Option<&AiServer>) -> Result<Found, Problem> {
    read::read(receipt, files, ctx, ai).await
}
