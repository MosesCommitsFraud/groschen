//! Receipts and trips: what a device may see of them, and what its person does to them.

use super::files::{held, sizes};
use super::keep::{closed_in, must_stay};
use super::{By, Result, Refused, Store, Who, digest, lists, mark, meta, next, not_allowed, note, person, policy, queue, who, word};
use groschen_link::proto::{Changes, ErrorCode, LogEntry, MAX_CHANGES, MAX_OPS, Me};
use groschen_model::{payout, rules};
use groschen_model::{Access, Action, Actor, Change, FileRef, Lists, LogLine, NewReceipt, Op, Outcome, Rate, Receipt, Refusal, Status, Trip};
use groschen_reading::talk::Material;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// An answer is cut after about this much, so that neither side needs much memory for it.
const MAX_BYTES: usize = 4 * 1024 * 1024;

/// Changes with everything that decides what a device gets to see.
fn epoch(c: &Connection, w: &Who, all: bool) -> Result<String> {
    let generation: String = c.query_row("SELECT generation FROM state", [], |r| r.get(0))?;
    Ok(digest(&[&generation, &w.person.id, if w.person.admin { "admin" } else { "" }, if all { "all" } else { "" }]))
}

/// The number of the newest change this device may know about.
fn latest(c: &Connection, w: &Who) -> Result<u64> {
    if w.sees_all() {
        return mark(c, "rev");
    }
    let own = c.query_row(
        "SELECT max(coalesce((SELECT max(rev) FROM receipts WHERE person=?1),0), coalesce((SELECT max(rev) FROM trips WHERE person=?1),0), coalesce((SELECT max(rev) FROM moved WHERE person=?1),0), lists, rates, company) FROM state",
        [&w.person.id],
        |r| r.get::<_, i64>(0),
    )? as u64;
    Ok(own.max(if w.person.admin { mark(c, "people")? } else { w.person.rev }))
}

pub(super) fn receipt(c: &Connection, id: &str) -> Result<Option<Receipt>> {
    let v: Option<String> = c.query_row("SELECT v FROM receipts WHERE id=?1", [id], |r| r.get(0)).optional()?;
    Ok(v.map(|v| serde_json::from_str(&v)).transpose()?)
}

pub(super) fn trip(c: &Connection, id: &str) -> Result<Option<Trip>> {
    let v: Option<String> = c.query_row("SELECT v FROM trips WHERE id=?1", [id], |r| r.get(0)).optional()?;
    Ok(v.map(|v| serde_json::from_str(&v)).transpose()?)
}

/// Stores a receipt as it is now. `old` is how it was before.
pub(super) fn save(tx: &Transaction, r: &mut Receipt, old: Option<&Receipt>, now: i64) -> Result<()> {
    r.rev = next(tx)?;
    let closed = r.status.is_booked().then(|| closed_in(r.fields.date, now));
    tx.execute(
        "INSERT INTO receipts(id,person,rev,status,deleted,closed,due,v) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(id) DO UPDATE SET person=?2, rev=?3, status=?4, deleted=?5, closed=CASE WHEN ?6 IS NULL THEN closed ELSE max(coalesce(closed,0),?6) END, due=?7, v=?8",
        params![r.id, r.person, r.rev as i64, word(&r.status), r.deleted, closed, queue::due(tx, r, old, now)?, serde_json::to_string(r)?],
    )?;
    if old.is_none_or(|o| o.files != r.files) {
        tx.execute("UPDATE receipt_files SET current=0 WHERE receipt=?1", [&r.id])?;
        for (f, _) in r.files.iter().flat_map(FileRef::parts) {
            tx.execute("INSERT INTO receipt_files VALUES(?1,?2,1) ON CONFLICT DO UPDATE SET current=1", [&r.id, f])?;
        }
    }
    if let Some(o) = old.filter(|o| o.person != r.person) {
        tx.execute("INSERT INTO moved VALUES(?1,?2,?3,?4) ON CONFLICT DO UPDATE SET rev=?3, at=?4", params![r.id, o.person, r.rev as i64, now])?;
        tx.execute("DELETE FROM moved WHERE receipt=?1 AND person=?2", [&r.id, &r.person])?;
    }
    Ok(())
}

fn save_trip(tx: &Transaction, t: &mut Trip, now: i64) -> Result<()> {
    t.rev = next(tx)?;
    let closed = t.status.is_booked().then(|| closed_in(Some(t.end.date()), now));
    tx.execute(
        "INSERT INTO trips VALUES(?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(id) DO UPDATE SET person=?2, rev=?3, status=?4, deleted=?5, closed=CASE WHEN ?6 IS NULL THEN closed ELSE max(coalesce(closed,0),?6) END, v=?7",
        params![t.id, t.person, t.rev as i64, word(&t.status), t.deleted, closed, serde_json::to_string(t)?],
    )?;
    Ok(())
}

/// Ids in the history are of no use to a reader.
pub(super) fn named(c: &Connection, mut lines: Vec<LogLine>) -> Result<Vec<LogLine>> {
    for l in &mut lines {
        for v in [&mut l.old, &mut l.new] {
            let name = match l.what.as_str() {
                "Person" => person(c, v)?.map(|p| p.name),
                "Reise" if groschen_model::id::is_id(v) => trip(c, v)?.map(|t| t.title),
                _ => None,
            };
            if let Some(n) = name {
                *v = n;
            }
        }
    }
    Ok(lines)
}

fn refused<T>(text: &str) -> std::result::Result<T, Refusal> {
    Err(Refusal(text.into()))
}

/// Pays somebody, or takes it back: everything in the payout in one step.
fn pay(tx: &Transaction, w: &Who, action: &Action, now: i64) -> Result<std::result::Result<(), Refusal>> {
    const GONE: &str = "Diese Auszahlung gibt es nicht.";
    let owner: Option<String> = match action {
        Action::Pay(p) => Some(p.person.clone()),
        _ => tx
            .query_row(
                "SELECT person FROM receipts WHERE json_extract(v,'$.paid.payout')=?1 UNION ALL SELECT person FROM trips WHERE json_extract(v,'$.paid.payout')=?1",
                [action.target()],
                |r| r.get(0),
            )
            .optional()?,
    };
    // on a phone an admin is a person like any other
    let Some(owner) = owner.filter(|o| w.sees(o)) else { return Ok(refused(GONE)) };
    fn all<T: serde::de::DeserializeOwned>(c: &Connection, table: &str, person: &str) -> Result<Vec<T>> {
        let mut q = c.prepare(&format!("SELECT v FROM {table} WHERE person=?1 AND deleted IS NULL"))?;
        let rows = q.query_map([person], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.iter().map(|v| serde_json::from_str(v)).collect::<serde_json::Result<_>>()?)
    }
    let (receipts, trips): (Vec<Receipt>, Vec<Trip>) = (all(tx, "receipts", &owner)?, all(tx, "trips", &owner)?);
    let rates: Vec<Rate> = meta(tx, "rates")?.unwrap_or_default();
    let actor = Actor { person: &w.person.id, admin: w.person.admin, policy: policy(tx)? };
    let (r, t) = (receipts.iter().collect::<Vec<_>>(), trips.iter().collect::<Vec<_>>());
    let changed = match payout::apply(action, &r, &t, &rates, actor, now) {
        Ok(c) => c,
        Err(r) => return Ok(Err(r)),
    };
    for (mut r, lines) in changed.receipts {
        let old = receipts.iter().find(|o| o.id == r.id);
        save(tx, &mut r, old, now)?;
        note(tx, &r.id, now, w.by(), &lines)?;
    }
    for (mut t, lines) in changed.trips {
        save_trip(tx, &mut t, now)?;
        note(tx, &t.id, now, w.by(), &lines)?;
    }
    Ok(Ok(()))
}

/// Leaves out categories that are not in the list: an older app made its own, and the receipt must not be lost with them.
fn known_categories<'a>(action: &'a Action, lists: &Lists) -> Cow<'a, Action> {
    let unknown = |c: &Change| matches!(c, Change::Category(id) if !id.is_empty() && lists.category(id).is_none());
    let mut out = Cow::Borrowed(action);
    if let Action::Add(NewReceipt { changes, .. }) | Action::Edit { changes, .. } = action
        && changes.iter().any(unknown)
    {
        match out.to_mut() {
            Action::Add(n) => {
                n.changes.retain(|c| !unknown(c));
                // it was all there is, and an empty receipt is refused
                if n.files.is_empty() && n.spoken.trim().is_empty() && n.changes.is_empty() {
                    n.changes.push(Change::Category(String::new()));
                }
            }
            Action::Edit { changes, .. } => changes.retain(|c| !unknown(c)),
            _ => {}
        }
    }
    out
}

/// What a single action does. The outer error is the server's own, the inner one is for the person.
pub(super) fn apply(tx: &Transaction, w: &Who, action: &Action, now: i64) -> Result<std::result::Result<(), Refusal>> {
    if action.is_payout() {
        return pay(tx, w, action, now);
    }
    let (id, center) = (action.target(), &w.person.cost_center);
    let actor = Actor { person: &w.person.id, admin: w.person.admin, policy: policy(tx)? };
    if action.is_trip() {
        // on a phone an admin is a person like any other
        let old = trip(tx, id)?;
        if old.as_ref().is_some_and(|t| !w.sees(&t.person)) {
            return Ok(refused("Diese Reise gibt es nicht."));
        }
        if matches!(action, Action::DeleteTrip { .. })
            && let Some(year) = must_stay(tx, "trips", id, now)?
        {
            return Ok(refused(&format!("Die Reise war schon geprüft und muss bis Ende {year} aufbewahrt werden.")));
        }
        let (mut t, lines) = match rules::apply_trip(action, old.as_ref(), actor, now, center) {
            Ok(x) => x,
            Err(r) => return Ok(Err(r)),
        };
        if old.as_ref() != Some(&t) {
            save_trip(tx, &mut t, now)?;
            note(tx, id, now, w.by(), &lines)?;
        }
        return Ok(Ok(()));
    }
    let old = receipt(tx, id)?;
    if old.as_ref().is_some_and(|r| !w.sees(&r.person)) {
        return Ok(refused("Diesen Beleg gibt es nicht."));
    }
    if matches!(action, Action::Delete { .. })
        && let Some(year) = must_stay(tx, "receipts", id, now)?
    {
        return Ok(refused(&format!("Der Beleg war schon geprüft und muss bis Ende {year} aufbewahrt werden.")));
    }
    // entered for somebody else: with what is preset for them
    let theirs = match rules::entered_for(action) {
        Some(p) if w.person.admin => person(tx, p)?.map(|p| p.cost_center),
        _ => None,
    };
    let lists = lists(tx)?;
    let (mut r, lines) = match rules::apply(&known_categories(action, &lists), old.as_ref(), actor, now, &lists, theirs.as_ref().unwrap_or(center)) {
        Ok(x) => x,
        Err(r) => return Ok(Err(r)),
    };
    if old.as_ref().is_none_or(|o| o.person != r.person) && person(tx, &r.person)?.is_none_or(|p| p.access == Access::Waiting) {
        return Ok(refused("Diese Person gibt es nicht."));
    }
    if old.as_ref() != Some(&r) {
        save(tx, &mut r, old.as_ref(), now)?;
        note(tx, id, now, w.by(), &named(tx, lines)?)?;
    }
    Ok(Ok(()))
}

impl Store {
    /// Does what a device asks for, each action exactly once however often it is sent. Stops at the first one whose
    /// files are not here.
    pub fn act(&self, device: &str, ops: &[Op]) -> Result<Vec<Outcome>> {
        if ops.len() > MAX_OPS {
            return Err(Refused(ErrorCode::Limit, format!("{MAX_OPS} Änderungen")));
        }
        let mut out = vec![];
        for op in ops {
            let o = self.write(|tx| {
                let w = who(tx, device)?;
                let before: Option<String> = tx.query_row("SELECT outcome FROM done WHERE op=?1", [&op.id], |r| r.get(0)).optional()?;
                if let Some(o) = before {
                    return Ok(serde_json::from_str(&o)?);
                }
                if !groschen_model::id::is_id(&op.id) {
                    return Ok(Outcome::Refused("Die Änderung ist beschädigt.".into()));
                }
                // whoever names a file has to have it: a name alone must not open what somebody else has sent
                let mut missing = BTreeSet::new();
                let mut wrong = false;
                for (f, size) in op.action.files().iter().flat_map(FileRef::parts) {
                    match sizes(tx, f)? {
                        Some(s) if held(tx, &w, f)? => wrong |= s != size,
                        _ => _ = missing.insert(f.to_string()),
                    }
                }
                if !missing.is_empty() {
                    return Ok(Outcome::Missing(missing.into_iter().collect()));
                }
                let now = self.now();
                let result = if wrong { refused("Die Datei ist beschädigt.") } else { apply(tx, &w, &op.action, now)? };
                let o = match result {
                    Ok(()) => Outcome::Done,
                    Err(r) => Outcome::Refused(r.0),
                };
                tx.execute("INSERT INTO done VALUES(?1,?2,?3)", params![op.id, now, serde_json::to_string(&o)?])?;
                Ok(o)
            })?;
            let stop = matches!(o, Outcome::Missing(_));
            out.push(o);
            if stop {
                break;
            }
        }
        Ok(out)
    }

    /// `ai`, `dictation`: whether they are set up.
    pub fn me(&self, device: &str, ai: bool, dictation: bool) -> Result<Me> {
        self.read(|c| me(c, super::known(c, device)?.as_ref(), ai, dictation))
    }

    pub fn latest(&self, device: &str) -> Result<(Who, u64)> {
        self.read(|c| {
            let w = who(c, device)?;
            let l = latest(c, &w)?;
            Ok((w, l))
        })
    }

    pub fn pull(&self, device: &str, after: u64, known_epoch: &str, all: bool, ai: bool, dictation: bool) -> Result<Changes> {
        self.read(|c| {
            let w = who(c, device)?;
            if all && !w.sees_all() {
                return not_allowed();
            }
            let epoch = epoch(c, &w, all)?;
            let reset = epoch != known_epoch;
            let after = if reset { 0 } else { after };
            let mut out = Changes { reset, epoch, me: me(c, Some(&w), ai, dictation)?, ..Default::default() };
            let mut q = c.prepare(
                "SELECT rev, 0, v, 0 FROM receipts WHERE rev>?1 AND (?3 OR person=?2)
                 UNION ALL SELECT rev, 1, v, 0 FROM trips WHERE rev>?1 AND (?3 OR person=?2)
                 UNION ALL SELECT rev, 2, receipt, at FROM moved WHERE rev>?1 AND person=?2 AND NOT ?3
                 ORDER BY 1",
            )?;
            let mut rows = q.query(params![after as i64, w.person.id, all])?;
            let (mut last, mut bytes) = (after, 0);
            while let Some(row) = rows.next()? {
                if out.receipts.len() + out.trips.len() >= MAX_CHANGES || bytes > MAX_BYTES {
                    out.more = true;
                    break;
                }
                let v: String = row.get(2)?;
                bytes += v.len();
                last = row.get::<_, i64>(0)? as u64;
                match row.get::<_, i64>(1)? {
                    0 => out.receipts.push(serde_json::from_str(&v)?),
                    1 => out.trips.push(serde_json::from_str(&v)?),
                    // belongs to somebody else now: only that it is gone
                    _ => out.receipts.push(Receipt { id: v, person: w.person.id.clone(), status: Status::Open, deleted: Some(row.get(3)?), rev: last, ..Default::default() }),
                }
            }
            out.upto = if out.more { last } else { latest(c, &w)?.max(after) };
            let new = |part: &str| -> Result<bool> { Ok((after + 1..=out.upto).contains(&mark(c, part)?)) };
            if new("lists")? {
                out.lists = Some(lists(c)?);
            }
            if new("rates")? {
                out.rates = Some(meta(c, "rates")?.unwrap_or_default());
            }
            out.people = if w.person.admin {
                let mut q = c.prepare(&format!("SELECT {} FROM persons p ORDER BY p.created, p.id", super::PERSON))?;
                q.query_map([], super::person_row)?.collect::<rusqlite::Result<_>>()?
            } else {
                vec![w.person]
            };
            Ok(out)
        })
    }

    /// What the AI gets to see for a question of this device: what its person may see, without the receipts of those who
    /// do not want the AI.
    pub fn material(&self, device: &str, all: bool) -> Result<Material> {
        let today = super::local_date(self.now());
        self.read(|c| {
            let w = who(c, device)?;
            if all && !w.sees_all() {
                return not_allowed();
            }
            if !super::account::uses_ai(c, &w.person.id)? {
                return Err(Refused(ErrorCode::Ai, "Du hast die KI für dich ausgeschaltet.".into()));
            }
            fn of<T: serde::de::DeserializeOwned>(c: &Connection, table: &str, person: &str, all: bool) -> Result<Vec<T>> {
                let mut q = c.prepare(&format!("SELECT v FROM {table} WHERE deleted IS NULL AND (?2 OR person=?1) AND person NOT IN (SELECT person FROM without_ai)"))?;
                let rows = q.query_map(params![person, all], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(rows.iter().map(|v| serde_json::from_str(v)).collect::<serde_json::Result<_>>()?)
            }
            let left_out: i64 = c.query_row("SELECT count(*) FROM receipts WHERE ?1 AND deleted IS NULL AND person IN (SELECT person FROM without_ai)", [all], |r| r.get(0))?;
            let people = if all {
                c.prepare(&format!("SELECT {} FROM persons p", super::PERSON))?.query_map([], super::person_row)?.collect::<rusqlite::Result<_>>()?
            } else {
                vec![w.person.clone()]
            };
            Ok(Material {
                receipts: of(c, "receipts", &w.person.id, all)?,
                trips: of(c, "trips", &w.person.id, all)?,
                people,
                lists: lists(c)?,
                rates: meta(c, "rates")?.unwrap_or_default(),
                me: w.person,
                all,
                today,
                left_out: left_out as usize,
            })
        })
    }

    /// The history of a receipt or trip, newest last.
    pub fn log_for(&self, device: &str, id: &str) -> Result<Vec<LogEntry>> {
        self.read(|c| {
            let w = who(c, device)?;
            let owner: Option<String> = c.query_row("SELECT person FROM receipts WHERE id=?1 UNION ALL SELECT person FROM trips WHERE id=?1", [id], |r| r.get(0)).optional()?;
            // the same answer for what is not there and what is somebody else's
            if !owner.is_some_and(|o| w.sees(&o)) {
                return not_allowed();
            }
            log_of(c, id)
        })
    }

    /// The history of anything: a receipt, a person, "lists", "rates", "company", "backup".
    pub fn log(&self, target: &str) -> Result<Vec<LogEntry>> {
        log_of(&self.db(), target)
    }

    pub fn note(&self, target: &str, by: By, what: &str, old: &str, new: &str) -> Result<()> {
        self.write(|tx| note(tx, target, self.now(), by, &[super::line(what, old, new)]))
    }

    pub fn receipt(&self, id: &str) -> Result<Option<Receipt>> {
        receipt(&self.db(), id)
    }
}

fn log_of(c: &Connection, target: &str) -> Result<Vec<LogEntry>> {
    let mut q = c.prepare("SELECT at, who, what, old, new FROM log WHERE target=?1 ORDER BY n")?;
    let rows = q.query_map([target], |r| Ok(LogEntry { at: r.get(0)?, who: r.get(1)?, line: LogLine { what: r.get(2)?, old: r.get(3)?, new: r.get(4)? } }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn me(c: &Connection, w: Option<&Who>, ai: bool, dictation: bool) -> Result<Me> {
    // a stranger learns nothing, not even whose server this is
    let Some(w) = w else { return Ok(Me::default()) };
    let active = w.person.access == Access::Active;
    // for them it is as if there was none
    let ai = ai && super::account::uses_ai(c, &w.person.id)?;
    Ok(Me { person: Some(w.person.clone()), company: meta(c, "company")?.unwrap_or_default(), ai: active && ai, dictation: active && dictation, policy: policy(c)?, version: env!("CARGO_PKG_VERSION").into() })
}
