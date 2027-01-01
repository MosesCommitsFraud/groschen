//! Amounts and dates the way they are written in German. Every app and every export uses these.

use crate::receipt::Cents;
use chrono::{Datelike, NaiveDate, NaiveDateTime, Weekday};

/// Digits after the comma.
pub fn digits(currency: &str) -> u32 {
    match currency {
        "JPY" | "KRW" | "VND" | "CLP" | "ISK" => 0,
        "KWD" | "BHD" | "OMR" | "TND" | "JOD" => 3,
        _ => 2,
    }
}

/// "1.234,56" without the currency.
pub fn amount(v: Cents, currency: &str) -> String {
    let d = digits(currency);
    let unit = 10i64.pow(d);
    let (whole, rest) = (v.unsigned_abs() / unit as u64, v.unsigned_abs() % unit as u64);
    let s = whole.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if d > 0 {
        out.push_str(&format!(",{rest:0w$}", w = d as usize));
    }
    if v < 0 { format!("−{out}") } else { out }
}

/// "1.234,56 €", "99,00 CHF"; with a narrow space that does not break.
pub fn money(v: Cents, currency: &str) -> String {
    let sign = match currency {
        "" | "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        c => c,
    };
    format!("{}\u{a0}{sign}", amount(v, currency))
}

/// What somebody typed: "12,5", "1.234,56 €", "12.50", "-3". None when it is not an amount.
pub fn parse_amount(text: &str, currency: &str) -> Option<Cents> {
    let t: String = text.chars().filter(|c| !c.is_whitespace() && !matches!(c, '€' | '$' | '£' | '\u{a0}' | '\'')).collect();
    let t = t.trim_end_matches(|c: char| c.is_ascii_alphabetic()).trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let (neg, t) = match t.strip_prefix(['-', '−']) {
        Some(r) => (true, r),
        None => (false, t),
    };
    let t = t.strip_suffix(",-").or(t.strip_suffix(",–")).unwrap_or(t);
    // the last mark is the comma, unless it can only group thousands
    let mark = t.rfind([',', '.']).filter(|i| {
        let (c, after) = (t.as_bytes()[*i], t.len() - i - 1);
        let same = t.matches(c as char).count();
        let other = t.contains(if c == b',' { '.' } else { ',' });
        same == 1 && (other || after != 3 || c == b',' && digits(currency) == 3 || t[..*i].trim_start_matches('0').is_empty())
    });
    let (whole, rest) = match mark {
        Some(i) => (&t[..i], &t[i + 1..]),
        None => (t, ""),
    };
    // separators only stand before groups of three
    let mut groups = whole.split([',', '.']);
    let first = groups.next().unwrap_or("").len();
    if !groups.all(|g| g.len() == 3 && (1..=3).contains(&first)) {
        return None;
    }
    let whole: String = whole.chars().filter(|c| !matches!(c, ',' | '.')).collect();
    let d = digits(currency) as usize;
    if whole.is_empty() && rest.is_empty() || whole.len() > 12 || rest.len() > d || !whole.chars().chain(rest.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let v: i64 = format!("{}{rest:0<d$}", if whole.is_empty() { "0" } else { &whole }).parse().ok()?;
    Some(if neg { -v } else { v })
}

/// 1900 → "19 %", 550 → "5,5 %"
pub fn rate(r: u32) -> String {
    let (w, f) = (r / 100, r % 100);
    match f {
        0 => format!("{w}\u{a0}%"),
        f if f % 10 == 0 => format!("{w},{}\u{a0}%", f / 10),
        f => format!("{w},{f:02}\u{a0}%"),
    }
}

pub const MONTHS: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];

/// "03.02.2027"
pub fn date(d: NaiveDate) -> String {
    d.format("%d.%m.%Y").to_string()
}

/// "Mi, 3. Februar", with the year when it is not `today`'s.
pub fn day(d: NaiveDate, today: NaiveDate) -> String {
    let w = match d.weekday() {
        Weekday::Mon => "Mo",
        Weekday::Tue => "Di",
        Weekday::Wed => "Mi",
        Weekday::Thu => "Do",
        Weekday::Fri => "Fr",
        Weekday::Sat => "Sa",
        Weekday::Sun => "So",
    };
    let s = format!("{w}, {}. {}", d.day(), MONTHS[d.month0() as usize]);
    if d.year() == today.year() { s } else { format!("{s} {}", d.year()) }
}

/// "Februar 2027"
pub fn month(d: NaiveDate) -> String {
    format!("{} {}", MONTHS[d.month0() as usize], d.year())
}

/// "03.02.2027, 14:30"
pub fn time(t: NaiveDateTime) -> String {
    t.format("%d.%m.%Y, %H:%M").to_string()
}

/// "2,4 MB"
pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes}\u{a0}B"),
        1_000..1_000_000 => format!("{}\u{a0}KB", bytes / 1_000),
        1_000_000..1_000_000_000 => format!("{:.1}\u{a0}MB", bytes as f64 / 1e6).replace('.', ","),
        _ => format!("{:.1}\u{a0}GB", bytes as f64 / 1e9).replace('.', ","),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_amounts() {
        for (v, c, s) in [(0, "", "0,00\u{a0}€"), (123456789, "EUR", "1.234.567,89\u{a0}€"), (-5, "EUR", "−0,05\u{a0}€"), (1200, "JPY", "1.200\u{a0}JPY"), (100000, "CHF", "1.000,00\u{a0}CHF"), (1, "KWD", "0,001\u{a0}KWD")] {
            assert_eq!(money(v, c), s);
        }
        assert_eq!((rate(1900), rate(550), rate(1025)), ("19\u{a0}%".into(), "5,5\u{a0}%".into(), "10,25\u{a0}%".into()));
        assert_eq!((size(999), size(2_400_000)), ("999\u{a0}B".into(), "2,4\u{a0}MB".into()));
    }

    #[test]
    fn reads_what_people_type() {
        for (s, v) in [("12", 1200), ("12,5", 1250), ("12.50", 1250), ("1.234,56 €", 123456), ("1,234.56", 123456), ("1.234", 123400), ("-3", -300), ("12,-", 1200), (",99", 99), ("EUR 7,00", 700), ("1.234.567", 123456700), ("0.123", -1), ("", -1), ("abc", -1), ("1,2,3", -1), ("12,345", 1234500), ("1'234.50", 123450)] {
            assert_eq!(parse_amount(s, "EUR"), (v != -1).then_some(v), "{s}");
        }
        assert_eq!((parse_amount("1.200", "JPY"), parse_amount("0,125", "KWD")), (Some(1200), Some(125)));
        for v in [0, 1, 99, 100, 123456, -7, 99999999] {
            assert_eq!(parse_amount(&money(v, "EUR"), "EUR"), Some(v));
        }
    }

    #[test]
    fn writes_dates() {
        let d = NaiveDate::from_ymd_opt(2027, 2, 3).unwrap();
        let t = NaiveDate::from_ymd_opt(2028, 1, 1).unwrap();
        assert_eq!((date(d), day(d, d), day(d, t), month(d)), ("03.02.2027".into(), "Mi, 3. Februar".into(), "Mi, 3. Februar 2027".into(), "Februar 2027".into()));
    }
}
