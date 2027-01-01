//! How long things are kept: what was checked for eight years, what was thrown away for thirty days.

use super::{Result, Store, local_date};
use chrono::{Datelike, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};

const DAY: i64 = 86_400;
const BIN: i64 = 30 * DAY;
const INCOMING: i64 = 7 * DAY;
/// Accounting records are kept for eight years after the end of their calendar year.
const YEARS: i32 = 8;

/// The calendar year a checked receipt counts for. The later one of its date and the day it was checked, because it
/// is booked then.
pub(super) fn closed_in(date: Option<NaiveDate>, now: i64) -> i32 {
    let this = local_date(now).year();
    // a wrong date must not keep it forever
    date.map_or(this, |d| d.year().clamp(this - YEARS, this + 1).max(this))
}

/// The last year in which something from this calendar year has to be kept.
pub fn kept_until(year: i32) -> i32 {
    year + YEARS
}

/// The year until whose end it must not be deleted, if that is not over yet. Counts once it was ever checked.
pub(super) fn must_stay(c: &Connection, table: &str, id: &str, now: i64) -> Result<Option<i32>> {
    let year: Option<Option<i32>> = c.query_row(&format!("SELECT closed FROM {table} WHERE id=?1"), [id], |r| r.get(0)).optional()?;
    Ok(year.flatten().map(kept_until).filter(|y| local_date(now).year() <= *y))
}

/// What was cleared away.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Purged {
    pub receipts: usize,
    pub trips: usize,
    pub files: usize,
}

impl Store {
    /// Clears away for good what was thrown away long enough ago, files nobody uses and uploads nobody finished.
    pub fn purge(&self) -> Result<Purged> {
        let _none = self.files.lock().unwrap_or_else(|e| e.into_inner());
        let now = self.now();
        let (out, files, parts) = self.write(|tx| {
            let mut out = Purged::default();
            let first_year = local_date(now).year() - YEARS;
            for (table, n) in [("receipts", &mut out.receipts), ("trips", &mut out.trips)] {
                let gone = format!("SELECT id FROM {table} WHERE deleted<?1 AND (closed IS NULL OR closed<?2)");
                tx.execute(&format!("DELETE FROM log WHERE target IN ({gone})"), params![now - BIN, first_year])?;
                *n = tx.execute(&format!("DELETE FROM {table} WHERE id IN ({gone})"), params![now - BIN, first_year])?;
            }
            // sent, but the receipt never came, or it has just gone
            let unused = "SELECT id FROM files f WHERE NOT EXISTS(SELECT 1 FROM receipt_files WHERE file=f.id) AND NOT EXISTS(SELECT 1 FROM uploads WHERE file=f.id AND at>=?1)";
            let files: Vec<String> = tx.prepare(unused)?.query_map([now - BIN], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            for f in &files {
                tx.execute("DELETE FROM files WHERE id=?1", [f])?;
            }
            let parts: Vec<(String, String)> = tx.prepare("SELECT person, file FROM incoming WHERE at<?1")?.query_map([now - INCOMING], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            tx.execute("DELETE FROM incoming WHERE at<?1", [now - INCOMING])?;
            tx.execute("DELETE FROM codes WHERE expires<?1", [now])?;
            out.files = files.len();
            Ok((out, files, parts))
        })?;
        for f in files {
            std::fs::remove_file(self.path(&f)).ok();
        }
        for (p, f) in parts {
            std::fs::remove_file(self.part(&p, &f)).ok();
        }
        // left from a person who is gone, or from a stop at a bad moment
        for e in std::fs::read_dir(self.dir.join("incoming"))?.flatten() {
            let age = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
            if age.is_some_and(|a| a.as_secs() as i64 > INCOMING) {
                std::fs::remove_file(e.path()).ok();
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years() {
        let at = |t: &str| chrono::DateTime::parse_from_rfc3339(t).unwrap().timestamp();
        let now = at("2027-06-01T12:00:00Z");
        assert_eq!(closed_in(None, now), 2027);
        assert_eq!(closed_in(NaiveDate::from_ymd_opt(2026, 12, 30), now), 2027);
        assert_eq!(closed_in(NaiveDate::from_ymd_opt(9999, 1, 1), now), 2028);
        assert_eq!(kept_until(2027), 2035);
        assert_eq!(local_date(at("2026-12-31T23:30:00Z")), NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
        assert_eq!(local_date(at("2027-07-01T22:30:00Z")), NaiveDate::from_ymd_opt(2027, 7, 2).unwrap());
        assert_eq!(local_date(at("2027-01-01T22:30:00Z")), NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
    }
}
