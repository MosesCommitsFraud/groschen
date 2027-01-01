//! What is odd about a receipt as a whole, even if every value was read well.

use crate::text::{has_name, plain};
use crate::Context;
use groschen_model::{Field, Hint, HintKind, Mark, Receipt, format, rules};

/// Above this the small-amount rule (§ 33 UStDV) no longer applies: who it is for and a tax number have to be on it.
const SMALL: i64 = 25_000;

/// What is known about the paper besides the fields.
#[derive(Debug, Default)]
pub struct About<'a> {
    pub text: &'a str,
    pub recipient: &'a str,
    pub tax_number: &'a str,
    pub confirmed: bool,
}

/// `r`: the receipt with the new values.
pub fn hints(r: &Receipt, about: &About, ctx: &Context) -> Vec<Hint> {
    let mut out = vec![];
    let mut add = |kind, text: String| out.push(Hint { kind, text });
    if let Some(t) = duplicate(r, ctx) {
        add(HintKind::Duplicate, t);
    }
    if let Some(h) = rules::missing(r) {
        add(h.kind, h.text);
    }
    let f = &r.fields;
    // a ticket needs no name on it
    if !r.files.is_empty() && !r.is_foreign() && f.category != "fahrt" && f.gross.is_some_and(|g| g > SMALL) {
        let name = about.recipient.is_empty();
        let number = about.tax_number.chars().filter(char::is_ascii_digit).count() < 5 && !has_tax_number(about.text);
        let lacks = match (name, number) {
            (true, true) => "fehlen Empfänger und Steuernummer",
            (true, false) => "fehlt der Empfänger",
            (false, true) => "fehlt die Steuernummer",
            (false, false) => "",
        };
        if !lacks.is_empty() {
            add(HintKind::Check, format!("Über 250\u{a0}€: Auf der Rechnung {lacks}."));
        }
    }
    if f.gross.is_some_and(|g| g < 0) {
        add(HintKind::Check, "Das ist eine Gutschrift.".into());
    }
    if about.confirmed && r.marks.get(&Field::Gross).is_some_and(|m: &Mark| m.doubt.is_empty()) {
        add(HintKind::Confirmed, "Der Kassencode bestätigt den Betrag.".into());
    }
    out
}

fn has_tax_number(text: &str) -> bool {
    let low = text.to_lowercase();
    low.lines().any(|l| {
        let digits = l.chars().filter(char::is_ascii_digit).count();
        digits >= 9 && ["steuernummer", "steuer-nr", "steuernr", "st.-nr", "st.nr", "st-nr", "ust-id", "ust.-id", "ustid", "umsatzsteuer-id", "vat", "uid"].iter().any(|w| l.contains(w))
    }) || low.split(|c: char| !c.is_alphanumeric()).any(|w| w.strip_prefix("de").or(w.strip_prefix("atu")).is_some_and(|d| (8..=9).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit())))
}

fn duplicate(r: &Receipt, ctx: &Context) -> Option<String> {
    let others = || ctx.earlier.iter().filter(|o| o.id != r.id && o.deleted.is_none());
    let name = |o: &Receipt| {
        let day = o.fields.date.map(|d| format!(" vom {}", format::date(d))).unwrap_or_default();
        let worth = o.fields.gross.map(|g| format!(", {}", format::money(g, o.currency()))).unwrap_or_default();
        format!("„{}“{day}{worth}", o.title())
    };
    if let Some(o) = others().find(|o| o.files.iter().any(|f| r.files.iter().any(|g| f.id == g.id))) {
        return Some(format!("Dieselbe Datei wie bei {}.", name(o)));
    }
    let f = &r.fields;
    let merchant = |o: &&Receipt| has_name(&o.fields.merchant, &f.merchant) || has_name(&f.merchant, &o.fields.merchant);
    let number = plain(&f.number);
    if let Some(o) = others().filter(merchant).find(|o| number.len() >= 3 && plain(&o.fields.number) == number && o.fields.date.zip(f.date).is_none_or(|(a, b)| a == b)) {
        return Some(format!("Dieselbe Belegnummer wie bei {}.", name(o)));
    }
    if f.date.is_some()
        && f.gross.is_some()
        && let Some(o) = others().filter(merchant).find(|o| o.fields.date == f.date && o.fields.gross == f.gross && o.currency() == r.currency())
    {
        return Some(format!("Händler, Datum und Betrag wie bei {}.", name(o)));
    }
    // by somebody else: that it happened is enough to know
    ctx.same_files.then(|| "Diese Datei wurde schon eingereicht.".into())
}
