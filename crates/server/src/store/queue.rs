//! Which receipts the AI still has to look at. It is a column of the receipts and so survives every restart.

use super::{AI, Result, Store, lists, local_date, note, receipts};
use chrono::NaiveDate;
use groschen_model::rules::{self, Found};
use groschen_model::{FileRef, Reading, Receipt, Status};
use groschen_reading::Context;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::collections::{BTreeMap, BTreeSet};

/// How long to wait after a failure: doubling, in seconds.
const FIRST: i64 = 30;
const LONGEST: i64 = 1_800;
/// Where the exchange rates are kept.
pub const EXCHANGE: &str = "exchange";
/// Receipts whose reading has begun and not ended, and how often. What is in here when the server starts was being
/// read when it died.
const BEGUN: &str = "reading_begun";
/// How many earlier receipts of the same person are looked at for habits and duplicates.
const EARLIER: usize = 400;

/// A receipt to read, as it was when the reading began.
#[derive(Debug, Clone)]
pub struct Job {
    pub receipt: Receipt,
    pub context: Context,
}

/// Something the AI can be asked about.
fn readable(r: &Receipt) -> bool {
    !r.files.is_empty() || !r.spoken.is_empty()
}

/// What the reading goes by. If it has changed meanwhile, the result is out of date.
fn input(r: &Receipt) -> (Vec<&str>, &str) {
    (r.files.iter().map(|f| f.id.as_str()).collect(), &r.spoken)
}

/// When a receipt has to be read, after it was changed.
pub(super) fn due(c: &Connection, r: &Receipt, old: Option<&Receipt>, now: i64) -> Result<Option<i64>> {
    let wanted = r.deleted.is_none() && r.status != Status::Refunded && (r.status == Status::Reading || r.reading.done.is_none() && readable(r));
    if !wanted {
        return Ok(None);
    }
    // an edit in between is no reason to ask an AI again that did not answer just now
    let same = old.is_some_and(|o| o.reading == r.reading && input(o) == input(r));
    let planned: Option<Option<i64>> = if same { c.query_row("SELECT due FROM receipts WHERE id=?1", [&r.id], |x| x.get(0)).optional()? } else { None };
    Ok(Some(planned.flatten().unwrap_or(now)))
}

fn context(c: &Connection, r: &Receipt, today: NaiveDate) -> Result<Context> {
    let mut q = c.prepare("SELECT v FROM receipts WHERE person=?1 AND id<>?2 AND deleted IS NULL ORDER BY json_extract(v,'$.created') DESC LIMIT ?3")?;
    let mut earlier = vec![];
    for v in q.query_map(params![r.person, r.id, EARLIER as i64], |r| r.get::<_, String>(0))? {
        let mut e: Receipt = serde_json::from_str(&v?)?;
        // the recognised text is long and of no use here
        e.files.iter_mut().for_each(|f: &mut FileRef| f.text.clear());
        earlier.push(e);
    }
    let mut trips = vec![];
    let mut q = c.prepare("SELECT v FROM trips WHERE person=?1 AND deleted IS NULL")?;
    for v in q.query_map([&r.person], |r| r.get::<_, String>(0))? {
        trips.push(serde_json::from_str(&v?)?);
    }
    // that the same file is there is said, but not with whom
    let mut same_files = false;
    for f in &r.files {
        same_files |= c.query_row::<bool, _, _>(
            "SELECT EXISTS(SELECT 1 FROM receipt_files f JOIN receipts r ON r.id=f.receipt WHERE f.file=?1 AND f.current AND r.id<>?2 AND r.deleted IS NULL)",
            [&f.id, &r.id],
            |r| r.get(0),
        )?;
    }
    let person = super::person(c, &r.person)?.map(|p| p.name).unwrap_or_default();
    let (without_ai, model) = (!super::account::uses_ai(c, &r.person)?, super::meta(c, super::MODEL)?.unwrap_or_default());
    Ok(Context { without_ai, model, lists: lists(c)?, trips, earlier, same_files, person, today, rates: super::meta(c, EXCHANGE)?.unwrap_or_default() })
}

impl Store {
    /// The receipt that has waited longest, except those in `busy`.
    pub fn next_job(&self, busy: &BTreeSet<String>) -> Result<Option<Job>> {
        let now = self.now();
        self.read(|c| {
            let mut q = c.prepare("SELECT id FROM receipts WHERE due<=?1 ORDER BY due, rev")?;
            let ids = q.query_map([now], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            let Some(id) = ids.into_iter().find(|i| !busy.contains(i)) else { return Ok(None) };
            let Some(receipt) = receipts::receipt(c, &id)? else { return Ok(None) };
            let context = context(c, &receipt, local_date(now))?;
            Ok(Some(Job { receipt, context }))
        })
    }

    /// Receipts that wait to be read.
    pub fn queued(&self) -> Result<u64> {
        Ok(self.db().query_row("SELECT count(*) FROM receipts WHERE due IS NOT NULL", [], |r| r.get::<_, i64>(0))? as u64)
    }

    /// To be called before reading. Returns how often that was begun before without an end: maybe it is this receipt
    /// that the server dies of.
    pub fn read_begins(&self, job: &Receipt) -> Result<u32> {
        self.write(|tx| {
            let mut begun: BTreeMap<String, u32> = super::meta(tx, BEGUN)?.unwrap_or_default();
            let n = begun.entry(job.id.clone()).or_default();
            *n += 1;
            let before = *n - 1;
            super::set_meta(tx, BEGUN, &begun)?;
            Ok(before)
        })
    }

    /// The server ends because it was told to, not because of what it reads.
    pub fn stops_well(&self) -> Result<()> {
        self.set_meta(BEGUN, &BTreeMap::<String, u32>::new())
    }

    /// Runs `f` on the receipt as it is now. None: nothing came of it, because it was given something new to read
    /// meanwhile, is closed or gone; then only the plan is put right.
    fn finish(&self, job: &Receipt, f: impl FnOnce(&Transaction, &Receipt, i64) -> Result<Option<i64>>) -> Result<()> {
        let now = self.now();
        self.write(|tx| {
            let mut begun: BTreeMap<String, u32> = super::meta(tx, BEGUN)?.unwrap_or_default();
            if begun.remove(&job.id).is_some() {
                super::set_meta(tx, BEGUN, &begun)?;
            }
            let Some(r) = receipts::receipt(tx, &job.id)? else { return Ok(()) };
            let due = if r.deleted.is_some() || r.status == Status::Refunded {
                None
            } else if input(&r) != input(job) || r.reading.tries < job.reading.tries {
                // once more, with everything
                Some(now)
            } else {
                f(tx, &r, now)?
            };
            tx.execute("UPDATE receipts SET due=?2 WHERE id=?1", params![r.id, due])?;
            Ok(())
        })
    }

    /// Takes over what was read, into the receipt as it is now: what somebody has entered meanwhile stays.
    pub fn read_done(&self, job: &Receipt, found: &Found) -> Result<()> {
        self.finish(job, |tx, r, now| {
            // what an admin has checked does not change any more by itself
            let nothing = Found { model: found.model.clone(), hints: r.hints.clone(), values: vec![] };
            let (mut new, lines) = rules::take(r, if r.status.is_closed() { &nothing } else { found }, now, &lists(tx)?);
            receipts::save(tx, &mut new, Some(r), now)?;
            note(tx, &r.id, now, AI, &receipts::named(tx, lines)?)?;
            // it answers again: whoever waits because it did not can go on
            tx.execute("UPDATE receipts SET due=?1 WHERE due>?1", [now])?;
            Ok(None)
        })
    }

    /// It did not work. `later`: trying again may help.
    pub fn read_failed(&self, job: &Receipt, problem: &str, later: bool) -> Result<()> {
        self.finish(job, |tx, r, now| {
            let mut new = r.clone();
            new.reading = Reading { problem: problem.into(), tries: r.reading.tries + 1, done: (!later).then_some(now), ..r.reading.clone() };
            if !later && new.status == Status::Reading {
                new.status = Status::Open;
            }
            if r.reading.problem == new.reading.problem && later {
                // nobody has to hear about the same failure again
                tx.execute("UPDATE receipts SET v=?2 WHERE id=?1", params![r.id, serde_json::to_string(&new)?])?;
            } else {
                receipts::save(tx, &mut new, Some(r), now)?;
            }
            Ok(later.then(|| now + (FIRST << (new.reading.tries - 1).min(6)).min(LONGEST)))
        })
    }
}
