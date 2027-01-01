//! For Excel: real numbers and dates, filters, and sums that follow them.

use crate::book::{Book, Part, split};
use crate::{ExportError, OnProgress, Progress, Report};
use chrono::NaiveDate;
use groschen_model::format::digits;
use groschen_model::receipt::Cents;
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet, XlsxError};
use std::io::{Seek, Write};

impl From<XlsxError> for ExportError {
    fn from(e: XlsxError) -> Self {
        match e {
            XlsxError::IoError(e) => Self::Write(e),
            e => Self::Failed(e.to_string()),
        }
    }
}

struct Look {
    head: Format,
    head_right: Format,
    text: Format,
    date: Format,
    euro: Format,
    amount: Format,
    total: Format,
    total_euro: Format,
}

/// Excel shows points and commas as the computer is set; the pattern itself is always written like this.
const EURO: &str = "#,##0.00\\ \"€\"";

impl Look {
    fn new() -> Self {
        let font = || Format::new().set_font_name("Calibri").set_font_size(11.0);
        let body = || font().set_align(FormatAlign::Top);
        let head = || font().set_bold().set_border_bottom(FormatBorder::Thin).set_align(FormatAlign::Top);
        let total = || font().set_bold().set_border_top(FormatBorder::Thin);
        Self {
            head: head(),
            head_right: head().set_align(FormatAlign::Right),
            text: body(),
            date: body().set_num_format("dd.mm.yyyy").set_align(FormatAlign::Left),
            euro: body().set_num_format(EURO),
            amount: body().set_num_format("#,##0.00"),
            total: total(),
            total_euro: total().set_num_format(EURO),
        }
    }
}

enum Value<'a> {
    Text(&'a str),
    Number(u32),
    Date(Option<NaiveDate>),
    Euro(Option<Cents>),
    /// In its own currency.
    Amount(Option<Cents>, &'a str),
}

use Value::{Amount, Date, Euro, Number, Text};

fn put(s: &mut Worksheet, look: &Look, row: u32, values: &[Value]) -> Result<(), XlsxError> {
    for (c, v) in values.iter().enumerate() {
        let c = c as u16;
        match v {
            Text("") | Date(None) | Euro(None) | Amount(None, _) => {}
            // more does not fit into a cell
            Text(t) if t.len() > 32_000 => _ = s.write_with_format(row, c, t.chars().take(8_000).collect::<String>(), &look.text)?,
            Text(t) => _ = s.write_with_format(row, c, *t, &look.text)?,
            Number(n) => _ = s.write_with_format(row, c, *n, &look.text)?,
            Date(Some(d)) => _ = s.write_with_format(row, c, d, &look.date)?,
            Euro(Some(v)) => _ = s.write_with_format(row, c, *v as f64 / 100.0, &look.euro)?,
            Amount(Some(v), currency) => _ = s.write_with_format(row, c, *v as f64 / 10f64.powi(digits(currency) as i32), &look.amount)?,
        }
    }
    Ok(())
}

/// The head of a table: name, width, and whether it stands on the right.
type Head = (&'static str, f64, bool);

fn begin(s: &mut Worksheet, look: &Look, heads: &[Head]) -> Result<(), XlsxError> {
    for (c, (name, width, right)) in heads.iter().enumerate() {
        s.write_with_format(0, c as u16, *name, if *right { &look.head_right } else { &look.head })?;
        s.set_column_width(c as u16, *width)?;
    }
    s.set_freeze_panes(1, 0)?;
    s.set_landscape();
    s.set_paper_size(9);
    s.set_print_fit_to_pages(1, 0);
    s.set_repeat_rows(0, 0)?;
    Ok(())
}

/// Filters and a last row with the sums of what the filter shows. `rows` is without the head.
fn finish(s: &mut Worksheet, look: &Look, heads: &[Head], rows: u32, sums: &[(u16, Cents)]) -> Result<(), XlsxError> {
    let last = heads.len() as u16 - 1;
    for c in 0..=last {
        s.write_blank(rows + 1, c, &look.total)?;
    }
    s.write_with_format(rows + 1, 0, "Summe", &look.total)?;
    for (c, sum) in sums {
        let name = column(*c);
        // with the result, for programs that do not calculate
        let f = Formula::new(if rows == 0 { "=0".into() } else { format!("=SUBTOTAL(109,{name}2:{name}{})", rows + 1) }).set_result(format!("{}", *sum as f64 / 100.0));
        s.write_formula_with_format(rows + 1, *c, f, &look.total_euro)?;
    }
    if rows > 0 {
        s.autofilter(0, 0, rows, last)?;
    }
    Ok(())
}

fn column(c: u16) -> char {
    debug_assert!(c < 26);
    (b'A' + c as u8) as char
}

const RECEIPTS: [Head; 18] = [
    ("Nr.", 7.0, true), ("Datum", 12.0, false), ("Person", 22.0, false), ("Was", 32.0, false), ("Händler", 28.0, false), ("Anlass", 28.0, false), ("Teilnehmer", 24.0, false), ("Belegnummer", 16.0, false), ("Kategorie", 20.0, false),
    ("Reise", 22.0, false), ("Kunde oder Projekt", 24.0, false), ("Kostenstelle", 20.0, false), ("Bezahlt mit", 16.0, false), ("Status", 14.0, false), ("Betrag", 12.0, true), ("Währung", 10.0, false), ("In Euro", 14.0, true), ("Steuer in Euro", 15.0, true),
];
const TAXES: [Head; 9] = [("Nr.", 7.0, true), ("Datum", 12.0, false), ("Person", 22.0, false), ("Händler", 28.0, false), ("Kategorie", 20.0, false), ("Steuersatz", 18.0, false), ("Netto", 14.0, true), ("Steuer", 14.0, true), ("Brutto", 14.0, true)];
const TRIPS: [Head; 14] = [
    ("Person", 22.0, false), ("Reise", 26.0, false), ("Ort", 18.0, false), ("Kunde oder Projekt", 24.0, false), ("Kostenstelle", 20.0, false), ("Datum", 12.0, false), ("Abwesenheit", 17.0, false), ("Satz für", 24.0, false), ("Pauschale", 13.0, true), ("Kürzung", 13.0, true),
    ("Übernachtung", 14.0, true), ("Summe", 13.0, true), ("Status", 14.0, false), ("Hinweis", 44.0, false),
];

pub fn write<W: Write + Seek + Send>(b: &Book, out: &mut W, progress: OnProgress) -> Result<Report, ExportError> {
    let (mut book, look) = (Workbook::new(), Look::new());
    let total = b.rows.len();
    let s = book.add_worksheet().set_name("Belege")?;
    begin(s, &look, &RECEIPTS)?;
    let mut tax = 0;
    for (i, r) in b.rows.iter().enumerate() {
        if !progress(Progress { done: i, total }) {
            return Err(ExportError::Cancelled);
        }
        let (x, f) = (r.receipt, &r.receipt.fields);
        // foreign tax is none the tax office here gives back
        let mine: Cents = split(x).iter().map(|p| p.tax).sum();
        tax += mine;
        put(s, &look, i as u32 + 1, &[
            Number(r.number as u32), Date(f.date), Text(&r.person), Text(&f.what), Text(&f.merchant), Text(&f.occasion), Text(&f.guests), Text(&f.number), Text(&r.category), Text(&r.trip), Text(&f.project), Text(&r.cost_center), Text(f.payment.label()), Text(x.status.label()),
            Amount(f.gross, x.currency()), Text(x.currency()), Euro(x.euro()), Euro(Some(mine).filter(|m| *m != 0)),
        ])?;
    }
    finish(s, &look, &RECEIPTS, total as u32, &[(16, b.sum.euro), (17, tax)])?;
    taxes(&mut book, &look, b)?;
    if !b.trips.is_empty() {
        trips(&mut book, &look, b)?;
    }
    let title = [b.title, b.selection.period.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    book.set_properties(&rust_xlsxwriter::DocProperties::new().set_title(title).set_company(b.selection.company.trim()));
    book.save_to_writer(out)?;
    progress(Progress { done: total, total });
    Ok(Report { receipts: total, missing: vec![] })
}

fn taxes(book: &mut Workbook, look: &Look, b: &Book) -> Result<(), XlsxError> {
    let s = book.add_worksheet().set_name("Steuer")?;
    begin(s, look, &TAXES)?;
    let mut n = 0;
    for r in &b.rows {
        for p in split(r.receipt) {
            n += 1;
            let f = &r.receipt.fields;
            put(s, look, n, &[Number(r.number as u32), Date(f.date), Text(&r.person), Text(&f.merchant), Text(&r.category), Text(&label(p.part)), Euro(Some(p.net)), Euro(Some(p.tax)), Euro(Some(p.gross))])?;
        }
    }
    let sum = |v: fn(&crate::book::TaxSum) -> Cents| b.taxes.iter().map(v).sum::<Cents>();
    finish(s, look, &TAXES, n, &[(6, sum(|t| t.net)), (7, sum(|t| t.tax)), (8, sum(|t| t.gross))])?;
    // beside it: the sums for every rate, whatever the filter shows
    for (c, (name, width, right)) in [("Steuersatz", 18.0, false), ("Netto", 14.0, true), ("Steuer", 14.0, true), ("Brutto", 14.0, true)].into_iter().enumerate() {
        s.write_with_format(0, 10 + c as u16, name, if right { &look.head_right } else { &look.head })?;
        s.set_column_width(10 + c as u16, width)?;
    }
    for (i, t) in b.taxes.iter().enumerate() {
        let row = i as u32 + 1;
        s.write_with_format(row, 10, label(t.part), &look.text)?;
        for (c, (from, v)) in [('G', t.net), ('H', t.tax), ('I', t.gross)].into_iter().enumerate() {
            // SUMIFS would take "19 %" for a number
            let f = Formula::new(format!("=SUMPRODUCT(($F$2:$F${end}=$K{})*{from}$2:{from}${end})", row + 1, end = n + 1)).set_result(format!("{}", v as f64 / 100.0));
            s.write_formula_with_format(row, 11 + c as u16, f, &look.euro)?;
        }
    }
    Ok(())
}

/// As text: "19 %" is a name here, no number to calculate with.
fn label(p: Part) -> String {
    p.label().replace('\u{a0}', " ")
}

fn trips(book: &mut Workbook, look: &Look, b: &Book) -> Result<(), XlsxError> {
    let s = book.add_worksheet().set_name("Reisen")?;
    begin(s, look, &TRIPS)?;
    let mut n = 0;
    for t in &b.trips {
        for d in &t.settlement.allowance.days {
            n += 1;
            let off = Some(-d.reduction).filter(|r| *r != 0);
            put(s, look, n, &[
                Text(&t.person), Text(&t.trip.title), Text(&t.trip.place), Text(&t.trip.project), Text(&t.cost_center), Date(Some(d.date)), Text(d.class.label()), Text(&d.name), Euro(Some(d.base)), Euro(off), Euro(Some(d.night).filter(|n| *n != 0)), Euro(Some(d.total)), Text(t.trip.status.label()), Text(&d.note),
            ])?;
        }
    }
    let sum = |v: fn(&groschen_model::Allowance) -> Cents| b.trips.iter().map(|t| v(&t.settlement.allowance)).sum::<Cents>();
    finish(s, look, &TRIPS, n, &[(8, sum(|a| a.base)), (9, -sum(|a| a.reduction)), (10, sum(|a| a.nights)), (11, sum(|a| a.total))])
}
