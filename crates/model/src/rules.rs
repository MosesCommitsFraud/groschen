//! Who may do what, and what it does. The server decides with these rules; a device uses them to show a change at once.

use crate::action::{Action, NewReceipt};
use crate::format;
use crate::id::{is_file_id, is_id};
use crate::people::Lists;
use crate::policy::Policy;
use crate::receipt::{Change, Field, FileRef, Hint, HintKind, Mark, Receipt, Source, Status, Tax};
use crate::trip::Trip;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Who does something.
#[derive(Debug, Clone, Copy)]
pub struct Actor<'a> {
    pub person: &'a str,
    pub admin: bool,
    /// What the admins allow everybody else.
    pub policy: Policy,
}

/// Why something does not work, for the person who tried.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal(pub String);

pub(crate) fn no<T>(text: &str) -> Result<T, Refusal> {
    Err(Refusal(text.into()))
}

/// One line of the history of a receipt or trip, in the words of the app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LogLine {
    /// "Betrag", "Status", "Datei", …
    pub what: String,
    pub old: String,
    pub new: String,
}

impl LogLine {
    pub(crate) fn new(what: &str, old: impl Into<String>, new: impl Into<String>) -> Self {
        Self { what: what.into(), old: old.into(), new: new.into() }
    }
}

const MAX_TEXT: usize = 2_000;
const MAX_SPOKEN: usize = 20_000;
const MAX_RECOGNISED: usize = 200_000;
pub const MAX_FILES: usize = 50;
const MAX_PAGES: usize = 200;
/// Of one original.
pub const MAX_FILE: u64 = 100 * 1024 * 1024;
/// 10 million euros: more is a mistake, and sums never overflow.
const MAX_AMOUNT: i64 = 1_000_000_000;

impl Actor<'_> {
    pub fn may_see(&self, owner: &str) -> bool {
        self.admin || self.person == owner
    }

    /// Whoever may not see it learns no more than that it is not there.
    fn must_see(&self, owner: &str) -> Result<(), Refusal> {
        if self.may_see(owner) { Ok(()) } else { no("Diesen Beleg gibt es nicht.") }
    }

    pub(crate) fn must_be_admin(&self) -> Result<(), Refusal> {
        if self.admin { Ok(()) } else { no("Das darf nur ein Admin.") }
    }
}

fn check_change(c: &Change) -> Result<(), Refusal> {
    let fits = |v: &Option<i64>| v.is_none_or(|v| v.abs() <= MAX_AMOUNT);
    match c {
        Change::What(s) | Change::Occasion(s) | Change::Guests(s) | Change::Merchant(s) | Change::Number(s) | Change::Project(s) if s.len() > MAX_TEXT => no("Der Text ist zu lang."),
        Change::Currency(s) if !(s.is_empty() || s.trim().len() == 3 && s.trim().bytes().all(|b| b.is_ascii_alphabetic())) => no("Diese Währung gibt es nicht."),
        Change::Category(s) | Change::CostCenter(s) | Change::Trip(s) if s.len() > 64 => no("Diesen Eintrag gibt es nicht."),
        Change::Person(s) if !is_id(s) => no("Diese Person gibt es nicht."),
        Change::Gross(v) | Change::Tip(v) | Change::Euro(v) if !fits(v) => no("Der Betrag ist zu groß."),
        Change::Taxes(t) if t.len() > 10 || t.iter().any(|t| t.rate > 10_000 || t.net.abs() > MAX_AMOUNT || t.tax.abs() > MAX_AMOUNT) => no("Die Steuer kann nicht stimmen."),
        _ => Ok(()),
    }
}

fn check_files(files: &[FileRef]) -> Result<(), Refusal> {
    for f in files {
        if f.parts().any(|(id, size)| !is_file_id(id) || size == 0 || size > MAX_FILE) || f.pages.len() > MAX_PAGES || f.kind.len() > 100 || f.name.len() > 500 || f.text.len() > MAX_RECOGNISED {
            return no("Die Datei ist zu groß oder beschädigt.");
        }
        if f.codes.len() > 20 || f.codes.iter().any(|c| c.len() > 5_000) {
            return no("Die Datei ist zu groß oder beschädigt.");
        }
    }
    Ok(())
}

/// How a value looks in the history.
pub fn show(c: &Change, lists: &Lists, currency: &str) -> String {
    let money = |v: &Option<i64>| v.map(|v| format::money(v, currency)).unwrap_or_default();
    match c {
        Change::What(s) | Change::Occasion(s) | Change::Guests(s) | Change::Merchant(s) | Change::Number(s) | Change::Currency(s) | Change::Project(s) | Change::Trip(s) | Change::Person(s) => s.clone(),
        Change::Date(d) => d.map(format::date).unwrap_or_default(),
        Change::Gross(v) | Change::Tip(v) => money(v),
        Change::Euro(v) => v.map(|v| format::money(v, "EUR")).unwrap_or_default(),
        Change::Taxes(t) => t.iter().map(|t| format!("{} {}", format::rate(t.rate), format::money(t.tax, currency))).collect::<Vec<_>>().join(", "),
        Change::Payment(p) => p.label().into(),
        Change::Category(s) => lists.category(s).unwrap_or(s).into(),
        Change::CostCenter(s) => lists.cost_center(s).unwrap_or_else(|| s.clone()),
    }
}

/// Sets one field with its mark and notes it, if it is different.
fn put(r: &mut Receipt, c: Change, mark: Mark, lists: &Lists, log: &mut Vec<LogLine>) {
    let field = c.field();
    let old = r.get(field);
    let old_text = show(&old, lists, r.currency());
    r.set(c);
    let new = r.get(field);
    if field != Field::Person {
        if new.is_empty() && mark.source != Source::Person && mark.doubt.is_empty() {
            r.marks.remove(&field);
        } else {
            // emptied by a person stays empty when it is read again
            r.marks.insert(field, mark);
        }
    }
    if old != new {
        log.push(LogLine::new(field.label(), old_text, show(&new, lists, r.currency())));
    }
}

/// For whom an admin enters a new receipt, when it is not for themselves.
pub fn entered_for(action: &Action) -> Option<&str> {
    let Action::Add(new) = action else { return None };
    new.changes.iter().rev().find_map(|c| if let Change::Person(p) = c { Some(p.as_str()) } else { None })
}

fn add(new: &NewReceipt, actor: Actor, preset_cost_center: &str, lists: &Lists, log: &mut Vec<LogLine>) -> Result<Receipt, Refusal> {
    if !is_id(&new.id) {
        return no("Der Beleg ist beschädigt.");
    }
    if new.files.is_empty() && new.spoken.trim().is_empty() && new.changes.is_empty() {
        return no("Der Beleg ist leer.");
    }
    if new.files.len() > MAX_FILES || new.spoken.len() > MAX_SPOKEN {
        return no("Der Beleg ist zu groß.");
    }
    check_files(&new.files)?;
    new.changes.iter().try_for_each(check_change)?;
    let mut r = Receipt { id: new.id.clone(), person: actor.person.into(), created: new.created, files: new.files.clone(), spoken: new.spoken.trim().into(), ..Default::default() };
    // filled in by hand without anything to read
    if r.files.is_empty() && r.spoken.is_empty() {
        r.status = Status::Open;
    }
    log.push(LogLine::new("Beleg", "", "angelegt"));
    if !preset_cost_center.is_empty() {
        put(&mut r, Change::CostCenter(preset_cost_center.into()), Mark { source: Source::Preset, doubt: String::new() }, lists, &mut vec![]);
    }
    edit(&mut r, &new.changes, actor, lists, log)?;
    Ok(r)
}

fn edit(r: &mut Receipt, changes: &[Change], actor: Actor, lists: &Lists, log: &mut Vec<LogLine>) -> Result<(), Refusal> {
    let by_person = || Mark { source: Source::Person, doubt: String::new() };
    let given: BTreeSet<Field> = changes.iter().map(Change::field).collect();
    for c in changes {
        check_change(c)?;
        if matches!(c, Change::Person(p) if *p != r.person) {
            actor.must_be_admin()?;
        }
        let foreign = r.currency().to_string();
        put(r, c.clone(), by_person(), lists, log);
        // what was worked out from the old value is no longer right
        if c.field() == Field::Currency && foreign != r.currency() && !given.contains(&Field::Euro) {
            put(r, Change::Euro(None), Mark::default(), lists, log);
        }
        if c.field() == Field::Gross && !given.contains(&Field::Euro) && r.is_foreign() {
            put(r, Change::Euro(None), Mark::default(), lists, log);
        }
        if c.field() == Field::Gross
            && !given.contains(&Field::Taxes)
            && r.fields.taxes.len() == 1
            && let Some(g) = r.fields.gross
        {
            let t = Tax::from_gross(r.fields.taxes[0].rate, g - r.fields.tip.unwrap_or(0));
            let mark = r.marks.get(&Field::Taxes).cloned().unwrap_or_default();
            put(r, Change::Taxes(vec![t]), Mark { doubt: String::new(), ..mark }, lists, log);
        }
    }
    // what was missing may be there now, or the other way round
    if r.reading.done.is_some() && [Field::Guests, Field::Occasion, Field::Category].iter().any(|f| given.contains(f)) {
        r.hints.retain(|h| h.kind != HintKind::Missing);
        r.hints.extend(missing(r));
    }
    Ok(())
}

/// What the tax office wants to know about a business meal and is not filled in.
pub fn missing(r: &Receipt) -> Option<Hint> {
    let f = &r.fields;
    let text = match (f.guests.is_empty(), f.occasion.is_empty()) {
        _ if f.category != crate::people::MEAL => return None,
        (true, true) => "Für eine Bewirtung fehlen Teilnehmer und Anlass.",
        (true, false) => "Für eine Bewirtung fehlen die Teilnehmer.",
        (false, true) => "Für eine Bewirtung fehlt der Anlass.",
        (false, false) => return None,
    };
    Some(Hint { kind: HintKind::Missing, text: text.into() })
}

fn status(s: Status) -> String {
    s.label().into()
}

/// A status with what the admin has written about it.
fn with_text(s: Status, question: &str, reason: &str) -> String {
    match s {
        Status::Question => format!("{}: {question}", status(s)),
        Status::Rejected => format!("{}: {reason}", status(s)),
        _ => status(s),
    }
}

/// What was paid stays in its payout until that is taken back as a whole, or its sum would no longer be right.
fn may_leave(from: Status, in_payout: bool, to: Status) -> Result<(), Refusal> {
    match from {
        Status::Refunded if in_payout && to != from => no("Die Auszahlung muss zuerst zurückgenommen werden."),
        Status::Refunded if to == Status::Rejected => no("Das ist schon erstattet."),
        _ => Ok(()),
    }
}

/// Lets somebody do something to a receipt. `old` is the receipt as it is, None while there is none with this id.
/// Returns how it is afterwards and what to note in its history.
pub fn apply(action: &Action, old: Option<&Receipt>, actor: Actor, at: i64, lists: &Lists, preset_cost_center: &str) -> Result<(Receipt, Vec<LogLine>), Refusal> {
    let mut log = vec![];
    if let Action::Add(new) = action {
        return match old {
            Some(_) => no("Diesen Beleg gibt es schon."),
            None => add(new, actor, preset_cost_center, lists, &mut log).map(|r| (r, log)),
        };
    }
    let mut r = old.cloned().ok_or(Refusal("Diesen Beleg gibt es nicht.".into()))?;
    actor.must_see(&r.person)?;
    if r.deleted.is_some() && !matches!(action, Action::Restore { .. } | Action::Delete { .. }) {
        return no("Der Beleg ist gelöscht.");
    }
    let changeable = |r: &Receipt| match r.status {
        Status::Refunded => no("Der Beleg ist erstattet und lässt sich nicht mehr ändern."),
        Status::Rejected => no("Der Beleg ist abgelehnt und lässt sich nicht mehr ändern."),
        Status::Checked if !actor.admin => no("Der Beleg ist geprüft und lässt sich nicht mehr ändern."),
        _ => Ok(()),
    };
    match action {
        Action::Edit { changes, .. } => {
            changeable(&r)?;
            edit(&mut r, changes, actor, lists, &mut log)?;
            // nobody has to wait for an AI then; if it does answer, it adds what is still empty
            if r.status == Status::Reading && r.is_filled_by_hand() {
                r.status = Status::Open;
            }
        }
        Action::Say { text, .. } => {
            changeable(&r)?;
            let text = text.trim();
            if text.is_empty() || r.spoken.len() + text.len() > MAX_SPOKEN {
                return no("Der Text ist leer oder zu lang.");
            }
            if !r.spoken.is_empty() {
                r.spoken.push('\n');
            }
            r.spoken.push_str(text);
            log.push(LogLine::new("Diktat", "", text));
            read_again(&mut r);
        }
        Action::AddFiles { files, .. } => {
            changeable(&r)?;
            check_files(files)?;
            // the same one twice says nothing new
            let more: Vec<_> = files.iter().filter(|f| !r.files.iter().any(|g| g.id == f.id)).cloned().collect();
            if r.files.len() + more.len() > MAX_FILES {
                return no("Der Beleg hat zu viele Dateien.");
            }
            log.extend(more.iter().map(|f| LogLine::new("Datei", "", &f.name)));
            if !more.is_empty() {
                r.files.extend(more);
                read_again(&mut r);
            }
        }
        Action::RemoveFile { file, .. } => {
            changeable(&r)?;
            if let Some(i) = r.files.iter().position(|f| f.id == *file) {
                log.push(LogLine::new("Datei", r.files.remove(i).name, ""));
            }
        }
        Action::Delete { .. } => {
            if r.status.is_booked() {
                return no("Geprüfte Belege müssen aufbewahrt werden.");
            }
            if r.deleted.is_none() {
                if !actor.policy.may_delete(actor.admin, &r) {
                    return no("Diesen Beleg darf nur ein Admin löschen.");
                }
                r.deleted = Some(at);
                log.push(LogLine::new("Beleg", "", "gelöscht"));
            }
        }
        Action::Restore { .. } => {
            if r.deleted.take().is_some() {
                log.push(LogLine::new("Beleg", "", "wiederhergestellt"));
            }
        }
        Action::Read { .. } => {
            changeable(&r)?;
            read_again(&mut r);
        }
        Action::SetStatus { status: to, text, .. } => {
            actor.must_be_admin()?;
            may_leave(r.status, r.paid.is_some(), *to)?;
            match to {
                Status::Reading => return no("Dieser Status wird automatisch gesetzt."),
                Status::Question if text.trim().is_empty() => return no("Die Rückfrage ist leer."),
                Status::Rejected if text.trim().is_empty() => return no("Der Grund fehlt."),
                Status::Checked | Status::Refunded if r.euro().is_none() => return no("Der Betrag in Euro fehlt."),
                Status::Refunded if !r.fields.payment.is_refunded() => return no("Die Firma hat selbst bezahlt, es gibt nichts zu erstatten."),
                _ => {}
            }
            if text.len() > MAX_TEXT {
                return no("Der Text ist zu lang.");
            }
            if *to == Status::Question {
                r.question = text.trim().into();
                r.answer.clear();
            }
            r.reason = if *to == Status::Rejected { text.trim().into() } else { String::new() };
            if r.status != *to || matches!(to, Status::Question | Status::Rejected) {
                log.push(LogLine::new("Status", status(r.status), with_text(*to, &r.question, &r.reason)));
            }
            r.status = *to;
        }
        Action::Answer { text, .. } => {
            if r.status != Status::Question {
                return no("Zu diesem Beleg gibt es keine Rückfrage.");
            }
            if text.trim().is_empty() || text.len() > MAX_TEXT {
                return no("Der Text ist leer oder zu lang.");
            }
            r.answer = text.trim().into();
            r.status = Status::Open;
            log.push(LogLine::new("Antwort", "", &r.answer));
        }
        Action::Add(_) | Action::PutTrip(_) | Action::DeleteTrip { .. } | Action::SetTripStatus { .. } | Action::AnswerTrip { .. } | Action::Pay(_) | Action::Unpay { .. } => return no("Das geht mit einem Beleg nicht."),
    }
    Ok((r, log))
}

fn read_again(r: &mut Receipt) {
    r.reading = Default::default();
    // what the admin has seen or asked stays that way while it is read
    if r.status == Status::Open {
        r.status = Status::Reading;
    }
}

/// What the AI, the XML or a code said about a receipt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub values: Vec<(Change, Mark)>,
    pub hints: Vec<Hint>,
    pub model: String,
}

/// Takes over what was read. What a person has entered stays.
pub fn take(old: &Receipt, found: &Found, at: i64, lists: &Lists) -> (Receipt, Vec<LogLine>) {
    let (mut r, mut log) = (old.clone(), vec![]);
    for (c, mark) in &found.values {
        let by_person = r.marks.get(&c.field()).is_some_and(|m| m.source == Source::Person);
        // who it belongs to is not for a model to say, and nonsense is dropped
        if !by_person && c.field() != Field::Person && check_change(c).is_ok() {
            put(&mut r, c.clone(), mark.clone(), lists, &mut log);
        }
    }
    r.hints = found.hints.clone();
    r.reading = crate::receipt::Reading { problem: String::new(), tries: old.reading.tries + 1, model: found.model.clone(), done: Some(at) };
    if r.status == Status::Reading {
        r.status = Status::Open;
    }
    (r, log)
}

/// The same for trips.
pub fn apply_trip(action: &Action, old: Option<&Trip>, actor: Actor, at: i64, preset_cost_center: &str) -> Result<(Trip, Vec<LogLine>), Refusal> {
    const GONE: &str = "Diese Reise gibt es nicht.";
    let mut log = vec![];
    if let Some(t) = old
        && !actor.may_see(&t.person)
    {
        return no(GONE);
    }
    let closed = |t: &Trip| t.status.is_settled() || t.status == Status::Checked && !actor.admin;
    if let Action::PutTrip(new) = action {
        if !is_id(&new.id) || new.end < new.start || (new.end - new.start).num_days() > 400 {
            return no("Das Ende der Reise liegt vor dem Beginn oder zu weit danach.");
        }
        if [&new.title, &new.place, &new.project].iter().any(|s| s.len() > MAX_TEXT) || new.days.len() > 400 || new.rate.len() > 64 || new.cost_center.len() > 64 {
            return no("Der Text ist zu lang.");
        }
        let mut t = new.clone();
        match old {
            Some(o) if closed(o) => return no("Die Reise ist geprüft und lässt sich nicht mehr ändern."),
            Some(o) => {
                (t.person, t.created, t.rev, t.status, t.question, t.answer, t.deleted) = (o.person.clone(), o.created, o.rev, o.status, o.question.clone(), o.answer.clone(), None);
                (t.reason, t.paid) = (o.reason.clone(), o.paid.clone());
                let shown = |t: &Trip| [t.title.clone(), t.place.clone(), format::time(t.start), format::time(t.end), t.project.clone()];
                for (what, (a, b)) in ["Reise", "Ort", "Beginn", "Ende", "Kunde oder Projekt"].into_iter().zip(shown(o).into_iter().zip(shown(&t))) {
                    if a != b {
                        log.push(LogLine::new(what, a, b));
                    }
                }
                if (&o.days, &o.rate, o.no_night) != (&t.days, &t.rate, t.no_night) {
                    log.push(LogLine::new("Verpflegung", "", "geändert"));
                }
            }
            None => {
                (t.person, t.rev, t.status, t.question, t.answer, t.deleted) = (actor.person.into(), 0, Status::Open, String::new(), String::new(), None);
                (t.reason, t.paid) = (String::new(), None);
                if t.cost_center.is_empty() {
                    t.cost_center = preset_cost_center.into();
                }
                log.push(LogLine::new("Reise", "", "angelegt"));
            }
        }
        return Ok((t, log));
    }
    let mut t = old.cloned().ok_or(Refusal(GONE.into()))?;
    match action {
        Action::DeleteTrip { .. } => {
            if t.status.is_booked() {
                return no("Geprüfte Reisen müssen aufbewahrt werden.");
            }
            if t.deleted.is_none() {
                if !actor.policy.may_delete_trip(actor.admin, &t) {
                    return no("Diese Reise darf nur ein Admin löschen.");
                }
                t.deleted = Some(at);
                log.push(LogLine::new("Reise", "", "gelöscht"));
            }
        }
        Action::SetTripStatus { status: to, text, .. } => {
            actor.must_be_admin()?;
            may_leave(t.status, t.paid.is_some(), *to)?;
            match to {
                Status::Reading => return no("Dieser Status wird automatisch gesetzt."),
                Status::Question if text.trim().is_empty() || text.len() > MAX_TEXT => return no("Die Rückfrage ist leer oder zu lang."),
                Status::Rejected if text.trim().is_empty() || text.len() > MAX_TEXT => return no("Der Grund fehlt oder ist zu lang."),
                Status::Question => (t.question, t.answer) = (text.trim().into(), String::new()),
                _ => {}
            }
            t.reason = if *to == Status::Rejected { text.trim().into() } else { String::new() };
            log.push(LogLine::new("Status", status(t.status), with_text(*to, &t.question, &t.reason)));
            t.status = *to;
        }
        Action::AnswerTrip { text, .. } => {
            if t.status != Status::Question || text.trim().is_empty() || text.len() > MAX_TEXT {
                return no("Zu dieser Reise gibt es keine Rückfrage.");
            }
            (t.answer, t.status) = (text.trim().into(), Status::Open);
            log.push(LogLine::new("Antwort", "", &t.answer));
        }
        _ => return no("Das geht mit einer Reise nicht."),
    }
    Ok((t, log))
}

impl Action {
    /// The receipt, trip or payout it is about.
    pub fn target(&self) -> &str {
        match self {
            Action::Add(n) => &n.id,
            Action::Edit { receipt, .. }
            | Action::Say { receipt, .. }
            | Action::AddFiles { receipt, .. }
            | Action::RemoveFile { receipt, .. }
            | Action::Delete { receipt }
            | Action::Restore { receipt }
            | Action::Read { receipt }
            | Action::SetStatus { receipt, .. }
            | Action::Answer { receipt, .. } => receipt,
            Action::PutTrip(t) => &t.id,
            Action::DeleteTrip { trip } | Action::SetTripStatus { trip, .. } | Action::AnswerTrip { trip, .. } => trip,
            Action::Pay(p) => &p.id,
            Action::Unpay { payout } => payout,
        }
    }

    pub fn is_trip(&self) -> bool {
        matches!(self, Action::PutTrip(_) | Action::DeleteTrip { .. } | Action::SetTripStatus { .. } | Action::AnswerTrip { .. })
    }

    /// About a whole payout: see [`crate::payout`].
    pub fn is_payout(&self) -> bool {
        matches!(self, Action::Pay(_) | Action::Unpay { .. })
    }

    /// The files it needs at the server.
    pub fn files(&self) -> &[FileRef] {
        match self {
            Action::Add(n) => &n.files,
            Action::AddFiles { files, .. } => files,
            _ => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::{file_id, new_id};
    use crate::receipt::{Payment, Reading};

    fn file() -> FileRef {
        FileRef { id: file_id(b"x"), name: "bon.jpg".into(), kind: "image/jpeg".into(), size: 1, ..Default::default() }
    }

    fn fresh() -> (Receipt, String) {
        let p = new_id();
        let n = NewReceipt { id: new_id(), files: vec![file()], ..Default::default() };
        let (r, _) = apply(&Action::Add(n), None, Actor { person: &p, admin: false, policy: Policy::ALONE }, 1, &Lists::preset(), "k1").unwrap();
        (r, p)
    }

    fn act(a: Action, r: &Receipt, person: &str, admin: bool) -> Result<(Receipt, Vec<LogLine>), Refusal> {
        apply(&a, Some(r), Actor { person, admin, policy: Policy::ALONE }, 2, &Lists::preset(), "")
    }

    #[test]
    fn others_cannot_touch_it() {
        let (r, _) = fresh();
        let (other, id) = (new_id(), r.id.clone());
        for a in [
            Action::Edit { receipt: id.clone(), changes: vec![] },
            Action::Say { receipt: id.clone(), text: "x".into() },
            Action::AddFiles { receipt: id.clone(), files: vec![] },
            Action::RemoveFile { receipt: id.clone(), file: file().id },
            Action::Delete { receipt: id.clone() },
            Action::Restore { receipt: id.clone() },
            Action::Read { receipt: id.clone() },
            Action::SetStatus { receipt: id.clone(), status: Status::Checked, text: String::new() },
            Action::Answer { receipt: id.clone(), text: "x".into() },
        ] {
            assert_eq!(act(a, &r, &other, false).unwrap_err().0, "Diesen Beleg gibt es nicht.");
        }
    }

    /// The AI does not answer, and the person does not wait for it.
    #[test]
    fn filled_in_by_hand_it_is_no_longer_being_read() {
        let (r, p) = fresh();
        let edit = |r: &Receipt, c: Vec<Change>| act(Action::Edit { receipt: r.id.clone(), changes: c }, r, &p, false).unwrap().0;
        let r = edit(&r, vec![Change::Gross(Some(420)), Change::What("Kaffee".into())]);
        assert_eq!((r.status, r.is_to_fill()), (Status::Reading, false), "the day is missing, and it is still being read");
        let r = edit(&r, vec![Change::Date(chrono::NaiveDate::from_ymd_opt(2027, 1, 14))]);
        assert_eq!((r.status, r.is_to_fill()), (Status::Open, false));
        // somebody takes the amount away again
        assert!(edit(&r, vec![Change::Gross(None)]).is_to_fill());
    }

    #[test]
    fn what_a_person_entered_survives_reading() {
        let (r, p) = fresh();
        assert_eq!((r.status, r.fields.cost_center.as_str(), r.marks[&Field::CostCenter].source), (Status::Reading, "k1", Source::Preset));
        let (r, log) = act(Action::Edit { receipt: r.id.clone(), changes: vec![Change::Merchant(" Bäcker ".into()), Change::Tip(None)] }, &r, &p, false).unwrap();
        assert_eq!(log, [LogLine::new("Händler", "", "Bäcker")]);
        let doubt = Mark { source: Source::Ai, doubt: "Schlecht lesbar".into() };
        let found = Found { values: vec![(Change::Merchant("Backer".into()), Mark::default()), (Change::Gross(Some(420)), doubt), (Change::Tip(Some(5)), Mark::default()), (Change::Person(new_id()), Mark::default()), (Change::Currency("EURO".into()), Mark::default())], hints: vec![], model: "m".into() };
        let (r, _) = take(&r, &found, 9, &Lists::preset());
        assert_eq!((r.fields.merchant.as_str(), r.fields.gross, r.fields.tip, r.person == p, r.fields.currency.as_str()), ("Bäcker", Some(420), None, true, ""));
        assert_eq!((r.status, r.reading.clone(), r.needs_attention()), (Status::Open, Reading { tries: 1, model: "m".into(), done: Some(9), problem: String::new() }, true));
    }

    #[test]
    fn closed_receipts_stay_as_they_are() {
        let (r, p) = fresh();
        let id = r.id.clone();
        let set = |r: &Receipt, status, admin| act(Action::SetStatus { receipt: r.id.clone(), status, text: String::new() }, r, &p, admin);
        assert_eq!(set(&r, Status::Checked, true).unwrap_err().0, "Der Betrag in Euro fehlt.");
        let edit = |c| Action::Edit { receipt: id.clone(), changes: vec![c] };
        let (r, _) = act(edit(Change::Gross(Some(1000))), &r, &p, false).unwrap();
        assert!(set(&r, Status::Checked, false).is_err() && set(&r, Status::Reading, true).is_err() && set(&r, Status::Question, true).is_err());
        let (c, log) = set(&r, Status::Checked, true).unwrap();
        assert_eq!(log[0].new, "Geprüft");
        assert!(act(edit(Change::Gross(Some(1))), &c, &p, false).is_err() && act(Action::Delete { receipt: id.clone() }, &c, &p, true).is_err());
        assert!(act(edit(Change::Gross(Some(1))), &c, &p, true).is_ok(), "an admin may still correct it");
        let (f, _) = set(&c, Status::Refunded, true).unwrap();
        assert!(act(edit(Change::Gross(Some(1))), &f, &p, true).is_err());
        let (card, _) = act(edit(Change::Payment(Payment::CompanyCard)), &c, &p, true).unwrap();
        assert!(set(&card, Status::Refunded, true).is_err());
    }

    #[test]
    fn a_question_goes_back_and_forth() {
        let (r, p) = fresh();
        let (r, _) = act(Action::SetStatus { receipt: r.id.clone(), status: Status::Question, text: "Wer war dabei?".into() }, &r, &new_id(), true).unwrap();
        let (r, _) = act(Action::Answer { receipt: r.id.clone(), text: "Nur ich".into() }, &r, &p, false).unwrap();
        assert_eq!((r.status, r.question.as_str(), r.answer.as_str()), (Status::Open, "Wer war dabei?", "Nur ich"));
        assert!(act(Action::Answer { receipt: r.id.clone(), text: "x".into() }, &r, &p, false).is_err());
    }

    #[test]
    fn amounts_stay_consistent() {
        let (r, p) = fresh();
        let edit = |r: &Receipt, c: Vec<Change>| act(Action::Edit { receipt: r.id.clone(), changes: c }, r, &p, false).unwrap().0;
        let r = edit(&r, vec![Change::Gross(Some(11900)), Change::Taxes(vec![Tax::from_gross(1900, 11900)])]);
        let r = edit(&r, vec![Change::Gross(Some(23800))]);
        assert_eq!(r.fields.taxes, [Tax { rate: 1900, net: 20000, tax: 3800 }]);
        let r = edit(&r, vec![Change::Currency("usd".into()), Change::Euro(Some(20000))]);
        assert_eq!((r.fields.currency.as_str(), r.euro()), ("USD", Some(20000)));
        assert_eq!(edit(&r, vec![Change::Gross(Some(1))]).euro(), None);
        assert_eq!(edit(&r, vec![Change::Currency("CHF".into())]).euro(), None);
        assert!(act(Action::Edit { receipt: r.id.clone(), changes: vec![Change::Person(new_id())] }, &r, &p, false).is_err());
        assert!(act(Action::Edit { receipt: r.id.clone(), changes: vec![Change::Gross(Some(i64::MIN + 1))] }, &r, &p, false).is_err());
    }

    #[test]
    fn nonsense_is_refused() {
        let a = Actor { person: "p", admin: true, policy: Policy::ALONE };
        let add = |n| apply(&Action::Add(n), None, a, 1, &Lists::default(), "");
        assert!(add(NewReceipt { id: new_id(), ..Default::default() }).is_err());
        assert!(add(NewReceipt { id: "../x".into(), files: vec![file()], ..Default::default() }).is_err());
        assert!(add(NewReceipt { id: new_id(), files: vec![FileRef { id: "../x".into(), ..file() }], ..Default::default() }).is_err());
        assert!(add(NewReceipt { id: new_id(), files: vec![FileRef { pages: vec![crate::Page { id: "..".into(), size: 1 }], ..file() }], ..Default::default() }).is_err());
        assert_eq!(add(NewReceipt { id: new_id(), changes: vec![Change::What("Parken".into())], ..Default::default() }).unwrap().0.status, Status::Open);
    }

    #[test]
    fn trips_keep_their_owner_and_status() {
        let (p, q) = (new_id(), new_id());
        let (me, other) = (Actor { person: &p, admin: false, policy: Policy::ALONE }, Actor { person: &q, admin: false, policy: Policy::ALONE });
        let t = Trip { id: new_id(), title: "Messe".into(), person: q.clone(), status: Status::Refunded, ..Default::default() };
        let (t, _) = apply_trip(&Action::PutTrip(t), None, me, 1, "k").unwrap();
        assert_eq!((&t.person, t.status, t.cost_center.as_str()), (&p, Status::Open, "k"));
        assert!(apply_trip(&Action::PutTrip(t.clone()), Some(&t), other, 1, "").is_err() && apply_trip(&Action::DeleteTrip { trip: t.id.clone() }, Some(&t), other, 1, "").is_err());
        let checked = apply_trip(&Action::SetTripStatus { trip: t.id.clone(), status: Status::Checked, text: String::new() }, Some(&t), Actor { person: &q, admin: true, policy: Policy::ALONE }, 1, "").unwrap().0;
        assert!(apply_trip(&Action::PutTrip(t.clone()), Some(&checked), me, 1, "").is_err());
    }
}
