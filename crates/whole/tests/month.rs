//! A month in a small company: two people, a trip, an admin, an AI that answers, and the settlement at the end.

#[path = "../../reading/tests/common/mod.rs"]
mod ai;
#[path = "../../server/tests/common/mod.rs"]
mod devices;

use ai::{Fake, Say, copied, date, good};
use devices::{App, TestServer};
use groschen_client::{NewFile, Standing, State};
use groschen_export::{Kind, Selection, export, total};
use groschen_model::{Action, Day, Field, NewReceipt, Payout, Receipt, Status, Trip, new_id, payout};
use groschen_reading::{Context, Files};
use groschen_samples::{FUEL, MEAL, OFFICE, PARKING, Sample, TAXI, text, truth};
use groschen_server::reading::{Ai, Answer, Reader};
use std::io::{Cursor, Read};
use std::sync::Arc;

/// 20 January 2027, when everybody hands in. The samples are from the weeks before.
const HANDED_IN: i64 = 1_800_450_000;

/// The real reading, only that it is always the same day.
struct ThatDay(Ai);

impl Reader for ThatDay {
    fn read<'a>(&'a self, receipt: &'a Receipt, files: &'a dyn Files, context: &'a Context) -> Answer<'a> {
        Box::pin(async move {
            let context = Context { today: date(2027, 1, 21), ..context.clone() };
            self.0.read(receipt, files, &context).await
        })
    }
}

/// Hands in the picture of a sample, with the text a phone recognises or without.
fn hand_in(app: &App, s: &Sample, with_text: bool) -> String {
    let text = if with_text { text(s) } else { String::new() };
    let files = app.client.take_files(vec![NewFile { name: format!("{}.jpg", s.name), data: s.picture.into(), text, ..Default::default() }]).unwrap();
    let id = new_id();
    app.client.act(Action::Add(NewReceipt { id: id.clone(), created: HANDED_IN, files, ..Default::default() })).unwrap();
    id
}

fn status(s: &State, id: &str) -> Option<Status> {
    s.receipt(id).map(|r| r.status)
}

#[tokio::test(flavor = "multi_thread")]
async fn from_the_picture_to_the_settlement() {
    // the taxi comes without text, so the AI is the only one to see it
    let of = |prompt: &str| [&MEAL, &FUEL, &PARKING, &OFFICE].into_iter().find(|s| prompt.contains(s.lines[0].trim_start_matches('='))).unwrap_or(&TAXI);
    let fake = Fake::new(move |a| {
        let s = of(&a.prompt());
        Say::Json(if a.task == "lines" { copied(&text(s)) } else { good(s.name) })
    })
    .await;
    let mut server = TestServer::with(Arc::new(ThatDay(Ai(Some(fake.server.clone()))))).await;
    let anna = server.app("Anna Beispiel", false).await;
    let ben = server.app("Ben Muster", false).await;
    let chief = server.app("Clara Chef", true).await;

    // on the way, without a connection
    server.stop().await;
    let at = |d, h| date(2027, 1, d).and_hms_opt(h, 0, 0).unwrap();
    let trip = Trip {
        id: new_id(),
        title: "Messe Musterhafen".into(),
        place: "Musterhafen".into(),
        start: at(12, 9),
        end: at(15, 18),
        days: vec![Day { date: date(2027, 1, 14), breakfast: true, ..Default::default() }],
        ..Default::default()
    };
    anna.client.act(Action::PutTrip(trip.clone())).unwrap();
    let hers = [(&TAXI, false), (&MEAL, true), (&FUEL, true), (&PARKING, true)].map(|(s, text)| (s, hand_in(&anna, s, text)));
    let his = hand_in(&ben, &OFFICE, true);
    assert_eq!(anna.client.state().unsent.len(), 5);

    // back again: everything arrives and is read
    server.start().await;
    let s = anna.until(|s| s.unsent.is_empty() && hers.iter().all(|(_, id)| status(s, id) == Some(Status::Open))).await;
    assert!(s.failures.is_empty(), "{:?}", s.failures);
    for (sample, id) in &hers {
        let (f, t) = (&s.receipt(id).unwrap().fields, truth(sample.name));
        assert_eq!((&f.merchant, f.date, f.gross, &f.taxes, f.payment), (&t.merchant, t.date, t.gross, &t.taxes, t.payment), "{}", sample.name);
        assert_eq!(f.trip, trip.id, "{} belongs to the trip by its date", sample.name);
    }
    // what only the AI has seen is to be compared, the rest is not
    let taxi = &hers[0].1;
    let doubted = |r: &Receipt| r.doubts().any(|(f, _)| f == Field::Gross);
    assert_eq!(hers.each_ref().map(|(_, id)| doubted(s.receipt(id).unwrap())), [true, false, false, false]);

    // everybody sees their own, the admin all of it
    let b = ben.until(|s| status(s, &his) == Some(Status::Open)).await;
    assert_eq!((b.receipts.len(), b.trips.len(), b.people.len()), (1, 0, 1));
    chief.client.show_all(true);
    chief.until(|s| s.receipts.len() == 5 && s.trips.len() == 1).await;

    // a question and its answer
    let set = |receipt: &str, status, text: &str| chief.client.act(Action::SetStatus { receipt: receipt.into(), status, text: text.into() }).unwrap();
    set(taxi, Status::Question, "Wohin ging die Fahrt?");
    anna.until(|s| status(s, taxi) == Some(Status::Question)).await;
    anna.client.act(Action::Answer { receipt: taxi.clone(), text: "Zur Messe".into() }).unwrap();
    chief.until(|s| s.receipt(taxi).is_some_and(|r| r.status == Status::Open && r.answer == "Zur Messe")).await;

    // checked, and then exported on the admin's computer, which has none of the pictures yet
    for id in hers.iter().map(|(_, id)| id).chain([&his]) {
        set(id, Status::Checked, "");
    }
    chief.client.act(Action::SetTripStatus { trip: trip.id.clone(), status: Status::Checked, text: String::new() }).unwrap();
    let s = chief.until(|s| s.unsent.is_empty() && s.receipts.iter().all(|r| r.status == Status::Checked)).await;
    assert!(s.failures.is_empty(), "{:?}", s.failures);
    let select = |s: &State| Selection { receipts: s.receipts.clone(), trips: s.trips.clone(), lists: s.lists.clone(), people: s.people.clone(), rates: s.rates.clone(), period: "Januar 2027".into(), ..Default::default() };
    // arrival and departure 14 each, two full days 28 each, without one breakfast of 5,60
    let allowance = 2 * 1400 + 2 * 2800 - 560;
    let own = 2350 + 10500 + 1800 + 4345;
    let t = total(&select(&s));
    assert_eq!((t.allowance, t.by_company, t.refund, t.open, t.receipts.euro), (allowance, 7676, own + allowance, own + allowance, own + 7676));

    let mut pictures = std::collections::HashMap::new();
    for f in s.receipts.iter().flat_map(|r| &r.files) {
        assert!(chief.client.file_here(&f.id).is_none());
        pictures.insert(f.id.clone(), std::fs::read(chief.client.file(&f.id).await.unwrap()).unwrap());
    }
    let load = |id: &str| pictures.get(id).cloned().ok_or_else(|| "fehlt".to_string());
    let write = |kind| {
        let mut out = Cursor::new(vec![]);
        let report = export(kind, &select(&s), &load, &mut out, &mut |_| true).unwrap();
        assert_eq!((report.receipts, report.missing), (5, vec![]), "{kind:?}");
        out.into_inner()
    };
    assert!(write(Kind::Pdf).starts_with(b"%PDF-") && write(Kind::Excel).starts_with(b"PK"));
    // the originals come out as they went in
    let mut zip = zip::ZipArchive::new(Cursor::new(write(Kind::Zip))).unwrap();
    let mut out = vec![];
    for i in 0..zip.len() {
        let mut data = vec![];
        zip.by_index(i).unwrap().read_to_end(&mut data).unwrap();
        out.push(data);
    }
    for s in [&TAXI, &MEAL, &FUEL, &PARKING, &OFFICE] {
        assert!(out.iter().any(|d| d == s.picture), "{}", s.name);
    }

    // paid: nothing is open any more, and the people see it
    let trips: Vec<_> = s.trips.iter().collect();
    let due = payout::due(&s.receipts, &trips, &s.rates);
    assert_eq!((due.len(), due.values().map(|d| d.payout.total()).sum::<i64>()), (2, own + allowance));
    for d in due.into_values() {
        chief.client.act(Action::Pay(Payout { id: new_id(), ..d.payout })).unwrap();
    }
    let s = chief.until(|s| s.unsent.is_empty() && s.trips.iter().all(|t| t.status == Status::Refunded)).await;
    assert_eq!((total(&select(&s)).open, total(&select(&s)).refund), (0, own + allowance));
    anna.until(|s| s.standing == Standing::Ready && status(s, taxi) == Some(Status::Refunded) && s.trips[0].status == Status::Refunded).await;
    ben.until(|s| status(s, &his) == Some(Status::Refunded)).await;
}
