//! What a person gets for meals and nights on a trip without showing receipts (§ 9 Abs. 4a EStG).

use crate::rates::{self, DOMESTIC};
use crate::receipt::{Cents, Status};
use crate::trip::{Day, Rate, Trip};
use crate::format;
use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Shares of the full rate that go off for a meal somebody else paid, in percent.
const BREAKFAST: i64 = 20;
const LUNCH_OR_DINNER: i64 = 40;
/// More than this is needed on a trip without a night.
const HOURS: i64 = 8;
/// Whoever is back before this has not slept anywhere.
const NIGHT_OVER: u32 = 5;
/// Trips are not longer, see [`crate::rules::apply_trip`]. Keeps nonsense from becoming endless.
const MAX_DAYS: usize = 410;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Allowance {
    /// Every day of the trip, those without money too.
    pub days: Vec<AllowanceDay>,
    /// Before reductions.
    pub base: Cents,
    /// For meals provided, positive.
    pub reduction: Cents,
    pub nights: Cents,
    /// `base - reduction + nights`
    pub total: Cents,
    /// About the whole trip, only where something is out of the ordinary.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AllowanceDay {
    pub date: NaiveDate,
    pub class: Class,
    /// Whose rate it is, see [`Rate::place`], and its name. Empty while there is no rate for the day.
    pub place: String,
    pub name: String,
    pub base: Cents,
    /// What goes off for each meal; together they may be more than the base.
    pub breakfast: Cents,
    pub lunch: Cents,
    pub dinner: Cents,
    /// What really goes off: never more than the base.
    pub reduction: Cents,
    /// Flat rate for the night that follows.
    pub night: Cents,
    /// `base - reduction + night`
    pub total: Cents,
    pub note: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
    /// Not long enough: nothing.
    #[default]
    Short,
    /// More than 8 hours without a night.
    Hours,
    /// Arrival or departure of a trip with a night, however short.
    Travel,
    /// The whole day.
    Full,
}

impl Class {
    pub fn label(self) -> &'static str {
        match self {
            Class::Short => "Bis 8 Stunden",
            Class::Hours => "Über 8 Stunden",
            Class::Travel => "An- oder Abreise",
            Class::Full => "24 Stunden",
        }
    }
}

/// Minutes that really pass between two local times. The clocks change on the last Sundays of March and October.
fn minutes(from: NaiveDateTime, to: NaiveDateTime) -> i64 {
    let summer = |t: NaiveDateTime| {
        let switch = |month: u32, hour: u32| {
            let last = NaiveDate::from_ymd_opt(t.year(), month, 31).unwrap_or_default();
            let back = last.weekday().days_since(Weekday::Sun) as i64;
            (last - Duration::days(back)).and_hms_opt(hour, 0, 0).unwrap_or_default()
        };
        switch(3, 2) <= t && t < switch(10, 3)
    };
    (to - from).num_minutes() - 60 * (summer(to) as i64 - summer(from) as i64)
}

/// One day of a trip before it is known what it is worth.
struct Plan {
    date: NaiveDate,
    class: Class,
    /// Away on this day; only counted for trips without a night.
    minutes: i64,
    place: String,
    meals: [bool; 3],
    flat_night: bool,
    note: String,
}

fn midnight(d: NaiveDate) -> NaiveDateTime {
    d.and_time(NaiveTime::MIN)
}

fn plan(trip: &Trip) -> Vec<Plan> {
    if trip.end <= trip.start {
        return vec![];
    }
    let first = trip.start.date();
    // back at midnight sharp: the day that begins then is not part of it
    let last = if trip.end.time() == NaiveTime::MIN { trip.end.date() - Duration::days(1) } else { trip.end.date() };
    let special: BTreeMap<NaiveDate, &Day> = trip.days.iter().map(|d| (d.date, d)).collect();
    let chosen = |d: NaiveDate| special.get(&d).and_then(|s| s.rate.as_deref());
    let mut all: Vec<Plan> = first
        .iter_days()
        .take_while(|d| *d <= last)
        .take(MAX_DAYS)
        .map(|date| {
            let (begin, end) = (midnight(date), midnight(date + Duration::days(1)));
            let whole = trip.start <= begin && end <= trip.end;
            let s = special.get(&date);
            Plan {
                date,
                class: if whole { Class::Full } else { Class::Travel },
                minutes: minutes(trip.start.max(begin), trip.end.min(end)),
                place: chosen(date).unwrap_or(&trip.rate).into(),
                meals: s.map_or([false; 3], |s| [s.breakfast, s.lunch, s.dinner]),
                flat_night: s.is_some_and(|s| s.flat_night) && date != last,
                note: String::new(),
            }
        })
        .collect();
    let n = all.len();
    let foreign = |p: &str| !rates::is_domestic(p);
    let awake = n == 2 && !all[0].flat_night && (trip.no_night || trip.end < midnight(last) + Duration::hours(NIGHT_OVER as i64));
    if n == 1 || awake {
        // the last place abroad, wherever the day ended
        let place = all.iter().rev().map(|p| &p.place).find(|p| foreign(p)).unwrap_or(&trip.rate).clone();
        let long = minutes(trip.start, trip.end) > HOURS * 60;
        // both days together count for the one with the longer absence
        let counts = if awake && all[1].minutes > all[0].minutes { 1 } else { 0 };
        for (i, p) in all.iter_mut().enumerate() {
            p.place.clone_from(&place);
            if p.class != Class::Full {
                p.class = if long && i == counts { Class::Hours } else { Class::Short };
            }
        }
        if awake {
            let meals = [0, 1, 2].map(|m| all[0].meals[m] || all[1].meals[m]);
            all[counts].meals = meals;
            all[1 - counts].meals = [false; 3];
            if long {
                all[1 - counts].note = format!("Ohne Übernachtung: zählt zum {}", format::date(all[counts].date));
            }
        }
    } else if let [.., before, back] = &mut all[..] {
        // on the way back it is the last place of work abroad, not where the day ended
        if !foreign(&back.place) || chosen(back.date).is_none() {
            back.place.clone_from(&before.place);
        }
    }
    all
}

fn value(p: &Plan, all_rates: &[Rate]) -> AllowanceDay {
    let mut day = AllowanceDay { date: p.date, class: p.class, note: p.note.clone(), ..Default::default() };
    let Some(found) = rates::find(all_rates, &p.place, p.date) else {
        day.note = "Für diesen Tag ist kein Satz hinterlegt".into();
        return day;
    };
    let rate = found.rate;
    day.place.clone_from(&rate.place);
    day.name.clone_from(&rate.name);
    let wanted = rates::name(all_rates, &p.place);
    if found.stands_in && day.note.is_empty() && !wanted.starts_with(&rate.name) {
        // a dropped city simply shows its country
        day.note = format!("{wanted}: Satz von {}", rate.name);
    }
    day.base = match p.class {
        Class::Short => 0,
        Class::Hours | Class::Travel => rate.part,
        Class::Full => rate.full,
    };
    if day.base > 0 {
        // always from the full rate, also on days that only bring the smaller one
        let share = |has: bool, percent: i64| if has { (rate.full * percent + 50) / 100 } else { 0 };
        (day.breakfast, day.lunch, day.dinner) = (share(p.meals[0], BREAKFAST), share(p.meals[1], LUNCH_OR_DINNER), share(p.meals[2], LUNCH_OR_DINNER));
        day.reduction = (day.breakfast + day.lunch + day.dinner).min(day.base);
    }
    if p.flat_night {
        day.night = rate.night;
    }
    day.total = day.base - day.reduction + day.night;
    day
}

fn add_up(days: Vec<AllowanceDay>, notes: Vec<String>) -> Allowance {
    let sum = |f: fn(&AllowanceDay) -> Cents| days.iter().map(f).sum();
    Allowance { base: sum(|d| d.base), reduction: sum(|d| d.reduction), nights: sum(|d| d.night), total: sum(|d| d.total), days, notes }
}

/// After three months at the same place there is nothing more. Whether it was the same place of work all the time the
/// data cannot tell, so it is only said.
fn three_months(trip: &Trip, days: &[Plan]) -> Option<String> {
    let first = days.first()?;
    let over = first.date.checked_add_months(Months::new(3))?;
    (days.last()?.date >= over && days.iter().all(|d| d.place == first.place) && !trip.place.trim().is_empty())
        .then(|| format!("Ab {} länger als drei Monate am selben Ort: Dreimonatsfrist prüfen", format::date(over)))
}

/// The allowance for one trip on its own. Where a person has several, [`calculate_all`] also sees to days that occur
/// in more than one of them.
pub fn calculate(trip: &Trip, rates: &[Rate]) -> Allowance {
    if trip.status == Status::Rejected {
        return Allowance::default();
    }
    let days = plan(trip);
    let notes = three_months(trip, &days).into_iter().collect();
    add_up(days.iter().map(|p| value(p, rates)).collect(), notes)
}

/// The allowances for many trips, in the same order. A day that belongs to several trips of a person is paid once:
/// with the higher rate, less the meals of all of them. Short trips on the same day count together. Rejected trips get
/// nothing.
pub fn calculate_all(trips: &[&Trip], rates: &[Rate]) -> Vec<Allowance> {
    let mut plans: Vec<Vec<Plan>> = trips.iter().map(|t| if t.status == Status::Rejected { vec![] } else { plan(t) }).collect();
    let mut shared: BTreeMap<(&str, NaiveDate), Vec<(usize, usize)>> = BTreeMap::new();
    for (t, days) in plans.iter().enumerate() {
        for (d, p) in days.iter().enumerate() {
            shared.entry((&trips[t].person, p.date)).or_default().push((t, d));
        }
    }
    for ((_, date), places) in shared.into_iter().filter(|(_, p)| p.len() > 1) {
        // the same trip entered twice must not make a long day out of two short ones
        let spans: BTreeSet<_> = places.iter().map(|(t, _)| (trips[*t].start, trips[*t].end)).collect();
        let apart = spans.iter().zip(spans.iter().skip(1)).all(|(a, b)| a.1 <= b.0);
        let away: i64 = places.iter().map(|(t, d)| plans[*t][*d].minutes).sum();
        let together = spans.len() == places.len() && apart && away > HOURS * 60 && places.iter().all(|(t, d)| plans[*t][*d].class == Class::Short && plans[*t][*d].note.is_empty());
        if together {
            // for the longest of them
            let (t, d) = *places.iter().max_by_key(|(t, d)| (plans[*t][*d].minutes, std::cmp::Reverse(*t))).expect("more than one");
            plans[t][d].class = Class::Hours;
            plans[t][d].note = "Mit weiteren Reisen am selben Tag über 8 Stunden".into();
        }
        let worth = |(t, d): (usize, usize)| value(&Plan { meals: [false; 3], flat_night: false, note: String::new(), place: plans[t][d].place.clone(), ..plans[t][d] }, rates).base;
        // a day that was paid already stays where it is, or a later trip would pay it again
        let best = places.iter().copied().max_by_key(|p| (worth(*p) > 0 && trips[p.0].paid.is_some(), worth(*p), std::cmp::Reverse(p.0))).expect("more than one");
        if worth(best) == 0 {
            continue;
        }
        let meals = [0, 1, 2].map(|m| places.iter().any(|(t, d)| plans[*t][*d].meals[m]));
        let others: Vec<_> = places.iter().copied().filter(|p| *p != best).map(|p| (p, worth(p) > 0)).collect();
        for ((t, d), had_some) in others {
            let title = trips[best.0].title.trim();
            let p = &mut plans[t][d];
            p.class = Class::Short;
            if had_some {
                p.note = if title.is_empty() { format!("{} ist schon in einer anderen Reise enthalten", format::date(date)) } else { format!("Schon in „{title}“ enthalten") };
            }
        }
        plans[best.0][best.1].meals = meals;
        // nobody sleeps in two places
        if plans[best.0][best.1].flat_night {
            places.iter().filter(|p| **p != best).for_each(|(t, d)| plans[*t][*d].flat_night = false);
        }
    }
    trips.iter().zip(&plans).map(|(t, p)| add_up(p.iter().map(|p| value(p, rates)).collect(), three_months(t, p).into_iter().collect())).collect()
}

/// Whether the trip leaves Germany at any time.
pub fn is_abroad(trip: &Trip) -> bool {
    std::iter::once(trip.rate.as_str()).chain(trip.days.iter().filter_map(|d| d.rate.as_deref())).any(|p| p != DOMESTIC && !rates::is_domestic(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Class::{Full, Hours, Short, Travel};

    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn trip(start: &str, end: &str, rate: &str) -> Trip {
        Trip { person: "P".into(), title: "Reise".into(), place: "Ort".into(), rate: rate.into(), start: t(start), end: t(end), ..Default::default() }
    }

    fn with(mut trip: Trip, days: &[(&str, &str, Option<&str>)]) -> Trip {
        trip.days = days.iter().map(|(date, what, rate)| Day { date: d(date), breakfast: what.contains('b'), lunch: what.contains('l'), dinner: what.contains('d'), flat_night: what.contains('n'), rate: rate.map(Into::into) }).collect();
        trip
    }

    fn result(trip: &Trip) -> (Vec<(Class, Cents)>, Cents) {
        let a = calculate(trip, &rates::preset());
        assert_eq!(a.total, a.base - a.reduction + a.nights);
        (a.days.iter().map(|d| (d.class, d.total)).collect(), a.total)
    }

    #[test]
    fn one_day() {
        // exactly 8 hours are not more than 8 hours
        assert_eq!(result(&trip("2027-02-03 08:00", "2027-02-03 16:00", "")), (vec![(Short, 0)], 0));
        assert_eq!(result(&trip("2027-02-03 08:00", "2027-02-03 16:01", "")), (vec![(Hours, 1400)], 1400));
        // 23:59 hours are no whole day, 24 are: § 9 Abs. 4a Satz 3 Nr. 1
        assert_eq!(result(&trip("2027-02-03 00:00", "2027-02-03 23:59", "")).1, 1400);
        assert_eq!(result(&trip("2027-02-03 00:00", "2027-02-04 00:00", "")), (vec![(Full, 2800)], 2800));
        // Strasbourg and back: France 2027, part 44
        assert_eq!(result(&trip("2027-02-03 06:00", "2027-02-03 20:00", "FR")).1, 4400);
        // ended in Germany, still the last place of work abroad
        assert_eq!(result(&with(trip("2027-02-03 06:00", "2027-02-03 20:00", "FR"), &[("2027-02-03", "", Some(""))])).1, 4400);
        assert_eq!(result(&trip("2027-02-03 08:00", "2027-02-03 08:00", "")), (vec![], 0));
        assert_eq!(result(&trip("2027-02-03 08:00", "2027-02-01 08:00", "")), (vec![], 0));
    }

    #[test]
    fn several_days() {
        // 14 + 28 + 14 = 56; arrival at 22:00 and departure at 06:00 need no minimum
        assert_eq!(result(&trip("2027-02-03 22:00", "2027-02-05 06:00", "")), (vec![(Travel, 1400), (Full, 2800), (Travel, 1400)], 5600));
        // leaves at midnight sharp: away the whole first day, 28 + 14
        assert_eq!(result(&trip("2027-02-03 00:00", "2027-02-04 12:00", "")), (vec![(Full, 2800), (Travel, 1400)], 4200));
        // back at midnight sharp: 14 + 28, and the 5th is no day of the trip
        assert_eq!(result(&trip("2027-02-03 10:00", "2027-02-05 00:00", "")), (vec![(Travel, 1400), (Full, 2800)], 4200));
    }

    #[test]
    fn meals() {
        // the demo trip: 13th 14; 14th 28 - 5.60 = 22.40; 15th 14 - 5.60 = 8.40; together 44.80
        let x = with(trip("2027-01-13 07:30", "2027-01-15 20:15", ""), &[("2027-01-14", "b", None), ("2027-01-15", "b", None)]);
        assert_eq!(result(&x), (vec![(Travel, 1400), (Full, 2240), (Travel, 840)], 4480));
        // whole day, all meals: 28 - 5.60 - 11.20 - 11.20 = 0
        // departure with breakfast and lunch: 14 - 5.60 - 11.20 < 0, so 0 and not -2.80
        let x = with(trip("2027-01-13 07:30", "2027-01-15 20:15", ""), &[("2027-01-14", "bld", None), ("2027-01-15", "bl", None)]);
        let a = calculate(&x, &rates::preset());
        assert_eq!(a.days.iter().map(|d| (d.reduction, d.total)).collect::<Vec<_>>(), [(0, 1400), (2800, 0), (1400, 0)]);
        assert_eq!((a.days[2].breakfast, a.days[2].lunch, a.base, a.reduction, a.total), (560, 1120, 5600, 4200, 1400));
        // abroad from the full rate of the place: Denmark 2027, 53 - 20 % of 80 = 37, as in the example of the letter
        assert_eq!(result(&with(trip("2027-03-02 08:00", "2027-03-04 20:00", "DK"), &[("2027-03-02", "b", None)])).0[0], (Travel, 3700));
        // too short for an allowance: nothing to take away either
        assert_eq!(result(&with(trip("2027-02-03 08:00", "2027-02-03 12:00", ""), &[("2027-02-03", "l", None)])).1, 0);
    }

    #[test]
    fn nights() {
        // two nights, one without a receipt: 14 + 20, 28, 14 = 76
        let x = with(trip("2027-02-03 10:00", "2027-02-05 15:00", ""), &[("2027-02-03", "n", None)]);
        assert_eq!(result(&x), (vec![(Travel, 3400), (Full, 2800), (Travel, 1400)], 7600));
        // there is no night after the last day; Italy 2027: 28 + 150, 28
        let x = with(trip("2027-02-03 10:00", "2027-02-04 15:00", "IT"), &[("2027-02-03", "n", None), ("2027-02-04", "n", None)]);
        assert_eq!(result(&x), (vec![(Travel, 17800), (Travel, 2800)], 20600));
        // a night that is paid for was one, even if the person was back early
        let x = with(trip("2027-02-03 10:00", "2027-02-04 04:00", ""), &[("2027-02-03", "n", None)]);
        assert_eq!(result(&x).1, 1400 + 2000 + 1400);
    }

    #[test]
    fn over_midnight_without_a_night() {
        // 17:00 to 02:30 = 9.5 h, 7 of them on the first day: once 14
        let x = trip("2027-02-03 17:00", "2027-02-04 02:30", "");
        assert_eq!(result(&x), (vec![(Hours, 1400), (Short, 0)], 1400));
        assert_eq!(calculate(&x, &rates::preset()).days[1].note, "Ohne Übernachtung: zählt zum 03.02.2027");
        // 22:00 to 08:00 = 10 h, 8 of them on the second day; only said so by the person
        let x = Trip { no_night: true, ..trip("2027-02-03 22:00", "2027-02-04 08:00", "") };
        assert_eq!(result(&x), (vec![(Short, 0), (Hours, 1400)], 1400));
        // not said: there was a night, 14 + 14
        assert_eq!(result(&Trip { no_night: false, ..x }).1, 2800);
        // 20:00 to 04:00 are exactly 8 hours
        assert_eq!(result(&trip("2027-02-03 20:00", "2027-02-04 04:00", "")).1, 0);
        // as long on both days: the first
        assert_eq!(result(&trip("2027-02-03 19:30", "2027-02-04 04:30", "")).0, [(Hours, 1400), (Short, 0)]);
        // dinner on the first evening goes off where the money is: 14 - 11.20
        let x = with(Trip { no_night: true, ..trip("2027-02-03 22:00", "2027-02-04 08:00", "") }, &[("2027-02-03", "d", None)]);
        assert_eq!(result(&x), (vec![(Short, 0), (Hours, 280)], 280));
        // away from midnight to 02:00 the next day: the first day is a whole one
        assert_eq!(result(&trip("2027-02-03 00:00", "2027-02-04 02:00", "")), (vec![(Full, 2800), (Short, 0)], 2800));
        // three days with the last ending at 02:00: there were nights before, so 14 + 28 + 14
        assert_eq!(result(&trip("2027-02-03 17:00", "2027-02-05 02:00", "")).1, 5600);
    }

    #[test]
    fn over_new_year() {
        // France: 2026 part 36, full 53; 2027 full 66, part 44. 30.12. 36, 31.12. 53, 1.1. 66, 2.1. 44 = 199
        let x = trip("2026-12-30 09:00", "2027-01-02 18:00", "FR");
        assert_eq!(result(&x), (vec![(Travel, 3600), (Full, 5300), (Full, 6600), (Travel, 4400)], 19900));
        // Paris was a place of its own in 2026 only: 39, 58, then France
        let x = Trip { rate: "FR-PARIS".into(), ..x };
        assert_eq!(result(&x).1, 3900 + 5800 + 6600 + 4400);
        let a = calculate(&x, &rates::preset());
        assert_eq!(a.days.iter().map(|d| d.place.as_str()).collect::<Vec<_>>(), ["FR-PARIS", "FR-PARIS", "FR", "FR"]);
        assert!(a.days.iter().all(|d| d.note.is_empty()));
        // without a night the whole belongs to one year: 31.12. 18:00 to 01:30, 6 h before midnight, but only 7.5 h
        assert_eq!(result(&trip("2026-12-31 18:00", "2027-01-01 01:30", "FR")).1, 0);
        // 17:00 to 01:30 = 8.5 h: the rate of 2026
        assert_eq!(result(&trip("2026-12-31 17:00", "2027-01-01 01:30", "FR")).1, 3600);
    }

    #[test]
    fn the_clocks_change() {
        // 28.03.2027: 01:00 to 09:30 on the clock are 7.5 hours, on any other Sunday 8.5
        assert_eq!(result(&trip("2027-03-28 01:00", "2027-03-28 09:30", "")).1, 0);
        assert_eq!(result(&trip("2027-03-21 01:00", "2027-03-21 09:30", "")).1, 1400);
        // 31.10.2027: 01:00 to 08:30 on the clock are 8.5 hours
        assert_eq!(result(&trip("2027-10-31 01:00", "2027-10-31 08:30", "")).1, 1400);
        // a day of 23 hours is a whole one: 14 + 28 + 14
        assert_eq!(result(&trip("2027-03-27 10:00", "2027-03-29 10:00", "")).1, 5600);
        assert_eq!(minutes(t("2027-03-27 12:00"), t("2027-03-28 12:00")), 23 * 60);
        assert_eq!(minutes(t("2027-10-30 12:00"), t("2027-10-31 12:00")), 25 * 60);
    }

    #[test]
    fn abroad() {
        // Vienna to Zurich: 1st Austria part 33, 2nd reached Switzerland before midnight 70, 3rd back from there 47
        let x = with(trip("2027-02-01 08:00", "2027-02-03 20:00", "AT"), &[("2027-02-02", "", Some("CH"))]);
        assert_eq!(result(&x), (vec![(Travel, 3300), (Full, 7000), (Travel, 4700)], 15000));
        // the last day ended in Germany, as every return: changes nothing
        let y = with(x.clone(), &[("2027-02-02", "", Some("CH")), ("2027-02-03", "", Some(""))]);
        assert_eq!(result(&y).1, 15000);
        // the last night was in Germany: 33, 28, 14
        let y = with(x.clone(), &[("2027-02-02", "", Some("")), ("2027-02-03", "", Some(""))]);
        assert_eq!(result(&y).1, 3300 + 2800 + 1400);
        // without an entry for the last day too: it starts where the night was
        let y = with(x.clone(), &[("2027-02-02", "", Some(""))]);
        assert_eq!(result(&y).1, 3300 + 2800 + 1400);
        // worked in Belgium (part 24) on the way back from Germany
        let y = with(trip("2027-02-01 08:00", "2027-02-02 20:00", ""), &[("2027-02-02", "", Some("BE"))]);
        assert_eq!(result(&y).1, 1400 + 2400);
        // not listed: Luxembourg 33 + 50 + 33, and that is said
        let a = calculate(&trip("2027-02-01 08:00", "2027-02-03 20:00", "IQ"), &rates::preset());
        assert_eq!((a.total, a.days[0].note.as_str(), a.days[0].name.as_str()), (11600, "Irak: Satz von Luxemburg", "Luxemburg"));
    }

    #[test]
    fn notes() {
        // no table for 2025
        let a = calculate(&trip("2025-02-03 06:00", "2025-02-03 20:00", "FR"), &rates::preset());
        assert_eq!((a.total, a.days[0].note.as_str()), (0, "Für diesen Tag ist kein Satz hinterlegt"));
        // 10.01. plus three months is 10.04.: until the 9th nothing to say
        assert!(calculate(&trip("2027-01-10 08:00", "2027-04-09 20:00", ""), &rates::preset()).notes.is_empty());
        assert_eq!(calculate(&trip("2027-01-10 08:00", "2027-04-10 20:00", ""), &rates::preset()).notes, ["Ab 10.04.2027 länger als drei Monate am selben Ort: Dreimonatsfrist prüfen"]);
    }

    fn all(trips: &[Trip]) -> Vec<Cents> {
        calculate_all(&trips.iter().collect::<Vec<_>>(), &rates::preset()).iter().map(|a| a.total).collect()
    }

    #[test]
    fn a_day_is_paid_once() {
        // the example of the letter of 22.12.2026: back from Strasbourg (44) and on to Copenhagen (53) on Tuesday,
        // breakfast in Strasbourg: only 53 - 20 % of 80 = 37
        let strasbourg = with(Trip { title: "Straßburg".into(), ..trip("2027-03-01 08:00", "2027-03-02 15:00", "FR") }, &[("2027-03-02", "b", None)]);
        let copenhagen = Trip { title: "Kopenhagen".into(), ..trip("2027-03-02 17:00", "2027-03-03 20:00", "DK") };
        let l = calculate_all(&[&strasbourg, &copenhagen], &rates::preset());
        assert_eq!((l[0].days[1].total, l[1].days[0].total), (0, 3700));
        assert_eq!(l[0].days[1].note, "Schon in „Kopenhagen“ enthalten");
        assert_eq!((l[0].total, l[1].total), (4400, 3700 + 5300));
        // somebody else's trip has nothing to do with it
        assert_eq!(all(&[strasbourg.clone(), Trip { person: "Q".into(), ..copenhagen }]), [4400 + 4400 - 1320, 5300 + 5300]);
    }

    #[test]
    fn short_trips_on_one_day_count_together() {
        // 5 h + 4 h = 9 h: once 14, for the longer one
        let (a, b) = (trip("2027-02-03 07:00", "2027-02-03 12:00", ""), trip("2027-02-03 14:00", "2027-02-03 18:00", ""));
        assert_eq!(all(&[a.clone(), b.clone()]), [1400, 0]);
        // 5 h + 3 h are not enough, and the same trip entered twice stays 5 h
        assert_eq!(all(&[a.clone(), trip("2027-02-03 14:00", "2027-02-03 17:00", "")]), [0, 0]);
        assert_eq!(all(&[a.clone(), a.clone()]), [0, 0]);
        // one long enough on its own, entered twice: once
        let long = trip("2027-02-03 07:00", "2027-02-03 18:00", "");
        assert_eq!(all(&[long.clone(), long]), [1400, 0]);
        // a night entered twice: 14 + 20, 14, and nothing more
        let night = with(trip("2027-02-03 07:00", "2027-02-04 18:00", ""), &[("2027-02-03", "n", None)]);
        assert_eq!(all(&[night.clone(), night]), [4800, 0]);
    }
}
