//! What the app draws.

use crate::{edit::payment_id, trips};
use groschen_client::State;
use groschen_client::model::overview::{self, Filter, GroupBy, Sum};
use groschen_client::model::{HintKind, Paid, Receipt, format, payout};
use chrono::{Datelike, NaiveDate};
use std::collections::BTreeMap;

pub type Field = groschen_client::model::Field;
pub type Payment = groschen_client::model::Payment;
pub type Source = groschen_client::model::Source;
pub type Standing = groschen_client::Standing;
pub type Status = groschen_client::model::Status;

#[uniffi::remote(Enum)]
pub enum Standing {
    New,
    Waiting,
    Blocked,
    Ready,
}

#[uniffi::remote(Enum)]
pub enum Status {
    Reading,
    Open,
    Question,
    Checked,
    Refunded,
    Rejected,
}

#[uniffi::remote(Enum)]
pub enum Source {
    Ai,
    Exact,
    Preset,
    Person,
}

#[uniffi::remote(Enum)]
pub enum Payment {
    Unknown,
    Cash,
    Private,
    CompanyCard,
    Invoice,
}

#[uniffi::remote(Enum)]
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
    Person,
}

/// Where the device stands, and what the person should know wherever they are in the app.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Home {
    pub standing: Standing,
    /// No server yet: everything stays on this device until there is one.
    pub alone: bool,
    /// Seconds since 1970, of the last exchange since the start.
    pub synced: Option<i64>,
    pub admin: bool,
    pub online: bool,
    pub syncing: bool,
    pub name: String,
    pub company: String,
    pub ai: bool,
    pub dictation: bool,
    pub demo: bool,
    /// Receipts and trips with changes the server does not have yet.
    pub unsent: u32,
    pub failures: Vec<FailureInfo>,
    /// Ids of the receipts an admin has a question about.
    pub questions: Vec<String>,
    /// Ids of the receipts somebody has to fill in, newest first.
    pub to_fill: Vec<String>,
    /// What the person still gets back, of everything.
    pub open: String,
    /// Six digits by which an admin recognises this device while it waits to be let in; otherwise empty.
    pub check_number: String,
    /// What an admin has decided. None while this device may not know everything the server does.
    pub news: Option<Vec<News>>,
    /// Everything there is, and that of this month.
    pub total: Total,
    pub month: Total,
    /// "Januar"
    pub month_name: String,
}

/// Something was paid, or will not be.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct News {
    /// "beleg/…", "reise/…", or "auszahlung/…" for several at once.
    pub key: String,
    pub title: String,
    pub text: String,
    /// Says nothing about what it was.
    pub short: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FailureInfo {
    pub id: String,
    /// Title of the receipt or trip it was about; empty when it is gone.
    pub title: String,
    pub text: String,
}

/// Which receipts to show. Empty = all.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Query {
    pub search: String,
    pub status: Option<Status>,
    pub category: Option<String>,
    pub trip: Option<String>,
    pub project: Option<String>,
    /// "2027-01-13", both included.
    pub from: Option<String>,
    pub until: Option<String>,
    /// Only what somebody should look at.
    pub attention: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Total {
    pub euro: String,
    /// What the person still gets back; empty when that is nothing.
    pub open: String,
    pub count: u32,
    /// Receipts without an amount yet, missing in the sum.
    pub unknown: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Overview {
    pub total: Total,
    pub months: Vec<Month>,
    /// Whether there are receipts at all, fitting or not.
    pub any: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Month {
    /// "2027-01"
    pub key: String,
    pub name: String,
    pub total: Total,
    pub rows: Vec<ReceiptRow>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReceiptRow {
    pub id: String,
    /// The amount or the day is missing and somebody has to enter it.
    pub to_fill: bool,
    pub title: String,
    /// Empty when the title says it already.
    pub merchant: String,
    /// "Mi, 13.", for a list that names the month above
    pub day: String,
    /// In its own currency; empty while it is not known.
    pub amount: String,
    /// In euros, only for another currency.
    pub euro: String,
    pub status: Status,
    pub status_label: String,
    pub unsent: bool,
    /// There are doubtful values or something odd.
    pub attention: bool,
    /// Why it has not been read yet.
    pub problem: String,
    /// Id of its category; empty = none.
    pub category: String,
    /// Name of the Phosphor icon that stands for it.
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FieldInfo {
    pub field: Field,
    pub label: String,
    /// As it is shown; empty = not known.
    pub text: String,
    /// For editing: an amount without currency, "2027-01-13", or the id of a choice.
    pub raw: String,
    /// Why it is doubtful; empty = it is not.
    pub doubt: String,
    pub source: Option<Source>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FileInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// "2,4 MB"
    pub size: String,
    /// Files with the pictures of its pages.
    pub pictures: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HintInfo {
    pub warning: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TaxInfo {
    pub rate: u32,
    /// "19 %"
    pub label: String,
    pub net: String,
    pub tax: String,
    pub gross: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReceiptInfo {
    pub id: String,
    /// The amount or the day is missing and somebody has to enter it.
    pub to_fill: bool,
    pub title: String,
    /// Checked or refunded: the person can no longer change it.
    pub closed: bool,
    pub status: Status,
    pub status_label: String,
    /// Name of the Phosphor icon that stands for its category.
    pub icon: String,
    pub unsent: bool,
    pub problem: String,
    pub question: String,
    pub answer: String,
    /// Why it was rejected.
    pub reason: String,
    /// "18. Januar"; empty while nothing was paid for it.
    pub paid: String,
    pub spoken: String,
    /// "EUR"
    pub currency: String,
    pub foreign: bool,
    pub amount: String,
    /// All but the taxes, in the order of the form.
    pub fields: Vec<FieldInfo>,
    pub taxes: Vec<TaxInfo>,
    pub tax_doubt: String,
    pub files: Vec<FileInfo>,
    pub hints: Vec<HintInfo>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Choice {
    pub id: String,
    pub name: String,
    /// Name of a Phosphor icon; only categories have one.
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Choices {
    pub categories: Vec<Choice>,
    pub cost_centers: Vec<Choice>,
    /// Suggestions; anything else can be entered.
    pub projects: Vec<Choice>,
    pub trips: Vec<Choice>,
    pub payments: Vec<Choice>,
}

fn own(s: &State) -> impl Iterator<Item = &Receipt> {
    s.receipts.iter().filter(|r| r.person == s.me.id)
}

/// "18. Januar"
pub(crate) fn paid_day(paid: &Option<Paid>) -> String {
    let day = paid.as_ref().and_then(|p| chrono::DateTime::from_timestamp(p.at, 0)).map(|t| t.with_timezone(&chrono::Local).date_naive());
    day.map(|d| format::day(d, today())).and_then(|d| d.split_once(", ").map(|(_, d)| d.to_string())).unwrap_or_default()
}

fn news(s: &State) -> Option<Vec<News>> {
    // the people come with everything else from the server
    if s.standing != Standing::Ready || s.syncing || !s.online || s.people.is_empty() {
        return None;
    }
    let own_trips = || s.trips.iter().filter(|t| t.person == s.me.id);
    let name = |id: &str| s.receipt(id).map(title).or_else(|| s.trip(id).map(trips::title)).unwrap_or_default();
    let mut out: Vec<News> = payout::payouts(own(s), own_trips())
        .iter()
        .map(|p| {
            let (key, text) = match (&p.receipts[..], &p.trips[..]) {
                ([(id, _)], []) => (format!("beleg/{id}"), name(id)),
                ([], [(id, _)]) => (format!("reise/{id}"), name(id)),
                (r, t) => {
                    let count = |n: usize, one: &str, many: &str| if n == 0 { None } else { Some(format!("{n} {}", if n == 1 { one } else { many })) };
                    let parts: Vec<_> = count(r.len(), "Beleg", "Belege").into_iter().chain(count(t.len(), "Reise", "Reisen")).collect();
                    (format!("auszahlung/{}", p.id), parts.join(", "))
                }
            };
            News { key, title: format!("{} ausgezahlt", format::money(p.total(), "EUR")), text, short: "Ausgezahlt".into() }
        })
        .collect();
    let rejected = |key: String, what: String, reason: &str| News { key, title: format!("Abgelehnt: {what}"), text: reason.into(), short: "Abgelehnt".into() };
    out.extend(own(s).filter(|r| r.status == Status::Rejected).map(|r| rejected(format!("beleg/{}", r.id), title(r), &r.reason)));
    out.extend(own_trips().filter(|t| t.status == Status::Rejected).map(|t| rejected(format!("reise/{}", t.id), trips::title(t), &t.reason)));
    Some(out)
}

/// `check_number`: of this device, see [`groschen_client::Client::check_number`].
pub fn home(s: &State, demo: bool, check_number: String) -> Home {
    let title = |id: &str| s.receipt(id).map(|r| r.title()).or(s.trip(id).map(|t| t.title.as_str())).unwrap_or("").to_string();
    let mut questions: Vec<_> = own(s).filter(|r| r.status == Status::Question).map(|r| r.id.clone()).collect();
    questions.sort();
    let mut to_fill: Vec<_> = own(s).filter(|r| r.is_to_fill()).collect();
    to_fill.sort_by_key(|r| (std::cmp::Reverse(r.created), &r.id));
    let today = today();
    Home {
        standing: s.standing,
        alone: s.alone,
        synced: s.synced,
        admin: s.me.admin,
        online: s.online,
        syncing: s.syncing,
        name: s.me.name.clone(),
        company: s.company.clone(),
        ai: s.ai,
        dictation: s.dictation,
        demo,
        unsent: s.unsent.len() as u32,
        failures: s.failures.iter().map(|f| FailureInfo { id: f.id.clone(), title: title(&f.target), text: f.text.clone() }).collect(),
        questions,
        to_fill: to_fill.into_iter().map(|r| r.id.clone()).collect(),
        open: format::money(overview::sum(own(s)).open, "EUR"),
        check_number: if s.standing == Standing::Waiting { check_number } else { String::new() },
        news: news(s),
        total: total(&overview::sum(own(s))),
        month: total(&overview::sum(own(s).filter(|r| same_month(overview::day_of(r), today)))),
        month_name: format::month(today).split(' ').next().unwrap_or("").into(),
    }
}

fn same_month(a: NaiveDate, b: NaiveDate) -> bool {
    (a.year(), a.month()) == (b.year(), b.month())
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CalendarDay {
    /// "2027-01-13"
    pub date: String,
    /// Whole euros, without the sign: there is little room. Empty while no amount is known.
    pub euro: String,
    /// "Mi, 13. Januar"
    pub name: String,
    pub total: Total,
    /// One of its receipts waits for the person.
    pub attention: bool,
}

/// What was spent on one kind of thing.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Share {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub total: Total,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CalendarMonth {
    /// "Januar 2027"
    pub name: String,
    pub total: Total,
    /// Only those on which something was spent.
    pub days: Vec<CalendarDay>,
    /// The largest first.
    pub categories: Vec<Share>,
}

/// `day`: any one of the month.
pub fn calendar(s: &State, day: NaiveDate) -> CalendarMonth {
    let list: Vec<&Receipt> = own(s).filter(|r| same_month(overview::day_of(r), day)).collect();
    let mut days = BTreeMap::<NaiveDate, Vec<&Receipt>>::new();
    for r in &list {
        days.entry(overview::day_of(r)).or_default().push(r);
    }
    let groups = overview::group(&list, GroupBy::Category, &s.lists, &s.trips, |_| String::new());
    CalendarMonth {
        name: format::month(day),
        total: total(&overview::sum(list.iter().copied())),
        days: days
            .into_iter()
            .map(|(d, l)| {
                let sum = overview::sum(l.iter().copied());
                CalendarDay {
                    date: d.to_string(),
                    euro: if sum.unknown == sum.count { String::new() } else { format::money((sum.euro + 50).div_euclid(100) * 100, "EUR").split(',').next().unwrap_or("").into() },
                    name: format::day(d, d),
                    total: total(&sum),
                    attention: l.iter().any(|r| r.is_to_fill() || r.status == Status::Question || r.needs_attention() && !r.status.is_closed()),
                }
            })
            .collect(),
        categories: groups.into_iter().map(|g| Share { icon: s.lists.icon(&g.key).into(), name: if g.key.is_empty() { "Ohne Kategorie".into() } else { g.name }, id: g.key, total: total(&g.sum) }).collect(),
    }
}

/// A category as it is edited.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub icon: String,
    /// No longer offered.
    pub retired: bool,
    /// By this person: an admin may change all of them, everybody those they have just made.
    pub editable: bool,
}

pub fn categories(s: &State) -> Vec<Category> {
    s.lists.categories.iter().map(|c| Category { id: c.id.clone(), name: c.name.clone(), icon: s.lists.icon(&c.id).into(), retired: c.retired, editable: s.me.admin || s.own_categories.contains(&c.id) }).collect()
}

fn total(s: &Sum) -> Total {
    Total { euro: format::money(s.euro, "EUR"), open: if s.open == 0 { String::new() } else { format::money(s.open, "EUR") }, count: s.count as u32, unknown: s.unknown as u32 }
}

pub fn overview(s: &State, q: Query) -> Overview {
    let day = |t: Option<String>| t.and_then(|t| t.parse().ok());
    let filter = Filter { search: q.search, status: q.status, category: q.category, trip: q.trip, project: q.project, from: day(q.from), until: day(q.until), attention: q.attention, ..Default::default() };
    let mut list: Vec<&Receipt> = own(s).filter(|r| filter.fits(r, &s.lists, "")).collect();
    overview::sort(&mut list);
    let months = overview::group(&list, GroupBy::Month, &s.lists, &s.trips, |_| String::new());
    Overview {
        total: total(&overview::sum(list.iter().copied())),
        months: months.into_iter().map(|g| Month { key: g.key, name: g.name, total: total(&g.sum), rows: g.receipts.into_iter().map(|r| row(s, r)).collect() }).collect(),
        any: own(s).next().is_some(),
    }
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

fn short_day(d: chrono::NaiveDate) -> String {
    let s = format::day(d, d);
    s.rsplit_once(' ').map_or(s.clone(), |(day, _)| day.into())
}

/// A name from a file says nothing to the person who has just taken the picture.
fn title(r: &Receipt) -> String {
    match (&r.fields.what, &r.fields.merchant, r.spoken.lines().next()) {
        (w, m, _) if !(w.is_empty() && m.is_empty()) => r.title().into(),
        (_, _, Some(said)) => said.into(),
        _ if r.files.iter().all(|f| f.is_image()) => "Neuer Beleg".into(),
        _ => r.title().into(),
    }
}

pub(crate) fn row(s: &State, r: &Receipt) -> ReceiptRow {
    let amount = r.fields.gross.map(|g| format::money(g, r.currency())).unwrap_or_default();
    ReceiptRow {
        id: r.id.clone(),
        to_fill: r.is_to_fill(),
        title: title(r),
        merchant: if r.fields.what.is_empty() { String::new() } else { r.fields.merchant.clone() },
        day: short_day(overview::day_of(r)),
        euro: if r.is_foreign() { r.euro().map(|e| format::money(e, "EUR")).unwrap_or_default() } else { String::new() },
        amount,
        status: r.status,
        status_label: r.status.label().into(),
        unsent: !s.alone && s.unsent.contains(&r.id),
        attention: r.needs_attention() && !r.status.is_closed(),
        problem: r.reading.problem.clone(),
        category: r.fields.category.clone(),
        icon: s.lists.icon(&r.fields.category).into(),
    }
}

fn field(s: &State, r: &Receipt, field: Field) -> FieldInfo {
    let (f, currency) = (&r.fields, r.currency());
    let same = |t: &str| (t.to_string(), t.to_string());
    let money = |v: Option<i64>, c: &str| (v.map(|v| format::money(v, c)).unwrap_or_default(), v.map(|v| format::amount(v, c)).unwrap_or_default());
    let (text, raw) = match field {
        Field::What => same(&f.what),
        Field::Occasion => same(&f.occasion),
        Field::Guests => same(&f.guests),
        Field::Merchant => same(&f.merchant),
        Field::Number => same(&f.number),
        Field::Project => same(&f.project),
        Field::Currency => same(currency),
        Field::Date => (f.date.map(|d| format::day(d, today())).unwrap_or_default(), f.date.map(|d| d.to_string()).unwrap_or_default()),
        Field::Gross => money(f.gross, currency),
        Field::Tip => money(f.tip, currency),
        Field::Euro => money(f.euro, "EUR"),
        Field::Payment => (if f.payment == Payment::Unknown { String::new() } else { f.payment.label().into() }, payment_id(f.payment).into()),
        Field::Category => (s.lists.category(&f.category).unwrap_or("").into(), f.category.clone()),
        Field::Trip => (s.trip(&f.trip).map(|t| t.title.clone()).unwrap_or_default(), f.trip.clone()),
        Field::CostCenter => (s.lists.cost_center(&f.cost_center).unwrap_or_default(), f.cost_center.clone()),
        Field::Taxes | Field::Person => Default::default(),
    };
    let mark = r.marks.get(&field);
    FieldInfo { field, label: field.label().into(), text, raw, doubt: mark.map(|m| m.doubt.clone()).unwrap_or_default(), source: mark.map(|m| m.source) }
}

const FORM: [Field; 15] = [
    Field::Gross, Field::Currency, Field::Euro, Field::Tip, Field::What, Field::Merchant, Field::Date, Field::Category, Field::Occasion, Field::Guests,
    Field::Payment, Field::Trip, Field::Project, Field::CostCenter, Field::Number,
];

pub fn receipt(s: &State, r: &Receipt) -> ReceiptInfo {
    let c = r.currency();
    ReceiptInfo {
        id: r.id.clone(),
        to_fill: r.is_to_fill(),
        title: title(r),
        closed: r.status.is_closed(),
        status: r.status,
        status_label: r.status.label().into(),
        icon: s.lists.icon(&r.fields.category).into(),
        unsent: !s.alone && s.unsent.contains(&r.id),
        problem: r.reading.problem.clone(),
        question: r.question.clone(),
        answer: r.answer.clone(),
        reason: if r.status == Status::Rejected { r.reason.clone() } else { String::new() },
        paid: paid_day(&r.paid),
        spoken: r.spoken.clone(),
        currency: c.into(),
        foreign: r.is_foreign(),
        amount: r.fields.gross.map(|g| format::money(g, c)).unwrap_or_default(),
        fields: FORM.map(|f| field(s, r, f)).into(),
        taxes: r.fields.taxes.iter().map(|t| TaxInfo { rate: t.rate, label: format::rate(t.rate), net: format::amount(t.net, c), tax: format::amount(t.tax, c), gross: format::amount(t.gross(), c) }).collect(),
        tax_doubt: r.marks.get(&Field::Taxes).map(|m| m.doubt.clone()).unwrap_or_default(),
        files: r.files.iter().map(|f| FileInfo { id: f.id.clone(), name: f.name.clone(), kind: f.kind.clone(), size: format::size(f.size), pictures: f.pictures().into_iter().map(Into::into).collect() }).collect(),
        hints: r.hints.iter().map(|h| HintInfo { warning: h.kind != HintKind::Confirmed, text: h.text.clone() }).collect(),
    }
}

pub fn choices(s: &State) -> Choices {
    let plain = |id: String, name: String| Choice { id, name, icon: String::new() };
    let mut trips: Vec<_> = s.trips.iter().filter(|t| t.person == s.me.id).collect();
    trips.sort_by_key(|t| std::cmp::Reverse(t.start));
    Choices {
        categories: s.lists.categories.iter().filter(|c| !c.retired).map(|c| Choice { icon: s.lists.icon(&c.id).into(), ..plain(c.id.clone(), c.name.clone()) }).collect(),
        cost_centers: s.lists.cost_centers.iter().filter(|c| !c.retired).map(|c| plain(c.id.clone(), c.label())).collect(),
        projects: s.lists.projects.iter().filter(|p| !p.retired).map(|p| plain(p.id.clone(), p.name.clone())).collect(),
        trips: trips.into_iter().map(|t| plain(t.id.clone(), t.title.clone())).collect(),
        payments: Payment::ALL.into_iter().filter(|p| *p != Payment::Unknown).map(|p| plain(payment_id(p).into(), p.label().into())).collect(),
    }
}
