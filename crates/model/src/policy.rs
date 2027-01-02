//! What the company's admins allow everybody else. The server enforces it, the devices only offer what it allows.

use crate::{Receipt, Status, Trip};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    /// Which of their own receipts and trips people may delete.
    pub delete: Deletable,
    /// Whether people may clear everything of theirs on the server at once.
    pub delete_all: bool,
    /// After how many days without being opened the devices let go of originals the server has. None = never.
    pub free_after: Option<u16>,
}

/// What was checked has to be kept whatever this says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Deletable {
    /// As long as no admin has done anything with it.
    #[default]
    Open,
    /// Those with a question and rejected ones as well.
    Unchecked,
    Nothing,
}

impl Deletable {
    pub const ALL: [Deletable; 3] = [Deletable::Open, Deletable::Unchecked, Deletable::Nothing];

    pub fn label(self) -> &'static str {
        match self {
            Deletable::Open => "Offene",
            Deletable::Unchecked => "Ungeprüfte",
            Deletable::Nothing => "Keine",
        }
    }
}

impl Policy {
    /// Without a server everything belongs to the person alone.
    pub const ALONE: Policy = Policy { delete: Deletable::Unchecked, delete_all: true, free_after: None };

    pub const MAX_DAYS: u16 = 3650;

    pub fn may_delete(&self, admin: bool, r: &Receipt) -> bool {
        self.allows(admin, r.status, &r.question)
    }

    pub fn may_delete_trip(&self, admin: bool, t: &Trip) -> bool {
        self.allows(admin, t.status, &t.question)
    }

    /// `question`: what an admin has asked, answered or not.
    fn allows(&self, admin: bool, status: Status, question: &str) -> bool {
        !status.is_booked()
            && (admin
                || match self.delete {
                    Deletable::Open => matches!(status, Status::Reading | Status::Open) && question.is_empty(),
                    Deletable::Unchecked => true,
                    Deletable::Nothing => false,
                })
    }

    /// "Nie", "30 Tage"
    pub fn free_label(days: Option<u16>) -> String {
        match days {
            None => "Nie".into(),
            Some(1) => "1 Tag".into(),
            Some(n) => format!("{n} Tage"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_may_be_deleted() {
        let r = |status, question: &str| Receipt { status, question: question.into(), ..Default::default() };
        let all = [r(Status::Reading, ""), r(Status::Open, ""), r(Status::Open, "Wer?"), r(Status::Question, "Wer?"), r(Status::Rejected, ""), r(Status::Checked, ""), r(Status::Refunded, "")];
        let of = |delete, admin| all.iter().map(|r| Policy { delete, ..Default::default() }.may_delete(admin, r)).collect::<Vec<_>>();
        assert_eq!(of(Deletable::Open, false), [true, true, false, false, false, false, false]);
        assert_eq!(of(Deletable::Unchecked, false), [true, true, true, true, true, false, false]);
        assert_eq!(of(Deletable::Nothing, false), [false; 7]);
        assert_eq!(of(Deletable::Nothing, true), of(Deletable::Unchecked, false));
        // from a server that does not know it yet
        assert_eq!(serde_json::from_str::<Policy>("{}").unwrap(), Policy { delete: Deletable::Open, delete_all: false, free_after: None });
    }
}
