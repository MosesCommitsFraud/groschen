//! Writes all three files and reads them again with other programs' code.

mod common;

use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use common::{Store, load, month, photo};
use groschen_export::{ExportError, Kind, Progress, Report, Selection, export, export_to};
use groschen_model::{FileRef, Page, Receipt, Status, file_id, overview, settlement};
use lopdf::{Document, Object};
use std::io::{Cursor, Read};

fn write(kind: Kind, s: &Selection, store: &Store) -> (Vec<u8>, Report) {
    let mut out = Cursor::new(vec![]);
    let report = export(kind, s, &load(store), &mut out, &mut |_| true).unwrap();
    (out.into_inner(), report)
}

fn pdf(s: &Selection, store: &Store) -> (Document, Report) {
    let (data, report) = write(Kind::Pdf, s, store);
    let d = Document::load_mem(&data).unwrap();
    // every object that is pointed to is there
    for o in d.objects.values() {
        check(&d, o);
    }
    (d, report)
}

fn check(d: &Document, o: &Object) {
    match o {
        Object::Reference(id) => assert!(d.get_object(*id).is_ok(), "{id:?} is missing"),
        Object::Array(a) => a.iter().for_each(|o| check(d, o)),
        Object::Dictionary(x) => x.iter().for_each(|(_, o)| check(d, o)),
        Object::Stream(s) => s.dict.iter().for_each(|(_, o)| check(d, o)),
        _ => {}
    }
}

/// What can be searched and copied on a page.
fn words(d: &Document, page: u32) -> String {
    d.extract_text(&[page]).unwrap().replace(['\u{a0}', '\n'], " ")
}

fn euro(v: i64) -> String {
    groschen_model::format::money(v, "EUR").replace('\u{a0}', " ")
}

#[test]
fn the_pdf_has_everything_and_adds_up() {
    let (s, store) = month();
    let (d, report) = pdf(&s, &store);
    assert_eq!(report, Report { receipts: 14, missing: vec!["Nr. 9: verschwunden.pdf".into(), "Nr. 9: kaputt.pdf".into()] });
    // 3 with tables; 11 receipts with one page, one with three, one with two notes, one without a file
    assert_eq!(d.get_pages().len(), 3 + 11 + 3 + 2);
    let sum = overview::sum(&s.receipts);
    assert_eq!((sum.euro, sum.unknown), (188484, 1));
    let first = words(&d, 1);
    // for persons, categories and rates
    assert_eq!(first.matches(&euro(sum.euro)).count(), 3, "{first}");
    assert!(first.contains("Seite 1 von 19") && first.contains("Spesenabrechnung"));
    let trips: Vec<_> = s.trips.iter().collect();
    let allowances: i64 = settlement::settlements(&trips, &[], &s.rates, &s.lists).iter().map(|s| s.allowance.total).sum();
    assert_eq!(allowances, 4480 + 26100);
    assert!(first.contains(&euro(allowances)), "{first}");
    let list = words(&d, 2);
    for t in ["Gasthaus Zur Linde", "Probst (Nordwerk)", "34,80 CHF", "Ohne Datei", "Firmenkarte"] {
        assert!(list.contains(t) || words(&d, 3).contains(t), "{t}: {list}");
    }
    assert!((2..=3).any(|p| words(&d, p).contains("Kundenbesuch Zürich")));
    let all: String = (4..=19).map(|p| words(&d, p)).collect();
    for t in ["Diese Datei fehlt: nicht auf dem Server", "Diese Datei lässt sich hier nicht darstellen.", "Bildschirm 27 Zoll", "Blatt 3"] {
        assert!(all.contains(t), "{t}");
    }
}

#[test]
fn rows_and_bookmarks_lead_to_the_receipts() {
    let (s, store) = month();
    let (d, _) = pdf(&s, &store);
    let pages = d.get_pages();
    let number = |id| pages.iter().find(|(_, p)| **p == id).map(|(n, _)| *n).unwrap();
    let root = d.catalog().unwrap();
    let outlines = common::dictionary_of(&d, root.get(b"Outlines").unwrap());
    let chapter = common::dictionary_of(&d, outlines.get(b"First").unwrap()).get(b"Next").unwrap();
    let mut next = Some(common::dictionary_of(&d, chapter).get(b"First").unwrap());
    let mut marks = vec![];
    while let Some(o) = next {
        let m = common::dictionary_of(&d, o);
        marks.push(number(m.get(b"Dest").unwrap().as_array().unwrap()[0].as_reference().unwrap()));
        next = m.get(b"Next").ok();
    }
    // the last one has no file and leads to the table
    assert_eq!(marks, [4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 16, 19, 2]);
    let links: usize = (1..=3).map(|p| d.get_dictionary(pages[&p]).unwrap().get(b"Annots").map_or(0, |a| a.as_array().unwrap().len())).sum();
    assert_eq!(links, 13);
}

#[test]
fn pages_of_other_pdfs_stay_text() {
    let (mut s, store) = month();
    s.receipts.retain(|r| r.fields.merchant == "Akademie Muster");
    s.trips.clear();
    let (d, report) = pdf(&s, &store);
    assert!(report.missing.is_empty() && d.get_pages().len() == 2 + 3);
    let forms: Vec<_> = d.objects.values().filter_map(|o| o.as_stream().ok()).filter(|s| s.dict.get(b"Subtype").and_then(|n| n.as_name()).ok() == Some(b"Form".as_slice())).collect();
    // three pages and the stamp
    assert_eq!(forms.len(), 4);
    let content: Vec<String> = forms.iter().map(|f| String::from_utf8_lossy(&f.get_plain_content().unwrap()).into_owned()).collect();
    assert!(content.iter().any(|c| c.contains("Rechnung 4711") && c.contains("Gesamt 476,00 EUR")), "{content:?}");
    // the font was only inherited, and is there once
    assert_eq!(d.objects.values().filter(|o| o.as_dict().is_ok_and(|d| d.get(b"BaseFont").and_then(|n| n.as_name()).ok() == Some(b"Helvetica".as_slice()))).count(), 1);
}

#[test]
fn photos_stand_upright_and_shrink() {
    let (mut s, mut store) = month();
    let data = photo();
    let small = s.receipts[0].files[0].clone();
    let file = common::add(&mut store, "foto.jpg", "image/jpeg", data);
    s.receipts.truncate(1);
    s.receipts[0].files = vec![small.clone(), file];
    let (d, _) = pdf(&s, &store);
    let pictures: Vec<_> = d.objects.values().filter_map(|o| o.as_stream().ok()).filter(|s| s.dict.get(b"Subtype").and_then(|n| n.as_name()).ok() == Some(b"Image".as_slice())).collect();
    assert_eq!(pictures.len(), 2);
    // the small one is the original to the byte
    assert!(pictures.iter().any(|p| file_id(&p.content) == small.id));
    let big = pictures.iter().find(|p| file_id(&p.content) != small.id).unwrap();
    let img = image::load_from_memory(&big.content).unwrap().into_rgb8();
    assert_eq!((img.width(), img.height()), (1800, 2400));
    assert!(img.get_pixel(20, 20)[0] < 40 && img.get_pixel(1780, 20)[0] > 150 && img.get_pixel(20, 2380)[0] > 150);
}

#[test]
fn pictures_of_the_pages_help_out() {
    let (mut s, mut store) = month();
    let page = common::add(&mut store, "", "image/jpeg", groschen_samples::TAXI.picture.to_vec());
    let pages = vec![Page { id: page.id, size: page.size }];
    let heic = FileRef { pages: pages.clone(), ..common::add(&mut store, "IMG_1.HEIC", "image/heic", b"something".to_vec()) };
    let broken = FileRef { pages, ..common::add(&mut store, "x.pdf", "application/pdf", b"%PDF-1.7 broken".to_vec()) };
    s.receipts.truncate(1);
    s.receipts[0].files = vec![heic, broken];
    let (d, report) = pdf(&s, &store);
    assert_eq!((report.missing.len(), d.get_pages().len()), (0, 2 + 2));
}

#[test]
fn the_zip_holds_the_originals() {
    let (mut s, store) = month();
    // two receipts that would have the same name, and one that wants out of the folder
    let twin = Receipt { id: "x".into(), ..s.receipts[0].clone() };
    s.receipts.push(twin);
    s.receipts[2].fields.merchant = "..\\..\\=cmd|' /C calc'!A0".into();
    let (data, report) = write(Kind::Zip, &s, &store);
    assert_eq!(report.missing, ["Nr. 10: verschwunden.pdf"]);
    let mut z = zip::ZipArchive::new(Cursor::new(data)).unwrap();
    let names: Vec<String> = z.file_names().map(|n| n.unwrap().into_owned()).collect();
    assert!(names.contains(&"2027-01-13 Gasthaus Zur Linde 105,00 EUR – Anna Beispiel.jpg".into()), "{names:?}");
    assert!(names.contains(&"2027-01-12 Taxi Nordstern 23,50 EUR – Anna Beispiel (2).jpg".into()));
    assert!(names.contains(&"2027-01-20 Café Seeblick 34,80 CHF – Ben Muster.jpg".into()));
    assert!(names.iter().all(|n| !n.contains(['/', '\\', '|'])));
    // 14 files and two tables
    assert_eq!(names.len(), 14 + 2);
    let mut read = |name: &str| {
        let mut b = vec![];
        z.by_name(name).unwrap().read_to_end(&mut b).unwrap();
        b
    };
    let meal = read("2027-01-13 Gasthaus Zur Linde 105,00 EUR – Anna Beispiel.jpg");
    assert_eq!(meal, groschen_samples::MEAL.picture);
    let index = String::from_utf8(read("Übersicht.csv")).unwrap();
    assert!(index.starts_with("\u{feff}Nr.;Datum;") && index.contains("\r\n"));
    for n in names.iter().filter(|n| !n.ends_with(".csv")) {
        assert!(index.contains(n.as_str()), "{n} is not in the table");
    }
    assert!(index.contains("fehlt: verschwunden.pdf"));
    let sum = overview::sum(&s.receipts).euro;
    assert!(index.lines().last().unwrap().contains(&format!(";{},{:02};", sum / 100, sum % 100)), "{}", index.lines().last().unwrap());
    assert!(String::from_utf8(read("Reisen.csv")).unwrap().contains("Schweiz;47,00;-28,00;195,00;214,00"));
}

#[test]
fn the_sheet_calculates() {
    let (s, store) = month();
    let (data, _) = write(Kind::Excel, &s, &store);
    let mut book: Xlsx<_> = open_workbook_from_rs(Cursor::new(data)).unwrap();
    assert_eq!(book.sheet_names(), ["Belege", "Steuer", "Reisen"]);
    let sum = overview::sum(&s.receipts).euro as f64 / 100.0;
    let number = |d: &Data| if let Data::Float(f) = d { *f } else { panic!("{d:?} is no number") };
    let close = |a: f64, b: f64| assert!((a - b).abs() < 0.001, "{a} {b}");

    let t = book.worksheet_range("Belege").unwrap();
    assert_eq!(t.height(), 1 + 14 + 1);
    close(number(&t[(15, 16)]), sum);
    close((1..15).filter(|r| t[(*r, 16)] != Data::Empty).map(|r| number(&t[(r, 16)])).sum(), sum);
    assert!(matches!(t[(1, 1)], Data::DateTime(_)) && t[(1, 2)] == Data::String("Anna Beispiel".into()));
    let formulas = book.worksheet_formula("Belege").unwrap();
    assert!(formulas.used_cells().any(|(_, _, f)| f == "SUBTOTAL(109,Q2:Q15)"));

    let t = book.worksheet_range("Steuer").unwrap();
    let last = t.rows().rfind(|r| r[0] == Data::String("Summe".into())).unwrap();
    close(number(&last[8]), sum);
    // the block beside it: 19 %, 7 %, tip, unknown, foreign
    let block: Vec<(String, f64)> = (1..6).map(|r| (t[(r, 10)].to_string(), number(&t[(r, 13)]))).collect();
    assert_eq!(block.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), ["19 %", "7 %", "Trinkgeld", "Ohne Angabe", "Andere Währungen"]);
    close(block.iter().map(|b| b.1).sum(), sum);

    let t = book.worksheet_range("Reisen").unwrap();
    close(number(&t[(t.height() - 1, 11)]), 44.80 + 261.00);
}

#[test]
fn nothing_selected_is_still_a_file() {
    let (s, store) = (Selection::default(), Store::new());
    assert_eq!(pdf(&s, &store).0.get_pages().len(), 1);
    assert!(Xlsx::new(Cursor::new(write(Kind::Excel, &s, &store).0)).is_ok());
    assert!(zip::ZipArchive::new(Cursor::new(write(Kind::Zip, &s, &store).0)).is_ok());
    // and deleted ones are not selected
    let (mut s, store) = month();
    s.receipts.iter_mut().for_each(|r| r.deleted = Some(1));
    s.trips.iter_mut().for_each(|t| t.deleted = Some(1));
    assert_eq!(pdf(&s, &store).0.get_pages().len(), 1);
}

#[test]
fn stopping_leaves_nothing_behind() {
    let (s, store) = month();
    let dir = std::env::temp_dir().join(format!("groschen-export-{}", groschen_model::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for kind in Kind::ALL {
        let path = dir.join(format!("a.{}", kind.extension()));
        std::fs::write(&path, b"old").unwrap();
        let r = export_to(kind, &s, &load(&store), &path, &mut |p: Progress| p.done < 3);
        assert!(matches!(r, Err(ExportError::Cancelled)));
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        let mut seen = vec![];
        export_to(kind, &s, &load(&store), &path, &mut |p| {
            seen.push(p);
            true
        })
        .unwrap();
        assert_eq!((seen.len(), seen[14]), (15, Progress { done: 14, total: 14 }));
        assert!(std::fs::read(&path).unwrap().len() > 1000);
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn wild_texts_break_nothing() {
    let (mut s, store) = month();
    for (i, r) in s.receipts.iter_mut().enumerate() {
        let wild = ["", "\u{202e}abc", "🧾 漢字 عربي", "a\0b\u{1}", "))>>endstream", &"x".repeat(2000), &"lang ".repeat(400), "\n\n\n", "\u{a0}"][i % 9].to_string();
        (r.fields.what, r.fields.merchant, r.fields.occasion, r.fields.guests, r.fields.project) = (wild.clone(), wild.clone(), wild.clone(), wild.clone(), wild);
        r.fields.gross = Some([i64::from(i32::MAX), -5, 0][i % 3]);
        r.fields.currency = ["", "JPY", "XXX"][i % 3].into();
        r.status = Status::Open;
    }
    s.people.clear();
    s.title = "a/b".into();
    for kind in Kind::ALL {
        assert!(!write(kind, &s, &store).0.is_empty());
    }
    pdf(&s, &store);
}
