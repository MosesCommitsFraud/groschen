//! What another currency was worth in euros on a day.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Units of a currency for one euro, in millionths, by day. The caller keeps it between readings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rates {
    pub days: BTreeMap<NaiveDate, BTreeMap<String, u64>>,
}
