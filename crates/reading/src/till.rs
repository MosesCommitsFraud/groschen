//! The signed code on German till receipts ("V0;…;Kassenbeleg-V1;Beleg^…").
//!
//! It holds the amounts as the till has booked them. The signature is not checked: whoever wants to cheat can print any
//! code, but a misread amount does not get past it.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, Weekday};
use groschen_model::receipt::Cents;

/// The rates of the five amounts, in the order the fiscal interface lays down.
pub const RATES: [u32; 5] = [1900, 700, 1070, 550, 0];

#[derive(Debug, Clone, PartialEq)]
pub struct Till {
    /// Including tax, for each of [`RATES`].
    pub amounts: [Cents; 5],
    pub gross: Cents,
    /// None when it was paid in more than one way.
    pub cash: Option<bool>,
    /// When it was finished, in Germany.
    pub time: Option<NaiveDateTime>,
}

/// None for codes of other kinds and for those that contradict themselves.
pub fn parse(code: &str) -> Option<Till> {
    let parts: Vec<&str> = code.trim().split(';').collect();
    if parts.len() < 8 || parts[0] != "V0" || parts[2] != "Kassenbeleg-V1" {
        return None;
    }
    let mut data = parts[3].split('^');
    // trainings, cancellations and orders are no receipts
    if data.next()? != "Beleg" {
        return None;
    }
    let amounts: Vec<Cents> = data.next()?.split('_').map(cents).collect::<Option<_>>()?;
    let amounts: [Cents; 5] = amounts.try_into().ok()?;
    let gross = amounts.iter().sum();
    let (mut paid, mut cash, mut card, mut foreign) = (0, false, false, false);
    for p in data.next().unwrap_or("").split('_').filter(|p| !p.is_empty()) {
        let mut p = p.split(':');
        paid += cents(p.next()?)?;
        match p.next()? {
            "Bar" => cash = true,
            "Unbar" => card = true,
            _ => return None,
        }
        foreign |= p.next().is_some_and(|c| c != "EUR");
    }
    if (cash || card) && !foreign && paid != gross {
        return None;
    }
    let time = [parts[7], parts[6]].iter().find_map(|t| at(t));
    Some(Till { amounts, gross, cash: (cash != card).then_some(cash), time })
}

/// "-1234.50", always with two digits.
fn cents(t: &str) -> Option<Cents> {
    let (w, f) = t.split_once('.')?;
    let neg = w.starts_with('-');
    let w = w.trim_start_matches('-');
    if f.len() != 2 || w.is_empty() || w.len() > 9 || !w.bytes().chain(f.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: Cents = format!("{w}{f}").parse().ok()?;
    Some(if neg { -v } else { v })
}

fn at(t: &str) -> Option<NaiveDateTime> {
    let utc = match t.parse::<i64>() {
        Ok(s) => DateTime::from_timestamp(s, 0)?,
        Err(_) => DateTime::parse_from_rfc3339(t).ok()?.to_utc(),
    };
    let t = utc.naive_utc();
    (t.year() > 2019).then(|| in_germany(t))
}

/// Summer time from the last Sunday of March to the last Sunday of October, both at 1:00 UTC.
pub fn in_germany(utc: NaiveDateTime) -> NaiveDateTime {
    let last_sunday = |m| {
        let d = NaiveDate::from_ymd_opt(utc.year(), m, 31).expect("both months have 31 days");
        let back = d.weekday().days_since(Weekday::Sun);
        (d - Duration::days(back.into())).and_hms_opt(1, 0, 0).expect("a valid time")
    };
    let summer = utc >= last_sunday(3) && utc < last_sunday(10);
    utc + Duration::hours(if summer { 2 } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use groschen_samples::till_code;

    #[test]
    fn reads_codes() {
        let t = parse(till_code("restaurant").unwrap()).unwrap();
        assert_eq!((t.amounts, t.gross, t.cash), ([1820, 7950, 0, 0, 730], 10500, Some(false)));
        assert_eq!(t.time.unwrap().to_string(), "2027-01-13 20:47:03");
        let c = |data: &str, t: &str| parse(&format!("V0;x;Kassenbeleg-V1;{data};1;2;{t};{t};a;b;c;d"));
        // after midnight in summer it is the next day
        let t = c("Beleg^0.00_10.00_0.00_0.00_0.00^5.00:Bar_5.00:Unbar", "2026-07-01T22:30:00.000Z").unwrap();
        assert_eq!((t.cash, t.time.unwrap().date()), (None, NaiveDate::from_ymd_opt(2026, 7, 2).unwrap()));
        assert_eq!(c("Beleg^-5.00_0.00_0.00_0.00_0.00^-5.00:Bar", "1767225600").unwrap().gross, -500);
        for bad in ["Beleg^1.00_0.00_0.00_0.00_0.00^2.00:Bar", "AVTraining^1.00_0.00_0.00_0.00_0.00^1.00:Bar", "Beleg^1.00^1.00:Bar", "Beleg^1,00_0.00_0.00_0.00_0.00^1.00:Bar", ""] {
            assert!(c(bad, "").is_none(), "{bad}");
        }
        assert!(parse("https://example.com").is_none());
    }
}
