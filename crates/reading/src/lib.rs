//! From "a receipt with files has arrived" to "these are its values, and these are doubtful".

pub mod rates;

use chrono::NaiveDate;
use groschen_link::ai::AiServer;
use groschen_model::rules::Found;
use groschen_model::{Lists, Receipt, Trip};
pub use rates::Rates;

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
}

/// Why there are no values. The texts are for the person.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// The AI cannot be reached: try again.
    Later(String),
    /// Trying again will not help.
    Never(String),
}

/// Reads a receipt.
pub async fn read(_receipt: &Receipt, _files: &dyn Files, _ctx: &Context, _ai: Option<&AiServer>) -> Result<Found, Problem> {
    Err(Problem::Later("Das Auslesen ist noch nicht eingebaut.".into()))
}
