//! The selection in order, numbered and added up. PDF, ZIP and Excel only write down what is in here.

use crate::Selection;
use groschen_model::overview::{self, Sum, day_of};
use groschen_model::receipt::Cents;
use groschen_model::{Receipt, Settlement, Status, Trip, settlement};
use std::collections::BTreeMap;

pub struct Book<'a> {
    pub selection: &'a Selection,
    pub title: &'a str,
    /// By person, then by date.
    pub rows: Vec<Row<'a>>,
    pub trips: Vec<TripRow<'a>>,
    pub people: Vec<PersonSum>,
    pub categories: Vec<(String, Sum)>,
    pub taxes: Vec<TaxSum>,
    pub sum: Sum,
}

pub struct Row<'a> {
    /// From 1, the same in all files.
    pub number: usize,
    pub receipt: &'a Receipt,
    pub person: String,
    pub category: String,
    pub cost_center: String,
    pub trip: String,
}

pub struct TripRow<'a> {
    pub trip: &'a Trip,
    pub person: String,
    pub cost_center: String,
    pub settlement: Settlement,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PersonSum {
    pub name: String,
    pub receipts: Sum,
    /// Paid by the company, part of `receipts`.
    pub by_company: Cents,
    pub allowance: Cents,
    /// What the person gets: own receipts and allowances.
    pub refund: Cents,
    /// What of it is not refunded yet.
    pub open: Cents,
}

/// What the gross amounts are made of. All of them together are [`Sum::euro`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// Highest rate first, so the complement is stored.
    Rate(std::cmp::Reverse<u32>),
    Tip,
    /// In euros, but no rate is known for it.
    Open,
    /// Paid in another currency: foreign tax, not split.
    Foreign,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaxSum {
    pub part: Part,
    pub net: Cents,
    pub tax: Cents,
    pub gross: Cents,
}

impl Part {
    pub fn label(self) -> String {
        match self {
            Part::Rate(r) => groschen_model::format::rate(r.0),
            Part::Tip => "Trinkgeld".into(),
            Part::Open => "Ohne Angabe".into(),
            Part::Foreign => "Andere Währungen".into(),
        }
    }
}

/// How one receipt is split. The parts add up to what it counts in euros.
pub fn split(r: &Receipt) -> Vec<TaxSum> {
    let Some(euro) = r.euro() else { return vec![] };
    if r.is_foreign() {
        return vec![TaxSum { part: Part::Foreign, net: euro, tax: 0, gross: euro }];
    }
    let mut parts: Vec<TaxSum> = r.fields.taxes.iter().map(|t| TaxSum { part: Part::Rate(std::cmp::Reverse(t.rate)), net: t.net, tax: t.tax, gross: t.gross() }).collect();
    if let Some(tip) = r.fields.tip.filter(|t| *t != 0) {
        parts.push(TaxSum { part: Part::Tip, net: tip, tax: 0, gross: tip });
    }
    let rest = euro - parts.iter().map(|p| p.gross).sum::<Cents>();
    if rest != 0 {
        parts.push(TaxSum { part: Part::Open, net: rest, tax: 0, gross: rest });
    }
    parts
}

impl<'a> Book<'a> {
    pub fn new(s: &'a Selection) -> Self {
        let name_of = |id: &str| s.people.iter().find(|p| p.id == id).map(|p| p.name.trim()).filter(|n| !n.is_empty()).unwrap_or("Unbekannt").to_string();
        let cost_center = |id: &str| s.lists.cost_center(id).unwrap_or_default();
        let mut trips: Vec<&Trip> = s.trips.iter().filter(|t| t.deleted.is_none() && t.status != Status::Rejected).collect();
        trips.sort_by_cached_key(|t| (name_of(&t.person).to_lowercase(), t.person.clone(), t.start, t.id.clone()));
        // what was rejected is no expense of the company
        let mut receipts: Vec<&Receipt> = s.receipts.iter().filter(|r| r.deleted.is_none() && r.status != Status::Rejected).collect();
        receipts.sort_by_cached_key(|r| (name_of(&r.person).to_lowercase(), r.person.clone(), day_of(r), r.created, r.id.clone()));

        let settled = settlement::settlements(&trips, &receipts, &s.rates, &s.lists);
        let rows: Vec<Row> = receipts
            .iter()
            .enumerate()
            .map(|(i, r)| Row {
                number: i + 1,
                receipt: r,
                person: name_of(&r.person),
                category: s.lists.category(&r.fields.category).unwrap_or_default().into(),
                cost_center: cost_center(&r.fields.cost_center),
                trip: s.trips.iter().find(|t| t.id == r.fields.trip).map(|t| t.title.clone()).unwrap_or_default(),
            })
            .collect();
        let trips: Vec<TripRow> = trips.into_iter().zip(settled).map(|(trip, settlement)| TripRow { person: name_of(&trip.person), cost_center: cost_center(&trip.cost_center), trip, settlement }).collect();

        // two people may have the same name
        let mut people: BTreeMap<(String, &str), PersonSum> = BTreeMap::new();
        for r in &receipts {
            let p = people.entry((name_of(&r.person).to_lowercase(), &r.person)).or_default();
            add(&mut p.receipts, overview::sum([*r]));
            if let Some(e) = r.euro() {
                if r.fields.payment.is_refunded() { p.refund += e } else { p.by_company += e }
            }
        }
        for t in &trips {
            let p = people.entry((t.person.to_lowercase(), &t.trip.person)).or_default();
            let a = t.trip.paid.as_ref().map_or(t.settlement.allowance.total, |p| p.cents);
            p.allowance += a;
            p.refund += a;
            p.open += if t.trip.status == Status::Refunded { 0 } else { a };
        }
        let people = people.into_iter().map(|((_, id), p)| PersonSum { name: name_of(id), open: p.open + p.receipts.open, ..p }).collect();

        let mut taxes: BTreeMap<Part, TaxSum> = BTreeMap::new();
        for t in receipts.iter().flat_map(|r| split(r)) {
            let s = taxes.entry(t.part).or_insert(TaxSum { net: 0, tax: 0, gross: 0, ..t });
            (s.net, s.tax, s.gross) = (s.net + t.net, s.tax + t.tax, s.gross + t.gross);
        }
        let categories = overview::group(&receipts, overview::GroupBy::Category, &s.lists, &s.trips, name_of).into_iter().map(|g| (g.name, g.sum)).collect();
        let title = s.title.trim();
        Self { selection: s, title: if title.is_empty() { "Spesenabrechnung" } else { title }, rows, trips, people, categories, taxes: taxes.into_values().collect(), sum: overview::sum(receipts) }
    }

    pub fn total(&self) -> PersonSum {
        let mut t = PersonSum { receipts: self.sum, ..Default::default() };
        for p in &self.people {
            (t.by_company, t.allowance, t.refund, t.open) = (t.by_company + p.by_company, t.allowance + p.allowance, t.refund + p.refund, t.open + p.open);
        }
        t
    }

    /// "Januar 2027 · Musterfirma"
    pub fn subtitle(&self) -> String {
        [&self.selection.period, &self.selection.company].into_iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

fn add(a: &mut Sum, b: Sum) {
    (a.euro, a.count, a.unknown, a.open) = (a.euro + b.euro, a.count + b.count, a.unknown + b.unknown, a.open + b.open);
}
