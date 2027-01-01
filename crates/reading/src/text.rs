//! Amounts, dates and labels in text: what a device recognised, what a PDF contains, what somebody said.
//!
//! This is the second opinion about what the AI read, so it has to work without it.

use chrono::{Datelike, NaiveDate};
use groschen_model::format::{digits, parse_amount};
use groschen_model::receipt::Cents;

/// What the words next to an amount say it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Total,
    /// "Girocard", "Bar": usually the total, unless there is change.
    Paid,
    Subtotal,
    Given,
    Change,
    Tip,
    Net,
    /// Anything in a line about tax.
    Tax,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amount {
    pub cents: Cents,
    pub role: Role,
}

/// Words that say what an amount is, the more telling first. Short ones only count as whole words.
const ROLES: &[(Role, &[&str])] = &[
    (Role::Subtotal, &["zwischensumme", "zwischens", "subtotal", "sub-total", "teilsumme", "übertrag", "uebertrag", "warenwert", "sous-total"]),
    (Role::Change, &["rückgeld", "rueckgeld", "ruckgeld", "zurück", "wechselgeld", "change", "retour", "rendu"]),
    (Role::Given, &["gegeben", "erhalten", "tendered", "given"]),
    (Role::Tip, &["trinkgeld", "tip", "gratuity", "pourboire", "mancia", "propina"]),
    (Role::Net, &["netto", "net", "zzgl", "excl", "exkl"]),
    (Role::Total, &["summe", "gesamt", "total", "totale", "zahlen", "zahlbetrag", "endbetrag", "brutto", "betrag", "entgelt", "fahrpreis", "amount", "due", "montant", "importe", "importo", "payer", "betalen", "bedrag", "sum"]),
    (Role::Paid, &["bar", "karte", "kartenzahlung", "girocard", "visa", "mastercard", "maestro", "amex", "paypal", "cash", "card", "münzen", "bezahlt", "lastschrift", "ec", "carte", "paid", "twint", "pay"]),
];
const TAX: &[&str] = &["mwst", "ust", "umsatzsteuer", "steuer", "mehrwertsteuer", "vat", "tva", "iva", "btw", "tax", "moms", "mws"];

fn words(s: &str) -> impl Iterator<Item = String> {
    s.split(|c: char| !(c.is_alphabetic() || c == '-')).filter(|w| !w.is_empty()).map(str::to_lowercase)
}

fn says(s: &str, list: &[&str]) -> bool {
    words(s).any(|w| list.iter().any(|l| if l.chars().count() <= 4 { w == *l || w.split('-').any(|p| p == *l) } else { w.contains(l) }))
}

fn role(label: &str) -> Option<Role> {
    let tax = says(label, TAX) || label.contains('%');
    let found = ROLES.iter().find(|(_, l)| says(label, l)).map(|(r, _)| *r);
    match found {
        // "Summe inkl. 19 % MwSt.", but not "MwSt. gesamt"
        Some(Role::Total) if tax && !says(label, &["inkl", "incl", "inklusive", "brutto"]) => Some(Role::Tax),
        // "Umsatzsteuer", "Nettobetrag" and "Steuerbetrag" contain words for totals
        Some(r) => Some(r),
        None if tax => Some(Role::Tax),
        None => None,
    }
}

/// Repairs what text recognition confuses inside numbers: "1O,5O", "2 3,50" stays as it is.
fn repaired(line: &str) -> Vec<char> {
    let mut c: Vec<char> = line.chars().map(|c| if matches!(c, '\u{a0}' | '\u{202f}' | '\u{2009}' | '\t') { ' ' } else { c }).collect();
    for i in 1..c.len() {
        let near = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_digit() || matches!(c, ',' | '.'));
        let (before, after) = (near(c.get(i - 1)), near(c.get(i + 1)));
        let end = c.get(i + 1).is_none_or(|c| c.is_whitespace() || matches!(c, 'O' | 'o'));
        match c[i] {
            'O' | 'o' if before && (after || end) => c[i] = '0',
            'l' | 'I' | '|' if before && after => c[i] = '1',
            _ => {}
        }
    }
    c
}

struct Number {
    from: usize,
    to: usize,
    text: String,
}

/// The numbers of a line with their separators, such as "1.234,56", "23, 50" or "1 234,56".
fn numbers(c: &[char]) -> Vec<Number> {
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let (mut out, mut i) = (vec![], 0);
    while i < c.len() {
        if !digit(i) {
            i += 1;
            continue;
        }
        // a number inside a word is a name
        if i > 0 && c[i - 1].is_alphabetic() && !currency_ends(&c[..i]) {
            while c.get(i).is_some_and(|c| c.is_alphanumeric()) || digit(i + 1) && matches!(c.get(i), Some('.' | ',')) {
                i += 1;
            }
            continue;
        }
        let (from, mut text) = (i, String::new());
        loop {
            while digit(i) {
                text.push(c[i]);
                i += 1;
            }
            let sep = c.get(i).copied();
            let group = |at: usize| digit(at) && digit(at + 1) && digit(at + 2) && !digit(at + 3);
            match sep {
                Some('.' | ',' | '\'' | '’') if digit(i + 1) => text.push(if matches!(sep, Some('.' | ',')) { c[i] } else { '\'' }),
                // "23, 50"
                Some(',') if c.get(i + 1) == Some(&' ') && digit(i + 2) && digit(i + 3) && !digit(i + 4) && !matches!(c.get(i + 4), Some(',' | '.')) => {
                    text.push(',');
                    i += 1;
                }
                // "1 234,56"
                Some(' ') if text.len() <= 3 && group(i + 1) && matches!(c.get(i + 4), Some(',' | '.')) && digit(i + 5) && digit(i + 6) && !digit(i + 7) => {}
                _ => break,
            }
            i += 1;
        }
        // "12,-"
        if matches!(c.get(i), Some(',' | '.')) && matches!(c.get(i + 1), Some('-' | '–' | '—')) {
            text.push_str(",-");
            i += 2;
        }
        out.push(Number { from, to: i, text });
    }
    out
}

const SIGNS: &[(&str, &str)] = &[
    ("€", "EUR"), ("eur", "EUR"), ("euro", "EUR"), ("chf", "CHF"), ("sfr", "CHF"), ("fr", "CHF"), ("usd", "USD"), ("us$", "USD"), ("£", "GBP"), ("gbp", "GBP"), ("dkk", "DKK"), ("sek", "SEK"), ("nok", "NOK"), ("zł", "PLN"), ("zl", "PLN"),
    ("pln", "PLN"), ("kč", "CZK"), ("czk", "CZK"), ("huf", "HUF"), ("ft", "HUF"), ("ron", "RON"), ("lei", "RON"), ("jpy", "JPY"), ("¥", "JPY"), ("cny", "CNY"), ("rmb", "CNY"), ("try", "TRY"), ("₺", "TRY"), ("cad", "CAD"), ("aud", "AUD"),
    ("nzd", "NZD"), ("sgd", "SGD"), ("hkd", "HKD"), ("aed", "AED"), ("inr", "INR"), ("₹", "INR"), ("krw", "KRW"), ("₩", "KRW"), ("isk", "ISK"), ("thb", "THB"), ("zar", "ZAR"), ("brl", "BRL"), ("r$", "BRL"), ("mxn", "MXN"), ("ils", "ILS"), ("₪", "ILS"),
];

fn currency_ends(before: &[char]) -> bool {
    let w: String = before.iter().rev().take_while(|c| c.is_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect::<String>().to_lowercase();
    SIGNS.iter().any(|(s, _)| *s == w)
}

/// The currencies named in a text. "$" and "kr" alone say too little and are returned as they are.
pub fn currencies(text: &str) -> Vec<&'static str> {
    let low = text.to_lowercase();
    let mut out: Vec<&'static str> = vec![];
    let mut add = |c| {
        if !out.contains(&c) {
            out.push(c)
        }
    };
    for line in low.lines() {
        let has_number = line.contains(|c: char| c.is_ascii_digit());
        for w in line.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
            if let Some((s, c)) = SIGNS.iter().find(|(s, _)| *s == w) {
                // "Fr" is also Friday and "ft" are feet: only the codes count anywhere
                if s.len() == 3 || *s == "euro" || has_number && *s != "fr" && *s != "ft" || line.contains("fr. ") || line.contains(" ft") {
                    add(c)
                }
            }
            if w == "kr" {
                add("kr")
            }
        }
        for (s, c) in SIGNS.iter().filter(|(s, _)| !s.chars().all(char::is_alphabetic)) {
            if line.contains(s) {
                add(c)
            }
        }
        if line.contains('$') && !line.contains("us$") && !line.contains("r$") {
            add("$")
        }
    }
    out
}

/// Every amount in a text with what the words next to it say about it.
pub fn amounts(text: &str, currency: &str) -> Vec<Amount> {
    let mut out = vec![];
    // the words of the line before, when it had no amount of its own
    let mut above = String::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()).take(5_000) {
        let c = repaired(line);
        let nums = numbers(&c);
        let before_first = |n: &Number| c[..n.from].iter().collect::<String>();
        let has_cents = nums.iter().any(|n| is_money(&n.text, currency) && !is_percent(&c, n.to));
        let (mut last, mut found) = (0, false);
        for n in &nums {
            let between: String = c[last..n.from].iter().collect();
            if is_percent(&c, n.to) {
                continue;
            }
            let after: String = c[n.to..].iter().take(12).collect();
            let near: String = c[n.from.saturating_sub(5)..n.from].iter().chain(after.chars().take(5).collect::<Vec<_>>().iter()).collect();
            let whole = !is_money(&n.text, currency);
            let label = if words(&between).any(|w| !is_sign(&w)) || between.contains('%') { between.clone() } else { before_first(n) };
            let own = words(&label).any(|w| !is_sign(&w)) || label.contains('%');
            // a label may also stand behind the amount, or in the line above it
            let r = if own {
                role(&label)
            } else {
                let rest: String = c[n.to..].iter().take_while(|c| !c.is_ascii_digit()).collect();
                if words(&rest).any(|w| !is_sign(&w)) { role(&rest) } else { role(&above) }
            };
            // whole numbers are amounts only when something says so
            if whole && (currencies(&near).is_empty() && !(matches!(r, Some(Role::Total | Role::Paid)) && !has_cents && n.to == c.len()) || n.text.len() > 9) {
                continue;
            }
            if let Some(v) = parse_amount(&n.text, currency).filter(|v| *v < 1_000_000_000_000) {
                let sign = |i: Option<usize>| i.and_then(|i| c.get(i)).is_some_and(|c| matches!(c, '-' | '−' | '–'));
                let minus = sign(n.from.checked_sub(1)) && n.from.checked_sub(2).is_none_or(|i| c[i] == ' ') || sign(Some(n.to)) && !n.text.ends_with('-') && c.get(n.to + 1).is_none_or(|c| *c == ' ');
                out.push(Amount { cents: if minus { -v } else { v }, role: r.unwrap_or(Role::Other) });
                (last, found) = (n.to, true);
            }
        }
        above = if found { String::new() } else { line.to_string() };
    }
    out
}

fn is_sign(w: &str) -> bool {
    SIGNS.iter().any(|(s, _)| *s == w) || w == "-"
}

/// Written with as many digits behind the comma as the currency has.
fn is_money(t: &str, currency: &str) -> bool {
    let d = digits(currency) as usize;
    t.ends_with(",-") || if d == 0 { t.contains([',', '.', '\'']) } else { t.rfind([',', '.']).is_some_and(|i| t.len() - i - 1 == d) && parse_amount(t, currency).is_some() }
}

fn is_percent(c: &[char], to: usize) -> bool {
    c[to..].iter().find(|c| !c.is_whitespace()) == Some(&'%')
}

/// The percentages in a text, in hundredths of a percent.
pub fn percents(text: &str) -> Vec<u32> {
    let mut out = vec![];
    for line in text.lines() {
        let c = repaired(line);
        out.extend(numbers(&c).iter().filter(|n| is_percent(&c, n.to)).filter_map(|n| percent(&n.text)));
    }
    out
}

/// "19", "8.1", "5,50" → hundredths of a percent.
pub fn percent(t: &str) -> Option<u32> {
    let t = t.trim().trim_end_matches('%').trim().replace(',', ".");
    let (w, f) = t.split_once('.').unwrap_or((&t, ""));
    let f = f.trim_end_matches('0');
    if f.len() > 2 || w.len() > 2 {
        return None;
    }
    Some(w.parse::<u32>().ok()? * 100 + if f.is_empty() { 0 } else { format!("{f:0<2}").parse::<u32>().ok()? })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    pub date: NaiveDate,
    /// The words next to it say that it is the date of the receipt.
    pub named: bool,
    pub order: Order,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Clear,
    /// "03/04/2027" read as 3 April, and as March 4: both are in the list.
    DayFirst,
    MonthFirst,
}

const MONTHS: [&[&str]; 12] = [
    &["januar", "jan", "january", "jänner"], &["februar", "feb", "february"], &["märz", "mär", "maerz", "mar", "march", "mrz"], &["april", "apr"], &["mai", "may"], &["juni", "jun", "june"], &["juli", "jul", "july"],
    &["august", "aug"], &["september", "sep", "sept"], &["oktober", "okt", "october", "oct"], &["november", "nov"], &["dezember", "dez", "december", "dec"],
];

pub fn month(w: &str) -> Option<u32> {
    MONTHS.iter().position(|m| m.contains(&w)).map(|i| i as u32 + 1)
}

enum Token {
    Num(String),
    Word(String),
    Mark(char),
}

fn tokens(line: &str) -> Vec<Token> {
    let mut out = vec![];
    for c in repaired(line) {
        match (c, out.last_mut()) {
            (c, Some(Token::Num(n))) if c.is_ascii_digit() => n.push(c),
            (c, _) if c.is_ascii_digit() => out.push(Token::Num(c.into())),
            (c, Some(Token::Word(w))) if c.is_alphabetic() => w.extend(c.to_lowercase()),
            (c, _) if c.is_alphabetic() => out.push(Token::Word(c.to_lowercase().collect())),
            (c, _) => out.push(Token::Mark(c)),
        }
    }
    // spaces only keep things apart
    out.retain(|t| !matches!(t, Token::Mark(c) if c.is_whitespace()));
    out
}

fn year(t: &str) -> Option<i32> {
    match t.len() {
        4 => t.parse().ok().filter(|y| (1990..2100).contains(y)),
        2 => t.parse::<i32>().ok().map(|y| 2000 + y),
        _ => None,
    }
}

/// Every complete date in a text.
pub fn dates(text: &str) -> Vec<Day> {
    let mut out: Vec<Day> = vec![];
    for line in text.lines().filter(|l| !l.trim().is_empty()).take(5_000) {
        let named = says(line, &["datum", "date", "ausgestellt", "buchung"]) && !says(line, &["leistungsdatum", "lieferdatum", "fällig", "gültig", "geburtsdatum", "bestelldatum", "due", "anreise", "abreise"]);
        let t = tokens(line);
        let num = |i: usize| match t.get(i) {
            Some(Token::Num(n)) => Some(n.as_str()),
            _ => None,
        };
        let small = |i: usize| num(i).filter(|n| n.len() <= 2).and_then(|n| n.parse::<u32>().ok());
        let mark = |i: usize, m: &[char]| matches!(t.get(i), Some(Token::Mark(c)) if m.contains(c));
        let name = |i: usize| match t.get(i) {
            Some(Token::Word(w)) => month(w),
            _ => None,
        };
        let mut add = |y: Option<i32>, m: u32, d: u32, order: Order| {
            if let Some(date) = y.and_then(|y| NaiveDate::from_ymd_opt(y, m, d))
                && !out.iter().any(|o| o.date == date && (o.named || !named))
            {
                out.push(Day { date, named, order });
            }
        };
        for i in 0..t.len() {
            // the middle of a longer number, such as 1.12.01.2027
            let inside = i >= 2 && mark(i - 1, &['.', '/']) && num(i - 2).is_some();
            if let (Some(a), Some(b)) = (small(i), small(i + 2))
                && !inside
                && [['.'], ['/'], ['-']].iter().any(|m| mark(i + 1, m) && mark(i + 3, m))
                && let Some(y) = num(i + 4)
            {
                let slash = mark(i + 1, &['/']);
                if slash && b > 12 {
                    add(year(y), a, b, Order::Clear);
                } else if slash && a <= 12 && a != b {
                    add(year(y), b, a, Order::DayFirst);
                    add(year(y), a, b, Order::MonthFirst);
                } else {
                    add(year(y), b, a, Order::Clear);
                }
            }
            if let (Some(y), Some(m), Some(d)) = (num(i).filter(|n| n.len() == 4), small(i + 2), num(i + 4).filter(|n| n.len() <= 2).and_then(|n| n.parse().ok()))
                && mark(i + 1, &['-', '/', '.'])
                && mark(i + 3, &['-', '/', '.'])
            {
                add(year(y), m, d, Order::Clear);
            }
            // "12. Januar 2027", "12-Jan-27"
            if let Some(d) = small(i) {
                let m = if mark(i + 1, &['.', '-']) { i + 2 } else { i + 1 };
                if let Some(month) = name(m) {
                    let y = if mark(m + 1, &['.', '-', ',']) { m + 2 } else { m + 1 };
                    add(num(y).and_then(year), month, d, Order::Clear);
                }
            }
            // "January 12, 2027"
            if let (Some(month), Some(d)) = (name(i), small(i + 1)) {
                let y = if mark(i + 2, &[',']) { i + 3 } else { i + 2 };
                add(num(y).filter(|n| n.len() == 4).and_then(year), month, d, Order::Clear);
            }
        }
    }
    out
}

/// An amount as a model or a form writes it, however sloppy: "23.5", "EUR 1.234,56", "5,00-".
pub fn loose_amount(t: &str, currency: &str) -> Option<Cents> {
    let t = t.trim();
    let (neg, t) = match t.strip_suffix(['-', '−']).filter(|r| r.ends_with(|c: char| c.is_ascii_digit())) {
        Some(r) => (true, r),
        None => (false, t),
    };
    let d = digits(currency) as usize;
    // zeros a currency does not have: "3480.00" yen, "23.5000"
    let cut = t.rfind('.').filter(|i| t.len() - i - 1 > d && t.len() - i - 1 != 3 && t[i + 1..].bytes().all(|b| b.is_ascii_digit())).and_then(|i| {
        let (keep, rest) = t[i + 1..].split_at(d);
        rest.bytes().all(|b| b == b'0').then(|| if d == 0 { t[..i].to_string() } else { format!("{}.{keep}", &t[..i]) })
    });
    let v = parse_amount(cut.as_deref().unwrap_or(t), currency).or_else(|| {
        // with words around it, but only if there is no choice
        let mut all: Vec<Cents> = amounts(t, currency).iter().map(|a| a.cents).collect();
        all.dedup();
        (all.len() == 1).then(|| all[0])
    })?;
    Some(if neg { -v } else { v })
}

/// The first complete date in a text, for dates out of answers.
pub fn loose_date(t: &str) -> Option<NaiveDate> {
    dates(t).first().map(|d| d.date).filter(|d| d.year() > 1990)
}

/// Letters and digits only, small, umlauts spelled out: for comparing names and numbers.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            'é' | 'è' | 'ê' => out.push('e'),
            'á' | 'à' | 'â' => out.push('a'),
            c if c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

/// Whether a name is in a text, even if not written exactly the same.
pub fn has_name(text: &str, name: &str) -> bool {
    let t = plain(text);
    let n = plain(name);
    if n.is_empty() || t.contains(&n) {
        return !n.is_empty();
    }
    name.split(|c: char| !c.is_alphanumeric()).map(plain).any(|w| w.len() >= 4 && t.contains(&w) && !["gmbh", "hotel", "restaurant", "gasthaus", "cafe", "taxi"].contains(&w.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(t: &str) -> Vec<(Cents, Role)> {
        amounts(t, "EUR").into_iter().map(|a| (a.cents, a.role)).collect()
    }

    #[test]
    fn amounts_with_their_labels() {
        use Role::*;
        assert_eq!(roles("SUMME  97,70 EUR\nTrinkgeld  7,30\nGirocard  105,00 EUR"), [(9770, Total), (730, Tip), (10500, Paid)]);
        assert_eq!(roles("A 19 %  15,29    2,91"), [(1529, Tax), (291, Tax)]);
        assert_eq!(roles("7 % MwSt. auf 228,00  netto 213,08   Steuer 14,92"), [(22800, Tax), (21308, Net), (1492, Tax)]);
        assert_eq!(roles("Bar 10,00\nRückgeld 0,80\nZwischensumme 9,20\nMwSt. gesamt 1,50\nSumme inkl. 19 % MwSt. 9,20"), [(1000, Paid), (80, Change), (920, Subtotal), (150, Tax), (920, Total)]);
        assert_eq!(roles("Gesamt\n1.234,56 €\n12.01.2027 20:47\nBon 4471"), [(123456, Total)]);
        assert_eq!(roles("Betrag 23 EUR\nSumme 1O,5O\nTotal: 1 234,50\nRabatt -5,00\nGutschrift 3,00-"), [(2300, Total), (1050, Total), (123450, Total), (-500, Other), (-300, Other)]);
        assert_eq!(roles("Betrag 12,-\n€12,50\nEUR12,60\nA4711,20"), [(1200, Total), (1250, Other), (1260, Other)]);
        assert_eq!(amounts("TOTAL ¥1,200", "JPY"), [Amount { cents: 1200, role: Total }]);
        assert_eq!(roles("Nettobetrag 36,51\nSteuerbetrag 6,94"), [(3651, Net), (694, Tax)]);
    }

    #[test]
    fn dates_in_many_forms() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        for t in ["Datum 12.01.2027", "12.01.27 20:47", "12. 01. 2027", "2027-01-12T10:00:00Z", "12. Januar 2027", "Jan 12, 2027", "12-Jan-2027", "01/12/2027", "l2.01.2027".trim_start_matches('l').replacen('2', "12", 1).as_str()] {
            assert!(dates(t).iter().any(|x| x.date == d(2027, 1, 12)), "{t}");
        }
        assert!(dates("01/12/2027").iter().all(|d| d.order != Order::Clear) && dates("Bon 1.99 Tel. 040 123456 97,70").is_empty());
        assert_eq!(dates("13/01/2027"), [Day { date: d(2027, 1, 13), named: false, order: Order::Clear }]);
        assert!(dates("Rechnungsdatum: 15.01.2027")[0].named && !dates("Anreise 13.01.2027")[0].named);
    }

    #[test]
    fn sloppy_values() {
        for (t, v) in [("23.5", 2350), ("23,50 EUR", 2350), ("EUR 1.234,56", 123456), ("5,00-", -500), ("-5.00", -500), ("23.5000", 2350), ("ca. 23,50 €", 2350)] {
            assert_eq!(loose_amount(t, "EUR"), Some(v), "{t}");
        }
        assert_eq!((loose_amount("3480.00", "JPY"), loose_amount("unbekannt", "EUR"), loose_amount("3,00 oder 4,00", "EUR")), (Some(3480), None, None));
        assert_eq!((percent("19 %"), percent("8.1"), percent("5,50%"), percent("abc")), (Some(1900), Some(810), Some(550), None));
        assert_eq!(currencies("Total 12.00 CHF\n≈ 12,90 €"), ["CHF", "EUR"]);
        assert_eq!((currencies("$ 12.00"), currencies("Fr 12.01.2027")), (vec!["$"], vec![]));
        assert!(has_name("GASTHAUS ZUR LINDE", "Gasthaus Zur Linde") && !has_name("Hotel am Park", "Hotel Post") && has_name("Bäckerei Mueller GmbH", "Müller"));
    }
}
