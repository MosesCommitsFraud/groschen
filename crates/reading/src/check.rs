//! Whether to believe what the AI read. Nothing here trusts a value because a model is sure of it: an amount passes
//! without a mark only when the text, the code of the till or an electronic invoice shows the same one as the total.

use crate::ask::{self, Answer, Part};
use crate::text::{self, Amount, Order, Role};
use crate::till::{RATES, Till};
use crate::xml::Invoice;
use crate::{Context, rates};
use chrono::{Datelike, NaiveDate};
use groschen_model::format;
use groschen_model::receipt::{Cents, Field, Fields, Payment, Source, Tax};
use groschen_model::{Mark, Receipt};
use std::collections::BTreeMap;

const UNREADABLE: &str = "Nicht lesbar";
const NOT_THERE: &str = "Steht so nicht auf dem Beleg";
const NOT_SAID: &str = "Wurde so nicht gesagt";
const NOT_TOTAL: &str = "Ist vielleicht nicht der Endbetrag";
const SEVERAL: &str = "Auf dem Beleg stehen mehrere Summen";
const NO_SUM: &str = "Summe und Steuer passen nicht zusammen";
const UNSURE: &str = "Schlecht lesbar";
const COMPARE: &str = "Bitte mit dem Beleg vergleichen";

/// The text there is to compare with, and how good it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paper {
    pub text: String,
    pub origin: Origin,
    /// The AI has seen the picture, and the text comes from somewhere else: two readings that do not know each other.
    pub independent: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    Nothing,
    /// Only the lines with numbers, copied by the AI in a second look.
    Copied,
    /// By the text recognition of a device.
    Recognised,
    /// The characters of a PDF.
    Printed,
}

/// Values with their marks, and what to ask the AI about once more.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Judged {
    pub fields: Fields,
    pub marks: BTreeMap<Field, Mark>,
    pub wrong: Vec<(Field, String)>,
    /// The code of the till says the same.
    pub confirmed: bool,
}

impl Judged {
    fn mark(&mut self, f: Field, source: Source, doubt: &str) {
        let m = self.marks.entry(f).or_default();
        m.source = source;
        // the first reason is the most telling one
        if m.doubt.is_empty() {
            m.doubt = doubt.into();
        }
    }

    fn doubt(&mut self, f: Field, doubt: &str, ask: impl Into<String>) {
        self.mark(f, Source::Ai, doubt);
        self.wrong.push((f, ask.into()));
    }

    /// Only the AI has seen the total. It may misread the same place twice, so a person has to look.
    pub fn only_seen_by_ai(&mut self) {
        if self.fields.gross.is_some() && self.marks.get(&Field::Gross).is_none_or(|m| m.source != Source::Exact) {
            self.mark(Field::Gross, Source::Ai, COMPARE);
        }
    }

    /// How much is wrong with it: to choose between two readings.
    pub fn badness(&self) -> u32 {
        let weight = |f: &Field| match f {
            Field::Gross => 100,
            Field::Date | Field::Currency => 10,
            Field::Taxes => 5,
            _ => 1,
        };
        self.marks.iter().filter(|(_, m)| !m.doubt.is_empty()).map(|(f, _)| weight(f)).sum()
    }
}

/// The taxes as they can be true, and what speaks for them.
#[derive(Debug, Default, PartialEq)]
struct Taxes {
    list: Vec<Tax>,
    /// Together with the tip they make up the total, and each is what its rate says.
    fits: bool,
    /// Whether the tax itself was read, or worked out from the rate.
    read: Vec<bool>,
    /// Only after moving a cent or two.
    rounded: bool,
}

/// Cents a tax may differ from what the rate says: tills round every line.
fn slack(net: Cents) -> Cents {
    2 + net.abs() / 50_000
}

fn tax_on(net: Cents, rate: u32) -> Cents {
    let t = net as i128 * rate as i128;
    ((t.abs() + 5_000) / 10_000 * t.signum()) as Cents
}

/// Completes what is missing from the rest, and sets right what models like to mix up.
fn complete(parts: &[Part], gross: Cents, tip: Cents) -> Taxes {
    let out = fill(parts, gross, tip);
    if out.fits {
        return out;
    }
    // the column with the gross amounts taken for the net ones
    let parts: Vec<Part> = parts.iter().map(|p| Part { net: p.net.zip(p.tax).map(|(n, t)| n - t).or(p.net), ..*p }).collect();
    Some(fill(&parts, gross, tip)).filter(|o| o.fits).unwrap_or(out)
}

fn fill(parts: &[Part], gross: Cents, tip: Cents) -> Taxes {
    if parts.is_empty() {
        return Taxes { fits: true, ..Default::default() };
    }
    let goal = gross - tip;
    let mut list: Vec<(Part, u32)> = vec![];
    for p in parts {
        let p = *p;
        let rate = match (p.rate, p.net, p.tax) {
            (Some(r), ..) => r,
            (None, Some(n), Some(t)) => match crate::xml::rate_of(n, t) {
                Some(r) => r,
                None => continue,
            },
            _ => continue,
        };
        if list.iter().any(|(q, r)| *r == rate && *q == p) {
            continue;
        }
        list.push((p, rate));
    }
    let known = |p: &Part, rate: u32| match (p.net, p.tax) {
        (Some(n), Some(t)) => Some(n + t),
        (Some(n), None) => Some(n + tax_on(n, rate)),
        _ => None,
    };
    let sum: Cents = list.iter().filter_map(|(p, r)| known(p, *r)).sum();
    let open = list.iter().filter(|(p, r)| known(p, *r).is_none()).count();
    let mut out = Taxes { fits: true, ..Default::default() };
    for (p, rate) in &list {
        let t = match (p.net, p.tax) {
            (Some(net), Some(tax)) => Tax { rate: *rate, net, tax },
            (Some(net), None) => Tax { rate: *rate, net, tax: tax_on(net, *rate) },
            (None, Some(tax)) if open == 1 => Tax { rate: *rate, net: goal - sum - tax, tax },
            (None, None) if open == 1 => Tax::from_gross(*rate, goal - sum),
            // more than one unknown: as good as the rate allows
            (None, Some(tax)) if *rate > 0 => Tax { rate: *rate, net: tax * 10_000 / *rate as Cents, tax },
            _ => {
                out.fits = false;
                continue;
            }
        };
        out.fits &= (tax_on(t.net, *rate) - t.tax).abs() <= slack(t.net);
        // the same rate twice, for food and drinks
        match out.list.iter().position(|o| o.rate == t.rate) {
            Some(i) => (out.list[i].net, out.list[i].tax, out.read[i]) = (out.list[i].net + t.net, out.list[i].tax + t.tax, false),
            None => {
                out.list.push(t);
                out.read.push(p.tax.is_some());
            }
        }
    }
    let off = goal - out.list.iter().map(Tax::gross).sum::<Cents>();
    if off.abs() <= 1 + out.list.len() as Cents
        && let Some(t) = out.list.iter_mut().max_by_key(|t| t.net.abs())
    {
        // rounding, in Switzerland to five centimes
        t.net += off;
        out.rounded = off != 0;
    } else if off != 0 {
        out.fits = false;
    }
    out
}

/// Whether the text shows `gross` as what was paid. `Err`: a short reason, and what to tell the AI.
fn support(all: &[Amount], gross: Cents, tip: Cents, taxes: &Taxes, currency: &str) -> Result<(), (&'static str, String)> {
    let has = |v: Cents| all.iter().any(|a| a.cents == v);
    let change: Vec<Cents> = all.iter().filter(|a| a.role == Role::Change && a.cents > 0).map(|a| a.cents).collect();
    let is_total = |v: Cents| all.iter().any(|a| a.cents == v && a.role == Role::Total);
    let given = |v: Cents| change.iter().any(|c| v > *c && has(v - c)) || !is_total(v) && all.iter().any(|a| a.cents == v && a.role == Role::Given);
    let mut totals: Vec<Cents> = all.iter().filter(|a| matches!(a.role, Role::Total | Role::Paid) && a.cents.signum() == gross.signum() && !given(a.cents)).map(|a| a.cents).collect();
    totals.sort();
    totals.dedup();
    let show = |v: &[Cents]| v.iter().map(|v| format::amount(*v, currency)).collect::<Vec<_>>().join(", ");
    let g = show(&[gross]);
    if !has(gross) {
        let may = if totals.is_empty() { String::new() } else { format!(" Als Summe steht dort: {}.", show(&totals)) };
        return Err((NOT_THERE, format!("Der Endbetrag {g} kommt im Text des Belegs nicht vor.{may}")));
    }
    if gross < 0 && has(-gross) {
        return Err((NOT_TOTAL, format!("Ob {g} eine Gutschrift ist oder ein bezahlter Betrag, ist nicht klar.")));
    }
    if given(gross) {
        return Err((NOT_TOTAL, format!("{g} ist das gegebene Geld, nicht der Endbetrag.")));
    }
    let proven = taxes.fits && taxes.list.iter().any(|t| t.tax != 0) && taxes.list.iter().zip(&taxes.read).all(|(t, read)| *read && (t.tax == 0 || has(t.tax)));
    if totals.is_empty() {
        if all.iter().any(|a| a.cents > gross && !given(a.cents)) {
            return Err((NOT_TOTAL, format!("Auf dem Beleg stehen höhere Beträge als {g}.")));
        }
        let twice = all.iter().filter(|a| a.cents == gross).count() > 1;
        return if proven || twice { Ok(()) } else { Err((COMPARE, format!("Nichts auf dem Beleg sagt, dass {g} der Endbetrag ist."))) };
    }
    if !totals.contains(&gross) {
        return Err((NOT_TOTAL, format!("{g} steht nicht als Summe auf dem Beleg, sondern: {}.", show(&totals))));
    }
    let nets: Cents = taxes.list.iter().map(|t| t.net).sum();
    let part = |v: Cents| tip != 0 && v == gross - tip || taxes.fits && (v == nets || taxes.list.iter().any(|t| [t.gross(), t.net, t.tax].contains(&v)));
    let rest: Vec<Cents> = totals.into_iter().filter(|v| *v != gross && !part(*v)).collect();
    // a larger one means that something was added, such as a tip on the card slip
    let more = rest.iter().any(|v| *v > gross);
    if more || !rest.is_empty() && !proven && rest.iter().sum::<Cents>() != gross - tip {
        return Err((SEVERAL, format!("Als Summe stehen dort auch: {}. Was wurde wirklich bezahlt, und gibt es ein Trinkgeld?", show(&rest))));
    }
    Ok(())
}

fn short(rates: &[u32]) -> Vec<u32> {
    rates.iter().map(|r| r * 10).collect()
}

/// The rates that exist where the receipt is from, as far as it can be told.
fn rates_there(text: &str, tax_number: &str, currency: &str, date: Option<NaiveDate>) -> Vec<u32> {
    let low = text.to_lowercase();
    let n = tax_number.trim().to_uppercase();
    let has = |w: &[&str]| w.iter().any(|w| low.contains(w));
    match currency {
        "CHF" => short(&[81, 26, 38, 0]),
        "GBP" => short(&[200, 50, 0]),
        "DKK" => short(&[250, 0]),
        "SEK" => short(&[250, 120, 60, 0]),
        "NOK" => short(&[250, 150, 120, 0]),
        "PLN" => short(&[230, 80, 50, 0]),
        "CZK" => short(&[210, 120, 0]),
        "HUF" => short(&[270, 180, 50, 0]),
        "" | "EUR" => {
            // "ATU12345678", not "Datum"
            let austrian = low.split(|c: char| !c.is_alphanumeric()).any(|w| w.strip_prefix("atu").is_some_and(|d| d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit())));
            if n.starts_with("ATU") || austrian || has(&["österreich", "austria"]) {
                short(&[200, 130, 100, 0])
            } else if n.starts_with("DE") || has(&["mwst", "mehrwertsteuer", "umsatzsteuer", "st.-nr", "steuernummer", "ust-id", "ust.-id"]) {
                let old = date.is_some_and(|d| d.year() == 2020 && d.month() >= 7);
                // farms and inns with their own wine have rates of their own
                if old { short(&[160, 50, 0]) } else { short(&[190, 70, 107, 78, 55, 0]) }
            } else {
                // somewhere in the euro area
                short(&[0, 21, 30, 40, 50, 55, 60, 70, 80, 90, 100, 120, 130, 135, 140, 170, 180, 190, 200, 210, 220, 230, 240, 255])
            }
        }
        _ => vec![],
    }
}

fn date_near(a: NaiveDate, b: NaiveDate) -> bool {
    (a - b).num_days().abs() <= 1
}

fn day(j: &mut Judged, a: &Answer, paper: &Paper, till: Option<NaiveDate>, currency: &str, receipt: &Receipt, ctx: &Context) {
    let days = text::dates(&paper.text);
    // which way round "03/04/2027" is depends on where it was written
    let usable = |o: Order| match currency {
        "USD" => o != Order::DayFirst,
        "" | "EUR" | "CHF" | "GBP" | "DKK" | "SEK" | "NOK" | "PLN" | "CZK" | "HUF" => o != Order::MonthFirst,
        _ => o == Order::Clear,
    };
    let there = |d: NaiveDate| days.iter().any(|x| x.date == d && usable(x.order));
    if let Some(t) = till {
        // a few minutes after midnight the paper may still say the day before
        let printed = a.date.filter(|d| *d != t && date_near(*d, t) && there(*d));
        j.fields.date = Some(printed.unwrap_or(t));
        let agreed = printed.is_some() || a.date == Some(t) || there(t);
        j.mark(Field::Date, if printed.is_some() { Source::Ai } else { Source::Exact }, if agreed { "" } else { "Im Kassencode steht ein anderes Datum" });
        return;
    }
    let Some(d) = a.date.or(text::loose_date(&a.date_text)) else {
        j.doubt(Field::Date, UNREADABLE, "Es fehlt das Datum.");
        return;
    };
    j.fields.date = Some(d);
    j.mark(Field::Date, Source::Ai, "");
    let said = format::date(d);
    if paper.origin == Origin::Nothing {
        j.mark(Field::Date, Source::Ai, COMPARE);
    } else if !days.iter().any(|x| x.date == d) {
        j.doubt(Field::Date, NOT_THERE, format!("Das Datum {said} kommt im Text des Belegs nicht vor."));
    } else if !there(d) {
        j.doubt(Field::Date, "Tag und Monat sind vielleicht vertauscht", format!("Beim Datum {said} sind vielleicht Tag und Monat vertauscht."));
    } else if days.iter().any(|x| x.named) && !days.iter().any(|x| x.named && x.date == d) {
        j.doubt(Field::Date, "Auf dem Beleg stehen mehrere Daten", format!("{said} ist vielleicht nicht das Belegdatum."));
    }
    let literal = text::dates(&a.date_text);
    if !literal.is_empty() && !literal.iter().any(|x| x.date == d) {
        j.doubt(Field::Date, UNSURE, format!("Als Datum steht dort „{}“, angegeben ist {said}.", a.date_text));
    }
    let today = ctx.today.max(ask::created(receipt, ctx));
    if d > today {
        j.doubt(Field::Date, "Liegt in der Zukunft", format!("Das Datum {said} liegt in der Zukunft."));
    } else if (today - d).num_days() > 366 {
        j.doubt(Field::Date, "Ist älter als ein Jahr", format!("Das Datum {said} liegt mehr als ein Jahr zurück."));
    }
    if a.unsure.contains(&Field::Date) && paper.origin == Origin::Copied {
        j.mark(Field::Date, Source::Ai, UNSURE);
    }
}

/// The currency with the reason for a doubt; "" stands for euros.
fn currency(a: &Answer, paper: &Paper) -> (String, Option<&'static str>) {
    let all = format!("{}\n{}", paper.text, a.currency_text);
    let found = text::currencies(&all);
    let percents = text::percents(&all);
    let low = all.to_lowercase();
    let swiss = percents.iter().any(|p| [810, 260, 380].contains(p));
    // German tax needs no euro sign next to it
    let german = !swiss && (percents.iter().any(|p| [1900, 700].contains(p)) || ["mwst", "ust-id", "steuernummer"].iter().any(|w| low.contains(w))) || a.taxes.iter().any(|t| t.rate == Some(1900));
    let named: Vec<&str> = found.iter().copied().filter(|c| c.len() == 3).collect();
    let out = |c: &str| if c == "EUR" { String::new() } else { c.to_string() };
    let said = match a.currency.as_str() {
        "" => match named[..] {
            [one] => one,
            _ if german => "EUR",
            _ => return (String::new(), Some("Währung nicht erkannt")),
        },
        c => c,
    };
    // where the amount stands counts more than a conversion further down
    let at_total: Vec<&str> = match a.gross {
        Some(g) => paper.text.lines().filter(|l| text::amounts(l, said).iter().any(|a| a.cents == g)).flat_map(text::currencies).filter(|c| c.len() == 3).collect(),
        None => vec![],
    };
    let doubt = if !at_total.is_empty() && !at_total.contains(&said) || at_total.is_empty() && !named.is_empty() && !named.contains(&said) {
        Some(NOT_THERE)
    } else if named.contains(&said) || said == "EUR" && german && found.is_empty() || said == "CHF" && swiss {
        None
    } else {
        // "$" and "kr" belong to several countries
        Some("Die Währung ist nicht eindeutig")
    };
    (out(said), doubt)
}

/// The fields somebody has filled in by hand: they are right, and the rest has to fit them.
fn by_person(receipt: &Receipt, f: Field) -> bool {
    receipt.marks.get(&f).is_some_and(|m| m.source == Source::Person)
}

/// Judges what the AI read from a receipt.
pub fn judge(a: &Answer, paper: &Paper, tills: &[Till], receipt: &Receipt, ctx: &Context) -> Judged {
    let mut a = a.clone();
    let p = &receipt.fields;
    if by_person(receipt, Field::Gross) {
        a.gross = p.gross;
    }
    if by_person(receipt, Field::Tip) {
        a.tip = p.tip;
    }
    if by_person(receipt, Field::Currency) {
        a.currency = receipt.currency().into();
    }
    let mut j = Judged::default();

    let (cur, odd) = currency(&a, paper);
    j.fields.currency = cur.clone();
    j.mark(Field::Currency, Source::Ai, "");
    if let Some(d) = odd {
        j.doubt(Field::Currency, d, "Die Währung passt nicht zu dem, was auf dem Beleg steht.");
    }

    // several codes: several receipts, unless they say the same
    let till = tills.first().filter(|t| tills.iter().all(|o| o.gross == t.gross));
    let said = crate::spoken::listen(&receipt.spoken, ctx.today).amounts;
    amounts(&mut j, &a, paper, till, tills, &cur, &said);
    // one pair of eyes only: when the tax is odd, nobody knows which of the two is wrong
    if till.is_none() && !paper.independent && paper.origin != Origin::Printed && j.marks.get(&Field::Taxes).is_some_and(|m| !m.doubt.is_empty()) {
        j.mark(Field::Gross, Source::Ai, COMPARE);
    }
    day(&mut j, &a, paper, till.and_then(|t| t.time).map(|t| t.date()), &cur, receipt, ctx);

    let full = matches!(paper.origin, Origin::Recognised | Origin::Printed);
    j.fields.merchant = a.merchant.clone();
    j.mark(Field::Merchant, Source::Ai, "");
    if a.merchant.is_empty() {
        j.doubt(Field::Merchant, UNREADABLE, "Es fehlt der Händler.");
    } else if full && !text::has_name(&paper.text, &a.merchant) {
        j.doubt(Field::Merchant, NOT_THERE, format!("Der Händler „{}“ kommt im Text des Belegs nicht vor.", a.merchant));
    } else if !full && a.unsure.contains(&Field::Merchant) {
        j.mark(Field::Merchant, Source::Ai, UNSURE);
    }
    if !a.number.is_empty() {
        j.fields.number = a.number.clone();
        let there = !full || text::plain(&paper.text).contains(&text::plain(&a.number));
        j.mark(Field::Number, Source::Ai, if there { "" } else { NOT_THERE });
    }

    let heard = format!("{}\n{}", paper.text, receipt.spoken);
    j.fields.payment = a.payment;
    match till.and_then(|t| t.cash) {
        Some(true) => {
            j.fields.payment = Payment::Cash;
            j.mark(Field::Payment, Source::Exact, "");
        }
        Some(false) if a.payment == Payment::Cash => {
            j.fields.payment = Payment::Private;
            j.mark(Field::Payment, Source::Ai, "Laut Kassencode nicht bar bezahlt");
        }
        _ => payment(&mut j, &heard),
    }
    soft(&mut j, &a, &heard, receipt, ctx);
    if a.several {
        j.mark(Field::Gross, Source::Ai, "Auf dem Bild sind mehrere Belege");
    }
    euro(&mut j, receipt, ctx);
    j.wrong.retain(|(f, _)| !by_person(receipt, *f));
    j
}

/// Who gets money back depends on whose card it was: the company's needs to be named.
fn payment(j: &mut Judged, heard: &str) {
    let low = heard.to_lowercase();
    let company = ["firmen", "firma", "company", "corporate", "business"].iter().any(|w| low.contains(w));
    match j.fields.payment {
        Payment::Unknown => {}
        Payment::CompanyCard if !company => j.mark(Field::Payment, Source::Ai, "Firmenkarte oder eigene?"),
        _ => j.mark(Field::Payment, Source::Ai, ""),
    }
}

fn amounts(j: &mut Judged, a: &Answer, paper: &Paper, till: Option<&Till>, tills: &[Till], cur: &str, said: &[Cents]) {
    let all = text::amounts(&paper.text, cur);
    let has = |v: Cents| all.iter().any(|a| a.cents == v);
    let mut tip = a.tip.unwrap_or(0);
    // the amount of an exact code; a tip on the card slip comes on top
    let exact = till.map(|t| t.gross);
    let extra = exact.is_some_and(|e| tip > 0 && a.gross == Some(e + tip));
    let gross = match (exact, a.gross) {
        (Some(_), Some(g)) if extra => Some(g),
        (Some(e), _) => Some(e),
        (None, g) => g,
    };
    let Some(g) = gross else {
        j.doubt(Field::Gross, UNREADABLE, "Es fehlt der Endbetrag.");
        if !a.taxes.is_empty() {
            j.doubt(Field::Taxes, UNREADABLE, "Die Steuer lässt sich ohne Endbetrag nicht prüfen.");
        }
        return;
    };
    let mut taxes = complete(&a.taxes, g, tip);
    // a tip that stands there and explains the difference was only overlooked
    if !taxes.fits && tip == 0 && till.is_none() {
        for t in all.iter().filter(|t| t.role == Role::Tip && t.cents > 0) {
            let with = complete(&a.taxes, g, t.cents);
            if with.fits && !with.list.is_empty() {
                (tip, taxes) = (t.cents, with);
                break;
            }
        }
    }
    if let Some(t) = till {
        let more = if extra { tip } else { 0 };
        let free = t.amounts[4];
        // what the till books without tax is usually the tip
        let is_tip = free > 0 && (a.tip == Some(free) || all.iter().any(|x| x.role == Role::Tip && x.cents == free));
        tip = more + if is_tip { free } else { 0 };
        let list: Vec<Tax> = (0..5)
            .filter(|i| t.amounts[*i] != 0 && !(*i == 4 && is_tip))
            .map(|i| {
                let same = taxes.list.iter().find(|x| x.rate == RATES[i] && x.gross() == t.amounts[i] && (tax_on(x.net, x.rate) - x.tax).abs() <= slack(x.net));
                same.copied().unwrap_or(Tax::from_gross(RATES[i], t.amounts[i]))
            })
            .collect();
        taxes = Taxes { fits: true, read: vec![false; list.len()], list, rounded: false };
    }
    j.fields.gross = Some(g);
    // a tip that was only said comes on top of what the paper shows
    let told = tip > 0 && !has(tip) && said.contains(&tip);
    let shown = if told { support(&all, g - tip, 0, &taxes, cur) } else { support(&all, g, tip, &taxes, cur) };
    match exact {
        Some(e) if g == e => {
            let agreed = a.gross == Some(e) || shown.is_ok();
            j.confirmed = agreed;
            j.mark(Field::Gross, Source::Exact, if agreed { "" } else { "Im Kassencode steht ein anderer Betrag als auf dem Beleg" });
            if !agreed {
                j.wrong.push((Field::Gross, format!("Der Kassencode nennt {} als Endbetrag.", format::amount(e, cur))));
            }
        }
        _ => {
            j.mark(Field::Gross, Source::Ai, "");
            if paper.origin == Origin::Nothing || all.is_empty() {
                j.mark(Field::Gross, Source::Ai, COMPARE);
            } else if let Err((doubt, ask)) = shown {
                j.doubt(Field::Gross, doubt, ask);
            }
            if tills.len() > 1 {
                j.mark(Field::Gross, Source::Ai, "Auf dem Bild sind mehrere Belege");
            }
            // what it says it has read, and what it made of it
            let literal = text::amounts(&a.gross_text, cur);
            if !literal.is_empty() && !literal.iter().any(|x| x.cents == g || told && x.cents == g - tip) {
                j.doubt(Field::Gross, UNSURE, format!("Als Endbetrag steht dort „{}“, angegeben ist {}.", a.gross_text, format::amount(g, cur)));
            }
            if a.unsure.contains(&Field::Gross) && !paper.independent && paper.origin != Origin::Printed {
                j.mark(Field::Gross, Source::Ai, UNSURE);
            }
        }
    }
    if tip != 0 {
        j.fields.tip = Some(tip);
        let known = has(tip) || told || till.is_some_and(|t| t.amounts[4] == tip) || paper.origin == Origin::Nothing;
        if known { j.mark(Field::Tip, Source::Ai, "") } else { j.doubt(Field::Tip, NOT_THERE, format!("Das Trinkgeld {} steht nicht auf dem Beleg.", format::amount(tip, cur))) }
    }
    j.fields.taxes = taxes.list.clone();
    if till.is_some() {
        j.mark(Field::Taxes, Source::Exact, "");
        return;
    }
    if taxes.list.is_empty() {
        if !taxes.fits || all.iter().any(|a| a.role == Role::Tax && a.cents != 0) {
            j.doubt(Field::Taxes, "Steuer nicht erkannt", "Auf dem Beleg steht eine Steuer, sie fehlt aber.");
        }
        return;
    }
    j.mark(Field::Taxes, Source::Ai, "");
    let there = rates_there(&format!("{}\n{}", paper.text, a.taxes_text), &a.tax_number, cur, a.date);
    let percents = text::percents(&paper.text);
    for (t, read) in taxes.list.iter().zip(&taxes.read) {
        if !there.is_empty() && !there.contains(&t.rate) {
            j.doubt(Field::Taxes, "Diesen Steuersatz gibt es dort nicht", format!("Der Steuersatz {} kann nicht stimmen.", format::rate(t.rate)));
        } else if !all.is_empty() && t.tax != 0 && if *read { !has(t.tax) } else { !percents.contains(&t.rate) } {
            j.doubt(Field::Taxes, NOT_THERE, format!("Die Steuer {} zu {} steht nicht auf dem Beleg.", format::amount(t.tax, cur), format::rate(t.rate)));
        }
    }
    if !taxes.fits {
        let sum = taxes.list.iter().map(Tax::gross).sum::<Cents>() + tip;
        j.doubt(Field::Taxes, NO_SUM, format!("Netto, Steuer und Trinkgeld ergeben zusammen {}, der Endbetrag ist aber {}.", format::amount(sum, cur), format::amount(g, cur)));
    }
    if taxes.rounded && !paper.independent && paper.origin != Origin::Printed {
        j.mark(Field::Gross, Source::Ai, COMPARE);
    }
    if a.unsure.contains(&Field::Taxes) && !paper.independent && paper.origin != Origin::Printed {
        j.mark(Field::Taxes, Source::Ai, UNSURE);
    }
}

/// What is not on paper. Models like to be helpful here, so names need to have come from somewhere.
fn soft(j: &mut Judged, a: &Answer, heard: &str, receipt: &Receipt, ctx: &Context) {
    let mut put = |f: Field, to: fn(&mut Fields) -> &mut String, v: String| {
        if !v.is_empty() {
            *to(&mut j.fields) = v;
            j.marks.insert(f, Mark::default());
        }
    };
    put(Field::What, |f| &mut f.what, a.what.clone());
    if text::has_name(heard, &a.guests) {
        put(Field::Guests, |f| &mut f.guests, a.guests.clone());
    }
    let trips = ask::trips(receipt, ctx);
    let date = j.fields.date;
    let covers = |t: &&groschen_model::Trip| date.is_some_and(|d| t.start.date() <= d && d <= t.end.date());
    // tickets are bought before and bills come after
    let chosen = trips.iter().find(|t| t.id == a.trip).filter(|t| date.is_none_or(|d| (t.start.date() - d).num_days() <= 120 && (d - t.end.date()).num_days() <= 30));
    let trip = chosen.or_else(|| {
        let mut c = trips.iter().filter(covers);
        c.next().filter(|_| c.next().is_none())
    });
    let mut put = |f: Field, to: fn(&mut Fields) -> &mut String, v: String| {
        if !v.is_empty() {
            *to(&mut j.fields) = v;
            j.marks.insert(f, Mark::default());
        }
    };
    if !receipt.spoken.trim().is_empty() || trip.is_some() || text::has_name(heard, &a.occasion) {
        put(Field::Occasion, |f| &mut f.occasion, a.occasion.clone());
    }
    let mut project = if text::has_name(heard, &a.project) { a.project.clone() } else { String::new() };
    let known = ctx.lists.cost_center(&a.cost_center).is_some_and(|l| l.split(' ').any(|w| w.chars().count() > 2 && text::has_name(heard, w)));
    let mut center = if known { a.cost_center.clone() } else { String::new() };
    if let Some(t) = trip {
        put(Field::Trip, |f| &mut f.trip, t.id.clone());
        if project.is_empty() {
            project = t.project.clone();
        }
        if center.is_empty() {
            center = t.cost_center.clone();
        }
    }
    put(Field::Project, |f| &mut f.project, project);
    put(Field::CostCenter, |f| &mut f.cost_center, center);
    let category = if a.category.is_empty() {
        // as the last time there
        let m = text::plain(&j.fields.merchant);
        ctx.earlier.iter().find(|r| !m.is_empty() && r.deleted.is_none() && text::plain(&r.fields.merchant) == m && ctx.lists.category(&r.fields.category).is_some()).map(|r| r.fields.category.clone()).unwrap_or_default()
    } else {
        a.category.clone()
    };
    if !category.is_empty() {
        j.fields.category = category;
        j.marks.insert(Field::Category, Mark::default());
    }
}

/// What it was worth in euros on that day.
fn euro(j: &mut Judged, receipt: &Receipt, ctx: &Context) {
    let f = &j.fields;
    if f.currency.is_empty() {
        return;
    }
    let (Some(gross), date) = (f.gross, if by_person(receipt, Field::Date) { receipt.fields.date } else { f.date }) else {
        j.mark(Field::Euro, Source::Ai, "Ohne Betrag nicht umzurechnen");
        return;
    };
    match date.ok_or("Ohne Datum nicht umzurechnen").and_then(|d| rates::to_euro(&ctx.rates, gross, &f.currency, d)) {
        Ok(v) => {
            j.fields.euro = Some(v);
            j.mark(Field::Euro, Source::Ai, "");
        }
        Err(e) => j.mark(Field::Euro, Source::Ai, e),
    }
}

/// The values of an electronic invoice, with what the AI says about the rest if it was there.
pub fn invoice(i: &Invoice, a: &Answer, paper: &Paper, receipt: &Receipt, ctx: &Context) -> Judged {
    let mut j = Judged::default();
    let cur = if i.currency == "EUR" { "" } else { &i.currency };
    j.fields = Fields { merchant: i.merchant.clone(), number: i.number.clone(), date: i.date, gross: Some(i.gross), currency: cur.into(), payment: i.payment, what: i.items.iter().take(3).cloned().collect::<Vec<_>>().join(", "), ..Default::default() };
    let all = text::amounts(&paper.text, cur);
    // what people see has to be what the machine reads
    let same = all.is_empty() || all.iter().any(|a| a.cents.abs() == i.gross.abs());
    j.mark(Field::Gross, Source::Exact, if same { "" } else { "Im PDF steht ein anderer Betrag als in der E-Rechnung" });
    let days = text::dates(&paper.text);
    let doubt = match i.date {
        None => UNREADABLE,
        Some(d) if !days.is_empty() && !days.iter().any(|x| x.date == d) => "Im PDF steht ein anderes Datum als in der E-Rechnung",
        Some(d) if d > ctx.today => "Liegt in der Zukunft",
        Some(d) if (ctx.today - d).num_days() > 366 => "Ist älter als ein Jahr",
        _ => "",
    };
    j.mark(Field::Date, Source::Exact, doubt);
    j.mark(Field::Merchant, Source::Exact, if i.merchant.is_empty() { UNREADABLE } else { "" });
    j.mark(Field::Number, Source::Exact, "");
    j.mark(Field::Currency, Source::Exact, if i.currency.len() == 3 { "" } else { "Währung nicht erkannt" });
    j.fields.taxes = i.taxes.clone();
    let off = i.gross - i.taxes.iter().map(Tax::gross).sum::<Cents>();
    if let Some(t) = j.fields.taxes.iter_mut().max_by_key(|t| t.net.abs()).filter(|_| off.abs() <= 2) {
        t.net += off;
    }
    let fits = off.abs() <= 2 && i.taxes.iter().all(|t| (tax_on(t.net, t.rate) - t.tax).abs() <= slack(t.net));
    j.mark(Field::Taxes, Source::Exact, if i.taxes.is_empty() { "Steuer nicht erkannt" } else if fits { "" } else { NO_SUM });
    if a.payment != Payment::Unknown && !receipt.spoken.trim().is_empty() {
        j.fields.payment = a.payment;
    }
    let source = if j.fields.payment == i.payment { Source::Exact } else { Source::Ai };
    if j.fields.payment != Payment::Unknown {
        j.mark(Field::Payment, source, "");
    }
    if !j.fields.what.is_empty() {
        j.mark(Field::What, Source::Exact, "");
    }
    let heard = format!("{}\n{}\n{}", paper.text, i.items.join("\n"), receipt.spoken);
    soft(&mut j, a, &heard, receipt, ctx);
    euro(&mut j, receipt, ctx);
    j
}

/// Judges what the AI understood of something only said.
pub fn dictated(a: &Answer, receipt: &Receipt, ctx: &Context) -> Judged {
    let mut j = Judged::default();
    let said = crate::spoken::listen(&receipt.spoken, ask::created(receipt, ctx));
    j.fields.currency = if a.currency == "EUR" { String::new() } else { a.currency.clone() };
    let euros = text::currencies(&format!("1 {}", receipt.spoken.to_lowercase().replace('\n', " ")));
    if !j.fields.currency.is_empty() && !euros.contains(&j.fields.currency.as_str()) && !said.foreign {
        j.doubt(Field::Currency, NOT_SAID, format!("Die Währung {} wurde nicht gesagt.", a.currency));
    } else {
        let odd = a.currency.is_empty() && said.foreign;
        j.mark(Field::Currency, Source::Ai, if odd { "Währung nicht erkannt" } else { "" });
    }
    let cur = j.fields.currency.clone();
    let tip = a.tip.filter(|t| said.amounts.contains(t));
    match a.gross {
        None => j.doubt(Field::Gross, "Kein Betrag gesagt", "Es fehlt der Betrag."),
        Some(g) => {
            j.fields.gross = Some(g);
            let sum = said.amounts.iter().sum::<Cents>();
            let fits = match said.amounts[..] {
                [one] => one == g,
                // "20 Euro und 3 Euro Trinkgeld"
                [_, _, ..] => tip.is_some() && (sum == g || said.amounts.contains(&g) && g == *said.amounts.iter().max().unwrap_or(&0)),
                [] => false,
            };
            if fits {
                j.mark(Field::Gross, Source::Ai, "");
            } else {
                let heard = said.amounts.iter().map(|v| format::amount(*v, &cur)).collect::<Vec<_>>().join(", ");
                let doubt = if said.amounts.contains(&g) { "Es wurden mehrere Beträge gesagt" } else { NOT_SAID };
                j.doubt(Field::Gross, doubt, format!("Gesagt wurden diese Beträge: {heard}. Angegeben ist {}.", format::amount(g, &cur)));
            }
        }
    }
    if tip.is_some() {
        j.fields.tip = tip;
        j.mark(Field::Tip, Source::Ai, "");
    }
    // what was not said was on the day it was entered, but that is a guess
    let date = a.date.or(said.date).or(Some(ask::created(receipt, ctx)));
    j.fields.date = date;
    let doubt = match (date, said.date) {
        (Some(d), Some(s)) if d != s => NOT_SAID,
        (Some(d), None) if said.vague || d != ask::created(receipt, ctx) => NOT_SAID,
        (Some(_), None) => "Kein Tag gesagt",
        (Some(d), _) if d > ctx.today => "Liegt in der Zukunft",
        (Some(d), _) if (ctx.today - d).num_days() > 366 => "Ist älter als ein Jahr",
        _ => "",
    };
    j.mark(Field::Date, Source::Ai, doubt);
    if let Some(s) = said.date.filter(|s| date != Some(*s)) {
        j.wrong.push((Field::Date, format!("Gesagt wurde der {}.", format::date(s))));
    }
    if text::has_name(&receipt.spoken, &a.merchant) {
        j.fields.merchant = a.merchant.clone();
        j.mark(Field::Merchant, Source::Ai, "");
    }
    j.fields.payment = a.payment;
    payment(&mut j, &receipt.spoken);
    soft(&mut j, a, &receipt.spoken, receipt, ctx);
    euro(&mut j, receipt, ctx);
    j.wrong.retain(|(f, _)| !by_person(receipt, *f));
    j
}

#[cfg(test)]
mod tests {
    use super::*;
    use groschen_model::format::parse_amount;

    /// Papers as they are really printed: what was paid is believed, everything else on them is not.
    #[test]
    fn totals_of_all_kinds() {
        for (paper, paid, tip) in [
            ("Vollmilch 1,19 B\nKaffee 5,99 B\nZahnbürste 2,49 A\nSUMME EUR 9,67\nGeg. EC-Karte EUR 9,67\nSteuer % Netto + Steuer = Brutto\nA= 19,0% 2,09 0,40 2,49\nB= 7,0% 6,71 0,47 7,18\nGesamtbetrag 8,80 0,87 9,67", "9,67", ""),
            ("Zu zahlen 12,40\nGegeben BAR 20,00\nZurück 7,60\nMwSt 19% 1,98", "12,40", ""),
            ("2x Flat White 7.80\nSubtotal 7.80\nVAT 20% 1.30\nTotal 7.80\nVisa 7.80", "7,80", ""),
            ("Zimmer 2 Nächte 180,00\nCity Tax 9,00\nGesamt EUR 189,00\n7% MwSt 11,78 Netto 168,22\nMastercard -189,00\nSaldo 0,00", "189,00", ""),
            ("Rechnungsbetrag netto 100,00 EUR\nzzgl. 19% USt 19,00 EUR\nRechnungsbetrag brutto 119,00 EUR\nBitte zahlen Sie 119,00 EUR bis 01.02.2027", "119,00", ""),
            ("Speisen 42,00\nGetränke 18,00\nRechnung 60,00\nTrinkgeld 6,00\nGesamt 66,00\nKartenzahlung 66,00 EUR", "66,00", "6,00"),
            ("Parkgebühr EUR 4,50\nBezahlt EUR 4,50", "4,50", ""),
            ("Fahrpreis\n14,90 €\nbezahlt mit Kreditkarte", "14,90", ""),
            ("Mitgliedsbeitrag 29,00\nGesamt 29,00\ndavon 19% MwSt. 4,63", "29,00", ""),
        ] {
            let all = text::amounts(paper, "EUR");
            let v = |t: &str| parse_amount(t, "EUR").unwrap_or(0);
            let none = Taxes { fits: true, ..Default::default() };
            assert_eq!(support(&all, v(paid), v(tip), &none, "EUR"), Ok(()), "{paper}\n{all:?}");
            for a in &all {
                if a.cents != v(paid) {
                    assert!(support(&all, a.cents, 0, &none, "EUR").is_err(), "{} of\n{paper}\n{all:?}", a.cents);
                }
            }
        }
    }

    #[test]
    fn taxes_are_completed_but_not_invented() {
        let p = |rate, net, tax| Part { rate, net, tax };
        let t = |parts: &[Part], gross, tip| {
            let t = complete(parts, gross, tip);
            (t.list.iter().map(|t| (t.rate, t.net, t.tax)).collect::<Vec<_>>(), t.fits)
        };
        // the gross column taken for the net one
        assert_eq!(t(&[p(Some(1900), Some(360), Some(57)), p(Some(700), Some(560), Some(37))], 920, 0), (vec![(1900, 303, 57), (700, 523, 37)], true));
        assert_eq!(t(&[p(Some(810), None, Some(261))], 3480, 0), (vec![(810, 3219, 261)], true));
        assert_eq!(t(&[p(Some(1900), None, None)], 11900, 0), (vec![(1900, 10000, 1900)], true));
        assert_eq!(t(&[p(None, Some(10000), Some(1900))], 11900, 0), (vec![(1900, 10000, 1900)], true));
        assert_eq!(t(&[p(Some(1900), Some(10000), None), p(Some(700), None, Some(70))], 12970, 0), (vec![(1900, 10000, 1900), (700, 1000, 70)], true));
        // does not add up, or is not what the rate says
        assert!(!t(&[p(Some(1900), Some(10000), Some(1900))], 12900, 0).1);
        assert!(!t(&[p(Some(700), Some(10000), Some(1900))], 11900, 0).1);
        assert!(!t(&[p(Some(1900), None, None), p(Some(700), None, None)], 11900, 0).1);
        assert!(t(&[p(Some(1900), Some(10000), Some(1900))], 12900, 1000).1);
    }
}
