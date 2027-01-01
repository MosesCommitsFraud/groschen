//! Amounts and days in something that was said: "Taxi zum Kunden, 23 Euro 50, bar, gestern".

use crate::text;
use chrono::{Datelike, Duration, NaiveDate};
use groschen_model::receipt::Cents;

#[derive(Debug, Default, PartialEq)]
pub struct Said {
    /// In the order they were said, without repetitions.
    pub amounts: Vec<Cents>,
    pub date: Option<NaiveDate>,
    /// A day was mentioned, but not clearly enough.
    pub vague: bool,
    /// Another currency than the euro was named.
    pub foreign: bool,
}

const ONES: [&str; 20] = [
    "null", "ein", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf", "dreizehn", "vierzehn", "fünfzehn", "sechzehn", "siebzehn", "achtzehn", "neunzehn",
];
const TENS: [&str; 8] = ["zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig"];

/// "dreiundzwanzig" → 23, "zweihundertfünfzig" → 250; also digits.
pub fn number(w: &str) -> Option<i64> {
    if !w.is_empty() && w.len() <= 7 && w.bytes().all(|b| b.is_ascii_digit()) {
        return w.parse().ok();
    }
    let w = w.to_lowercase().replace("dreissig", "dreißig").replace("fuenf", "fünf").replace("zwoelf", "zwölf");
    let big = |name: &str, unit: i64| {
        let (a, b) = w.split_once(name)?;
        let a = if a.is_empty() { 1 } else { number(a).filter(|a| *a < unit)? };
        let b = b.strip_prefix("und").unwrap_or(b);
        Some(a * unit + if b.is_empty() { 0 } else { number(b).filter(|b| *b < unit)? })
    };
    if let Some(v) = big("tausend", 1000).or_else(|| big("hundert", 100)) {
        return Some(v);
    }
    if let Some(i) = ONES.iter().position(|o| *o == w || *o == "ein" && (w == "eins" || w == "eine" || w == "einen")) {
        return Some(i as i64);
    }
    TENS.iter().enumerate().find_map(|(i, t)| {
        let rest = w.strip_suffix(t)?;
        let tens = (i as i64 + 2) * 10;
        if rest.is_empty() {
            return Some(tens);
        }
        ONES[1..10].iter().position(|o| Some(*o) == rest.strip_suffix("und")).map(|o| tens + o as i64 + 1)
    })
}

const WEEKDAYS: [&str; 7] = ["montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag"];

/// `day`: when it was said.
pub fn listen(spoken: &str, day: NaiveDate) -> Said {
    let mut out = Said::default();
    let low = spoken.to_lowercase();
    let mut add = |v: Cents| {
        if v > 0 && !out.amounts.contains(&v) {
            out.amounts.push(v);
        }
    };
    // "23,50 Euro" and "23,50" without anything
    let w: Vec<String> = low.split(|c: char| c.is_whitespace() || matches!(c, ';' | '!' | '?' | '(' | ')')).map(|w| w.trim_matches(|c: char| matches!(c, '.' | ',' | ':' | '"' | '„' | '“')).to_string()).filter(|w| !w.is_empty()).collect();
    let unit = |w: &str| matches!(w, "euro" | "euros" | "eur" | "€" | "franken" | "chf" | "dollar" | "usd" | "pfund" | "gbp" | "kronen" | "zloty");
    let mut i = 0;
    while i < w.len() {
        let next = w.get(i + 1).map(String::as_str).unwrap_or("");
        let mut value = w[i].as_str();
        let glued = value.strip_suffix('€').filter(|v| !v.is_empty());
        value = glued.unwrap_or(value);
        let whole = number(value);
        let with_cents = value.contains([',', '.']).then(|| text::loose_amount(value, "EUR")).flatten().filter(|_| text::dates(&w[i]).is_empty() && !value.ends_with('.') && value.matches(['.', ',']).count() <= 2);
        if glued.is_some() || unit(next) {
            if let Some(v) = with_cents {
                add(v);
            } else if let Some(e) = whole {
                // "23 Euro 50", "23 Euro und 50 Cent"
                let mut at = i + if glued.is_some() { 1 } else { 2 };
                if w.get(at).is_some_and(|w| w == "und") {
                    at += 1;
                }
                let cents = w.get(at).and_then(|w| number(w)).filter(|c| *c < 100 && !w.get(at + 1).is_some_and(|n| unit(n)));
                let named = w.get(at + 1).is_some_and(|w| w == "cent");
                let straight = at == i + if glued.is_some() { 1 } else { 2 };
                // "23 Euro 5" are five cents only when somebody says so
                let c = cents.filter(|c| named || straight && *c >= 10);
                add(e * 100 + c.unwrap_or(0));
                if c.is_some() {
                    i = at;
                }
            }
        } else if let Some(v) = with_cents.filter(|_| value.split([',', '.']).next_back().is_some_and(|f| f.len() == 2) && !matches!(next, "uhr" | "km" | "kilometer" | "prozent" | "%" | "liter")) {
            add(v);
        }
        i += 1;
    }
    out.foreign = w.iter().any(|w| unit(w) && !matches!(w.as_str(), "euro" | "euros" | "eur" | "€")) || low.contains('$') || low.contains('£');

    let has = |s: &str| w.iter().any(|w| w == s);
    let mut days: Vec<NaiveDate> = vec![];
    for (name, back) in [("heute", 0), ("vorhin", 0), ("gestern", 1), ("vorgestern", 2)] {
        if has(name) {
            days.push(day - Duration::days(back));
        }
    }
    for (i, name) in WEEKDAYS.iter().enumerate() {
        let Some(at) = w.iter().position(|w| w == name || name == &"samstag" && w == "sonnabend") else { continue };
        // the last one before today; "letzte Woche" could be another
        let back = (day.weekday().num_days_from_monday() as i64 - i as i64).rem_euclid(7);
        days.push(day - Duration::days(if back == 0 && !has("heute") { 7 } else { back }));
        out.vague |= low.contains("woche") || at > 0 && w[at - 1].starts_with("vorletzt");
    }
    days.extend(text::dates(spoken).iter().map(|d| d.date));
    // "am 3. Januar", "am 3.1.", "vor drei Tagen"
    for i in 0..w.len() {
        let n = number(&w[i]);
        let next = w.get(i + 1).map(String::as_str).unwrap_or("");
        if let (Some(d), Some(m)) = (n.filter(|n| (1..=31).contains(n)), text::month(next)) {
            let years = w.get(i + 2).is_some_and(|y| y.len() == 4 && number(y).is_some());
            if !years {
                days.extend(latest(m, d as u32, day));
            }
        }
        if let Some((d, m)) = w[i].split_once('.')
            && !m.contains('.')
            && low.contains(&format!("{}.", w[i]))
            && let (Ok(d), Ok(m)) = (d.parse(), m.parse())
        {
            days.extend(latest(m, d, day));
        }
        if let Some(n) = n.filter(|n| *n < 400)
            && i > 0
            && w[i - 1] == "vor"
            && matches!(next, "tag" | "tagen")
        {
            days.push(day - Duration::days(n));
        }
    }
    days.sort();
    days.dedup();
    out.vague |= days.len() > 1 || low.contains("letzte woche") || low.contains("letzten monat");
    out.date = (days.len() == 1 && !out.vague).then(|| days[0]);
    out
}

/// The last time there was this day.
fn latest(m: u32, d: u32, today: NaiveDate) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(today.year(), m, d).filter(|x| *x <= today).or_else(|| NaiveDate::from_ymd_opt(today.year() - 1, m, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_numbers() {
        for (w, n) in [("dreiundzwanzig", 23), ("zwölf", 12), ("hundert", 100), ("zweihundertfünfzig", 250), ("eintausendzweihundertdreiunddreißig", 1233), ("47", 47), ("einundzwanzig", 21), ("siebzig", 70), ("hunderteins", 101)] {
            assert_eq!(number(w), Some(n), "{w}");
        }
        for w in ["", "taxi", "undzwanzig", "einundeins", "hunderthundert"] {
            assert_eq!(number(w), None, "{w}");
        }
    }

    #[test]
    fn what_was_said() {
        // a Thursday
        let day = NaiveDate::from_ymd_opt(2027, 1, 14).unwrap();
        let d = |n| NaiveDate::from_ymd_opt(2027, 1, n);
        for (t, amounts, date) in [
            ("Taxi vom Bahnhof zum Kunden, 23 Euro 50, bar, gestern", vec![2350], d(13)),
            ("Parken zwölf Euro am Dienstag", vec![1200], d(12)),
            ("23,50 Euro Taxi vorgestern", vec![2350], d(12)),
            ("20 Euro plus 3 Euro Trinkgeld, heute", vec![2000, 300], d(14)),
            ("dreiundzwanzig Euro und fünf Cent am 3. Januar", vec![2305], d(3)),
            ("Brötchen 4,20 am 11.1.", vec![420], d(11)),
            ("Hotel 1.250 € am 12.01.2027", vec![125000], d(12)),
            ("Bus 23 kostet 4 Euro, um 18.30 Uhr", vec![400], None),
            ("Essen 30 Euro letzte Woche Montag", vec![3000], None),
            ("Am Donnerstag 5 Euro", vec![500], d(7)),
            ("vor drei Tagen 8€", vec![800], d(11)),
        ] {
            let s = listen(t, day);
            assert_eq!((s.amounts, s.date), (amounts, date), "{t}");
        }
        assert!(listen("100 Franken", day).foreign && !listen("100 Euro", day).foreign);
    }
}
