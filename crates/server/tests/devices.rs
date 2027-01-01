//! Whole apps against a whole server: what counts is what the person sees in the end.

mod common;

use common::*;
use groschen_client::{NewFile, Standing};
use groschen_link::proto::DeviceKind;
use groschen_model::rules::Found;
use groschen_model::{Access, Action, Change, FileRef, Mark, Receipt, Source, Status, file_id};
use groschen_server::reading::{Answer, Context, Files, Problem, Reader};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::Semaphore;

fn amount(c: i64) -> Vec<Change> {
    vec![Change::Gross(Some(c)), Change::What("Taxi".into())]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cut_connection_goes_on_where_it_was() {
    let mut s = TestServer::new().await;
    let mut a = s.app("Anna", false).await;
    let big = picture(1, 30_000_000);
    let (data, id) = (big.data.clone(), file_id(&big.data));
    a.client.add(vec![big], "", vec![]).unwrap();
    let part = || std::fs::read_dir(s.dir.0.join("incoming")).unwrap().count();
    until(async || part() > 0).await;
    s.stop().await;
    assert!(a.client.state().receipts.len() == 1 && s.store.load(&id).is_none(), "cut in the middle");
    // the app is closed as well, and both come back
    a.restart().await;
    s.start().await;
    let st = a.until(|s| s.unsent.is_empty() && s.receipts.len() == 1).await;
    assert!(st.failures.is_empty(), "{:?}", st.failures);
    assert_eq!(s.store.load(&id).unwrap(), data);
    let p = s.store.everybody().unwrap();
    let all = s.store.pull(&p[0].devices[0].id, 0, "", false, false, false).unwrap().receipts;
    assert_eq!(all.len(), 1);
    assert_eq!(std::fs::read_dir(s.dir.0.join("incoming")).unwrap().count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn receipts_made_offline_on_two_devices_arrive_once() {
    let mut s = TestServer::new().await;
    let mut a = s.app("Anna", false).await;
    let b = App::new(DeviceKind::Phone);
    b.client.join(&a.client.new_code().await.unwrap().0, "").await.unwrap();
    b.until(|s| s.standing == Standing::Ready).await;
    s.stop().await;
    for (app, seed) in [(&a, 1), (&b, 10)] {
        for i in 0..3 {
            app.client.add(vec![picture(seed + i, 1_500_000)], "", amount(seed as i64 * 100)).unwrap();
        }
        let first = app.client.state().receipts[0].id.clone();
        app.client.act(Action::Say { receipt: first, text: "zum Flughafen".into() }).unwrap();
    }
    a.restart().await;
    assert_eq!(a.client.state().unsent.len(), 3);
    s.start().await;
    for app in [&a, &b] {
        // what was said goes after the receipts: the other device may see all six a moment before
        let said = |s: &groschen_client::State| s.receipts.iter().filter(|r| r.spoken == "zum Flughafen").count();
        let st = app.until(|s| s.receipts.len() == 6 && s.unsent.is_empty() && said(s) == 2).await;
        assert!(st.failures.is_empty(), "{:?}", st.failures);
    }
    // a picture from the other device is fetched when it is looked at
    let r = b.client.state().receipts.iter().find(|r| r.fields.gross == Some(100)).unwrap().files[0].id.clone();
    assert!(b.client.file_here(&r).is_none());
    assert_eq!(std::fs::read(b.client.file(&r).await.unwrap()).unwrap(), a.client.file_here(&r).map(|p| std::fs::read(p).unwrap()).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_admin_no_more_forgets_the_others() {
    let s = TestServer::new().await;
    let anna = s.app("Anna", false).await;
    let chef = s.app("Chef", true).await;
    anna.client.add(vec![picture(1, 1000)], "", amount(100)).unwrap();
    chef.client.add(vec![picture(2, 1000)], "", amount(200)).unwrap();
    anna.until(|s| s.unsent.is_empty()).await;
    chef.client.show_all(true);
    let st = chef.until(|s| s.receipts.len() == 2 && s.unsent.is_empty()).await;
    assert!(st.all && st.people.len() == 2);
    let other = st.receipts.iter().find(|r| r.person != st.me.id).unwrap().files[0].id.clone();
    let path = chef.client.file(&other).await.unwrap();

    s.store.set_admin(&st.me.id, false).unwrap();
    let st = chef.until(|s| !s.me.admin && s.receipts.len() == 1).await;
    assert!(!st.all && st.people.len() == 1 && st.receipts[0].person == st.me.id);
    assert!(!path.exists(), "the picture is gone as well");
    assert!(chef.client.file(&other).await.is_err());
    assert!(chef.client.file_here(&st.receipts[0].files[0].id).is_some(), "one's own stay");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_device_forgets_and_a_removed_one_starts_anew() {
    let s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    a.client.add(vec![picture(1, 1000)], "", amount(100)).unwrap();
    let st = a.until(|s| s.unsent.is_empty() && s.receipts.len() == 1).await;
    s.store.operator_set(&st.me.id, None, None, Some(Access::Blocked)).unwrap();
    a.until(|s| s.standing == Standing::Blocked && s.receipts.is_empty()).await;
    s.store.operator_set(&st.me.id, None, None, Some(Access::Active)).unwrap();
    a.client.sync().await.unwrap();
    a.until(|s| s.standing == Standing::Ready && s.receipts.len() == 1).await;
    let device = s.store.everybody().unwrap()[0].devices[0].id.clone();
    s.store.operator_remove_device(&device).unwrap();
    a.until(|s| s.standing == Standing::New && s.receipts.is_empty()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_moved_receipt_leaves_the_former_owners_device() {
    let s = TestServer::new().await;
    let (anna, bob, chef) = (s.app("Anna", false).await, s.app("Bob", false).await, s.app("Chef", true).await);
    let id = anna.client.add(vec![picture(1, 1000)], "", amount(100)).unwrap();
    anna.until(|s| s.unsent.is_empty()).await;
    chef.client.show_all(true);
    chef.until(|s| s.receipts.len() == 1).await;
    chef.client.act(Action::Edit { receipt: id.clone(), changes: vec![Change::Person(bob.client.state().me.id.clone())] }).unwrap();
    bob.until(|s| s.receipt(&id).is_some()).await;
    anna.until(|s| s.receipts.is_empty()).await;
    assert_eq!(chef.client.state().receipts.len(), 1);
}

/// An AI that waits for a sign before it answers, and fails as often as it is told.
struct Slow {
    started: AtomicUsize,
    go: Semaphore,
    failures: AtomicUsize,
}

impl Reader for Slow {
    fn read<'a>(&'a self, r: &'a Receipt, files: &'a dyn Files, _: &'a Context) -> Answer<'a> {
        Box::pin(async move {
            assert!(r.files.iter().all(|f: &FileRef| files.load(&f.id).is_some()));
            self.started.fetch_add(1, Ordering::SeqCst);
            self.go.acquire().await.unwrap().forget();
            let left = self.failures.load(Ordering::SeqCst);
            if left > 0 {
                self.failures.store(left - 1, Ordering::SeqCst);
                return Err(Problem::Later("Die KI ist nicht erreichbar.".into()));
            }
            let mark = || Mark { source: Source::Ai, doubt: String::new() };
            Ok(Found { values: vec![(Change::Merchant("Taxi Nordstern".into()), mark()), (Change::Gross(Some(2350)), mark())], hints: vec![], model: "test".into() })
        })
    }
}

fn slow(failures: usize) -> Arc<Slow> {
    Arc::new(Slow { started: AtomicUsize::new(0), go: Semaphore::new(0), failures: AtomicUsize::new(failures) })
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_entered_while_reading_stays() {
    let ai = slow(0);
    let mut s = TestServer::with(ai.clone()).await;
    let a = s.app("Anna", false).await;
    let id = a.client.add(vec![picture(1, 1000)], "", vec![]).unwrap();
    until(async || ai.started.load(Ordering::SeqCst) == 1).await;
    a.client.act(Action::Edit { receipt: id.clone(), changes: vec![Change::Gross(Some(2400)), Change::Occasion("Messe".into())] }).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    ai.go.add_permits(1);
    let st = a.until(|s| s.receipts[0].status == Status::Open).await;
    let r = &st.receipts[0];
    assert_eq!((r.fields.gross, r.fields.merchant.as_str(), r.fields.occasion.as_str(), r.reading.model.as_str()), (Some(2400), "Taxi Nordstern", "Messe", "test"));
    assert!(a.client.log(&id).await.unwrap().iter().any(|l| l.who == "KI" && l.line.what == "Händler"));

    // something new to read while it reads: the answer is out of date, it is read again
    a.client.act(Action::Say { receipt: id.clone(), text: "mit Bob".into() }).unwrap();
    until(async || ai.started.load(Ordering::SeqCst) == 2).await;
    a.client.act(Action::Say { receipt: id.clone(), text: "und Cleo".into() }).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    ai.go.add_permits(1);
    until(async || ai.started.load(Ordering::SeqCst) == 3).await;
    assert_eq!(s.store.receipt(&id).unwrap().unwrap().status, Status::Reading);
    // a restart in the middle loses nothing
    s.stop().await;
    s.start().await;
    until(async || ai.started.load(Ordering::SeqCst) == 4).await;
    ai.go.add_permits(2);
    a.until(|s| s.receipts[0].status == Status::Open).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_an_ai_the_reason_is_shown() {
    let ai = slow(1);
    ai.go.add_permits(10);
    let s = TestServer::with(ai.clone()).await;
    let a = s.app("Anna", false).await;
    a.client.add(vec![picture(1, 1000)], "", vec![]).unwrap();
    let st = a.until(|s| !s.receipts[0].reading.problem.is_empty()).await;
    assert_eq!((st.receipts[0].status, st.receipts[0].reading.problem.as_str()), (Status::Reading, "Die KI ist nicht erreichbar."));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!((ai.started.load(Ordering::SeqCst), s.store.queued().unwrap()), (1, 1), "not again at once");
    s.store.advance(40);
    let st = a.until(|s| s.receipts[0].status == Status::Open).await;
    assert_eq!((st.receipts[0].reading.problem.as_str(), st.receipts[0].fields.gross), ("", Some(2350)));

    // none set up at all: nothing to wait for, and nothing went wrong
    let s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    a.client.add(vec![NewFile { name: "taxi.jpg".into(), data: groschen_samples::TAXI.picture.to_vec(), ..Default::default() }], "", vec![]).unwrap();
    let st = a.until(|s| s.receipts[0].status == Status::Open).await;
    assert_eq!((st.receipts[0].reading.problem.as_str(), st.receipts[0].is_to_fill(), st.ai), ("", true, false));
    until(async || s.store.queued().unwrap() == 0).await;
    let id = st.receipts[0].id.clone();
    let day = chrono::NaiveDate::from_ymd_opt(2027, 1, 14);
    a.client.act(Action::Edit { receipt: id.clone(), changes: vec![Change::Gross(Some(2350)), Change::Date(day), Change::What("Taxi".into())] }).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    let r = s.store.receipt(&id).unwrap().unwrap();
    assert_eq!((r.status, r.fields.gross, r.files.len(), r.is_to_fill()), (Status::Open, Some(2350), 1, false));
    // the same picture again is noticed without an AI, too
    let again = a.client.add(vec![NewFile { name: "taxi.jpg".into(), data: groschen_samples::TAXI.picture.to_vec(), ..Default::default() }], "", vec![]).unwrap();
    a.until(|s| s.receipt(&again).is_some_and(|r| r.hints.iter().any(|h| h.kind == groschen_model::HintKind::Duplicate))).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_receipt_the_server_dies_of_is_given_up() {
    let ai = slow(0);
    let mut s = TestServer::with(ai.clone()).await;
    let a = s.app("Anna", false).await;
    a.client.add(vec![picture(1, 1000)], "", vec![]).unwrap();
    for n in 1..=3 {
        until(async || ai.started.load(Ordering::SeqCst) == n).await;
        s.stop().await;
        s.start().await;
    }
    let st = a.until(|s| s.receipts[0].status == Status::Open).await;
    assert!(st.receipts[0].reading.problem.starts_with("Beim Auslesen ist der Server mehrmals ausgefallen"));
    assert_eq!((ai.started.load(Ordering::SeqCst), s.store.queued().unwrap()), (3, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_device_shows_the_number_the_admin_sees() {
    let s = TestServer::new().await;
    let chef = s.app("Chef", true).await;
    let anna = s.join("Anna").await;
    // a stranger with the same name
    let eve = s.join("Anna").await;
    let listed: Vec<_> = chef.client.people().await.unwrap().iter().filter(|p| p.person.access == Access::Waiting).map(|p| (p.person.id.clone(), chef.client.check_number_of(&p.devices[0].id))).collect();
    let of = |a: &App| listed.iter().find(|(id, _)| *id == a.client.state().me.id).unwrap().1.clone();
    assert_eq!((of(&anna), of(&eve)), (anna.client.check_number(), eve.client.check_number()));
    assert!(of(&anna) != of(&eve) && of(&anna).len() == 7);
}
