//! The first pages: sums, then every receipt as a row, then the trips day by day.

use super::canvas::Style;
use super::font::Font;
use super::table::{BODY, Cell, Flow, SMALL, Table, bold, cell, left, right};
use crate::book::{Book, Part, Row, TripRow};
use groschen_model::receipt::Cents;
use groschen_model::{Status, format};

const TITLE: Style = Style::new(20.0).bold();
const HEADING: Style = Style::new(12.0).bold();
const SIDE: f32 = 42.0;
/// The last row of a table waits for the sum below it, so that it is not alone on the next page.
fn with_total(i: usize, n: usize) -> f32 {
    if i + 1 == n { Table::plain() } else { 0.0 }
}

const WIDE: f32 = super::A4.1 - 2.0 * SIDE;

/// The pages, and on which of them (from 0) the chapters begin.
pub struct Overview<'f> {
    pub flow: Flow<'f>,
    pub chapters: Vec<(&'static str, usize)>,
}

fn euro(v: Cents) -> String {
    format::money(v, "EUR")
}

/// Nothing instead of a zero that says nothing.
fn some(v: Cents) -> String {
    if v == 0 { String::new() } else { euro(v) }
}

fn strong(v: Cents) -> Cell {
    bold(euro(v))
}

pub fn receipts(n: usize) -> String {
    if n == 1 { "1 Beleg".into() } else { format!("{n} Belege") }
}

pub fn lay<'f>(fonts: &'f [Font; 2], b: &Book) -> Overview<'f> {
    let mut f = Flow::new(fonts, (super::A4.1, super::A4.0), SIDE, 42.0, 46.0);
    f.y = 36.0;
    f.heading(b.title, TITLE);
    let one = (b.people.len() == 1).then(|| b.people[0].name.as_str());
    let subtitle = [one.unwrap_or_default().to_string(), b.subtitle()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    f.y += 7.0;
    f.paragraph(&subtitle, Style::new(10.5).soft());
    f.y += 22.0;
    people(&mut f, b);
    f.y += 24.0;
    categories_and_taxes(&mut f, b);
    let mut chapters = vec![("Übersicht", 0)];
    if !b.rows.is_empty() {
        f.break_page();
        chapters.push(("Belege", f.pages.len() - 1));
        f.heading("Belege", HEADING);
        f.y += 8.0;
        rows(&mut f, b);
    }
    if !b.trips.is_empty() {
        // a short table is not worth a page of its own
        if f.room() < 220.0 { f.break_page() } else { f.y += 30.0 }
        chapters.push(("Reisen", f.pages.len() - 1));
        f.heading("Reisen", HEADING);
        f.y += 10.0;
        b.trips.iter().enumerate().for_each(|(i, t)| trip(&mut f, t, i > 0));
    }
    Overview { flow: f, chapters }
}

fn people(f: &mut Flow, b: &Book) {
    let cols = [left("Person", WIDE - 510.0), right("Anzahl", 60.0), right("Belege", 90.0), right("davon Firma bezahlt", 110.0), right("Pauschalen", 80.0), right("Erstattung", 85.0), right("davon offen", 85.0)];
    let x = f.left;
    let mut t = Table::new(&cols, x);
    for (i, p) in b.people.iter().enumerate() {
        t.row(f, &[cell(&p.name), cell(p.receipts.count.to_string()), cell(euro(p.receipts.euro)), cell(some(p.by_company)), cell(some(p.allowance)), cell(euro(p.refund)), cell(euro(p.open))], None, true, with_total(i, b.people.len()));
    }
    let s = b.total();
    if b.people.len() != 1 {
        t.total(f, &[bold("Summe"), bold(s.receipts.count.to_string()), strong(s.receipts.euro), strong(s.by_company), strong(s.allowance), strong(s.refund), strong(s.open)]);
    }
    if b.sum.unknown > 0 {
        f.paragraph(&unknown(b.sum.unknown), SMALL);
    }
}

fn unknown(n: usize) -> String {
    format!("{} ohne Betrag in Euro, in keiner Summe enthalten", receipts(n))
}

fn categories_and_taxes(f: &mut Flow, b: &Book) {
    let half = (WIDE - 36.0) / 2.0;
    let rows = b.categories.len().max(b.taxes.len()) as f32 + 3.0;
    f.need((rows * Table::plain()).min(300.0));
    let (page, start) = (f.pages.len(), f.y);
    let cols = [left("Kategorie", half - 150.0), right("Anzahl", 60.0), right("Betrag", 90.0)];
    let x = f.left;
    let mut t = Table::new(&cols, x);
    for (i, (name, s)) in b.categories.iter().enumerate() {
        t.row(f, &[cell(name), cell(s.count.to_string()), cell(euro(s.euro))], None, true, with_total(i, b.categories.len()));
    }
    t.total(f, &[bold("Summe"), bold(b.sum.count.to_string()), strong(b.sum.euro)]);
    let end = f.y;
    if f.pages.len() == page {
        f.y = start;
    } else {
        f.y += 24.0;
    }
    let beside = f.pages.len() == page;
    let cols = [left("Steuersatz", half - 250.0), right("Netto", 90.0), right("Steuer", 70.0), right("Brutto", 90.0)];
    let mut t = Table::new(&cols, if beside { x + half + 36.0 } else { x });
    for (i, s) in b.taxes.iter().enumerate() {
        let split = matches!(s.part, Part::Rate(_));
        t.row(f, &[cell(s.part.label()), cell(if split { euro(s.net) } else { String::new() }), cell(if split { euro(s.tax) } else { String::new() }), cell(euro(s.gross))], None, true, with_total(i, b.taxes.len()));
    }
    let sum = |v: fn(&crate::book::TaxSum) -> Cents| b.taxes.iter().filter(|s| matches!(s.part, Part::Rate(_))).map(v).sum::<Cents>();
    t.total(f, &[bold("Summe"), strong(sum(|s| s.net)), strong(sum(|s| s.tax)), strong(b.sum.euro)]);
    if beside {
        f.y = f.y.max(end);
    }
}

fn rows(f: &mut Flow, b: &Book) {
    let several = b.people.len() > 1;
    let cols = [right("Nr.", 30.0), left("Datum", 58.0), left("Beleg", 172.0), left("Anlass", 130.0), left("Kategorie", 100.0), left("Projekt, Kostenstelle", 0.0), right("Satz", 38.0), right("Steuer", 56.0), right("Betrag", 72.0)];
    let rest = WIDE - cols.iter().map(|c| c.w).sum::<f32>();
    let cols = cols.map(|c| if c.w == 0.0 { left(c.title, rest) } else { c });
    let x = f.left;
    let mut t = Table::new(&cols, x);
    let mut person = None;
    for r in &b.rows {
        if several && person != Some(&r.receipt.person) {
            person = Some(&r.receipt.person);
            let mine = b.rows.iter().filter(|o| o.receipt.person == r.receipt.person).map(|o| o.receipt);
            let sum = groschen_model::overview::sum(mine);
            let none = Cell::default;
            t.row(f, &[none(), Cell::default(), bold(&r.person), none(), none(), none(), none(), none(), strong(sum.euro)], None, true, 2.0 * Table::plain());
        }
        t.row(f, &row(r), Some(r.number), true, with_total(r.number - 1, b.rows.len()));
    }
    let none = Cell::default;
    t.total(f, &[none(), none(), bold(format!("Summe, {}", receipts(b.rows.len()))), none(), none(), none(), none(), none(), strong(b.sum.euro)]);
}

fn row(r: &Row) -> Vec<Cell> {
    let f = &r.receipt.fields;
    let currency = r.receipt.currency();
    let what = r.receipt.title();
    let mut name = cell(what);
    if f.merchant != what {
        name = name.line(&f.merchant, SMALL);
    }
    if r.receipt.files.is_empty() {
        name = name.line("Ohne Datei", SMALL);
    }
    let (mut rates, mut taxes) = (Cell::default(), Cell::default());
    for t in &f.taxes {
        rates = rates.line(format::rate(t.rate), BODY);
        taxes = taxes.line(if r.receipt.is_foreign() { format::money(t.tax, currency) } else { format::amount(t.tax, currency) }, BODY);
    }
    let mut amount = match r.receipt.euro() {
        Some(e) => cell(euro(e)),
        None => cell("–"),
    };
    if let Some(g) = f.gross.filter(|_| r.receipt.is_foreign()) {
        amount = amount.line(format::money(g, currency), SMALL);
    }
    if !f.payment.is_refunded() {
        amount = amount.line(f.payment.label(), SMALL);
    }
    vec![
        cell(r.number.to_string()),
        cell(f.date.map(format::date).unwrap_or_else(|| "–".into())),
        name,
        // the tax office wants to know why and with whom
        Cell::default().lines(&f.occasion, BODY, 12).lines(&f.guests, SMALL, 20),
        cell(&r.category),
        if f.project.is_empty() { cell(&r.cost_center) } else { cell(&f.project).line(&r.cost_center, SMALL) },
        rates,
        taxes,
        amount,
    ]
}

fn trip(f: &mut Flow, t: &TripRow, again: bool) {
    let (trip, s) = (t.trip, &t.settlement);
    if again {
        f.y += 22.0;
    }
    let days = s.allowance.days.len() as f32;
    f.need(((days + 5.0) * Table::plain()).min(260.0));
    f.y += 14.0;
    let title = [trip.title.trim(), trip.place.trim()].into_iter().find(|s| !s.is_empty()).unwrap_or("Reise");
    let (x, y, edge) = (f.left, f.y, f.right);
    let head = Style::new(10.0).bold();
    f.page().text(x, y, title, head);
    let from_to = format!("{} bis {}", format::time(trip.start), format::time(trip.end));
    f.page().text_right(edge, y, &from_to, BODY.soft());
    let about = [t.person.as_str(), if trip.place.trim() == title { "" } else { trip.place.trim() }, if trip.project.trim() == title { "" } else { &trip.project }, &t.cost_center].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    f.y += 1.5;
    f.paragraph(&about, BODY.soft());
    f.y += 7.0;
    let cols = [left("Datum", 66.0), left("Abwesenheit", 92.0), left("Satz für", WIDE - 582.0), right("Pauschale", 74.0), right("Frühstück", 70.0), right("Mittagessen", 70.0), right("Abendessen", 70.0), right("Übernachtung", 76.0), right("Summe", 64.0)];
    let mut table = Table::new(&cols, x);
    for (i, d) in s.allowance.days.iter().enumerate() {
        table.row(f, &[cell(format::date(d.date)), cell(d.class.label()), cell(&d.name).line(&d.note, SMALL), cell(some(d.base)), cell(some(-d.breakfast)), cell(some(-d.lunch)), cell(some(-d.dinner)), cell(some(d.night)), cell(euro(d.total))], None, true, with_total(i, s.allowance.days.len()));
    }
    let off = |v: fn(&groschen_model::allowance::AllowanceDay) -> Cents| bold(some(-s.allowance.days.iter().map(v).sum::<Cents>()));
    table.total(f, &[bold("Pauschalen"), Cell::default(), Cell::default(), bold(some(s.allowance.base)), off(|d| d.breakfast), off(|d| d.lunch), off(|d| d.dinner), bold(some(s.allowance.nights)), strong(s.allowance.total)]);
    f.y += 5.0;
    let paid = if trip.status == Status::Refunded { " · Pauschalen erstattet" } else { "" };
    let sums = format!("Eigene Belege {} · Firma bezahlt {} · Erstattung {}{paid}", euro(s.by_person), euro(s.by_company), euro(s.refund));
    f.paragraph(&sums, BODY);
    f.y += 2.0;
    for n in s.allowance.notes.iter().chain(s.hints.iter().map(|h| &h.text)) {
        f.paragraph(n, BODY.soft());
    }
    if s.unknown > 0 {
        f.paragraph(&unknown(s.unknown), BODY.soft());
    }
}
