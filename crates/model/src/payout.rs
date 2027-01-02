//! Paying people back: what is due, and what was paid when.
//!
//! Groschen moves no money. An admin pays the way they always do and says so here. A payout is not stored on its own:
//! everything in it bears its id, so there can be no payout without receipts and no receipt in two of them.

use crate::action::Action;
use crate::allowance;
use crate::format;
use crate::id::is_id;
use crate::receipt::{Cents, Paid, Receipt, Status};
use crate::rules::{Actor, LogLine, Refusal, no};
use crate::trip::{Rate, Trip};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Of one person; more than anybody hands in.
const MAX_ITEMS: usize = 2_000;

/// What was paid to one person at once.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Payout {
    pub id: String,
    pub person: String,
    /// Seconds since 1970.
    pub at: i64,
    /// Ids, each with what is paid for it.
    pub receipts: Vec<(String, Cents)>,
    /// The allowances of these trips.
    pub trips: Vec<(String, Cents)>,
}

impl Payout {
    pub fn total(&self) -> Cents {
        self.receipts.iter().chain(&self.trips).map(|(_, c)| c).sum()
    }

    pub fn count(&self) -> usize {
        self.receipts.len() + self.trips.len()
    }
}

/// What one person is waiting for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Due {
    /// Everything that was checked, ready to be paid; without an id.
    pub payout: Payout,
    /// Worth of what nobody has checked yet, and how many receipts and trips that are.
    pub unchecked: Cents,
    pub unchecked_count: usize,
}

/// What a receipt is worth to the person, if they get anything for it.
fn worth(r: &Receipt) -> Option<Cents> {
    r.euro().filter(|_| r.fields.payment.is_refunded())
}

/// Checked, and the person gets something for it.
pub fn is_due(r: &Receipt) -> bool {
    r.status == Status::Checked && worth(r).is_some()
}

/// Everybody who gets something or has something waiting, by id. `trips` has to be all trips of these people: a day
/// that belongs to two of them is paid once.
pub fn due<'a>(receipts: impl IntoIterator<Item = &'a Receipt>, trips: &[&Trip], rates: &[Rate]) -> BTreeMap<String, Due> {
    let mut out: BTreeMap<String, Due> = BTreeMap::new();
    let mut of = |person: &str, id: &str, status: Status, cents: Option<Cents>, is_trip: bool| {
        let waits = matches!(status, Status::Reading | Status::Open | Status::Question);
        if !waits && (status != Status::Checked || cents.is_none()) {
            return;
        }
        let d = out.entry(person.to_string()).or_default();
        d.payout.person = person.into();
        if waits {
            d.unchecked += cents.unwrap_or(0);
            d.unchecked_count += 1;
        } else if is_trip {
            d.payout.trips.push((id.into(), cents.unwrap_or(0)));
        } else {
            d.payout.receipts.push((id.into(), cents.unwrap_or(0)));
        }
    };
    for r in receipts.into_iter().filter(|r| r.deleted.is_none()) {
        of(&r.person, &r.id, r.status, worth(r), false);
    }
    let there: Vec<&Trip> = trips.iter().copied().filter(|t| t.deleted.is_none()).collect();
    for (t, a) in there.iter().zip(allowance::calculate_all(&there, rates)) {
        of(&t.person, &t.id, t.status, Some(a.total).filter(|c| *c != 0), true);
    }
    out
}

fn entry<'m, 'a>(all: &'m mut BTreeMap<&'a str, Payout>, person: &str, paid: &'a Paid) -> &'m mut Payout {
    all.entry(&paid.payout).or_insert_with(|| Payout { id: paid.payout.clone(), person: person.into(), at: paid.at, ..Default::default() })
}

/// All payouts there were, newest first.
pub fn payouts<'a>(receipts: impl IntoIterator<Item = &'a Receipt>, trips: impl IntoIterator<Item = &'a Trip>) -> Vec<Payout> {
    let mut all: BTreeMap<&str, Payout> = BTreeMap::new();
    for r in receipts.into_iter().filter(|r| r.deleted.is_none()) {
        if let Some(p) = &r.paid {
            entry(&mut all, &r.person, p).receipts.push((r.id.clone(), p.cents));
        }
    }
    for t in trips.into_iter().filter(|t| t.deleted.is_none()) {
        if let Some(p) = &t.paid {
            entry(&mut all, &t.person, p).trips.push((t.id.clone(), p.cents));
        }
    }
    let mut out: Vec<_> = all.into_values().collect();
    out.sort_by(|a, b| (b.at, &b.id).cmp(&(a.at, &a.id)));
    out
}

/// A receipt and a trip as they are after a payout, each with the lines for its history.
#[derive(Debug, Default, PartialEq)]
pub struct Changed {
    pub receipts: Vec<(Receipt, Vec<LogLine>)>,
    pub trips: Vec<(Trip, Vec<LogLine>)>,
}

/// Pays or takes back a payout. `receipts` and `trips` have to be all there are of the person, for [`Action::Unpay`] at
/// least those in the payout. Nothing is done unless all of it can be: the money was one sum.
pub fn apply(action: &Action, receipts: &[&Receipt], trips: &[&Trip], rates: &[Rate], actor: Actor, at: i64) -> Result<Changed, Refusal> {
    actor.must_be_admin()?;
    let (paid, checked) = (Status::Refunded.label(), Status::Checked.label());
    match action {
        Action::Pay(p) => {
            if !is_id(&p.id) || p.count() == 0 || p.count() > MAX_ITEMS {
                return no("Die Auszahlung ist leer oder beschädigt.");
            }
            if receipts.iter().any(|r| is_in(&r.paid, &p.id)) || trips.iter().any(|t| is_in(&t.paid, &p.id)) {
                return no("Diese Auszahlung gibt es schon.");
            }
            let twice = |l: &[(String, Cents)]| l.iter().map(|(id, _)| id).collect::<BTreeSet<_>>().len() != l.len();
            // what is due is worked out anew: somebody may have changed something since the admin looked
            let due = due(receipts.iter().copied(), trips, rates).remove(&p.person).unwrap_or_default().payout;
            let all_due = p.receipts.iter().all(|r| due.receipts.contains(r)) && p.trips.iter().all(|t| due.trips.contains(t));
            if !all_due || twice(&p.receipts) || twice(&p.trips) {
                return no("Inzwischen hat sich etwas geändert. Bitte die Auszahlung noch einmal ansehen.");
            }
            let lines = |cents| vec![LogLine::new("Status", checked, paid), LogLine::new("Ausgezahlt", "", format::money(cents, "EUR"))];
            let bears = |cents| Some(Paid { payout: p.id.clone(), at, cents });
            let mut out = Changed::default();
            for (id, cents) in &p.receipts {
                let r = receipts.iter().find(|r| r.id == *id).expect("it is due");
                out.receipts.push((Receipt { status: Status::Refunded, paid: bears(*cents), ..(*r).clone() }, lines(*cents)));
            }
            for (id, cents) in &p.trips {
                let t = trips.iter().find(|t| t.id == *id).expect("it is due");
                out.trips.push((Trip { status: Status::Refunded, paid: bears(*cents), ..(*t).clone() }, lines(*cents)));
            }
            Ok(out)
        }
        Action::Unpay { payout } => {
            let lines = || vec![LogLine::new("Status", paid, checked), LogLine::new("Ausgezahlt", "", "zurückgenommen")];
            let out = Changed {
                receipts: receipts.iter().filter(|r| is_in(&r.paid, payout)).map(|r| (Receipt { status: Status::Checked, paid: None, ..(*r).clone() }, lines())).collect(),
                trips: trips.iter().filter(|t| is_in(&t.paid, payout)).map(|t| (Trip { status: Status::Checked, paid: None, ..(*t).clone() }, lines())).collect(),
            };
            if out == Changed::default() { no("Diese Auszahlung gibt es nicht mehr.") } else { Ok(out) }
        }
        _ => no("Das ist keine Auszahlung."),
    }
}

fn is_in(paid: &Option<Paid>, payout: &str) -> bool {
    paid.as_ref().is_some_and(|p| p.payout == payout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::new_id;
    use crate::receipt::{Fields, Payment};
    use crate::{Lists, Policy, rates, rules, settlement};
    use chrono::NaiveDate;

    fn receipt(person: &str, status: Status, cents: Cents, payment: Payment) -> Receipt {
        Receipt { id: new_id(), person: person.into(), status, fields: Fields { gross: Some(cents), payment, ..Default::default() }, ..Default::default() }
    }

    fn trip(person: &str, from: u32, to: u32, status: Status) -> Trip {
        let at = |d, h| NaiveDate::from_ymd_opt(2027, 1, d).unwrap().and_hms_opt(h, 0, 0).unwrap();
        Trip { id: new_id(), person: person.into(), start: at(from, 7), end: at(to, 20), status, ..Default::default() }
    }

    const CHIEF: Actor = Actor { person: "C", admin: true, policy: Policy::ALONE };

    #[test]
    fn only_what_was_checked_is_due() {
        let l = [
            receipt("A", Status::Checked, 1000, Payment::Cash),
            receipt("A", Status::Checked, 500, Payment::CompanyCard),
            receipt("A", Status::Open, 300, Payment::Cash),
            receipt("A", Status::Rejected, 7000, Payment::Cash),
            receipt("A", Status::Refunded, 9000, Payment::Cash),
            receipt("B", Status::Checked, 200, Payment::Private),
        ];
        // 14 + 28 + 14
        let t = [trip("A", 4, 6, Status::Checked)];
        let d = due(&l, &t.iter().collect::<Vec<_>>(), &rates::preset());
        assert_eq!((d.len(), d["A"].payout.total(), d["A"].payout.count(), d["A"].unchecked, d["A"].unchecked_count), (2, 6600, 2, 300, 1));
        assert_eq!(d["B"].payout.total(), 200);
    }

    #[test]
    fn a_payout_is_all_or_nothing_and_can_be_taken_back() {
        let l = [receipt("A", Status::Checked, 1000, Payment::Cash), receipt("A", Status::Checked, 250, Payment::Cash)];
        let t = [trip("A", 4, 6, Status::Checked)];
        let (lr, tr, rates) = (l.iter().collect::<Vec<_>>(), t.iter().collect::<Vec<_>>(), rates::preset());
        let p = Payout { id: new_id(), ..due(&l, &tr, &rates)["A"].payout.clone() };
        let pay = Action::Pay(p.clone());
        assert!(apply(&pay, &lr, &tr, &rates, Actor { person: "A", admin: false, policy: Policy::ALONE }, 9).is_err());
        // an amount was corrected, a receipt reopened, or one is in it twice
        let other = Receipt { fields: Fields { gross: Some(1001), ..l[0].fields.clone() }, ..l[0].clone() };
        let open = Receipt { status: Status::Open, ..l[0].clone() };
        assert!([other, open].iter().all(|r| apply(&pay, &[r, &l[1]], &tr, &rates, CHIEF, 9).is_err()));
        let twice = Payout { receipts: vec![p.receipts[0].clone(), p.receipts[0].clone()], ..p.clone() };
        assert!(apply(&Action::Pay(twice), &lr, &tr, &rates, CHIEF, 9).is_err() && apply(&Action::Pay(Payout { person: "B".into(), ..p.clone() }), &lr, &tr, &rates, CHIEF, 9).is_err());

        let done = apply(&pay, &lr, &tr, &rates, CHIEF, 9).unwrap();
        let (r, t): (Vec<_>, Vec<_>) = (done.receipts.into_iter().map(|x| x.0).collect(), done.trips.into_iter().map(|x| x.0).collect());
        assert!(r.iter().all(|r| r.status == Status::Refunded) && t[0].status == Status::Refunded);
        assert_eq!(payouts(&r, &t), [Payout { at: 9, ..p.clone() }]);
        let (rr, tt) = (r.iter().collect::<Vec<_>>(), t.iter().collect::<Vec<_>>());
        assert!(apply(&pay, &rr, &tt, &rates, CHIEF, 9).is_err(), "not twice");
        // one of them alone cannot leave
        let set = |status| Action::SetStatus { receipt: r[0].id.clone(), status, text: "x".into() };
        assert!([Status::Open, Status::Checked, Status::Rejected].into_iter().all(|s| rules::apply(&set(s), Some(&r[0]), CHIEF, 1, &Lists::default(), "").is_err()));
        let back = apply(&Action::Unpay { payout: p.id.clone() }, &rr, &tt, &rates, CHIEF, 10).unwrap();
        assert!(back.receipts.iter().all(|(r, _)| l.contains(r)) && back.trips.len() == 1 && back.trips[0].0.paid.is_none());
        assert!(apply(&Action::Unpay { payout: p.id }, &lr, &tr, &rates, CHIEF, 10).is_err());
    }

    #[test]
    fn what_was_paid_stays_and_is_not_paid_again() {
        let paid = Trip { paid: Some(Paid { payout: new_id(), at: 1, cents: 5600 }), ..trip("A", 4, 6, Status::Refunded) };
        // handed in later for the same days, with a place that pays more
        let later = Trip { rate: "CH".into(), ..trip("A", 4, 6, Status::Checked) };
        assert!(due(&[], &[&later], &rates::preset())["A"].payout.total() > 5600);
        assert!(due(&[], &[&paid, &later], &rates::preset()).is_empty());
        let s = settlement::settlement(&Trip { paid: Some(Paid { cents: 5000, ..paid.paid.clone().unwrap() }), ..paid }, &[], &rates::preset(), &Lists::preset());
        assert_eq!((s.refund, s.open), (5000, 0));
        // a rejected one does not take the days from another
        let rejected = Trip { rate: "CH".into(), ..trip("A", 4, 6, Status::Rejected) };
        assert_eq!(due(&[], &[&rejected, &trip("A", 4, 6, Status::Checked)], &rates::preset())["A"].payout.total(), 5600);
    }

    #[test]
    fn rejecting_needs_a_reason_and_can_be_taken_back() {
        let r = receipt("A", Status::Open, 1000, Payment::Cash);
        let set = |r: &Receipt, status, text: &str| rules::apply(&Action::SetStatus { receipt: r.id.clone(), status, text: text.into() }, Some(r), CHIEF, 1, &Lists::default(), "");
        assert!(set(&r, Status::Rejected, " ").is_err());
        let (no, log) = set(&r, Status::Rejected, "Privat").unwrap();
        assert_eq!((no.status, no.reason.as_str(), log[0].new.as_str()), (Status::Rejected, "Privat", "Abgelehnt: Privat"));
        let own = Actor { person: "A", admin: false, policy: Policy::ALONE };
        let act = |a: Action| rules::apply(&a, Some(&no), own, 2, &Lists::default(), "");
        assert!(act(Action::Edit { receipt: r.id.clone(), changes: vec![] }).is_err());
        assert!(act(Action::Delete { receipt: r.id.clone() }).is_ok(), "it never got into the books");
        let (again, _) = set(&no, Status::Open, "").unwrap();
        assert_eq!((again.status, again.reason.as_str()), (Status::Open, ""));
    }
}
