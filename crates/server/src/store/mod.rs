//! What the server keeps: a database, and next to it the originals as files.
//!
//! Every function for a device looks up who is asking in the same step in which it answers, so that there is no moment
//! in which somebody who was just shut out still gets something.

mod account;
mod files;
mod keep;
mod people;
mod queue;
mod receipts;
mod snapshot;

pub use account::MODEL;
pub use files::ROOM;
pub use keep::{Purged, kept_until};
pub use people::CODE_MINUTES;
pub use queue::{EXCHANGE, Job};
pub use snapshot::make_valid;

use groschen_link::proto::{DeviceKind, ErrorCode};
use groschen_model::{Access, Lists, LogLine, Person, Policy, Rate, new_id};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// Why a request is not answered.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused(pub ErrorCode, pub String);

pub type Result<T> = std::result::Result<T, Refused>;

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.1.is_empty() { write!(f, "{:?}", self.0) } else { f.write_str(&self.1) }
    }
}

impl std::error::Error for Refused {}

macro_rules! internal {
    ($($t:ty),*) => { $(impl From<$t> for Refused {
        fn from(e: $t) -> Self {
            Self(ErrorCode::Internal, e.to_string())
        }
    })* };
}
internal!(rusqlite::Error, serde_json::Error, std::io::Error);

pub(crate) fn invalid<T>(text: &str) -> Result<T> {
    Err(Refused(ErrorCode::Invalid, text.into()))
}

pub(crate) fn not_allowed<T>() -> Result<T> {
    Err(Refused(ErrorCode::NotAllowed, String::new()))
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL) WITHOUT ROWID;
-- `rev` counts every change there is; the others are its value when that part changed last.
-- `generation` is a new one after a backup was played back.
CREATE TABLE IF NOT EXISTS state(one INTEGER PRIMARY KEY CHECK(one=1), rev INTEGER NOT NULL, people INTEGER NOT NULL, lists INTEGER NOT NULL, rates INTEGER NOT NULL, company INTEGER NOT NULL, generation TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS persons(id TEXT PRIMARY KEY, name TEXT NOT NULL, access TEXT NOT NULL, admin INTEGER NOT NULL DEFAULT 0, cost_center TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, rev INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS devices(id TEXT PRIMARY KEY, person TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE, name TEXT NOT NULL, kind TEXT NOT NULL, added INTEGER NOT NULL, seen INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS devices_person ON devices(person);
CREATE TABLE IF NOT EXISTS codes(hash TEXT PRIMARY KEY, person TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE, expires INTEGER NOT NULL);
-- With these somebody gets back in who has lost all devices.
CREATE TABLE IF NOT EXISTS recovery(person TEXT PRIMARY KEY REFERENCES persons(id) ON DELETE CASCADE, hash TEXT NOT NULL UNIQUE, made INTEGER NOT NULL) WITHOUT ROWID;
-- Who does not want the AI to read their receipts.
CREATE TABLE IF NOT EXISTS without_ai(person TEXT PRIMARY KEY REFERENCES persons(id) ON DELETE CASCADE) WITHOUT ROWID;
-- `closed`: the last year in which it was checked or whose date it bears; it has to be kept from then on.
-- `due`: when the AI should look at it, NULL = it does not have to.
CREATE TABLE IF NOT EXISTS receipts(id TEXT PRIMARY KEY, person TEXT NOT NULL REFERENCES persons(id), rev INTEGER NOT NULL, status TEXT NOT NULL, deleted INTEGER, closed INTEGER, due INTEGER, v TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS receipts_rev ON receipts(rev);
CREATE INDEX IF NOT EXISTS receipts_person ON receipts(person, rev);
CREATE INDEX IF NOT EXISTS receipts_due ON receipts(due) WHERE due IS NOT NULL;
-- Every file a receipt ever had, `current`=0 once it was taken off.
CREATE TABLE IF NOT EXISTS receipt_files(receipt TEXT NOT NULL REFERENCES receipts(id) ON DELETE CASCADE, file TEXT NOT NULL REFERENCES files(id), current INTEGER NOT NULL, PRIMARY KEY(receipt, file)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS receipt_files_file ON receipt_files(file);
-- Receipts that now belong to somebody else: whoever had them has to forget them.
CREATE TABLE IF NOT EXISTS moved(receipt TEXT NOT NULL REFERENCES receipts(id) ON DELETE CASCADE, person TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE, rev INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(receipt, person)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS trips(id TEXT PRIMARY KEY, person TEXT NOT NULL REFERENCES persons(id), rev INTEGER NOT NULL, status TEXT NOT NULL, deleted INTEGER, closed INTEGER, v TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS trips_rev ON trips(rev);
CREATE INDEX IF NOT EXISTS trips_person ON trips(person, rev);
CREATE TABLE IF NOT EXISTS files(id TEXT PRIMARY KEY, size INTEGER NOT NULL, added INTEGER NOT NULL);
-- Who has sent a file. Nobody else learns that it is there.
CREATE TABLE IF NOT EXISTS uploads(person TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE, file TEXT NOT NULL REFERENCES files(id) ON DELETE CASCADE, at INTEGER NOT NULL, PRIMARY KEY(person, file)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS uploads_file ON uploads(file);
-- Uploads that are not complete; `have` has one byte per piece.
CREATE TABLE IF NOT EXISTS incoming(person TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE, file TEXT NOT NULL, size INTEGER NOT NULL, have BLOB NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(person, file)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS log(n INTEGER PRIMARY KEY AUTOINCREMENT, target TEXT NOT NULL, at INTEGER NOT NULL, person TEXT, who TEXT NOT NULL, what TEXT NOT NULL, old TEXT NOT NULL, new TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS log_target ON log(target, n);
-- Files at the backup target; `gone`: since when they are no longer here.
CREATE TABLE IF NOT EXISTS saved(file TEXT PRIMARY KEY, gone INTEGER) WITHOUT ROWID;
-- The actions that were dealt with, and what became of them.
CREATE TABLE IF NOT EXISTS done(op TEXT PRIMARY KEY, at INTEGER NOT NULL, outcome TEXT NOT NULL) WITHOUT ROWID;
";

pub struct Store {
    db: Mutex<Connection>,
    dir: PathBuf,
    /// One piece of a file at a time, and none while files are cleared away.
    files: Mutex<()>,
    guesses: Mutex<people::Guesses>,
    /// Seconds the clock is ahead, for tests.
    ahead: AtomicI64,
}

/// Who is asking, let in and not blocked.
#[derive(Debug, Clone)]
pub struct Who {
    pub device: String,
    pub kind: DeviceKind,
    pub person: Person,
}

impl Who {
    /// Whether the receipts of others are there for this device: for admins, and on a computer only.
    pub fn sees_all(&self) -> bool {
        self.person.admin && self.kind == DeviceKind::Computer
    }

    pub fn sees(&self, owner: &str) -> bool {
        self.sees_all() || self.person.id == owner
    }

    fn by(&self) -> By<'_> {
        By { person: Some(&self.person.id), name: &self.person.name }
    }
}

/// Whose doing something is, for the history.
#[derive(Debug, Clone, Copy)]
pub struct By<'a> {
    pub person: Option<&'a str>,
    pub name: &'a str,
}

/// The administration page and the command line.
pub const OPERATOR: By = By { person: None, name: "Verwaltung" };
pub const AI: By = By { person: None, name: "KI" };

/// Numbers that say whether something is new.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Marks {
    pub rev: u64,
    pub people: u64,
}

fn word<T: Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

fn unword<T: DeserializeOwned>(s: String) -> rusqlite::Result<T> {
    serde_json::from_value(serde_json::Value::String(s)).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

const PERSON: &str = "p.id, p.name, p.access, p.admin, p.cost_center, p.created, p.rev";

fn person_row(r: &rusqlite::Row) -> rusqlite::Result<Person> {
    Ok(Person { id: r.get(0)?, name: r.get(1)?, access: unword(r.get(2)?)?, admin: r.get(3)?, cost_center: r.get(4)?, created: r.get(5)?, rev: r.get::<_, i64>(6)? as u64 })
}

fn meta<T: DeserializeOwned>(c: &Connection, k: &str) -> Result<Option<T>> {
    let v: Option<String> = c.query_row("SELECT v FROM meta WHERE k=?1", [k], |r| r.get(0)).optional()?;
    Ok(v.map(|v| serde_json::from_str(&v)).transpose()?)
}

fn set_meta(c: &Connection, k: &str, v: &impl Serialize) -> Result<()> {
    c.execute("INSERT INTO meta VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", params![k, serde_json::to_string(v)?])?;
    Ok(())
}

/// The next number. Every change gets one of its own, so that an answer can be cut anywhere between two.
fn next(tx: &Transaction) -> Result<u64> {
    Ok(tx.query_row("UPDATE state SET rev=rev+1 RETURNING rev", [], |r| r.get::<_, i64>(0))? as u64)
}

fn touch(tx: &Transaction, part: &str) -> Result<u64> {
    let n = next(tx)?;
    tx.execute(&format!("UPDATE state SET {part}=?1"), [n as i64])?;
    Ok(n)
}

fn mark(c: &Connection, part: &str) -> Result<u64> {
    Ok(c.query_row(&format!("SELECT {part} FROM state"), [], |r| r.get::<_, i64>(0))? as u64)
}

fn person(c: &Connection, id: &str) -> Result<Option<Person>> {
    Ok(c.query_row(&format!("SELECT {PERSON} FROM persons p WHERE id=?1"), [id], person_row).optional()?)
}

fn note(tx: &Transaction, target: &str, at: i64, by: By, lines: &[LogLine]) -> Result<()> {
    for l in lines {
        tx.execute("INSERT INTO log(target,at,person,who,what,old,new) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![target, at, by.person, by.name, l.what, l.old, l.new])?;
    }
    Ok(())
}

fn line(what: &str, old: impl Into<String>, new: impl Into<String>) -> LogLine {
    LogLine { what: what.into(), old: old.into(), new: new.into() }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn lists(c: &Connection) -> Result<Lists> {
    Ok(meta(c, "lists")?.unwrap_or_default())
}

fn policy(c: &Connection) -> Result<Policy> {
    Ok(meta(c, "policy")?.unwrap_or_default())
}

/// The device and its person, whatever their standing.
fn known(c: &Connection, device: &str) -> Result<Option<Who>> {
    let who = c.query_row(&format!("SELECT {PERSON}, d.kind FROM devices d JOIN persons p ON p.id=d.person WHERE d.id=?1"), [device], |r| {
        Ok(Who { device: device.into(), kind: unword(r.get(7)?)?, person: person_row(r)? })
    });
    Ok(who.optional()?)
}

fn who(c: &Connection, device: &str) -> Result<Who> {
    match known(c, device)? {
        None => Err(Refused(ErrorCode::NotPaired, String::new())),
        Some(w) if w.person.access != Access::Active => Err(Refused(ErrorCode::NotLetIn, String::new())),
        Some(w) => Ok(w),
    }
}

fn admin(c: &Connection, device: &str) -> Result<Who> {
    who(c, device).and_then(|w| if w.person.admin { Ok(w) } else { not_allowed() })
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        for d in ["files", "incoming"] {
            std::fs::create_dir_all(dir.join(d))?;
        }
        let db = Connection::open(dir.join("groschen.db"))?;
        // the command line and a second process may use it at the same time
        db.busy_timeout(Duration::from_secs(10))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;")?;
        let s = Self { db: Mutex::new(db), dir: dir.into(), files: Mutex::new(()), guesses: Mutex::default(), ahead: AtomicI64::new(0) };
        s.write(|tx| {
            tx.execute_batch(SCHEMA)?;
            if tx.execute("INSERT OR IGNORE INTO state VALUES(1,1,1,1,1,1,?1)", [new_id()])? > 0 {
                set_meta(tx, "lists", &Lists::preset())?;
                set_meta(tx, CATEGORIES, &PRESET_CATEGORIES)?;
            }
            new_categories(tx)?;
            new_rates(tx, groschen_model::rates::preset())
        })?;
        Ok(s)
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// All of it or nothing.
    fn write<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut db = self.db();
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// Everything from one and the same moment.
    fn read<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut db = self.db();
        let tx = db.transaction()?;
        f(&tx)
    }

    pub fn now(&self) -> i64 {
        chrono::Utc::now().timestamp() + self.ahead.load(Ordering::Relaxed)
    }

    /// Lets time pass, for tests.
    #[doc(hidden)]
    pub fn advance(&self, secs: i64) {
        self.ahead.fetch_add(secs, Ordering::Relaxed);
    }

    pub fn meta<T: DeserializeOwned>(&self, k: &str) -> Result<Option<T>> {
        meta(&self.db(), k)
    }

    pub fn set_meta(&self, k: &str, v: &impl Serialize) -> Result<()> {
        set_meta(&self.db(), k, v)
    }

    pub fn who(&self, device: &str) -> Result<Who> {
        who(&self.db(), device)
    }

    pub fn marks(&self) -> Result<Marks> {
        let m = self.db().query_row("SELECT rev, people FROM state", [], |r| Ok(Marks { rev: r.get::<_, i64>(0)? as u64, people: r.get::<_, i64>(1)? as u64 }))?;
        Ok(m)
    }

    pub fn lists(&self) -> Result<Lists> {
        lists(&self.db())
    }

    pub fn rates(&self) -> Result<Vec<Rate>> {
        Ok(meta(&self.db(), "rates")?.unwrap_or_default())
    }

    pub fn company(&self) -> Result<String> {
        Ok(meta(&self.db(), "company")?.unwrap_or_default())
    }

    pub fn set_company(&self, name: &str) -> Result<()> {
        let name = people::clean(name, 100);
        self.write(|tx| {
            let old: String = meta(tx, "company")?.unwrap_or_default();
            if old != name {
                set_meta(tx, "company", &name)?;
                touch(tx, "company")?;
                note(tx, "company", self.now(), OPERATOR, &[line("Firma", old, name)])?;
            }
            Ok(())
        })
    }
}

const CATEGORIES: &str = "categories_preset";
/// To be raised when [`Lists::preset`] gets more categories.
const PRESET_CATEGORIES: u32 = 2;

/// Takes over the categories that came with a newer version of the server, once. What was changed stays.
fn new_categories(tx: &Transaction) -> Result<()> {
    if meta::<u32>(tx, CATEGORIES)?.is_some_and(|n| n >= PRESET_CATEGORIES) {
        return Ok(());
    }
    let mut l = lists(tx)?;
    if l.add_categories(&Lists::preset().categories) {
        set_meta(tx, "lists", &l)?;
        touch(tx, "lists")?;
    }
    set_meta(tx, CATEGORIES, &PRESET_CATEGORIES)
}

/// Takes over the rates that came with a newer version of the server. What the operator has changed stays.
fn new_rates(tx: &Transaction, preset: Vec<Rate>) -> Result<()> {
    let known: Option<chrono::NaiveDate> = meta(tx, "rates_preset")?;
    let newest = preset.iter().map(|r| r.from).max();
    if newest <= known {
        return Ok(());
    }
    let mut rates: Vec<Rate> = meta(tx, "rates")?.unwrap_or_default();
    for new in preset.into_iter().filter(|r| known.is_none_or(|k| r.from > k)) {
        if rates.iter().any(|r| r.place == new.place && r.from >= new.from) {
            continue;
        }
        for old in rates.iter_mut().filter(|r| r.place == new.place && r.until.is_none_or(|u| u >= new.from)) {
            old.until = new.from.pred_opt();
        }
        rates.push(new);
    }
    set_meta(tx, "rates", &rates)?;
    set_meta(tx, "rates_preset", &newest)?;
    touch(tx, "rates")?;
    Ok(())
}

fn digest(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_be_bytes());
        h.update(p);
    }
    hex(&h.finalize()[..16])
}

/// The date in Germany: a receipt from half past midnight is not from tomorrow. The container has no time zones.
pub fn local_date(at: i64) -> chrono::NaiveDate {
    use chrono::{DateTime, Datelike, NaiveDate};
    let utc = DateTime::from_timestamp(at, 0).unwrap_or_default().naive_utc();
    // summer time: from the last Sunday of March to that of October, 1:00 UTC
    let last_sunday = |month| {
        let d = NaiveDate::from_ymd_opt(utc.year(), month, 31).expect("has 31 days");
        (d - chrono::Days::new(d.weekday().num_days_from_sunday() as u64)).and_hms_opt(1, 0, 0).expect("a time")
    };
    let summer = utc >= last_sunday(3) && utc < last_sunday(10);
    (utc + chrono::TimeDelta::hours(if summer { 2 } else { 1 })).date()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_year_ends_the_old_rates_but_not_what_was_entered() {
        let day = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let rate = |place: &str, from, until, full| Rate { place: place.into(), name: place.into(), from, until, full, part: 0, night: 0 };
        let mut c = Connection::open_in_memory().unwrap();
        let tx = c.transaction().unwrap();
        tx.execute_batch(SCHEMA).unwrap();
        tx.execute("INSERT INTO state VALUES(1,1,1,1,1,1,'x')", []).unwrap();
        new_rates(&tx, vec![rate("FR", day(2027, 1, 1), None, 1), rate("IT", day(2027, 1, 1), None, 1)]).unwrap();
        let mut own: Vec<Rate> = meta(&tx, "rates").unwrap().unwrap();
        own[1].full = 7;
        own.push(rate("IT", day(2028, 1, 1), None, 8));
        set_meta(&tx, "rates", &own).unwrap();
        let next = || vec![rate("FR", day(2027, 1, 1), Some(day(2027, 12, 31)), 1), rate("FR", day(2028, 1, 1), None, 2), rate("IT", day(2028, 1, 1), None, 2)];
        new_rates(&tx, next()).unwrap();
        let after: Vec<Rate> = meta(&tx, "rates").unwrap().unwrap();
        assert_eq!(after, [rate("FR", day(2027, 1, 1), Some(day(2027, 12, 31)), 1), own[1].clone(), own[2].clone(), rate("FR", day(2028, 1, 1), None, 2)]);
        let rev = mark(&tx, "rev").unwrap();
        new_rates(&tx, next()).unwrap();
        assert_eq!(mark(&tx, "rev").unwrap(), rev, "nothing new, nothing to tell");
    }
}
