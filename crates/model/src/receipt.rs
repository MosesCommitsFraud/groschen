//! A receipt: its files, what was read from them, and where it stands.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Amounts are cents, or the smallest unit of another currency. Never floating point.
pub type Cents = i64;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Receipt {
    pub id: String,
    /// Who spent it, see [`crate::Person`].
    pub person: String,
    /// Seconds since 1970, from the device.
    pub created: i64,
    pub status: Status,
    /// In the order of the pages. None for something only dictated.
    pub files: Vec<FileRef>,
    /// What was said about it, one line per dictation. The AI reads it together with the files.
    pub spoken: String,
    pub fields: Fields,
    /// Where the values came from and which are doubtful. A field without a mark is empty.
    pub marks: BTreeMap<Field, Mark>,
    /// About the receipt as a whole.
    pub hints: Vec<Hint>,
    pub reading: Reading,
    /// What the admin wants to know, and what came back.
    pub question: String,
    pub answer: String,
    /// Why it is [`Status::Rejected`].
    pub reason: String,
    /// The payout it was part of.
    pub paid: Option<Paid>,
    /// When it was thrown away. Gone from every list, but not from the server at once.
    pub deleted: Option<i64>,
    /// Counts up with every change on the server.
    pub rev: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// The AI has not been there yet.
    #[default]
    Reading,
    Open,
    /// The admin has a question.
    Question,
    Checked,
    Refunded,
    /// Will not be paid, [`Receipt::reason`] says why.
    Rejected,
}

impl Status {
    pub const ALL: [Status; 6] = [Status::Reading, Status::Open, Status::Question, Status::Checked, Status::Refunded, Status::Rejected];

    pub fn label(self) -> &'static str {
        match self {
            Status::Reading => "Wird gelesen",
            Status::Open => "Offen",
            Status::Question => "Rückfrage",
            Status::Checked => "Geprüft",
            Status::Refunded => "Erstattet",
            Status::Rejected => "Abgelehnt",
        }
    }

    /// From here on the person can no longer change it.
    pub fn is_closed(self) -> bool {
        matches!(self, Status::Checked | Status::Refunded | Status::Rejected)
    }

    /// Belongs to the books and has to be kept. What was rejected never got there.
    pub fn is_booked(self) -> bool {
        matches!(self, Status::Checked | Status::Refunded)
    }

    /// Nothing happens to it any more, unless an admin goes back a step.
    pub fn is_settled(self) -> bool {
        matches!(self, Status::Refunded | Status::Rejected)
    }
}

/// Which payout something was part of, and with how much.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paid {
    /// Id of the [`crate::Payout`].
    pub payout: String,
    /// Seconds since 1970.
    pub at: i64,
    /// What was given for it then, whatever becomes of the rates later.
    pub cents: Cents,
}

/// An original. It never changes: its name is the hash of its content.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileRef {
    /// [`crate::file_id`] of the content.
    pub id: String,
    pub name: String,
    /// "image/jpeg", "application/pdf", "text/xml", …
    pub kind: String,
    pub size: u64,
    /// Pictures of the pages, made by the device, for files that are not pictures the AI can read (PDF, HEIC).
    pub pages: Vec<Page>,
    /// What the device itself recognised on it, pages separated by a form feed.
    pub text: String,
    /// The contents of QR codes the device found on it.
    pub codes: Vec<String>,
}

/// A JPEG of one page, stored like an original.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub id: String,
    pub size: u64,
}

impl FileRef {
    pub fn is_image(&self) -> bool {
        matches!(self.kind.as_str(), "image/jpeg" | "image/png" | "image/webp")
    }

    pub fn is_pdf(&self) -> bool {
        self.kind == "application/pdf"
    }

    /// Everything that has to be at the server for this file: the original and its pages, with their sizes.
    pub fn parts(&self) -> impl Iterator<Item = (&str, u64)> {
        std::iter::once((self.id.as_str(), self.size)).chain(self.pages.iter().map(|p| (p.id.as_str(), p.size)))
    }

    /// The pictures to show or to let the AI look at.
    pub fn pictures(&self) -> Vec<&str> {
        if self.pages.is_empty() && self.is_image() { vec![&self.id] } else { self.pages.iter().map(|p| p.id.as_str()).collect() }
    }
}

/// The values of a receipt. Empty text and `None` mean: not known.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fields {
    /// "Bahnfahrt Hamburg – Berlin"
    pub what: String,
    /// Why it was spent: "Kundentermin".
    pub occasion: String,
    /// Who was there, for a business meal.
    pub guests: String,
    pub merchant: String,
    /// Invoice or receipt number.
    pub number: String,
    pub date: Option<NaiveDate>,
    pub gross: Option<Cents>,
    /// Net and tax for every rate. Together with `tip` they make up `gross`.
    pub taxes: Vec<Tax>,
    /// Not taxed.
    pub tip: Option<Cents>,
    /// ISO code; empty = EUR.
    pub currency: String,
    /// `gross` in euros, only for other currencies.
    pub euro: Option<Cents>,
    pub payment: Payment,
    /// Id in [`crate::Lists::categories`].
    pub category: String,
    /// Id of a [`crate::Trip`].
    pub trip: String,
    /// Customer or project, free text; [`crate::Lists::projects`] are suggestions.
    pub project: String,
    /// Id in [`crate::Lists::cost_centers`].
    pub cost_center: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tax {
    /// In hundredths of a percent: 1900 = 19 %, 700 = 7 %, 0 = without tax.
    pub rate: u32,
    pub net: Cents,
    pub tax: Cents,
}

impl Tax {
    pub fn gross(&self) -> Cents {
        self.net + self.tax
    }

    /// Splits an amount that includes the tax; the two always add up to it again.
    pub fn from_gross(rate: u32, gross: Cents) -> Self {
        let (g, d) = (gross as i128 * 10_000, 10_000 + rate as i128);
        // rounded half away from zero, as tills do
        let net = ((g.abs() * 2 + d) / (d * 2) * g.signum()) as Cents;
        Self { rate, net, tax: gross - net }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Payment {
    #[default]
    Unknown,
    Cash,
    /// The person's own card or account.
    Private,
    /// Paid by the company, nothing to refund.
    CompanyCard,
    /// To be transferred by the company.
    Invoice,
}

impl Payment {
    pub const ALL: [Payment; 5] = [Payment::Unknown, Payment::Cash, Payment::Private, Payment::CompanyCard, Payment::Invoice];

    pub fn label(self) -> &'static str {
        match self {
            Payment::Unknown => "Unbekannt",
            Payment::Cash => "Bar",
            Payment::Private => "Private Karte",
            Payment::CompanyCard => "Firmenkarte",
            Payment::Invoice => "Auf Rechnung",
        }
    }

    /// Whether the person gets the money back.
    pub fn is_refunded(self) -> bool {
        !matches!(self, Payment::CompanyCard | Payment::Invoice)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Field {
    What,
    Occasion,
    Guests,
    Merchant,
    Number,
    Date,
    Gross,
    Taxes,
    Tip,
    Currency,
    Euro,
    Payment,
    Category,
    Trip,
    Project,
    CostCenter,
    /// Who spent it. Only an admin can change it.
    Person,
}

impl Field {
    pub const ALL: [Field; 17] = [
        Field::What, Field::Occasion, Field::Guests, Field::Merchant, Field::Number, Field::Date, Field::Gross, Field::Taxes, Field::Tip,
        Field::Currency, Field::Euro, Field::Payment, Field::Category, Field::Trip, Field::Project, Field::CostCenter, Field::Person,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Field::What => "Was",
            Field::Occasion => "Anlass",
            Field::Guests => "Teilnehmer",
            Field::Merchant => "Händler",
            Field::Number => "Belegnummer",
            Field::Date => "Datum",
            Field::Gross => "Betrag",
            Field::Taxes => "Steuer",
            Field::Tip => "Trinkgeld",
            Field::Currency => "Währung",
            Field::Euro => "In Euro",
            Field::Payment => "Bezahlt mit",
            Field::Category => "Kategorie",
            Field::Trip => "Reise",
            Field::Project => "Kunde oder Projekt",
            Field::CostCenter => "Kostenstelle",
            Field::Person => "Person",
        }
    }
}

/// A new value for one field. Single fields, so that two devices changing different ones do not get in each other's way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Change {
    What(String),
    Occasion(String),
    Guests(String),
    Merchant(String),
    Number(String),
    Date(Option<NaiveDate>),
    Gross(Option<Cents>),
    Taxes(Vec<Tax>),
    Tip(Option<Cents>),
    Currency(String),
    Euro(Option<Cents>),
    Payment(Payment),
    Category(String),
    Trip(String),
    Project(String),
    CostCenter(String),
    Person(String),
}

impl Change {
    pub fn field(&self) -> Field {
        match self {
            Change::What(_) => Field::What,
            Change::Occasion(_) => Field::Occasion,
            Change::Guests(_) => Field::Guests,
            Change::Merchant(_) => Field::Merchant,
            Change::Number(_) => Field::Number,
            Change::Date(_) => Field::Date,
            Change::Gross(_) => Field::Gross,
            Change::Taxes(_) => Field::Taxes,
            Change::Tip(_) => Field::Tip,
            Change::Currency(_) => Field::Currency,
            Change::Euro(_) => Field::Euro,
            Change::Payment(_) => Field::Payment,
            Change::Category(_) => Field::Category,
            Change::Trip(_) => Field::Trip,
            Change::Project(_) => Field::Project,
            Change::CostCenter(_) => Field::CostCenter,
            Change::Person(_) => Field::Person,
        }
    }

    /// Whether it empties the field.
    pub fn is_empty(&self) -> bool {
        match self {
            Change::What(s) | Change::Occasion(s) | Change::Guests(s) | Change::Merchant(s) | Change::Number(s) | Change::Currency(s) | Change::Category(s) | Change::Trip(s) | Change::Project(s) | Change::CostCenter(s) | Change::Person(s) => s.is_empty(),
            Change::Date(d) => d.is_none(),
            Change::Gross(c) | Change::Tip(c) | Change::Euro(c) => c.is_none(),
            Change::Taxes(t) => t.is_empty(),
            Change::Payment(p) => *p == Payment::Unknown,
        }
    }
}

impl Receipt {
    /// The present value of a field, as a change that would set it again.
    pub fn get(&self, field: Field) -> Change {
        let f = &self.fields;
        match field {
            Field::What => Change::What(f.what.clone()),
            Field::Occasion => Change::Occasion(f.occasion.clone()),
            Field::Guests => Change::Guests(f.guests.clone()),
            Field::Merchant => Change::Merchant(f.merchant.clone()),
            Field::Number => Change::Number(f.number.clone()),
            Field::Date => Change::Date(f.date),
            Field::Gross => Change::Gross(f.gross),
            Field::Taxes => Change::Taxes(f.taxes.clone()),
            Field::Tip => Change::Tip(f.tip),
            Field::Currency => Change::Currency(f.currency.clone()),
            Field::Euro => Change::Euro(f.euro),
            Field::Payment => Change::Payment(f.payment),
            Field::Category => Change::Category(f.category.clone()),
            Field::Trip => Change::Trip(f.trip.clone()),
            Field::Project => Change::Project(f.project.clone()),
            Field::CostCenter => Change::CostCenter(f.cost_center.clone()),
            Field::Person => Change::Person(self.person.clone()),
        }
    }

    /// Sets a field without asking any rule; see [`crate::rules`].
    pub(crate) fn set(&mut self, change: Change) {
        let text = |s: String| s.trim().to_string();
        let f = &mut self.fields;
        match change {
            Change::What(s) => f.what = text(s),
            Change::Occasion(s) => f.occasion = text(s),
            Change::Guests(s) => f.guests = text(s),
            Change::Merchant(s) => f.merchant = text(s),
            Change::Number(s) => f.number = text(s),
            Change::Date(d) => f.date = d,
            Change::Gross(c) => f.gross = c,
            Change::Taxes(t) => f.taxes = t,
            Change::Tip(c) => f.tip = c,
            Change::Currency(s) => f.currency = text(s).to_ascii_uppercase(),
            Change::Euro(c) => f.euro = c,
            Change::Payment(p) => f.payment = p,
            Change::Category(s) => f.category = s,
            Change::Trip(s) => f.trip = s,
            Change::Project(s) => f.project = text(s),
            Change::CostCenter(s) => f.cost_center = s,
            Change::Person(s) => self.person = s,
        }
    }

    pub fn is_foreign(&self) -> bool {
        !matches!(self.fields.currency.as_str(), "" | "EUR")
    }

    pub fn currency(&self) -> &str {
        if self.fields.currency.is_empty() { "EUR" } else { &self.fields.currency }
    }

    /// What counts in sums. None while the amount, or for other currencies its worth in euros, is not known.
    pub fn euro(&self) -> Option<Cents> {
        if self.is_foreign() { self.fields.euro } else { self.fields.gross }
    }

    /// A name for lists, never empty.
    pub fn title(&self) -> &str {
        let f = &self.fields;
        [&f.what, &f.merchant].into_iter().find(|s| !s.is_empty()).map(String::as_str).or(self.files.first().map(|f| f.name.as_str()).filter(|n| !n.is_empty())).unwrap_or("Neuer Beleg")
    }

    /// Fields somebody should look at.
    pub fn doubts(&self) -> impl Iterator<Item = (Field, &str)> {
        self.marks.iter().filter(|(_, m)| !m.doubt.is_empty()).map(|(f, m)| (*f, m.doubt.as_str()))
    }

    /// The amount or the day is missing, and nobody is still finding it out: somebody has to fill it in.
    pub fn is_to_fill(&self) -> bool {
        self.deleted.is_none() && matches!(self.status, Status::Open | Status::Question) && (self.fields.gross.is_none() || self.fields.date.is_none())
    }

    /// Whether a person has entered what an expense cannot do without.
    pub fn is_filled_by_hand(&self) -> bool {
        let by_hand = |f| !self.get(f).is_empty() && self.marks.get(&f).is_some_and(|m| m.source == Source::Person);
        by_hand(Field::Gross) && by_hand(Field::Date) && (by_hand(Field::What) || by_hand(Field::Merchant))
    }

    /// Whether an admin should look twice: doubtful values or something odd about the whole.
    pub fn needs_attention(&self) -> bool {
        self.doubts().next().is_some() || self.hints.iter().any(|h| h.kind.is_warning())
    }
}

/// Where a value came from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub source: Source,
    /// Why it is doubtful, as a short sentence; empty = it is not.
    pub doubt: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// The AI has read or concluded it.
    #[default]
    Ai,
    /// From the XML of an electronic invoice or the signed code on a till receipt.
    Exact,
    /// Preset, such as the person's cost centre.
    Preset,
    /// Entered or confirmed by a person. Never overwritten by reading again.
    Person,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hint {
    pub kind: HintKind,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HintKind {
    /// Probably handed in already; the text names the other one.
    Duplicate,
    /// Something does not fit together.
    Check,
    /// Required and missing, such as the guests of a business meal.
    Missing,
    /// The signed code on the till receipt confirms the amount.
    Confirmed,
}

impl HintKind {
    pub fn is_warning(self) -> bool {
        self != HintKind::Confirmed
    }
}

/// How far the AI has got.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reading {
    /// Why it is not done yet, for the person: "Die KI ist nicht erreichbar." Empty = nothing wrong.
    pub problem: String,
    pub tries: u32,
    /// The model that read it.
    pub model: String,
    pub done: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tax_adds_up() {
        assert_eq!(Tax::from_gross(1900, 11900), Tax { rate: 1900, net: 10000, tax: 1900 });
        assert_eq!(Tax::from_gross(700, 1099), Tax { rate: 700, net: 1027, tax: 72 });
        assert_eq!(Tax::from_gross(1900, -500), Tax { rate: 1900, net: -420, tax: -80 });
        assert_eq!(Tax::from_gross(0, 500), Tax { rate: 0, net: 500, tax: 0 });
        for g in -2000..2000 {
            for r in [0, 500, 700, 1000, 1900, 2550] {
                assert_eq!(Tax::from_gross(r, g).gross(), g);
            }
        }
    }

    #[test]
    fn setting_what_is_there_changes_nothing() {
        let r = Receipt { person: "P".into(), fields: Fields { what: "x".into(), gross: Some(1), currency: "USD".into(), payment: Payment::Cash, ..Default::default() }, ..Default::default() };
        let mut s = r.clone();
        for f in Field::ALL {
            let c = r.get(f);
            assert_eq!(c.field(), f);
            s.set(c);
        }
        assert_eq!(r, s);
        assert_eq!(r.euro(), None);
    }

    #[test]
    fn titles_are_never_empty() {
        let mut r = Receipt::default();
        assert_eq!(r.title(), "Neuer Beleg");
        r.files.push(FileRef { name: "scan.pdf".into(), ..Default::default() });
        assert_eq!(r.title(), "scan.pdf");
        r.fields.merchant = "Bahn".into();
        assert_eq!(r.title(), "Bahn");
    }
}
