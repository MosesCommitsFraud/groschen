//! Trips and the allowances for them.

use crate::receipt::{Cents, Paid, Status};
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trip {
    pub id: String,
    pub person: String,
    /// "Messe Hannover"
    pub title: String,
    pub place: String,
    /// Id of the place in the list of rates, see [`Rate::place`]; empty = Germany.
    pub rate: String,
    /// Left home or the office, and came back. Local time.
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    /// Back the next day without having slept anywhere, such as after an evening event.
    pub no_night: bool,
    pub project: String,
    pub cost_center: String,
    /// Only days that differ from the ordinary, by date.
    pub days: Vec<Day>,
    pub status: Status,
    pub question: String,
    pub answer: String,
    /// Why it is [`Status::Rejected`].
    pub reason: String,
    /// The payout its allowance was part of. The receipts have their own.
    pub paid: Option<Paid>,
    pub created: i64,
    pub deleted: Option<i64>,
    pub rev: u64,
}

/// What was different on one day of a trip.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub date: NaiveDate,
    /// Meals somebody else paid for, hotel breakfast included.
    pub breakfast: bool,
    pub lunch: bool,
    pub dinner: bool,
    /// The night to the next day was without a receipt: flat rate.
    pub flat_night: bool,
    /// Where the day ended, if not at the place of the trip; None = there.
    pub rate: Option<String>,
}

/// What the tax office accepts per day in one place during a period.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rate {
    /// "", "FR", "FR-PARIS": stays the same over the years. See [`crate::rates`].
    pub place: String,
    /// "Deutschland", "Frankreich – Paris"
    pub name: String,
    pub from: NaiveDate,
    /// The last day; None = until further notice.
    pub until: Option<NaiveDate>,
    /// 24 hours away.
    pub full: Cents,
    /// Day of arrival or departure, or more than 8 hours.
    pub part: Cents,
    /// A night without a receipt.
    pub night: Cents,
}
