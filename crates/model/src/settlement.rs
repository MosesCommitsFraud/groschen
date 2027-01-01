//! What a trip has cost and what the person gets back for it.

use crate::allowance::{self, Allowance};
use crate::format;
use crate::overview::day_of;
use crate::people::{FOOD, LODGING, Lists, MEAL};
use crate::receipt::{Cents, Receipt, Status};
use crate::trip::{Rate, Trip};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settlement {
    pub trip: String,
    pub allowance: Allowance,
    /// Ids of the receipts of this trip, oldest first.
    pub receipts: Vec<String>,
    /// Receipts the person has paid, and the company, in euros.
    pub by_person: Cents,
    pub by_company: Cents,
    /// Receipts without an amount in euros yet; they are in none of the sums.
    pub unknown: usize,
    /// What the person gets altogether: allowance and own receipts.
    pub refund: Cents,
    /// What of it has not been refunded yet.
    pub open: Cents,
    /// `refund + by_company`
    pub cost: Cents,
    pub hints: Vec<TripHint>,
}

/// Something to look at before it is paid. Nothing is taken off on its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TripHint {
    /// Empty = about the trip.
    pub receipt: String,
    pub text: String,
}

/// One trip on its own; see [`settlements`] for several.
pub fn settlement(trip: &Trip, receipts: &[&Receipt], rates: &[Rate], lists: &Lists) -> Settlement {
    settle(trip, allowance::calculate(trip, rates), receipts, lists)
}

/// In the order of the trips. A day in two trips of a person is only paid once.
pub fn settlements(trips: &[&Trip], receipts: &[&Receipt], rates: &[Rate], lists: &Lists) -> Vec<Settlement> {
    trips.iter().zip(allowance::calculate_all(trips, rates)).map(|(t, a)| settle(t, a, receipts, lists)).collect()
}

fn settle(trip: &Trip, allowance: Allowance, receipts: &[&Receipt], lists: &Lists) -> Settlement {
    let mut mine: Vec<&Receipt> = receipts.iter().copied().filter(|r| r.fields.trip == trip.id && r.person == trip.person && r.deleted.is_none() && r.status != Status::Rejected).collect();
    mine.sort_by_key(|r| (day_of(r), r.created, &r.id));
    // what was paid stays what it was
    let granted = trip.paid.as_ref().map_or(allowance.total, |p| p.cents);
    let mut s = Settlement { trip: trip.id.clone(), refund: granted, open: if trip.status == Status::Refunded { 0 } else { granted }, ..Default::default() };
    for r in &mine {
        s.receipts.push(r.id.clone());
        match r.euro() {
            None => s.unknown += 1,
            Some(e) if r.fields.payment.is_refunded() => {
                s.by_person += e;
                s.refund += e;
                if r.status != Status::Refunded {
                    s.open += e;
                }
            }
            Some(e) => s.by_company += e,
        }
        if let Some(text) = hint(r, &allowance, lists) {
            s.hints.push(TripHint { receipt: r.id.clone(), text });
        }
    }
    s.cost = s.refund + s.by_company;
    s.allowance = allowance;
    s
}

/// Where a receipt pays for something the allowance already contains.
fn hint(r: &Receipt, a: &Allowance, lists: &Lists) -> Option<String> {
    let name = |id: &str| lists.category(id).unwrap_or("Beleg").to_string();
    let date = r.fields.date?;
    let day = a.days.iter().find(|d| d.date == date);
    match r.fields.category.as_str() {
        FOOD if day.is_some_and(|d| d.base > 0) => Some(format!("{} am {}: für den Tag gibt es schon die Pauschale", name(FOOD), format::date(date))),
        // a business meal is a meal provided
        MEAL if day.is_some_and(|d| d.base > 0 && d.lunch == 0 && d.dinner == 0) => Some(format!("{} am {}: Mittag- oder Abendessen ist nicht als gestellt angegeben", name(MEAL), format::date(date))),
        LODGING if a.nights > 0 => Some(format!("{}: für die Reise ist auch eine Nacht ohne Beleg angegeben", name(LODGING))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::receipt::{Fields, Payment};
    use crate::{Day, rates};
    use chrono::NaiveDate;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, d).unwrap()
    }

    fn trip() -> Trip {
        // 14 + (28 - 5.60) + (14 - 5.60) = 44.80
        let meals = |d| Day { date: day(d), breakfast: true, ..Default::default() };
        Trip { id: "T".into(), person: "P".into(), start: day(13).and_hms_opt(7, 30, 0).unwrap(), end: day(15).and_hms_opt(20, 15, 0).unwrap(), days: vec![meals(14), meals(15)], status: Status::Open, ..Default::default() }
    }

    fn receipt(id: &str, d: u32, category: &str, cents: Option<Cents>, payment: Payment) -> Receipt {
        Receipt { id: id.into(), person: "P".into(), status: Status::Open, fields: Fields { trip: "T".into(), date: Some(day(d)), category: category.into(), gross: cents, payment, ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn who_gets_what() {
        let mut list = [
            receipt("hotel", 15, LODGING, Some(25200), Payment::Private),
            receipt("bahn", 8, "fahrt", Some(11880), Payment::Private),
            receipt("tanken", 15, "tanken", Some(7676), Payment::CompanyCard),
            receipt("offen", 14, "", None, Payment::Cash),
            receipt("taxi", 13, "fahrt", Some(2350), Payment::Cash),
            receipt("fremd", 13, "fahrt", Some(99900), Payment::Cash),
            receipt("weg", 13, "fahrt", Some(99900), Payment::Cash),
            receipt("anders", 13, "fahrt", Some(99900), Payment::Cash),
        ];
        list[1].status = Status::Refunded;
        list[5].person = "Q".into();
        list[6].deleted = Some(1);
        list[7].fields.trip.clear();
        let s = settlement(&trip(), &list.iter().collect::<Vec<_>>(), &rates::preset(), &Lists::preset());
        assert_eq!(s.receipts, ["bahn", "taxi", "offen", "hotel", "tanken"]);
        // by the person 252.00 + 118.80 + 23.50 = 394.30, with the allowance 439.10; 118.80 of it is paid already
        assert_eq!((s.by_person, s.by_company, s.unknown), (39430, 7676, 1));
        assert_eq!((s.refund, s.open, s.cost), (43910, 32030, 51586));
        assert!(s.hints.is_empty());
        let paid = settlement(&Trip { status: Status::Refunded, ..trip() }, &list.iter().collect::<Vec<_>>(), &rates::preset(), &Lists::preset());
        assert_eq!((paid.refund, paid.open), (43910, 27550));
    }

    #[test]
    fn nothing_is_paid_twice_unnoticed() {
        let mut t = trip();
        let food = receipt("brot", 14, FOOD, Some(920), Payment::Cash);
        let before = receipt("vorher", 12, FOOD, Some(920), Payment::Cash);
        let meal = receipt("essen", 13, MEAL, Some(10500), Payment::Private);
        let hotel = receipt("hotel", 15, LODGING, Some(25200), Payment::Private);
        let list = [&food, &before, &meal, &hotel];
        let hints = |t: &Trip| settlement(t, &list, &rates::preset(), &Lists::preset()).hints.into_iter().map(|h| h.receipt).collect::<Vec<_>>();
        assert_eq!(hints(&t), ["essen", "brot"]);
        t.days.push(Day { date: day(13), dinner: true, flat_night: true, ..Default::default() });
        assert_eq!(hints(&t), ["brot", "hotel"]);
        let s = settlement(&t, &list, &rates::preset(), &Lists::preset());
        assert_eq!(s.hints[0].text, "Verpflegung am 14.01.2027: für den Tag gibt es schon die Pauschale");
    }

    #[test]
    fn several_trips() {
        let (a, mut b) = (trip(), trip());
        b.id = "U".into();
        let s = settlements(&[&a, &b], &[], &rates::preset(), &Lists::preset());
        assert_eq!((s[0].refund, s[1].refund), (4480, 0));
    }
}
