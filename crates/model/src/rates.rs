//! What the tax office accepts per day and night: the preset table and how to find a place in it.
//!
//! The numbers come from the letters of the finance ministry, see `data/rates.py`.

use crate::trip::Rate;
use chrono::{Datelike, NaiveDate};
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

/// At home. Trips and days have it unless somebody chooses another place.
pub const DOMESTIC: &str = "";
/// Stands for every country that is not in the table.
const ANY: &str = "LU";

const TABLES: [(i32, &str); 2] = [(2026, include_str!("../data/rates-2026.tsv")), (2027, include_str!("../data/rates-2027.tsv"))];

/// Countries and territories without rates of their own, with the place whose rates they have.
static LIKE: LazyLock<BTreeMap<&str, (&str, &str)>> = LazyLock::new(|| lines(include_str!("../data/places.tsv")).filter_map(|c| Some((*c.first()?, (*c.get(1)?, *c.get(2)?)))).collect());

fn lines(table: &str) -> impl Iterator<Item = Vec<&str>> {
    table.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| l.split('\t').collect())
}

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).expect("a day that exists")
}

/// What a new server starts with.
pub fn preset() -> Vec<Rate> {
    // § 9 Abs. 4a EStG since 2020, R 9.7 Abs. 3 LStR
    let mut all = vec![Rate { place: DOMESTIC.into(), name: "Deutschland".into(), from: day(2020, 1, 1), until: None, full: 2800, part: 1400, night: 2000 }];
    for (i, (year, table)) in TABLES.iter().enumerate() {
        // the newest applies until somebody enters a newer one
        let until = (i + 1 < TABLES.len()).then(|| day(*year, 12, 31));
        for c in lines(table) {
            let euro = |i: usize| c[i].parse::<i64>().expect("a number in the table") * 100;
            all.push(Rate { place: c[0].into(), name: c[1].into(), from: day(*year, 1, 1), until, full: euro(2), part: euro(3), night: euro(4) });
        }
    }
    all
}

/// The rate that applies somewhere on a day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found<'a> {
    pub rate: &'a Rate,
    /// The place has none of its own and another one's applies, as the letters lay down.
    pub stands_in: bool,
}

/// The place itself, else the country of the city, else the country a territory belongs to, else Luxembourg.
/// None when the table does not reach that day.
pub fn find<'a>(rates: &'a [Rate], place: &str, on: NaiveDate) -> Option<Found<'a>> {
    let at = |place: &str| rates.iter().filter(|r| r.place == place && r.from <= on && r.until.is_none_or(|u| on <= u)).max_by_key(|r| r.from);
    if is_domestic(place) {
        return at(DOMESTIC).map(|rate| Found { rate, stands_in: false });
    }
    if let Some(rate) = at(place) {
        return Some(Found { rate, stands_in: false });
    }
    let country = place.split('-').next().unwrap_or(place);
    let like = LIKE.get(country).map_or(ANY, |(_, like)| like);
    [country, like, ANY].into_iter().find_map(at).map(|rate| Found { rate, stands_in: true })
}

pub fn is_domestic(place: &str) -> bool {
    matches!(place, DOMESTIC | "DE")
}

/// "Frankreich – Paris". A place nobody knows is shown by its key.
pub fn name<'a>(rates: &'a [Rate], place: &'a str) -> &'a str {
    if is_domestic(place) {
        return "Deutschland";
    }
    rates.iter().filter(|r| r.place == place).max_by_key(|r| r.from).map(|r| r.name.as_str()).or_else(|| LIKE.get(place).map(|(n, _)| *n)).unwrap_or(place)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// For [`crate::Trip::rate`] and [`crate::Day::rate`].
    pub id: String,
    pub name: String,
}

/// Everything there is to choose from on a day: Germany first, then by name, a country before its cities.
pub fn places(rates: &[Rate], on: NaiveDate) -> Vec<Place> {
    let mut map: HashMap<&str, &str> = LIKE.iter().map(|(id, (name, _))| (*id, *name)).collect();
    map.extend(rates.iter().filter(|r| r.from <= on && r.until.is_none_or(|u| on <= u)).map(|r| (r.place.as_str(), r.name.as_str())));
    map.remove("DE");
    map.insert(DOMESTIC, "Deutschland");
    let mut all: Vec<_> = map.into_iter().map(|(id, name)| Place { id: id.into(), name: name.into() }).collect();
    all.sort_by_cached_key(|p| (!p.id.is_empty(), sort_key(&p.name)));
    all
}

/// As in a German index: Ä like A.
fn sort_key(name: &str) -> String {
    name.to_lowercase().chars().map(|c| match c {
        'ä' | 'å' | 'ã' => 'a',
        'ö' | 'ô' => 'o',
        'ü' => 'u',
        'é' => 'e',
        'ç' => 'c',
        // before every letter, so that a country stands before its cities
        '–' => ' ',
        c => c,
    }).collect()
}

/// Whether the preset foreign rates are out of date on a day, for a reminder to enter new ones.
pub fn is_outdated(rates: &[Rate], on: NaiveDate) -> bool {
    rates.iter().filter(|r| !is_domestic(&r.place)).map(|r| r.from.year()).max().is_some_and(|y| y < on.year())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn newest() -> NaiveDate {
        day(TABLES[TABLES.len() - 1].0 + 1, 1, 1)
    }

    fn at(place: &str, y: i32) -> (i64, i64, i64, String) {
        let all = preset();
        let f = find(&all, place, day(y, 6, 1)).unwrap();
        (f.rate.full / 100, f.rate.part / 100, f.rate.night / 100, f.rate.name.clone())
    }

    #[test]
    fn the_table_is_whole() {
        let all = preset();
        // counted in the letters: 214 lines with amounts for 2026, 209 for 2027, and Germany
        assert_eq!((all.iter().filter(|r| r.from.year() == 2026).count(), all.iter().filter(|r| r.from.year() == 2027).count(), all.len()), (214, 209, 424));
        for r in &all {
            // 120 % and 80 % of the same whole amount, rounded up, have to be possible for every pair
            let (full, part) = (r.full / 100, r.part / 100);
            assert!(r.place.is_empty() || (10..100).any(|t: i64| (t * 120 + 99) / 100 == full && (t * 80 + 99) / 100 == part), "{r:?}");
            assert!(r.night >= 2000 && !r.name.is_empty());
            assert_eq!(all.iter().filter(|o| (&o.place, o.from) == (&r.place, r.from)).count(), 1, "{r:?}");
        }
    }

    /// Typed from the letters by hand.
    #[test]
    fn samples_from_the_letters() {
        for (place, y, full, part, night, name) in [
            ("FR", 2027, 66, 44, 214, "Frankreich"),
            ("FR", 2026, 53, 36, 105, "Frankreich"),
            ("FR-PARIS", 2026, 58, 39, 159, "Frankreich – Paris und Umgebung"),
            ("US-NEW-YORK", 2027, 87, 58, 415, "USA – New York"),
            ("US", 2027, 57, 38, 209, "USA"),
            ("DK", 2027, 80, 53, 217, "Dänemark"),
            ("CH-GENF", 2027, 70, 47, 197, "Schweiz – Genf"),
            ("GB", 2027, 86, 57, 286, "Großbritannien"),
            ("GB-LONDON", 2026, 66, 44, 163, "Großbritannien – London"),
            ("LU", 2027, 50, 33, 242, "Luxemburg"),
            ("", 2027, 28, 14, 20, "Deutschland"),
            ("DE", 2026, 28, 14, 20, "Deutschland"),
        ] {
            assert_eq!(at(place, y), (full, part, night, name.into()), "{place} {y}");
        }
    }

    #[test]
    fn places_without_rates_have_somebody_elses() {
        // no longer listed in 2027, so the country applies
        assert_eq!((at("FR-PARIS", 2027).3, at("GB-LONDON", 2027).0), ("Frankreich".into(), 86));
        // territories, by name in the letters, not listed, unknown
        assert_eq!(["GL", "RE", "MO", "FM", "GD", "IQ", "XX"].map(|p| at(p, 2027).3), ["Dänemark", "Frankreich", "China", "Philippinen", "Trinidad und Tobago", "Luxemburg", "Luxemburg"]);
        let all = preset();
        assert!(find(&all, "IQ", day(2027, 1, 1)).unwrap().stands_in && !find(&all, "FR", day(2027, 1, 1)).unwrap().stands_in);
        assert_eq!(find(&all, "FR", day(2025, 12, 31)), None);
        assert_eq!((name(&all, "IQ"), name(&all, "FR-PARIS"), name(&all, "XX")), ("Irak", "Frankreich – Paris und Umgebung", "XX"));
        for (id, (_, like)) in LIKE.iter() {
            assert!(!all.iter().any(|r| r.place == *id) && all.iter().any(|r| r.place == *like && r.until.is_none()), "{id}");
        }
    }

    #[test]
    fn what_there_is_to_choose() {
        let l = places(&preset(), day(2027, 3, 1));
        let at = |id: &str| l.iter().position(|p| p.id == id);
        assert_eq!((l.len(), at(""), l[1].name.as_str(), l[2].name.as_str()), (1 + 209 + LIKE.len(), Some(0), "Afghanistan", "Ägypten"));
        assert!(at("US") < at("US-ATLANTA") && at("US-WASHINGTON") < at("UZ") && at("FR-PARIS").is_none() && at("GL").is_some());
    }

    #[test]
    fn a_newer_rate_wins_and_old_ones_are_noticed() {
        let mut all = preset();
        assert!(!is_outdated(&all, day(2027, 12, 31)) && is_outdated(&all, newest()));
        all.push(Rate { place: "FR".into(), name: "Frankreich".into(), from: newest(), until: None, full: 7000, part: 4700, night: 20000 });
        assert_eq!((find(&all, "FR", newest()).unwrap().rate.full, find(&all, "FR", day(2027, 12, 31)).unwrap().rate.full), (7000, 6600));
        assert!(!is_outdated(&all, newest()));
    }
}
