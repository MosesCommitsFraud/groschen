//! What a person can do about their own account: a key for the worst case, leaving for good, and the AI.

use super::people::{clean, hash, new_code, put_lists, remove, save};
use super::{Result, Store, admin, invalid, lists, line, meta, not_allowed, note, policy, receipts, set_meta, touch, who};
use groschen_link::proto::{Account, Chosen, Job, Stored};
use groschen_model::{Action, Item, Policy};
use rusqlite::{Connection, OptionalExtension, params};

/// The model an admin has chosen, in place of the one from the settings.
pub const MODEL: &str = "ai_model";
const MODEL_ASK: &str = "ai_model_ask";
const MODEL_LISTEN: &str = "ai_model_listen";

pub(super) fn uses_ai(c: &Connection, person: &str) -> Result<bool> {
    Ok(!c.query_row("SELECT EXISTS(SELECT 1 FROM without_ai WHERE person=?1)", [person], |r| r.get::<_, bool>(0))?)
}

/// `person`: None = everybody.
fn stored(c: &Connection, person: Option<&str>) -> Result<Stored> {
    let receipts: i64 = c.query_row("SELECT count(*) FROM receipts WHERE deleted IS NULL AND (?1 IS NULL OR person=?1)", [person], |r| r.get(0))?;
    // a file on two receipts is there once
    let (files, bytes): (i64, i64) = c.query_row(
        "SELECT count(*), coalesce(sum(size),0) FROM files WHERE id IN (SELECT f.file FROM receipt_files f JOIN receipts r ON r.id=f.receipt WHERE f.current AND r.deleted IS NULL AND (?1 IS NULL OR r.person=?1))",
        [person],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(Stored { receipts: receipts as u64, files: files as u64, bytes: bytes as u64 })
}

impl Store {
    pub fn account(&self, device: &str) -> Result<Account> {
        self.read(|c| {
            let w = who(c, device)?;
            Ok(Account {
                recovery: c.query_row("SELECT made FROM recovery WHERE person=?1", [&w.person.id], |r| r.get(0)).optional()?,
                own: stored(c, Some(&w.person.id))?,
                all: if w.person.admin { Some(stored(c, None)?) } else { None },
            })
        })
    }

    /// Only its hash stays here, so it can be shown this once. It replaces the one before.
    pub fn new_recovery_key(&self, device: &str) -> Result<String> {
        let (code, now) = (new_code(), self.now());
        self.write(|tx| {
            let w = who(tx, device)?;
            tx.execute("INSERT INTO recovery VALUES(?1,?2,?3) ON CONFLICT(person) DO UPDATE SET hash=?2, made=?3", params![w.person.id, hash(&code), now])?;
            note(tx, &w.person.id, now, w.by(), &[line("Wiederherstellungsschlüssel", "", "erstellt")])
        })?;
        Ok(code)
    }

    /// Throws away what the person may throw away, and lets none of their devices in any more. What was checked has to
    /// be kept, and with it the person it belongs to. Everybody but the admins needs leave for it.
    pub fn delete_all(&self, device: &str) -> Result<()> {
        let now = self.now();
        self.write(|tx| {
            let w = who(tx, device)?;
            if !w.person.admin && !policy(tx)?.delete_all {
                return not_allowed();
            }
            let ids = |table: &str| -> Result<Vec<String>> {
                let mut q = tx.prepare(&format!("SELECT id FROM {table} WHERE person=?1 AND deleted IS NULL"))?;
                Ok(q.query_map([&w.person.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
            };
            let (own, trips) = (ids("receipts")?, ids("trips")?);
            let all = own.into_iter().map(|receipt| Action::Delete { receipt }).chain(trips.into_iter().map(|trip| Action::DeleteTrip { trip }));
            for action in all {
                // refused is what has to stay
                receipts::apply(tx, &w, &action, now)?.ok();
            }
            tx.execute("DELETE FROM codes WHERE person=?1", [&w.person.id])?;
            tx.execute("DELETE FROM recovery WHERE person=?1", [&w.person.id])?;
            let devices: Vec<String> = tx.prepare("SELECT id FROM devices WHERE person=?1")?.query_map([&w.person.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            for d in devices {
                remove(tx, now, w.by(), &d)?;
            }
            note(tx, &w.person.id, now, w.by(), &[line("Konto", "", "alles gelöscht")])
        })
    }

    pub fn uses_ai(&self, device: &str) -> Result<bool> {
        self.read(|c| uses_ai(c, &who(c, device)?.person.id))
    }

    pub fn set_ai(&self, device: &str, on: bool) -> Result<()> {
        self.write(|tx| {
            let mut w = who(tx, device)?;
            if uses_ai(tx, &w.person.id)? == on {
                return Ok(());
            }
            match on {
                true => tx.execute("DELETE FROM without_ai WHERE person=?1", [&w.person.id])?,
                false => tx.execute("INSERT INTO without_ai VALUES(?1)", [&w.person.id])?,
            };
            // so that the other devices hear of it
            save(tx, &mut w.person)?;
            let word = |on| if on { "an" } else { "aus" };
            note(tx, &w.person.id, self.now(), w.by(), &[line("KI", word(!on), word(on))])
        })
    }

    /// The models chosen by the admins.
    pub fn chosen(&self) -> Result<Chosen> {
        self.read(|c| {
            let get = |key| Ok::<String, super::Refused>(meta(c, key)?.unwrap_or_default());
            Ok(Chosen { read: get(MODEL)?, ask: get(MODEL_ASK)?, listen: get(MODEL_LISTEN)? })
        })
    }

    pub fn set_model(&self, device: &str, job: Job, model: &str) -> Result<()> {
        let (key, name) = match job {
            Job::Read => (MODEL, "KI-Modell"),
            Job::Ask => (MODEL_ASK, "KI-Modell für Fragen"),
            Job::Listen => (MODEL_LISTEN, "KI-Modell für Diktate"),
        };
        let model = clean(model, 300);
        self.write(|tx| {
            let w = admin(tx, device)?;
            let old: String = meta(tx, key)?.unwrap_or_default();
            if old == model {
                return Ok(());
            }
            set_meta(tx, key, &model)?;
            note(tx, "company", self.now(), w.by(), &[line(name, old, model)])
        })
    }

    /// For admins only. An app from before that is told so as an invalid request: with any other refusal it would try
    /// again forever and send nothing else meanwhile.
    pub fn add_categories(&self, device: &str, mut new: Vec<Item>) -> Result<()> {
        self.write(|tx| {
            let w = who(tx, device)?;
            let mut l = lists(tx)?;
            new.retain(|i| l.category(&i.id).is_none());
            new.iter_mut().for_each(|i| i.retired = false);
            if new.is_empty() {
                return Ok(());
            }
            if new.iter().any(|i| i.id.is_empty() || i.name.trim().is_empty()) {
                return invalid("Der Name fehlt.");
            }
            if !w.person.admin {
                let names: Vec<_> = new.iter().map(|i| format!("„{}“", clean(&i.name, 100))).collect();
                return invalid(&format!("Kategorien legt nur ein Admin an. Nicht übernommen: {}.", names.join(", ")));
            }
            l.add_categories(&new);
            put_lists(tx, self.now(), w.by(), l)
        })
    }

    /// What everybody but the admins may do.
    pub fn set_policy(&self, device: &str, new: Policy) -> Result<()> {
        self.write(|tx| {
            let w = admin(tx, device)?;
            if new.free_after.is_some_and(|d| !(1..=Policy::MAX_DAYS).contains(&d)) {
                return invalid("Diese Zahl von Tagen geht nicht.");
            }
            let old = policy(tx)?;
            let yes = |on| if on { "erlaubt" } else { "nicht erlaubt" };
            let lines: Vec<_> = [
                ("Löschen", old.delete.label().to_string(), new.delete.label().to_string()),
                ("Alles löschen", yes(old.delete_all).into(), yes(new.delete_all).into()),
                ("Platz freigeben", Policy::free_label(old.free_after), Policy::free_label(new.free_after)),
            ]
            .into_iter()
            .filter(|(_, old, new)| old != new)
            .map(|(what, old, new)| line(what, old, new))
            .collect();
            if lines.is_empty() {
                return Ok(());
            }
            set_meta(tx, "policy", &new)?;
            // so that all devices hear of it
            touch(tx, "company")?;
            note(tx, "company", self.now(), w.by(), &lines)
        })
    }
}
