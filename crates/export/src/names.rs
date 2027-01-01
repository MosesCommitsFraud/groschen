//! Names of the files in the ZIP: they say what is in them, and every system can unpack them.

use crate::book::Row;
use groschen_model::{FileRef, format};
use std::collections::HashSet;

/// Characters. Windows allows 260 for the whole path, and folders need room too.
const LONGEST: usize = 120;
/// Bytes of a name that most file systems can hold, less some room for " (12)".
const BYTES: usize = 230;

/// "2027-01-13 Gasthaus Zur Linde 105,00 EUR – Anna Beispiel"; without the ending and not unique yet.
fn speaking(row: &Row) -> String {
    let r = row.receipt;
    let date = r.fields.date.map_or("ohne Datum".into(), |d| d.format("%Y-%m-%d").to_string());
    let who = [&r.fields.merchant, &r.fields.what].into_iter().map(|s| clean(s)).find(|s| !s.is_empty()).unwrap_or_else(|| "Beleg".into());
    let amount = r.fields.gross.map(|g| format!(" {} {}", format::amount(g, r.currency()).replace('−', "-"), clean(r.currency()))).unwrap_or_default();
    let person = shorten(&clean(&row.person), 40);
    let fixed = date.chars().count() + amount.chars().count() + person.chars().count() + 4;
    format!("{date} {}{amount} – {person}", shorten(&who, LONGEST.saturating_sub(fixed + 10)))
}

fn shorten(s: &str, most: usize) -> String {
    if s.chars().count() <= most { s.into() } else { format!("{}…", s.chars().take(most.saturating_sub(1)).collect::<String>().trim_end()) }
}

/// Without what Windows forbids, what cannot be seen, and what turns the direction of the text around.
fn clean(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '|' => '-',
            '"' => '\'',
            '<' | '>' | '?' | '*' => ' ',
            '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fffd}' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(['.', ' ', '-']).to_string()
}

/// From the kind, as the name may say anything; the name only where the kind is not known.
fn ending(f: &FileRef) -> String {
    match f.kind.as_str() {
        "image/jpeg" => "jpg".into(),
        "image/png" => "png".into(),
        "image/webp" => "webp".into(),
        "image/heic" | "image/heif" => "heic".into(),
        "image/tiff" => "tif".into(),
        "image/gif" => "gif".into(),
        "application/pdf" => "pdf".into(),
        "text/xml" | "application/xml" => "xml".into(),
        "text/plain" => "txt".into(),
        // never something a double click would run
        _ => f.name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).filter(|e| matches!(e.as_str(), "eml" | "msg" | "csv" | "docx" | "xlsx" | "odt" | "ods" | "bmp")).unwrap_or_else(|| "bin".into()),
    }
}

/// Names that were given already. Windows and macOS do not tell upper from lower case.
#[derive(Default)]
pub struct Taken(HashSet<String>);

impl Taken {
    pub fn give(&mut self, name: &str, ending: &str) -> String {
        let mut stem = name.trim_end_matches(['.', ' ']).to_string();
        while stem.len() > BYTES {
            stem.pop();
        }
        // names of devices, with any ending
        if matches!(stem.split('.').next().unwrap_or("").trim().to_ascii_uppercase().as_str(), "CON" | "PRN" | "AUX" | "NUL") || stem.is_empty() {
            stem.insert(0, '_');
        }
        for n in 1.. {
            let name = if n == 1 { format!("{stem}.{ending}") } else { format!("{stem} ({n}).{ending}") };
            if self.0.insert(name.to_lowercase()) {
                return name;
            }
        }
        unreachable!("there are enough numbers")
    }
}

pub fn of_file(row: &Row, file: &FileRef, taken: &mut Taken) -> String {
    taken.give(&speaking(row), &ending(file))
}

/// What to suggest when saving: "Spesenabrechnung Januar 2027.pdf"
pub fn file_name(kind: crate::Kind, s: &crate::Selection) -> String {
    let book = [if s.title.trim().is_empty() { "Spesenabrechnung" } else { &s.title }, &s.period].map(clean).into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    Taken::default().give(&shorten(&book, LONGEST), kind.extension())
}

#[cfg(test)]
mod tests {
    use super::*;
    use groschen_model::{Fields, Receipt};

    fn name(merchant: &str, person: &str) -> String {
        let r = Receipt { fields: Fields { merchant: merchant.into(), gross: Some(-123456), date: "2027-01-13".parse().ok(), ..Default::default() }, ..Default::default() };
        let row = Row { number: 1, receipt: &r, person: person.into(), category: String::new(), cost_center: String::new(), trip: String::new() };
        of_file(&row, &FileRef { kind: "application/pdf".into(), ..Default::default() }, &mut Taken::default())
    }

    #[test]
    fn names_say_what_is_in_them() {
        assert_eq!(name("Gasthaus Zur Linde", "Anna Beispiel"), "2027-01-13 Gasthaus Zur Linde -1.234,56 EUR – Anna Beispiel.pdf");
        assert_eq!(name("", "A"), "2027-01-13 Beleg -1.234,56 EUR – A.pdf");
    }

    #[test]
    fn nothing_gets_out_of_the_folder() {
        for bad in ["../../etc/passwd", "..\\..\\x", "C:\\x", "a\0b", "\u{202e}fdp.exe", "???", "...", "a\nb\tc", "<>|\"*", &"Ä".repeat(500), &"🧾".repeat(500), "CON", " "] {
            for n in [name(bad, "P"), name("M", bad)] {
                assert!(!n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\u{202e}']) && !n.chars().any(char::is_control), "{n:?}");
                assert!(!n.starts_with('.') && n.ends_with(".pdf") && !n.contains(" .pdf") && n.chars().count() <= LONGEST + 5 && n.len() <= 255, "{n:?}");
            }
        }
    }

    #[test]
    fn every_name_is_there_once() {
        let mut t = Taken::default();
        assert_eq!([t.give("a", "pdf"), t.give("A", "pdf"), t.give("a", "jpg"), t.give("a (2)", "pdf"), t.give("nul", "txt"), t.give("", "x")], ["a.pdf", "A (2).pdf", "a.jpg", "a (2) (2).pdf", "_nul.txt", "_.x"]);
    }

    #[test]
    fn endings_come_from_the_kind() {
        let e = |kind: &str, name: &str| ending(&FileRef { kind: kind.into(), name: name.into(), ..Default::default() });
        assert_eq!([e("image/jpeg", "x.exe"), e("", "rechnung.EML"), e("application/x-msdownload", "x.exe"), e("", "x")], ["jpg", "eml", "bin", "bin"]);
    }
}
