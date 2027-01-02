//! A made-up month with everything that can go wrong in it. For the tests and for the example that draws it.
#![allow(dead_code)]

use groschen_export::Selection;
use groschen_model::{CostCenter, Day, Fields, FileRef, Item, Lists, Payment, Person, Receipt, Status, Tax, Trip, file_id, rates};
use groschen_samples as samples;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream, dictionary};
use std::collections::HashMap;

pub type Store = HashMap<String, Vec<u8>>;

pub fn load(store: &Store) -> impl Fn(&str) -> Result<Vec<u8>, String> + '_ {
    |id| store.get(id).cloned().ok_or_else(|| "nicht auf dem Server".into())
}

pub fn add(store: &mut Store, name: &str, kind: &str, data: Vec<u8>) -> FileRef {
    let id = file_id(&data);
    let f = FileRef { id: id.clone(), name: name.into(), kind: kind.into(), size: data.len() as u64, ..Default::default() };
    store.insert(id, data);
    f
}

fn words(list: &[(i64, i64, i64, &str)]) -> Content {
    let mut operations = vec![];
    for (size, x, y, t) in list {
        operations.extend([Operation::new("BT", vec![]), Operation::new("Tf", vec!["F1".into(), (*size).into()]), Operation::new("Td", vec![(*x).into(), (*y).into()]), Operation::new("Tj", vec![Object::string_literal(*t)]), Operation::new("ET", vec![])]);
    }
    Content { operations }
}

/// Three pages as they come out of real programs: content in two parts with inherited resources and a stamp, one
/// turned by 90 degrees, and one that shows only a part of itself.
pub fn pdf() -> Vec<u8> {
    let mut d = Document::with_version("1.5");
    let tree = d.new_object_id();
    let font = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
    let a = d.add_object(Stream::new(dictionary! {}, words(&[(20, 60, 760, "Rechnung 4711"), (11, 60, 720, "Seminar Arbeitsrecht, 20.01.2027")]).encode().unwrap()));
    let b = d.add_object(Stream::new(dictionary! {}, words(&[(11, 60, 690, "Gesamt 476,00 EUR")]).encode().unwrap()));
    let stamp = d.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 100.into(), 40.into()] }, b"0.1 0.3 0.25 RG 3 w 2 2 96 36 re S 20 12 60 16 re f".to_vec()));
    let note = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Stamp", "Rect" => vec![400.into(), 700.into(), 500.into(), 740.into()], "AP" => dictionary! { "N" => stamp } });
    let one = d.add_object(dictionary! { "Type" => "Page", "Parent" => tree, "Contents" => vec![a.into(), b.into()], "Annots" => vec![note.into()] });
    let c = d.add_object(Stream::new(dictionary! {}, words(&[(20, 60, 760, "Gedreht um 90 Grad")]).encode().unwrap()));
    let two = d.add_object(dictionary! { "Type" => "Page", "Parent" => tree, "Contents" => c, "Rotate" => 90 });
    let e = d.add_object(Stream::new(dictionary! {}, words(&[(20, 120, 420, "Ausschnitt"), (20, 20, 20, "ausserhalb")]).encode().unwrap()));
    let three = d.add_object(dictionary! { "Type" => "Page", "Parent" => tree, "Contents" => e, "CropBox" => vec![100.into(), 300.into(), 400.into(), 500.into()] });
    d.objects.insert(tree, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![one.into(), two.into(), three.into()], "Count" => 3, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } } }));
    let root = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    d.trailer.set("Root", root);
    d.compress();
    let mut out = vec![];
    d.save_to(&mut out).unwrap();
    out
}

/// Gray, 300 by `h` pixels, with a line of its own every 100 pixels.
pub fn strip(h: u32) -> Vec<u8> {
    let img = image::GrayImage::from_fn(300, h, |x, y| image::Luma([if y % 100 < 12 && x > 20 && x < 40 + (y / 100) * 10 % 240 { 30 } else { 245 }]));
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// As a phone takes it: 4032 by 3024, lying on its side, which only the note in the file says. The top left corner as
/// it should be seen is black.
pub fn photo() -> Vec<u8> {
    let (w, h) = (4032, 3024);
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        if x < 400 && y > h - 400 {
            return image::Rgb([0, 0, 0]);
        }
        let n = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)).wrapping_mul(2_246_822_519) >> 28;
        image::Rgb([200 + n as u8, 190 + n as u8, 180 + n as u8])
    });
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img).unwrap();
    // orientation 6: to be turned by 90 degrees to the right
    let note = [&[0xff, 0xe1, 0, 34][..], b"Exif\0\0", b"MM\0\x2a\0\0\0\x08", &[0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0]].concat();
    out.splice(2..2, note);
    out
}

pub const ANNA: &str = "0000000000000000000000ANNA";
pub const BEN: &str = "00000000000000000000000BEN";

pub fn month() -> (Selection, Store) {
    let day = |d| chrono::NaiveDate::from_ymd_opt(2027, 1, d);
    let mut store = Store::new();
    let lists = Lists {
        cost_centers: [("k1", "1000", "Vertrieb"), ("k2", "2000", "Entwicklung")].map(|(id, number, name)| CostCenter { id: id.into(), number: number.into(), name: name.into(), retired: false }).into(),
        projects: vec![Item { id: "m".into(), name: "Messe Musterstadt".into(), ..Default::default() }],
        ..Lists::preset()
    };
    let person = |id: &str, name: &str| Person { id: id.into(), name: name.into(), ..Default::default() };
    let mut receipts = vec![];
    let mut put = |person: &str, fields: Fields, files: Vec<FileRef>, status| {
        let n = receipts.len();
        receipts.push(Receipt { id: format!("{n:026}"), person: person.into(), created: 1_800_000_000 + n as i64, status, fields, files, ..Default::default() });
    };
    for (s, who, status, category, on_trip, occasion) in [
        (&samples::TAXI, ANNA, Status::Checked, "fahrt", false, "Kundentermin"),
        (&samples::MEAL, ANNA, Status::Open, "bewirtung", true, "Abendessen nach der Messe, Gespräch über den Rahmenvertrag"),
        (&samples::BAKERY, ANNA, Status::Open, "verpflegung", true, ""),
        (&samples::FUEL, ANNA, Status::Open, "tanken", false, "Fahrt zum Kunden"),
        (&samples::HOTEL, ANNA, Status::Open, "uebernachtung", true, "Messe"),
        (&samples::TRAIN, ANNA, Status::Checked, "fahrt", true, "Messe"),
        (&samples::OFFICE, ANNA, Status::Refunded, "buero", false, ""),
        (&samples::SWISS, BEN, Status::Open, "verpflegung", false, "Kundenbesuch"),
        (&samples::PARKING, BEN, Status::Open, "parken", false, "Messebesuch"),
    ] {
        let mut f = samples::truth(s.name);
        (f.category, f.occasion, f.cost_center) = (category.into(), occasion.into(), if who == ANNA { "k1" } else { "k2" }.into());
        if on_trip {
            (f.trip, f.project) = ("T1".into(), "Messe Musterstadt".into());
        }
        if s.name == "restaurant" {
            f.guests = "Anna Beispiel, Ben Muster, Frau Probst (Nordwerk)".into();
        }
        if f.currency == "CHF" {
            f.euro = Some(3724);
        }
        let file = add(&mut store, &format!("{}.jpg", s.name), "image/jpeg", s.picture.to_vec());
        put(who, f, vec![file], status);
    }
    let own = |what: &str, merchant: &str, d, gross, taxes, payment, category: &str| Fields { what: what.into(), merchant: merchant.into(), date: day(d), gross, taxes, payment, category: category.into(), cost_center: "k2".into(), ..Default::default() };
    let file = add(&mut store, "rechnung.pdf", "application/pdf", pdf());
    put(BEN, own("Seminar Arbeitsrecht", "Akademie Muster", 20, Some(47600), vec![Tax { rate: 1900, net: 40000, tax: 7600 }], Payment::Invoice, "weiterbildung"), vec![file], Status::Open);
    let file = add(&mut store, "xrechnung.xml", "text/xml", include_bytes!("../files/cii.xml").to_vec());
    put(BEN, own("Bildschirme und Fachbuch", "Musterhandel GmbH", 18, Some(63476), vec![Tax { rate: 1900, net: 49980, tax: 9496 }, Tax { rate: 700, net: 3738, tax: 262 }], Payment::Invoice, "technik"), vec![file], Status::Open);
    let file = add(&mut store, "langer-bon.png", "image/png", strip(2400));
    put(BEN, own("Getränke und Kleinmaterial für die Werkstatt", "Großmarkt Musterstadt", 21, Some(8813), vec![], Payment::Cash, "sonstiges"), vec![file], Status::Open);
    // no file at all, no amount, and two that are not there or broken
    put(BEN, own("Trinkgeld Garderobe", "", 22, Some(200), vec![], Payment::Cash, ""), vec![], Status::Open);
    let gone = FileRef { id: file_id(b"gone"), name: "verschwunden.pdf".into(), kind: "application/pdf".into(), size: 4, ..Default::default() };
    let broken = add(&mut store, "kaputt.pdf", "application/pdf", b"%PDF-1.4 and then nothing".to_vec());
    put(BEN, Fields { what: "Bahnfahrt".into(), ..Default::default() }, vec![gone, broken], Status::Reading);
    let at = |d, h, m| day(d).unwrap().and_hms_opt(h, m, 0).unwrap();
    let morning = |d| Day { date: day(d).unwrap(), breakfast: true, ..Default::default() };
    let trips = vec![
        Trip { id: "T1".into(), person: ANNA.into(), title: "Messe Musterstadt".into(), place: "Musterstadt".into(), start: at(13, 7, 30), end: at(15, 20, 15), project: "Messe Musterstadt".into(), cost_center: "k1".into(), days: vec![morning(14), morning(15)], status: Status::Open, ..Default::default() },
        Trip { id: "T2".into(), person: BEN.into(), title: "Kundenbesuch Zürich".into(), place: "Zürich".into(), rate: "CH".into(), start: at(19, 15, 0), end: at(20, 21, 30), cost_center: "k2".into(), days: vec![Day { dinner: true, flat_night: true, breakfast: false, ..morning(19) }], status: Status::Open, ..Default::default() },
    ];
    let s = Selection { receipts, trips, lists, people: vec![person(ANNA, "Anna Beispiel"), person(BEN, "Ben Muster")], rates: rates::preset(), title: String::new(), period: "Januar 2027".into(), company: "Musterfirma".into() };
    (s, store)
}

pub fn dictionary_of<'a>(d: &'a Document, o: &'a Object) -> &'a Dictionary {
    d.dereference(o).unwrap().1.as_dict().unwrap()
}
