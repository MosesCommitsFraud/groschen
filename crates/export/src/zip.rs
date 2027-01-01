//! The originals with names that say what they are, and a table of contents.

use crate::book::{Book, Row};
use crate::names::{Taken, of_file};
use crate::{ExportError, Files, OnProgress, Progress, Report};
use groschen_model::receipt::Cents;
use groschen_model::{FileRef, format};
use std::io::{Seek, Write};
use ::zip::write::SimpleFileOptions;
use ::zip::{CompressionMethod, DateTime, ZipWriter, result::ZipError};

impl From<ZipError> for ExportError {
    fn from(e: ZipError) -> Self {
        match e {
            ZipError::Io(e) => Self::Write(e),
            e => Self::Failed(e.to_string()),
        }
    }
}

/// Pictures and PDFs are compressed already.
fn options(file: &FileRef, row: &Row) -> SimpleFileOptions {
    let packed = file.is_image() || file.is_pdf();
    options_for(if packed { CompressionMethod::Stored } else { CompressionMethod::Deflated }).last_modified_time(row.receipt.fields.date.and_then(|d| DateTime::from_date_and_time(u16::try_from(chrono::Datelike::year(&d)).ok()?, chrono::Datelike::month(&d) as u8, chrono::Datelike::day(&d) as u8, 12, 0, 0).ok()).unwrap_or_default())
}

fn options_for(method: CompressionMethod) -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(method).large_file(false)
}

pub fn write<W: Write + Seek>(book: &Book, files: &dyn Files, out: &mut W, progress: OnProgress) -> Result<Report, ExportError> {
    let mut zip = ZipWriter::new(out);
    let mut taken = Taken::default();
    // nothing else may have the names of the tables
    let (index, trips) = (taken.give("Übersicht", "csv"), taken.give("Reisen", "csv"));
    let mut report = Report { receipts: book.rows.len(), ..Default::default() };
    let mut names: Vec<Vec<String>> = vec![];
    for (i, row) in book.rows.iter().enumerate() {
        if !progress(Progress { done: i, total: book.rows.len() }) {
            return Err(ExportError::Cancelled);
        }
        let mut mine = vec![];
        for file in &row.receipt.files {
            match files.load(&file.id) {
                Ok(data) => {
                    let name = of_file(row, file, &mut taken);
                    zip.start_file(&name, options(file, row))?;
                    zip.write_all(&data)?;
                    mine.push(name);
                }
                Err(_) => {
                    report.missing.push(format!("Nr. {}: {}", row.number, file.name));
                    mine.push(format!("fehlt: {}", file.name));
                }
            }
        }
        names.push(mine);
    }
    zip.start_file(index, options_for(CompressionMethod::Deflated))?;
    zip.write_all(receipts_csv(book, &names).as_bytes())?;
    if !book.trips.is_empty() {
        zip.start_file(trips, options_for(CompressionMethod::Deflated))?;
        zip.write_all(trips_csv(book).as_bytes())?;
    }
    zip.finish()?.flush()?;
    progress(Progress { done: book.rows.len(), total: book.rows.len() });
    Ok(report)
}

/// For Excel in German: marked as UTF-8, semicolons, commas in numbers.
#[derive(Default)]
struct Csv(String);

enum Cell {
    Text(String),
    Number(String),
}

fn text(s: impl Into<String>) -> Cell {
    Cell::Text(s.into())
}

fn money(v: Option<Cents>, currency: &str) -> Cell {
    Cell::Number(v.map(|v| format::amount(v, currency).replace('.', "").replace('−', "-")).unwrap_or_default())
}

impl Csv {
    fn line(&mut self, cells: impl IntoIterator<Item = Cell>) {
        if self.0.is_empty() {
            self.0.push('\u{feff}');
        }
        for (i, c) in cells.into_iter().enumerate() {
            if i > 0 {
                self.0.push(';');
            }
            match c {
                Cell::Number(n) => self.0.push_str(&n),
                Cell::Text(t) => {
                    // what somebody typed must not become a formula
                    let guard = if t.starts_with(['=', '+', '-', '@', '\t', '\r']) { "'" } else { "" };
                    if t.contains([';', '"', '\n', '\r']) { self.0.push_str(&format!("\"{guard}{}\"", t.replace('"', "\"\""))) } else { self.0.extend([guard, &t]) }
                }
            }
        }
        self.0.push_str("\r\n");
    }
}

fn receipts_csv(book: &Book, names: &[Vec<String>]) -> String {
    let mut c = Csv::default();
    c.line(["Nr.", "Datum", "Person", "Was", "Händler", "Anlass", "Teilnehmer", "Belegnummer", "Kategorie", "Reise", "Kunde oder Projekt", "Kostenstelle", "Bezahlt mit", "Status", "Betrag", "Währung", "Betrag in Euro", "Steuer", "Dateien"].map(text));
    for (row, files) in book.rows.iter().zip(names) {
        let (r, f) = (row.receipt, &row.receipt.fields);
        let taxes = f.taxes.iter().map(|t| format!("{} {}", format::rate(t.rate), format::amount(t.tax, r.currency()))).collect::<Vec<_>>().join(", ").replace('\u{a0}', " ");
        c.line([
            Cell::Number(row.number.to_string()),
            text(f.date.map(format::date).unwrap_or_default()),
            text(&row.person),
            text(&f.what),
            text(&f.merchant),
            text(&f.occasion),
            text(&f.guests),
            text(&f.number),
            text(&row.category),
            text(&row.trip),
            text(&f.project),
            text(&row.cost_center),
            text(f.payment.label()),
            text(r.status.label()),
            money(f.gross, r.currency()),
            text(r.currency()),
            money(r.euro(), "EUR"),
            text(taxes),
            text(files.join("\n")),
        ]);
    }
    c.line((0..19).map(|i| match i {
        3 => text("Summe"),
        16 => money(Some(book.sum.euro), "EUR"),
        _ => text(""),
    }));
    c.0
}

fn trips_csv(book: &Book) -> String {
    let mut c = Csv::default();
    c.line(["Person", "Reise", "Ort", "Datum", "Dauer", "Satz", "Pauschale", "Kürzung", "Übernachtung", "Summe", "Hinweis"].map(text));
    for t in &book.trips {
        for d in &t.settlement.allowance.days {
            let e = |v| money(Some(v), "EUR");
            c.line([text(&t.person), text(&t.trip.title), text(&t.trip.place), text(format::date(d.date)), text(d.class.label()), text(&d.name), e(d.base), e(-d.reduction), e(d.night), e(d.total), text(&d.note)]);
        }
    }
    c.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_stay_cells() {
        let mut c = Csv::default();
        c.line([text("a;b"), text("=1+1"), text("sagt \"ja\"\nund nein"), money(Some(-123456), "EUR"), money(None, "EUR"), text("-5 Grad; kalt")]);
        assert_eq!(c.0, "\u{feff}\"a;b\";'=1+1;\"sagt \"\"ja\"\"\nund nein\";-1234,56;;\"'-5 Grad; kalt\"\r\n");
    }
}
