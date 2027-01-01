//! Every made-up receipt has to come out as what is really on it.

mod common;

use common::*;
use groschen_model::{Field, Fields, HintKind, Source};
use groschen_samples::{ALL, INVOICE_CII, INVOICE_PDF, INVOICE_UBL, INVOICE_ZUGFERD, KIOSK, KIOSK_MISREAD, MARKET, OFFICE, SCAN, truth};

fn doubts(r: &groschen_model::Receipt) -> Vec<(Field, String)> {
    r.doubts().map(|(f, d)| (f, d.to_string())).collect()
}

/// Nobody but the AI has seen the total: that is always to be compared, and nothing else.
fn compare() -> Vec<(Field, String)> {
    vec![(Field::Gross, "Bitte mit dem Beleg vergleichen".into())]
}

/// The fields that are on the paper.
fn paper(f: &Fields) -> Fields {
    Fields { trip: String::new(), euro: None, category: String::new(), ..f.clone() }
}

#[tokio::test]
async fn samples_come_out_right_with_and_without_text() {
    for s in ALL {
        for with_text in [true, false] {
            let (r, disk) = handed_in(s, with_text);
            let name = s.name;
            let fake = Fake::new(move |a| match a.task.as_str() {
                "lines" => Say::Json(copied(&groschen_samples::text(ALL.iter().find(|s| s.name == name).unwrap()))),
                _ => Say::Json(good(name)),
            })
            .await;
            let ctx = ctx();
            let (r, _) = run(&r, &disk, &ctx, &fake).await.unwrap();
            assert_eq!(paper(&r.fields), truth(name), "{name} {with_text}");
            let till = groschen_samples::till_code(name).is_some();
            assert_eq!(doubts(&r), if with_text || till { vec![] } else { compare() }, "{name} {with_text}");
            assert_eq!(r.marks[&Field::Gross].source == Source::Exact, till, "{name}");
            assert_eq!(r.hints.iter().any(|h| h.kind == HintKind::Confirmed), till, "{name}");
            // one question with text, a second look without
            assert_eq!(fake.tasks().len(), if with_text || till { 1 } else { 2 }, "{name}");
            if name == "schweiz" {
                assert_eq!(r.fields.euro, Some(3697));
            }
        }
    }
}

/// Once with the text of the device, once with only the picture.
#[tokio::test]
async fn difficult_ones() {
    for (name, text) in [("markt", groschen_samples::text(&MARKET)), ("markt", String::new()), ("kiosk", String::new())] {
        let s = if name == "markt" { &MARKET } else { &KIOSK };
        let fake = Fake::new(move |a| if a.task == "lines" { Say::Json(copied(&groschen_samples::text(s))) } else { Say::Json(good(name)) }).await;
        let (mut r, disk) = handed_in(s, false);
        let doubt = if text.is_empty() { compare() } else { vec![] };
        r.files[0].text = text;
        let (r, _) = run(&r, &disk, &ctx(), &fake).await.unwrap();
        assert_eq!((paper(&r.fields), doubts(&r)), (truth(name), doubt), "{name}");
    }
    // the picture says 6,90 and the phone has recognised 8,90: somebody should look
    let fake = Fake::new(|_| Say::Json(good("kiosk"))).await;
    let (mut r, disk) = handed_in(&KIOSK, false);
    r.files[0].text = KIOSK_MISREAD.into();
    let (r, _) = run(&r, &disk, &ctx(), &fake).await.unwrap();
    assert_eq!(r.fields.gross, Some(690));
    assert!(doubts(&r).iter().any(|(f, _)| *f == Field::Gross), "{:?}", doubts(&r));
    // subtotal, cash and the sum of the savings are not the total
    for wrong in ["60,08", "60,00", "5,58", "5,50"] {
        let fake = Fake::new(move |_| {
            let mut v = good("markt");
            v["gross"] = serde_json::json!(wrong);
            v["taxes"] = serde_json::json!([]);
            Say::Json(v)
        })
        .await;
        let (r, disk) = handed_in(&MARKET, true);
        let (r, _) = run(&r, &disk, &ctx(), &fake).await.unwrap();
        assert!(doubts(&r).iter().any(|(f, _)| *f == Field::Gross), "{wrong}");
    }
}

#[tokio::test]
async fn electronic_invoices_need_no_ai() {
    for (data, kind) in [(INVOICE_ZUGFERD, "application/pdf"), (INVOICE_CII, "text/xml"), (INVOICE_UBL, "application/xml")] {
        let mut disk = Disk::default();
        let r = receipt(disk.put("rechnung", kind, data));
        let found = groschen_reading::read(&r, &disk, &ctx(), None).await.unwrap();
        let (done, _) = groschen_model::rules::take(&r, &found, 1, &ctx().lists);
        assert_eq!((paper(&done.fields), doubts(&done)), (truth("rechnung"), vec![]), "{kind}");
        assert_eq!(done.marks[&Field::Gross].source, Source::Exact);
        // recipient and tax number are in the XML
        assert_eq!(done.hints, [], "{kind}");
        // with the AI there is also a category, and the amounts stay as they are
        let fake = Fake::new(|a| {
            assert_eq!(a.task, "about");
            Say::Json(serde_json::json!({ "what": "Seminar", "occasion": "", "guests": "", "project": "", "category": "Weiterbildung", "trip": "", "gross": "1,00" }))
        })
        .await;
        let (done, _) = run(&r, &disk, &ctx(), &fake).await.unwrap();
        assert_eq!((done.fields.gross, done.fields.category.as_str(), done.fields.what.as_str()), (Some(60972), "weiterbildung", "Seminar"));
    }
}

#[tokio::test]
async fn an_invoice_that_shows_something_else_than_its_xml() {
    // the same length, so that the file stays valid
    let needle = b"609.72";
    let mut data = INVOICE_CII.to_vec();
    while let Some(i) = data.windows(needle.len()).position(|w| w == needle) {
        data[i..i + needle.len()].copy_from_slice(b"909.72");
    }
    let mut disk = Disk::default();
    let mut r = receipt(disk.put("rechnung.pdf", "application/pdf", INVOICE_PDF));
    r.files.push(disk.put("rechnung.xml", "text/xml", &data));
    let found = groschen_reading::read(&r, &disk, &ctx(), None).await.unwrap();
    let (done, _) = groschen_model::rules::take(&r, &found, 1, &ctx().lists);
    let d = doubts(&done);
    assert!(d.iter().any(|(f, t)| *f == Field::Gross && t.contains("E-Rechnung")) && d.iter().any(|(f, _)| *f == Field::Taxes), "{d:?}");
}

#[tokio::test]
async fn pdfs_with_and_without_text() {
    let fake = Fake::new(|a| {
        assert!(a.prompt().contains("Rechnungsbetrag") && a.prompt().contains("609,72"), "{}", a.prompt());
        Say::Json(good("rechnung"))
    })
    .await;
    let mut disk = Disk::default();
    let r = receipt(disk.put("rechnung.pdf", "application/pdf", INVOICE_PDF));
    let (done, _) = run(&r, &disk, &ctx(), &fake).await.unwrap();
    assert_eq!((paper(&done.fields), doubts(&done)), (truth("rechnung"), vec![]));
    // a scan: the picture of the page comes from the device
    let fake = Fake::new(|a| {
        assert_eq!(a.pictures(), 1);
        Say::Json(if a.task == "lines" { copied(&groschen_samples::text(&OFFICE)) } else { good("buero") })
    })
    .await;
    let mut f = disk.put("scan.pdf", "application/pdf", SCAN);
    let page = disk.put("", "image/jpeg", OFFICE.picture);
    f.pages = vec![groschen_model::Page { id: page.id, size: page.size }];
    let (done, _) = run(&receipt(f), &disk, &ctx(), &fake).await.unwrap();
    assert_eq!((paper(&done.fields), doubts(&done)), (truth("buero"), compare()));
    // without pictures there is nothing to go by
    let r = receipt(disk.put("scan.pdf", "application/pdf", SCAN));
    assert!(matches!(run(&r, &disk, &ctx(), &fake).await, Err(groschen_reading::Problem::Never(_))));
    let r = receipt(disk.put("bild.heic", "image/heic", b"\0\0\0\x18ftypheic"));
    assert!(matches!(run(&r, &disk, &ctx(), &fake).await, Err(groschen_reading::Problem::Never(_))));
    // still on its way
    assert!(matches!(run(&r, &Disk::default(), &ctx(), &fake).await, Err(groschen_reading::Problem::Later(_))));
}
