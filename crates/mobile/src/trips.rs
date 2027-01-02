//! Trips and what the person gets for them.

use crate::core::{Core, CoreError, message};
use crate::view::{Choice, HintInfo, ReceiptRow, Status, paid_day, row};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use groschen_client::State;
use groschen_client::model::{Action, Day, Receipt, Trip, format, new_id, rates, settlement};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TripRow {
    pub id: String,
    pub title: String,
    /// "13. bis 15. Januar"
    pub period: String,
    pub place: String,
    /// What the person gets altogether.
    pub refund: String,
    pub status: Status,
    /// Whether the person may delete it: the admins decide that.
    pub deletable: bool,
    pub status_label: String,
    pub unsent: bool,
}

/// What can be changed about a trip.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TripDraft {
    pub id: String,
    pub title: String,
    pub place: String,
    /// Id of the place whose rates apply; empty = Germany.
    pub rate: String,
    /// "2027-01-13T07:30", local time.
    pub start: String,
    pub end: String,
    pub no_night: bool,
    pub project: String,
    pub cost_center: String,
    /// Only days that differ from the ordinary.
    pub days: Vec<DayDraft>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DayDraft {
    /// "2027-01-13"
    pub date: String,
    /// Meals somebody else paid for.
    pub breakfast: bool,
    pub lunch: bool,
    pub dinner: bool,
    /// The night to the next day was without a receipt.
    pub flat_night: bool,
    /// Where the day ended, if not at the place of the trip.
    pub rate: Option<String>,
}

/// One day, and what it is worth.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TripDay {
    pub day: DayDraft,
    /// "Mi, 13. Januar"
    pub label: String,
    /// "An- oder Abreise"
    pub class: String,
    /// The name of the place whose rate it is; only abroad.
    pub place: String,
    pub base: String,
    /// "−5,60 €"; empty when nothing goes off.
    pub reduction: String,
    pub night: String,
    pub total: String,
    pub note: String,
    /// The last day has no night that follows.
    pub is_last: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TripInfo {
    pub draft: TripDraft,
    /// Checked or refunded: the person can no longer change it.
    pub closed: bool,
    pub status: Status,
    /// Whether the person may delete it: the admins decide that.
    pub deletable: bool,
    pub status_label: String,
    pub unsent: bool,
    pub question: String,
    pub answer: String,
    /// Why the allowances were rejected.
    pub reason: String,
    /// "18. Januar"; empty while nothing was paid for it.
    pub paid: String,
    /// "13. bis 15. Januar"
    pub period: String,
    /// Name of the place whose rates apply.
    pub rate_name: String,
    pub cost_center_name: String,
    pub days: Vec<TripDay>,
    pub allowance: String,
    /// Receipts the person has paid, and the company.
    pub by_person: String,
    pub by_company: String,
    pub refund: String,
    /// What is still to be refunded; empty when that is nothing.
    pub open: String,
    pub cost: String,
    /// Receipts without an amount yet, in none of the sums.
    pub unknown: u32,
    pub receipts: Vec<ReceiptRow>,
    pub hints: Vec<HintInfo>,
}

const TIME: &str = "%Y-%m-%dT%H:%M";

impl TripDraft {
    fn of(t: &Trip) -> Self {
        let day = |d: &Day| DayDraft { date: d.date.to_string(), breakfast: d.breakfast, lunch: d.lunch, dinner: d.dinner, flat_night: d.flat_night, rate: d.rate.clone() };
        Self {
            id: t.id.clone(),
            title: t.title.clone(),
            place: t.place.clone(),
            rate: t.rate.clone(),
            start: t.start.format(TIME).to_string(),
            end: t.end.format(TIME).to_string(),
            no_night: t.no_night,
            project: t.project.clone(),
            cost_center: t.cost_center.clone(),
            days: t.days.iter().map(day).collect(),
        }
    }

    /// `old`: what the person cannot change is kept from it.
    fn trip(self, old: Option<&Trip>, person: &str) -> Result<Trip, CoreError> {
        let time = |t: &str| NaiveDateTime::parse_from_str(t, TIME).map_err(|_| message("Diese Uhrzeit gibt es nicht."));
        let (start, end) = (time(&self.start)?, time(&self.end)?);
        let mut days = vec![];
        for d in self.days {
            let date: NaiveDate = d.date.parse().map_err(|_| message("Dieses Datum gibt es nicht."))?;
            let day = Day { date, breakfast: d.breakfast, lunch: d.lunch, dinner: d.dinner, flat_night: d.flat_night && date < end.date(), rate: d.rate };
            // days that fell off when the trip became shorter, and ordinary ones
            if (start.date()..=end.date()).contains(&date) && day != (Day { date, ..Default::default() }) {
                days.push(day);
            }
        }
        days.sort_by_key(|d| d.date);
        Ok(Trip {
            id: self.id,
            title: self.title.trim().into(),
            place: self.place.trim().into(),
            rate: self.rate,
            start,
            end,
            no_night: self.no_night,
            project: self.project.trim().into(),
            cost_center: self.cost_center,
            days,
            ..old.cloned().unwrap_or_else(|| Trip { person: person.into(), status: Status::Open, created: chrono::Utc::now().timestamp(), ..Default::default() })
        })
    }
}

/// "13. Januar", "13. bis 15. Januar", "30. Dezember 2026 bis 2. Januar 2027"
fn period(t: &Trip, today: NaiveDate) -> String {
    let (a, b) = (t.start.date(), t.end.date());
    let month = |d: NaiveDate| format::MONTHS[d.month0() as usize];
    let year = |d: NaiveDate| if d.year() == today.year() { String::new() } else { format!(" {}", d.year()) };
    let full = |d: NaiveDate| format!("{}. {}{}", d.day(), month(d), year(d));
    match () {
        _ if a == b => full(a),
        _ if (a.year(), a.month()) == (b.year(), b.month()) => format!("{}. bis {}", a.day(), full(b)),
        _ if a.year() == b.year() => format!("{}. {} bis {}", a.day(), month(a), full(b)),
        _ => format!("{}. {} {} bis {}. {} {}", a.day(), month(a), a.year(), b.day(), month(b), b.year()),
    }
}

fn euro(v: i64) -> String {
    format::money(v, "EUR")
}

fn some_euro(v: i64) -> String {
    if v == 0 { String::new() } else { euro(v) }
}

fn own(s: &State) -> Vec<&Trip> {
    let mut l: Vec<_> = s.trips.iter().filter(|t| t.person == s.me.id).collect();
    l.sort_by(|a, b| b.start.cmp(&a.start).then_with(|| a.id.cmp(&b.id)));
    l
}

fn receipts(s: &State) -> Vec<&Receipt> {
    s.receipts.iter().filter(|r| r.person == s.me.id).collect()
}

pub fn rows(s: &State) -> Vec<TripRow> {
    let (trips, today) = (own(s), chrono::Local::now().date_naive());
    // all at once: a day in two trips is paid only once
    let all = settlement::settlements(&trips, &receipts(s), &s.rates, &s.lists);
    trips
        .into_iter()
        .zip(all)
        .map(|(t, a)| TripRow {
            id: t.id.clone(),
            deletable: s.may_delete_trip(t),
            title: title(t),
            period: period(t, today),
            place: t.place.clone(),
            refund: euro(a.refund),
            status: t.status,
            status_label: t.status.label().into(),
            unsent: !s.alone && s.unsent.contains(&t.id),
        })
        .collect()
}

pub(crate) fn title(t: &Trip) -> String {
    if t.title.is_empty() { if t.place.is_empty() { "Reise".into() } else { t.place.clone() } } else { t.title.clone() }
}

fn info(s: &State, trip: &Trip) -> TripInfo {
    let mut trips = own(s);
    trips.retain(|t| t.id != trip.id);
    trips.push(trip);
    let today = chrono::Local::now().date_naive();
    let a = settlement::settlements(&trips, &receipts(s), &s.rates, &s.lists).pop().unwrap_or_default();
    let last = trip.end.date();
    let days = a.allowance.days.iter().map(|d| {
        let own = trip.days.iter().find(|x| x.date == d.date).cloned().unwrap_or(Day { date: d.date, ..Default::default() });
        TripDay {
            day: DayDraft { date: d.date.to_string(), breakfast: own.breakfast, lunch: own.lunch, dinner: own.dinner, flat_night: own.flat_night, rate: own.rate },
            label: format::day(d.date, today),
            class: d.class.label().into(),
            place: if rates::is_domestic(&d.place) { String::new() } else { d.name.clone() },
            base: euro(d.base),
            reduction: some_euro(-d.reduction),
            night: some_euro(d.night),
            total: euro(d.total),
            note: d.note.clone(),
            is_last: d.date >= last,
        }
    });
    let notes = a.allowance.notes.iter().cloned().chain(a.hints.iter().map(|h| h.text.clone()));
    TripInfo {
        draft: TripDraft::of(trip),
        deletable: s.may_delete_trip(trip),
        closed: trip.status.is_closed(),
        status: trip.status,
        status_label: trip.status.label().into(),
        unsent: !s.alone && s.unsent.contains(&trip.id),
        question: trip.question.clone(),
        answer: trip.answer.clone(),
        reason: if trip.status == Status::Rejected { trip.reason.clone() } else { String::new() },
        paid: paid_day(&trip.paid),
        period: period(trip, today),
        rate_name: rates::name(&s.rates, &trip.rate).into(),
        cost_center_name: s.lists.cost_center(&trip.cost_center).unwrap_or_default(),
        days: days.collect(),
        allowance: euro(a.allowance.total),
        by_person: some_euro(a.by_person),
        by_company: some_euro(a.by_company),
        refund: euro(a.refund),
        open: some_euro(a.open),
        cost: euro(a.cost),
        unknown: a.unknown as u32,
        receipts: a.receipts.iter().filter_map(|id| s.receipt(id)).map(|r| row(s, r)).collect(),
        hints: notes.map(|text| HintInfo { warning: true, text }).collect(),
    }
}

#[uniffi::export]
impl Core {
    /// One's own trips, the latest first.
    pub fn trips(&self) -> Vec<TripRow> {
        rows(&self.client.state())
    }

    pub fn trip(&self, id: &str) -> Option<TripInfo> {
        let s = self.client.state();
        s.trip(id).map(|t| info(&s, t))
    }

    /// A new trip, today from morning to evening, to start with. Not stored.
    pub fn new_trip(&self) -> TripDraft {
        let today = chrono::Local::now().date_naive();
        let at = |h| today.and_hms_opt(h, 0, 0).unwrap_or_default();
        TripDraft::of(&Trip { id: new_id(), start: at(8), end: at(18), cost_center: self.client.state().me.cost_center.clone(), ..Default::default() })
    }

    /// What a trip would be worth, without storing it.
    pub fn look_at_trip(&self, draft: TripDraft) -> Result<TripInfo, CoreError> {
        let s = self.client.state();
        let trip = draft.clone().trip(s.trip(&draft.id), &s.me.id)?;
        if trip.end < trip.start {
            return Err(message("Das Ende liegt vor dem Beginn."));
        }
        if (trip.end - trip.start).num_days() > 400 {
            return Err(message("So lang kann eine Reise nicht sein."));
        }
        Ok(info(&s, &trip))
    }

    /// Creates or changes a trip; also brings a deleted one back.
    pub fn put_trip(&self, draft: TripDraft) -> Result<(), CoreError> {
        let s = self.client.state();
        let trip = draft.clone().trip(s.trip(&draft.id), &s.me.id)?;
        Ok(self.client.act(Action::PutTrip(trip))?)
    }

    pub fn delete_trip(&self, trip: String) -> Result<(), CoreError> {
        Ok(self.client.act(Action::DeleteTrip { trip })?)
    }

    pub fn answer_trip(&self, trip: String, text: String) -> Result<(), CoreError> {
        Ok(self.client.act(Action::AnswerTrip { trip, text })?)
    }

    /// Everything there is a rate for, Germany first.
    pub fn places(&self) -> Vec<Choice> {
        rates::places(&self.client.state().rates, chrono::Local::now().date_naive()).into_iter().map(|p| Choice { id: p.id, name: p.name, icon: String::new() }).collect()
    }
}
