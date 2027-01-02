//! People, their devices, and the codes with which they get in.

use super::{By, OPERATOR, Result, Refused, Store, Who, admin, invalid, known, line, lists, meta, not_allowed, note, person, person_row, set_meta, touch, unword, who, word};
use chrono::NaiveDate;
use groschen_link::proto::{Device, ErrorCode, NewDevice, PersonDevices};
use groschen_model::id::to_text;
use groschen_model::{Access, CostCenter, Item, Lists, Person, Rate, new_id};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::collections::{HashMap, HashSet};

/// How long a code for one more device of one's own is valid.
pub const CODE_MINUTES: i64 = 10;
/// How long an admin's invitation is valid: it goes out by e-mail and is read after the weekend.
const INVITE_DAYS: i64 = 7;
const MAX_DEVICES: i64 = 20;
const MAX_WAITING: i64 = 200;
/// Wrong codes within `WINDOW`, from one device and from everybody together. Devices cost nothing, hence the second.
const GUESSES: usize = 5;
const ALL_GUESSES: usize = 300;
const WINDOW: i64 = 600;

#[derive(Default)]
pub struct Guesses(Vec<(i64, String)>);

/// One line without control characters.
pub fn clean(text: &str, max: usize) -> String {
    let t: String = text.chars().filter(|c| !c.is_control()).take(max).collect();
    t.trim().into()
}

pub(super) fn new_code() -> String {
    let mut b = [0; 10];
    getrandom::fill(&mut b).expect("the system has no randomness");
    to_text(&b)
}

/// Codes are stored like passwords; they are long enough that no salt is needed.
pub(super) fn hash(code: &str) -> String {
    groschen_model::file_id(code.trim().to_ascii_uppercase().as_bytes())
}

fn devices(c: &Connection, person: &str, this: &str) -> Result<Vec<Device>> {
    let mut q = c.prepare("SELECT id, name, kind, added, seen FROM devices WHERE person=?1 ORDER BY added, id")?;
    let rows = q.query_map([person], |r| {
        let id: String = r.get(0)?;
        Ok(Device { this: id == this, id, name: r.get(1)?, kind: unword(r.get(2)?)?, added: r.get(3)?, seen: r.get(4)? })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn count(c: &Connection, sql: &str, p: &str) -> Result<i64> {
    Ok(c.query_row(sql, [p], |r| r.get(0))?)
}

fn put_device(tx: &Transaction, id: &str, person: &str, d: &NewDevice, now: i64) -> Result<()> {
    let name = Some(clean(&d.name, 100)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Gerät".into());
    if count(tx, "SELECT count(*) FROM devices WHERE person=?1", person)? >= MAX_DEVICES {
        return Err(Refused(ErrorCode::Limit, format!("{MAX_DEVICES} Geräte")));
    }
    tx.execute(
        "INSERT INTO devices VALUES(?1,?2,?3,?4,?5,?5) ON CONFLICT(id) DO UPDATE SET person=?2, name=?3, kind=?4, seen=?5",
        params![id, person, name, word(&d.kind), now],
    )?;
    Ok(())
}

/// Somebody who only waited and has no device left was never there.
fn drop_if_empty(tx: &Transaction, person: &str) -> Result<()> {
    tx.execute("DELETE FROM persons WHERE id=?1 AND access='waiting' AND NOT EXISTS(SELECT 1 FROM devices WHERE person=?1)", [person])?;
    Ok(())
}

pub(super) fn save(tx: &Transaction, p: &mut Person) -> Result<()> {
    p.rev = touch(tx, "people")?;
    tx.execute(
        "INSERT INTO persons VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO UPDATE SET name=?2, access=?3, admin=?4, cost_center=?5, rev=?7",
        params![p.id, p.name, word(&p.access), p.admin, p.cost_center, p.created, p.rev as i64],
    )?;
    Ok(())
}

fn there(c: &Connection, id: &str) -> Result<Person> {
    person(c, id)?.ok_or_else(|| Refused(ErrorCode::Invalid, "Diese Person gibt es nicht mehr.".into()))
}

fn access_word(a: Access) -> &'static str {
    match a {
        Access::Waiting => "wartet",
        Access::Active => "aktiv",
        Access::Blocked => "gesperrt",
    }
}

fn set(tx: &Transaction, at: i64, by: By, id: &str, name: Option<&str>, cost_center: Option<&str>, access: Option<Access>) -> Result<()> {
    let mut p = there(tx, id)?;
    let old = p.clone();
    if let Some(n) = name {
        p.name = clean(n, 100);
        if p.name.is_empty() {
            return invalid("Der Name fehlt.");
        }
    }
    if let Some(c) = cost_center {
        if !c.is_empty() && lists(tx)?.cost_center(c).is_none() {
            return invalid("Diese Kostenstelle gibt es nicht.");
        }
        p.cost_center = c.into();
    }
    if let Some(a) = access {
        if a == Access::Waiting && old.access != a {
            return invalid("Wer bestätigt ist, kann nur gesperrt werden.");
        }
        if a == Access::Blocked && by.person == Some(id) {
            return invalid("Du kannst dich nicht selbst sperren.");
        }
        if a == Access::Blocked {
            // an open invitation must not be good again once they are let in again
            tx.execute("DELETE FROM codes WHERE person=?1", [id])?;
        }
        p.access = a;
    }
    if (&p.name, p.access, &p.cost_center) == (&old.name, old.access, &old.cost_center) {
        return Ok(());
    }
    let l = lists(tx)?;
    let center = |c: &str| l.cost_center(c).unwrap_or_default();
    let mut lines = vec![];
    if p.name != old.name {
        lines.push(line("Name", &old.name, &p.name));
    }
    if p.cost_center != old.cost_center {
        lines.push(line("Kostenstelle", center(&old.cost_center), center(&p.cost_center)));
    }
    if p.access != old.access {
        lines.push(line("Zugang", access_word(old.access), access_word(p.access)));
    }
    save(tx, &mut p)?;
    note(tx, id, at, by, &lines)
}

fn reject(tx: &Transaction, at: i64, by: By, id: &str) -> Result<()> {
    let p = there(tx, id)?;
    if p.access != Access::Waiting {
        return invalid("Diese Person ist schon bestätigt.");
    }
    tx.execute("DELETE FROM persons WHERE id=?1", [id])?;
    touch(tx, "people")?;
    note(tx, id, at, by, &[line("Zugang", p.name, "abgelehnt")])
}

fn assign(tx: &Transaction, at: i64, by: By, waiting: &str, to: &str) -> Result<()> {
    let (from, p) = (there(tx, waiting)?, there(tx, to)?);
    if from.access != Access::Waiting || p.access != Access::Active {
        return invalid("Zuordnen geht nur von einer wartenden zu einer bestätigten Person.");
    }
    let names: Vec<_> = devices(tx, waiting, "")?.into_iter().map(|d| d.name).collect();
    if count(tx, "SELECT count(*) FROM devices WHERE person=?1", to)? + names.len() as i64 > MAX_DEVICES {
        return Err(Refused(ErrorCode::Limit, format!("{MAX_DEVICES} Geräte")));
    }
    tx.execute("UPDATE devices SET person=?2 WHERE person=?1", [waiting, to])?;
    tx.execute("DELETE FROM persons WHERE id=?1", [waiting])?;
    touch(tx, "people")?;
    note(tx, to, at, by, &names.iter().map(|n| line("Gerät", "", format!("{n} zugeordnet"))).collect::<Vec<_>>())
}

pub(super) fn remove(tx: &Transaction, at: i64, by: By, device: &str) -> Result<()> {
    let row: Option<(String, String)> = tx.query_row("SELECT person, name FROM devices WHERE id=?1", [device], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let Some((p, name)) = row else { return invalid("Dieses Gerät gibt es nicht mehr.") };
    tx.execute("DELETE FROM devices WHERE id=?1", [device])?;
    touch(tx, "people")?;
    note(tx, &p, at, by, &[line("Gerät", name, "entfernt")])?;
    drop_if_empty(tx, &p)
}

/// A code for one device of somebody who does not have to wait. It replaces the one before.
fn put_code(tx: &Transaction, person: &str, now: i64, secs: i64) -> Result<String> {
    let code = new_code();
    tx.execute("DELETE FROM codes WHERE person=?1 OR expires<?2", params![person, now])?;
    tx.execute("INSERT INTO codes VALUES(?1,?2,?3)", params![hash(&code), person, now + secs])?;
    Ok(code)
}

fn everybody(c: &Connection, this: &str, now: i64) -> Result<Vec<PersonDevices>> {
    let mut q = c.prepare(&format!("SELECT {} FROM persons p ORDER BY p.name COLLATE NOCASE, p.created", super::PERSON))?;
    let people = q.query_map([], person_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    people
        .into_iter()
        .map(|person| {
            let invited = c.query_row("SELECT max(expires) FROM codes WHERE person=?1 AND expires>=?2", params![person.id, now], |r| r.get(0))?;
            Ok(PersonDevices { devices: devices(c, &person.id, this)?, invited, person })
        })
        .collect()
}

pub(super) fn put_lists(tx: &Transaction, at: i64, by: By, mut new: Lists) -> Result<()> {
    const MAX: usize = 2_000;
    if new.categories.len() > MAX || new.cost_centers.len() > MAX || new.projects.len() > MAX {
        return invalid("Die Liste ist zu lang.");
    }
    let old = lists(tx)?;
    let used = |field: &str, id: &str| -> Result<bool> {
        let sql = format!("SELECT EXISTS(SELECT 1 FROM receipts WHERE json_extract(v,'$.fields.{field}')=?1)");
        Ok(tx.query_row(&sql, [id], |r| r.get(0))?)
    };
    for c in &mut new.cost_centers {
        (c.number, c.name) = (clean(&c.number, 50), clean(&c.name, 200));
    }
    for i in new.categories.iter_mut().chain(&mut new.projects) {
        i.name = clean(&i.name, 200);
    }
    for i in &mut new.categories {
        // an older app does not know about icons
        if i.icon.is_empty() {
            i.icon = old.categories.iter().find(|o| o.id == i.id).map(|o| o.icon.clone()).unwrap_or_default();
        }
        if i.icon.len() > 64 || !i.icon.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
            return invalid("Dieses Symbol gibt es nicht.");
        }
    }
    // what is written on a receipt keeps its name, even if an older app has lost it
    let (ids, centers): (HashSet<_>, HashSet<_>) = (new.categories.iter().map(|i| i.id.clone()).collect(), new.cost_centers.iter().map(|i| i.id.clone()).collect());
    for i in old.categories.iter().filter(|i| !ids.contains(&i.id)) {
        if used("category", &i.id)? {
            new.categories.push(Item { retired: true, ..i.clone() });
        }
    }
    for i in old.cost_centers.iter().filter(|i| !centers.contains(&i.id)) {
        if used("cost_center", &i.id)? || count(tx, "SELECT count(*) FROM persons WHERE cost_center=?1", &i.id)? > 0 {
            new.cost_centers.push(CostCenter { retired: true, ..i.clone() });
        }
    }
    let proper = |ids: Vec<(&str, bool)>| {
        let mut seen = HashSet::new();
        ids.iter().all(|(id, named)| *named && !id.is_empty() && id.len() <= 64 && seen.insert(*id))
    };
    let items = |l: &[Item]| proper(l.iter().map(|i| (i.id.as_str(), !i.name.is_empty())).collect());
    if !items(&new.categories) || !items(&new.projects) || !proper(new.cost_centers.iter().map(|i| (i.id.as_str(), !i.label().is_empty())).collect()) {
        return invalid("Ein Eintrag hat keinen Namen oder kommt doppelt vor.");
    }
    if new == old {
        return Ok(());
    }
    let mut lines = vec![];
    let mut compare = |what: &str, a: Vec<(String, String, bool)>, b: Vec<(String, String, bool)>| {
        let before: HashMap<_, _> = a.iter().map(|(id, n, r)| (id.clone(), (n.clone(), *r))).collect();
        let after: HashSet<_> = b.iter().map(|x| x.0.clone()).collect();
        for (id, name, retired) in &b {
            match before.get(id) {
                None => lines.push(line(what, "", name)),
                Some((n, _)) if n != name => lines.push(line(what, n, name)),
                Some((n, r)) if r != retired => lines.push(line(what, n, if *retired { "ausgeblendet" } else { "wieder da" })),
                _ => {}
            }
        }
        lines.extend(a.iter().filter(|x| !after.contains(&x.0)).map(|x| line(what, &x.1, "")));
    };
    let plain = |l: &[Item]| l.iter().map(|i| (i.id.clone(), i.name.clone(), i.retired)).collect::<Vec<_>>();
    let centers = |l: &[CostCenter]| l.iter().map(|i| (i.id.clone(), i.label(), i.retired)).collect::<Vec<_>>();
    compare("Kategorie", plain(&old.categories), plain(&new.categories));
    compare("Kostenstelle", centers(&old.cost_centers), centers(&new.cost_centers));
    compare("Kunde oder Projekt", plain(&old.projects), plain(&new.projects));
    set_meta(tx, "lists", &new)?;
    touch(tx, "lists")?;
    note(tx, "lists", at, by, &lines)
}

fn change_rates(tx: &Transaction, at: i64, by: By, change: impl FnOnce(&mut Vec<Rate>)) -> Result<()> {
    let old: Vec<Rate> = meta(tx, "rates")?.unwrap_or_default();
    let mut rates = old.clone();
    change(&mut rates);
    if rates.len() > 5_000 || rates.iter().any(|r| r.name.is_empty() || r.place.len() > 64 || r.until.is_some_and(|u| u < r.from) || [r.full, r.part, r.night].iter().any(|v| !(0..=1_000_000).contains(v))) {
        return invalid("Ein Satz hat keinen Namen, endet vor seinem Beginn oder ist zu hoch.");
    }
    if old == rates {
        return Ok(());
    }
    let show = |r: &Rate| format!("{} ab {}: {} / {} / {}", r.name, groschen_model::format::date(r.from), groschen_model::format::money(r.full, "EUR"), groschen_model::format::money(r.part, "EUR"), groschen_model::format::money(r.night, "EUR"));
    let gone = old.iter().filter(|r| !rates.contains(r)).map(|r| line("Spesensatz", show(r), ""));
    let new = rates.iter().filter(|r| !old.contains(r)).map(|r| line("Spesensatz", "", show(r)));
    let lines: Vec<_> = gone.chain(new).take(500).collect();
    set_meta(tx, "rates", &rates)?;
    touch(tx, "rates")?;
    note(tx, "rates", at, by, &lines)
}

/// Puts a rate in its place: the one before ends the day before, and it ends itself before the next one begins.
fn put_rate(all: &mut Vec<Rate>, mut new: Rate) {
    if let Some(r) = all.iter_mut().find(|r| (&r.place, r.from) == (&new.place, new.from)) {
        *r = new;
        return;
    }
    for r in all.iter_mut().filter(|r| r.place == new.place && r.from < new.from && r.until.is_none_or(|u| u >= new.from)) {
        r.until = new.from.pred_opt();
    }
    if let Some(next) = all.iter().filter(|r| r.place == new.place && r.from > new.from).map(|r| r.from).min()
        && new.until.is_none_or(|u| u >= next)
    {
        new.until = next.pred_opt();
    }
    all.push(new);
}

impl Store {
    /// The person of a device, whatever their standing; None for strangers.
    pub fn person_of(&self, device: &str) -> Result<Option<Person>> {
        Ok(known(&self.db(), device)?.map(|w| w.person))
    }

    /// Counts a try before looking at it: whoever has used theirs up learns nothing, not even from the right code.
    fn guess(&self, device: &str) -> Result<()> {
        let now = self.now();
        let mut g = self.guesses.lock().unwrap_or_else(|e| e.into_inner());
        g.0.retain(|(at, _)| now - at < WINDOW);
        if g.0.len() >= ALL_GUESSES || g.0.iter().filter(|(_, d)| d == device).count() >= GUESSES {
            return Err(Refused(ErrorCode::Limit, "zu viele Versuche, bitte 10 Minuten warten".into()));
        }
        g.0.push((now, device.into()));
        Ok(())
    }

    /// The code was right: its tries do not count.
    fn guessed(&self, device: &str) {
        self.guesses.lock().unwrap_or_else(|e| e.into_inner()).0.retain(|(_, d)| d != device);
    }

    /// The company's code. It stays the same until it is renewed and may be given to everybody who works there.
    pub fn company_code(&self) -> Result<String> {
        if let Some(c) = meta(&self.db(), "company_code")? {
            return Ok(c);
        }
        self.write(|tx| match meta(tx, "company_code")? {
            Some(c) => Ok(c),
            None => {
                let c = new_code();
                set_meta(tx, "company_code", &c)?;
                Ok(c)
            }
        })
    }

    /// The old one no longer lets anybody in. Who is in already stays.
    pub fn renew_company_code(&self) -> Result<String> {
        let c = new_code();
        self.write(|tx| {
            set_meta(tx, "company_code", &c)?;
            note(tx, "company", self.now(), OPERATOR, &[line("Firmencode", "", "erneuert")])
        })?;
        Ok(c)
    }

    /// A new person with their first device; waits for an admin. Sending it twice does no harm.
    pub fn join(&self, device: &str, code: &str, name: &str, d: &NewDevice) -> Result<()> {
        self.guess(device)?;
        let right = self.company_code()?;
        // the hashes differ at a place that says nothing about the code
        if hash(code) != hash(&right) {
            return Err(Refused(ErrorCode::BadCode, String::new()));
        }
        self.guessed(device);
        let (name, now) = (clean(name, 100), self.now());
        if name.is_empty() {
            return invalid("Der Name fehlt.");
        }
        self.write(|tx| {
            if let Some(w) = known(tx, device)? {
                if w.person.access == Access::Waiting && w.person.name != name {
                    save(tx, &mut Person { name, ..w.person })?;
                }
                return Ok(());
            }
            if tx.query_row("SELECT count(*) FROM persons WHERE access='waiting'", [], |r| r.get::<_, i64>(0))? >= MAX_WAITING {
                return Err(Refused(ErrorCode::Limit, "zu viele warten schon".into()));
            }
            let mut p = Person { id: new_id(), name, access: Access::Waiting, created: now, ..Default::default() };
            save(tx, &mut p)?;
            put_device(tx, device, &p.id, d, now)?;
            note(tx, &p.id, now, By { person: Some(&p.id), name: &p.name }, &[line("Zugang", "", access_word(p.access))])
        })
    }

    /// A code for one more device of the same person, and the seconds it is valid. It replaces the one before.
    pub fn new_code(&self, device: &str) -> Result<(String, i64)> {
        let code = self.write(|tx| put_code(tx, &who(tx, device)?.person.id, self.now(), CODE_MINUTES * 60))?;
        Ok((code, CODE_MINUTES * 60))
    }

    pub fn join_own(&self, device: &str, code: &str, d: &NewDevice) -> Result<()> {
        self.guess(device)?;
        let now = self.now();
        self.write(|tx| {
            let bad = || Refused(ErrorCode::BadCode, String::new());
            let owner: Option<String> = tx.query_row("DELETE FROM codes WHERE hash=?1 AND expires>=?2 RETURNING person", params![hash(code), now], |r| r.get(0)).optional()?;
            let (owner, how) = match owner {
                Some(o) => (o, ""),
                // stays valid: it is for the day on which everything else is lost
                None => (tx.query_row("SELECT person FROM recovery WHERE hash=?1", [hash(code)], |r| r.get(0)).optional()?.ok_or_else(bad)?, " mit dem Wiederherstellungsschlüssel"),
            };
            let p = person(tx, &owner)?.filter(|p| p.access == Access::Active).ok_or_else(bad)?;
            let before = known(tx, device)?;
            if let Some(w) = &before
                && w.person.id == p.id
            {
                return Ok(());
            }
            put_device(tx, device, &p.id, d, now)?;
            if let Some(w) = before {
                drop_if_empty(tx, &w.person.id)?;
            }
            touch(tx, "people")?;
            note(tx, &p.id, now, By { person: Some(&p.id), name: &p.name }, &[line("Gerät", "", clean(&d.name, 100) + how)])
        })?;
        self.guessed(device);
        Ok(())
    }

    pub fn devices(&self, device: &str) -> Result<Vec<Device>> {
        self.read(|c| devices(c, &who(c, device)?.person.id, device))
    }

    /// One of one's own. Whoever still waits can take back that they came, and no more.
    pub fn remove_own_device(&self, device: &str, other: &str) -> Result<()> {
        self.write(|tx| {
            if device == other
                && let Some(w) = known(tx, device)?
                && w.person.access == Access::Waiting
            {
                return remove(tx, self.now(), w.by(), device);
            }
            let w = who(tx, device)?;
            match known(tx, other)? {
                Some(o) if o.person.id == w.person.id => remove(tx, self.now(), w.by(), other),
                _ => not_allowed(),
            }
        })
    }

    /// The device was here. Not written down more than once a minute.
    pub fn seen(&self, device: &str) -> Result<()> {
        let (db, now) = (self.db(), self.now());
        let last: Option<i64> = db.query_row("SELECT seen FROM devices WHERE id=?1", [device], |r| r.get(0)).optional()?;
        if last.is_some_and(|l| l + 60 <= now) {
            db.execute("UPDATE devices SET seen=?2 WHERE id=?1", params![device, now])?;
        }
        Ok(())
    }

    // ---- an admin on their device

    /// Lets an admin do something to people, devices or lists.
    fn as_admin(&self, device: &str, f: impl FnOnce(&Transaction, i64, &Who) -> Result<()>) -> Result<()> {
        self.write(|tx| f(tx, self.now(), &admin(tx, device)?))
    }

    pub fn is_admin(&self, device: &str) -> Result<()> {
        admin(&self.db(), device).map(|_| ())
    }

    pub fn people_for(&self, device: &str) -> Result<Vec<PersonDevices>> {
        self.read(|c| {
            admin(c, device)?;
            everybody(c, device, self.now())
        })
    }

    /// A code for somebody new, or for a new device of somebody known, and the seconds it is valid. Whoever uses it is in
    /// without waiting: the admin has already said who it is.
    pub fn invite(&self, device: &str, known: Option<&str>, name: &str) -> Result<(String, i64)> {
        let (now, secs) = (self.now(), INVITE_DAYS * 24 * 3600);
        let code = self.write(|tx| {
            let w = admin(tx, device)?;
            let p = match known {
                Some(id) => there(tx, id)?,
                None => {
                    let mut p = Person { id: new_id(), name: clean(name, 100), access: Access::Active, created: now, ..Default::default() };
                    if p.name.is_empty() {
                        return invalid("Der Name fehlt.");
                    }
                    save(tx, &mut p)?;
                    p
                }
            };
            if p.access != Access::Active {
                return invalid("Einladen lässt sich nur, wer nicht gesperrt ist und nicht wartet.");
            }
            touch(tx, "people")?;
            note(tx, &p.id, now, w.by(), &[line("Einladung", "", "erstellt")])?;
            put_code(tx, &p.id, now, secs)
        })?;
        Ok((code, secs))
    }

    /// The code is worth nothing from now on. Whoever never came is forgotten.
    pub fn withdraw(&self, device: &str, id: &str) -> Result<()> {
        self.as_admin(device, |tx, at, w| {
            let p = there(tx, id)?;
            tx.execute("DELETE FROM codes WHERE person=?1", [id])?;
            let used: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM devices WHERE person=?1) OR EXISTS(SELECT 1 FROM receipts WHERE person=?1) OR EXISTS(SELECT 1 FROM trips WHERE person=?1)",
                [id],
                |r| r.get(0),
            )?;
            if !used && !p.admin {
                tx.execute("DELETE FROM persons WHERE id=?1", [id])?;
            }
            touch(tx, "people")?;
            note(tx, id, at, w.by(), &[line("Einladung", p.name, "zurückgezogen")])
        })
    }

    pub fn accept(&self, device: &str, id: &str) -> Result<()> {
        self.as_admin(device, |tx, at, w| set(tx, at, w.by(), id, None, None, Some(Access::Active)))
    }

    pub fn reject(&self, device: &str, id: &str) -> Result<()> {
        self.as_admin(device, |tx, at, w| reject(tx, at, w.by(), id))
    }

    pub fn assign(&self, device: &str, waiting: &str, to: &str) -> Result<()> {
        self.as_admin(device, |tx, at, w| assign(tx, at, w.by(), waiting, to))
    }

    pub fn set_person(&self, device: &str, id: &str, name: Option<&str>, cost_center: Option<&str>, access: Option<Access>) -> Result<()> {
        self.as_admin(device, |tx, at, w| set(tx, at, w.by(), id, name, cost_center, access))
    }

    pub fn remove_any_device(&self, device: &str, other: &str) -> Result<()> {
        self.as_admin(device, |tx, at, w| remove(tx, at, w.by(), other))
    }

    pub fn put_lists(&self, device: &str, l: Lists) -> Result<()> {
        self.as_admin(device, |tx, at, w| put_lists(tx, at, w.by(), l))
    }

    pub fn set_rate(&self, device: &str, new: Rate) -> Result<()> {
        let new = Rate { place: new.place.trim().to_uppercase(), name: clean(&new.name, 200), ..new };
        if !new.place.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return invalid("Das Kürzel darf nur Buchstaben, Ziffern und Striche enthalten.");
        }
        self.as_admin(device, |tx, at, w| change_rates(tx, at, w.by(), |all| put_rate(all, new)))
    }

    pub fn remove_rate(&self, device: &str, place: &str, from: NaiveDate) -> Result<()> {
        self.as_admin(device, |tx, at, w| change_rates(tx, at, w.by(), |all| all.retain(|r| (r.place.as_str(), r.from) != (place, from))))
    }

    // ---- the administration page and the command line

    pub fn everybody(&self) -> Result<Vec<PersonDevices>> {
        self.read(|c| everybody(c, "", self.now()))
    }

    pub fn operator_set(&self, id: &str, name: Option<&str>, cost_center: Option<&str>, access: Option<Access>) -> Result<()> {
        self.write(|tx| set(tx, self.now(), OPERATOR, id, name, cost_center, access))
    }

    pub fn operator_reject(&self, id: &str) -> Result<()> {
        self.write(|tx| reject(tx, self.now(), OPERATOR, id))
    }

    pub fn operator_assign(&self, waiting: &str, to: &str) -> Result<()> {
        self.write(|tx| assign(tx, self.now(), OPERATOR, waiting, to))
    }

    pub fn operator_remove_device(&self, device: &str) -> Result<()> {
        self.write(|tx| remove(tx, self.now(), OPERATOR, device))
    }

    /// Somebody who does not have to wait; the code is for their first device. For the command line.
    pub fn operator_add(&self, name: &str) -> Result<(Person, String)> {
        let now = self.now();
        let mut p = Person { id: new_id(), name: clean(name, 100), access: Access::Active, created: now, ..Default::default() };
        if p.name.is_empty() {
            return invalid("Der Name fehlt.");
        }
        let code = self.write(|tx| {
            save(tx, &mut p)?;
            note(tx, &p.id, now, OPERATOR, &[line("Zugang", "", access_word(p.access))])?;
            put_code(tx, &p.id, now, CODE_MINUTES * 60)
        })?;
        Ok((p, code))
    }

    /// The only way to become an admin. Whoever still waits is let in by it.
    pub fn set_admin(&self, id: &str, admin: bool) -> Result<()> {
        self.write(|tx| {
            let mut p = there(tx, id)?;
            if p.access == Access::Blocked && admin {
                return invalid("Diese Person ist gesperrt.");
            }
            let mut lines = vec![];
            if admin && p.access == Access::Waiting {
                lines.push(line("Zugang", access_word(p.access), access_word(Access::Active)));
                p.access = Access::Active;
            }
            if p.admin != admin {
                let word = |a| if a { "Admin" } else { "Mitarbeiter" };
                lines.push(line("Rechte", word(p.admin), word(admin)));
                p.admin = admin;
            }
            if lines.is_empty() {
                return Ok(());
            }
            save(tx, &mut p)?;
            note(tx, id, self.now(), OPERATOR, &lines)
        })
    }

    /// Number of people who wait.
    pub fn waiting(&self) -> Result<u64> {
        Ok(self.db().query_row("SELECT count(*) FROM persons WHERE access='waiting'", [], |r| r.get::<_, i64>(0))? as u64)
    }
}
