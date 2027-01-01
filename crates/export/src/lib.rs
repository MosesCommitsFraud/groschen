//! Receipts and trips to take away: a PDF with everything in it, a ZIP of the originals, and a sheet for Excel.
//!
//! All three are made from the same [`book::Book`], so that they say the same. Files are loaded one after the other
//! and written at once; only one of them is in memory at any time.

mod book;
mod names;
mod pdf;
mod sheet;
mod zip;

pub use book::PersonSum;
pub use names::file_name;

use groschen_model::{Lists, Person, Rate, Receipt, Trip};
use std::io::{Seek, Write};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    Zip,
    Excel,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Pdf, Kind::Zip, Kind::Excel];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Pdf => "PDF mit Belegen",
            Kind::Zip => "Originale als ZIP",
            Kind::Excel => "Excel",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Kind::Pdf => "pdf",
            Kind::Zip => "zip",
            Kind::Excel => "xlsx",
        }
    }
}

/// What goes in. Deleted receipts and trips are left out.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    pub receipts: Vec<Receipt>,
    pub trips: Vec<Trip>,
    pub lists: Lists,
    pub people: Vec<Person>,
    pub rates: Vec<Rate>,
    /// Empty = "Spesenabrechnung".
    pub title: String,
    /// "Januar 2027"
    pub period: String,
    pub company: String,
}

/// Where the originals come from. Called from the thread the export runs on, one file at a time.
pub trait Files {
    /// The content of a file by its id, or why it is not to be had. That does not stop the export.
    fn load(&self, id: &str) -> Result<Vec<u8>, String>;
}

impl<F: Fn(&str) -> Result<Vec<u8>, String>> Files for F {
    fn load(&self, id: &str) -> Result<Vec<u8>, String> {
        self(id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Receipts that are finished.
    pub done: usize,
    pub total: usize,
}

/// How it went, for the message afterwards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub receipts: usize,
    /// Files that could not be loaded or shown, as "Nr. 12: scan.pdf".
    pub missing: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("Abgebrochen")]
    Cancelled,
    #[error("Die Datei lässt sich nicht schreiben: {0}")]
    Write(#[from] std::io::Error),
    /// Something in here is wrong, not in the receipts.
    #[error("Der Export ist fehlgeschlagen: {0}")]
    Failed(String),
}

/// Asked before every receipt; false stops the export.
pub type OnProgress<'a> = &'a mut dyn FnMut(Progress) -> bool;

/// The sums of everything together, as they stand in the overview. To show before anything is written.
pub fn total(selection: &Selection) -> PersonSum {
    book::Book::new(selection).total()
}

/// Writes to `out` from its present position, which has to be the beginning.
pub fn export<W: Write + Seek + Send>(kind: Kind, selection: &Selection, files: &dyn Files, out: &mut W, progress: OnProgress) -> Result<Report, ExportError> {
    let book = book::Book::new(selection);
    match kind {
        Kind::Pdf => pdf::write(&book, files, out, progress),
        Kind::Zip => zip::write(&book, files, out, progress),
        Kind::Excel => sheet::write(&book, out, progress),
    }
}

/// Complete or not at all: a file that is already there stays until the new one is finished.
pub fn export_to(kind: Kind, selection: &Selection, files: &dyn Files, path: &Path, progress: OnProgress) -> Result<Report, ExportError> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.part", groschen_model::new_id()));
    let part = path.with_file_name(name);
    let result = (|| {
        let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&part)?);
        let report = export(kind, selection, files, &mut out, progress)?;
        let file = out.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&part, path)?;
        Ok(report)
    })();
    if result.is_err() {
        std::fs::remove_file(&part).ok();
    }
    result
}
