//! Choosing and adding up receipts for lists, the same on every device.

use crate::people::Lists;
use crate::receipt::{Cents, Receipt, Status};
use crate::trip::Trip;
use chrono::NaiveDate;
use std::collections::BTreeMap;

/// Everything that is set has to fit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    /// Words that all occur somewhere in the receipt.
    pub search: String,
    pub status: Option<Status>,
    pub person: Option<String>,
    pub from: Option<NaiveDate>,
    /// Including this day.
    pub until: Option<NaiveDate>,
    pub category: Option<String>,
    pub trip: Option<String>,
    pub project: Option<String>,
    pub cost_center: Option<String>,
    /// Only what somebody should look at.
    pub attention: bool,
}

/// The day a receipt is sorted under: its own, or while it is not known the day it was added.
pub fn day_of(r: &Receipt) -> NaiveDate {
    r.fields.date.unwrap_or_else(|| local_day(r.created))
}

/// The day of a time in seconds since 1970, in the time zone of this device.
pub fn local_day(secs: i64) -> NaiveDate {
    chrono::DateTime::from_timestamp(secs, 0).unwrap_or_default().with_timezone(&chrono::Local).date_naive()
}

impl Filter {
    pub fn fits(&self, r: &Receipt, lists: &Lists, person_name: &str) -> bool {
        let is = |want: &Option<String>, have: &str| want.as_ref().is_none_or(|w| w == have);
        let day = day_of(r);
        r.deleted.is_none()
            && self.status.is_none_or(|s| s == r.status)
            && is(&self.person, &r.person)
            && self.from.is_none_or(|d| day >= d)
            && self.until.is_none_or(|d| day <= d)
            && is(&self.category, &r.fields.category)
            && is(&self.trip, &r.fields.trip)
            && is(&self.project, &r.fields.project)
            && is(&self.cost_center, &r.fields.cost_center)
            && (!self.attention || r.needs_attention())
            && self.finds(r, lists, person_name)
    }

    fn finds(&self, r: &Receipt, lists: &Lists, person_name: &str) -> bool {
        if self.search.trim().is_empty() {
            return true;
        }
        let f = &r.fields;
        let mut all = [f.what.as_str(), &f.occasion, &f.guests, &f.merchant, &f.number, &f.project, lists.category(&f.category).unwrap_or(""), person_name, &r.spoken].join("\n");
        for file in &r.files {
            all.extend(["\n", &file.name, "\n", &file.text]);
        }
        if let Some(g) = f.gross {
            all.extend(["\n", &crate::format::amount(g, r.currency())]);
        }
        let all = all.to_lowercase();
        self.search.to_lowercase().split_whitespace().all(|w| all.contains(w))
    }
}

/// Newest first; the same day in the order they were added.
pub fn sort(list: &mut [&Receipt]) {
    list.sort_by(|a, b| (day_of(b), b.created, &b.id).cmp(&(day_of(a), a.created, &a.id)));
}

/// Rejected receipts are only counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sum {
    pub euro: Cents,
    pub count: usize,
    /// Receipts without an amount in euros yet; `euro` is without them.
    pub unknown: usize,
    /// What the person still gets back.
    pub open: Cents,
}

pub fn sum<'a>(list: impl IntoIterator<Item = &'a Receipt>) -> Sum {
    let mut s = Sum::default();
    for r in list {
        s.count += 1;
        // nobody has spent that for the company
        if r.status == Status::Rejected {
            continue;
        }
        match r.euro() {
            Some(e) => {
                s.euro += e;
                if r.fields.payment.is_refunded() && r.status != Status::Refunded {
                    s.open += e;
                }
            }
            None => s.unknown += 1,
        }
    }
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GroupBy {
    #[default]
    Month,
    Category,
    Person,
    Trip,
    Project,
    CostCenter,
}

impl GroupBy {
    pub const ALL: [GroupBy; 6] = [GroupBy::Month, GroupBy::Category, GroupBy::Person, GroupBy::Trip, GroupBy::Project, GroupBy::CostCenter];

    pub fn label(self) -> &'static str {
        match self {
            GroupBy::Month => "Monat",
            GroupBy::Category => "Kategorie",
            GroupBy::Person => "Person",
            GroupBy::Trip => "Reise",
            GroupBy::Project => "Kunde oder Projekt",
            GroupBy::CostCenter => "Kostenstelle",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Group<'a> {
    /// What it stands for: an id, a text, or "2027-02"; empty = not assigned.
    pub key: String,
    pub name: String,
    pub sum: Sum,
    pub receipts: Vec<&'a Receipt>,
}

/// Months newest first, everything else by amount. What is not assigned comes last. `list` keeps its order inside.
pub fn group<'a>(list: &[&'a Receipt], by: GroupBy, lists: &Lists, trips: &[Trip], name_of: impl Fn(&str) -> String) -> Vec<Group<'a>> {
    let mut map: BTreeMap<String, Vec<&Receipt>> = BTreeMap::new();
    for r in list {
        let f = &r.fields;
        let key = match by {
            GroupBy::Month => day_of(r).format("%Y-%m").to_string(),
            GroupBy::Category => f.category.clone(),
            GroupBy::Person => r.person.clone(),
            GroupBy::Trip => f.trip.clone(),
            GroupBy::Project => f.project.clone(),
            GroupBy::CostCenter => f.cost_center.clone(),
        };
        map.entry(key).or_default().push(r);
    }
    let mut out: Vec<Group> = map
        .into_iter()
        .map(|(key, receipts)| {
            let known = match by {
                GroupBy::Month => Some(crate::format::month(day_of(receipts[0]))),
                GroupBy::Category => lists.category(&key).map(Into::into),
                GroupBy::Person => Some(name_of(&key)),
                GroupBy::Trip => trips.iter().find(|t| t.id == key).map(|t| t.title.clone()),
                GroupBy::Project => Some(key.clone()),
                GroupBy::CostCenter => lists.cost_center(&key),
            };
            let name = known.filter(|n| !n.is_empty()).unwrap_or_else(|| if key.is_empty() { "Ohne Zuordnung".into() } else { "Unbekannt".into() });
            Group { sum: sum(receipts.iter().copied()), name, receipts, key }
        })
        .collect();
    match by {
        GroupBy::Month => out.reverse(),
        _ => out.sort_by(|a, b| (a.key.is_empty(), b.sum.euro, &a.name).cmp(&(b.key.is_empty(), a.sum.euro, &b.name))),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::receipt::{Fields, Payment};

    fn r(what: &str, cents: i64, day: u32, category: &str, payment: Payment) -> Receipt {
        Receipt { id: what.into(), person: "p".into(), status: Status::Open, fields: Fields { what: what.into(), gross: Some(cents), date: NaiveDate::from_ymd_opt(2027, 1 + day / 30, 1 + day % 28), category: category.into(), payment, ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn groups_add_up() {
        let mut l = [r("Taxi", 2000, 3, "fahrt", Payment::Cash), r("Bahn", 8000, 40, "fahrt", Payment::CompanyCard), r("Essen", 12000, 5, "", Payment::Private)];
        l[2].fields.currency = "USD".into();
        let mut v: Vec<_> = l.iter().collect();
        sort(&mut v);
        assert_eq!(v.iter().map(|r| r.title()).collect::<Vec<_>>(), ["Bahn", "Essen", "Taxi"]);
        assert_eq!(sum(v.iter().copied()), Sum { euro: 10000, count: 3, unknown: 1, open: 2000 });
        let g = group(&v, GroupBy::Category, &Lists::preset(), &[], |_| String::new());
        assert_eq!(g.iter().map(|g| (g.name.as_str(), g.sum.count)).collect::<Vec<_>>(), [("Fahrt", 2), ("Ohne Zuordnung", 1)]);
        let g = group(&v, GroupBy::Month, &Lists::preset(), &[], |_| String::new());
        assert_eq!(g.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Februar 2027", "Januar 2027"]);
    }

    #[test]
    fn search_finds_words_anywhere() {
        let x = r("Taxi zum Flughafen", 2050, 3, "fahrt", Payment::Cash);
        let hit = |s: &str| Filter { search: s.into(), ..Default::default() }.fits(&x, &Lists::preset(), "Anna");
        assert!(hit("") && hit("flug TAXI") && hit("fahrt") && hit("20,50") && hit("anna") && !hit("taxi berlin"));
        assert!(!Filter { status: Some(Status::Checked), ..Default::default() }.fits(&x, &Lists::preset(), ""));
        assert!(!Filter::default().fits(&Receipt { deleted: Some(1), ..x }, &Lists::preset(), ""));
    }
}
