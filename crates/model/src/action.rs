//! What a person can do to receipts and trips. A device collects actions while it is offline and sends them later.

use crate::payout::Payout;
use crate::receipt::{Change, FileRef, Status};
use crate::trip::Trip;
use serde::{Deserialize, Serialize};

/// An action with a name of its own. The server remembers the names it has dealt with, so sending one again after a
/// broken connection does nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Op {
    /// [`crate::new_id`]
    pub id: String,
    /// When it happened on the device, seconds since 1970.
    pub at: i64,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    /// The files have to be at the server before.
    Add(NewReceipt),
    Edit { receipt: String, changes: Vec<Change> },
    /// Something more was said about it: the AI reads it again and fills what is still empty.
    Say { receipt: String, text: String },
    AddFiles { receipt: String, files: Vec<FileRef> },
    /// Takes a file off the receipt. The original stays at the server.
    RemoveFile { receipt: String, file: String },
    Delete { receipt: String },
    /// Takes a deletion back.
    Restore { receipt: String },
    /// Let the AI read it once more.
    Read { receipt: String },
    /// Admins only. `text` is the question for [`Status::Question`] and the reason for [`Status::Rejected`], otherwise empty.
    SetStatus { receipt: String, status: Status, text: String },
    /// To the admin's question; the receipt is open again.
    Answer { receipt: String, text: String },
    /// Creates or changes a trip. Status, question and answer in it are ignored.
    PutTrip(Trip),
    DeleteTrip { trip: String },
    SetTripStatus { trip: String, status: Status, text: String },
    AnswerTrip { trip: String, text: String },
    /// Admins only: the money is on its way. All of it or nothing.
    Pay(Payout),
    /// Admins only: it was not paid after all; what was in it is checked again.
    Unpay { payout: String },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewReceipt {
    pub id: String,
    pub created: i64,
    pub files: Vec<FileRef>,
    /// Dictated instead of or besides the files.
    pub spoken: String,
    /// What the person has entered already.
    pub changes: Vec<Change>,
}

/// What became of an [`Op`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    Done,
    /// Will never work; the device drops it and shows why.
    Refused(String),
    /// These files are not at the server yet; to be sent again after them.
    Missing(Vec<String>),
}
