//! Who gets what: the part that must never go wrong.

mod common;

use common::*;
use groschen_link::proto::{Admin, DeviceKind, ErrorCode, Event, PIECE, Reply, Request};
use groschen_link::{Link, LinkError};
use groschen_model::{Access, Action, Change, Deletable, FileRef, Item, NewReceipt, Op, Outcome, Payment, Payout, Policy, Receipt, Status, Trip, file_id, new_id};
use std::time::Duration;

fn op(action: Action) -> Op {
    Op { id: new_id(), at: 1, action }
}

fn code<T: std::fmt::Debug>(r: Result<T, LinkError>) -> Option<ErrorCode> {
    r.unwrap_err().code()
}

/// Sends a file and a receipt with it; returns both ids.
async fn add(l: &Link, data: &[u8]) -> (String, String) {
    let file = file_id(data);
    for (f, missing) in l.missing(vec![(file.clone(), data.len() as u64)]).await.unwrap() {
        for p in missing {
            l.put_piece(&f, data.len() as u64, p, data.chunks(PIECE).nth(p as usize).unwrap().into()).await.unwrap();
        }
    }
    let id = new_id();
    let r = l.act(vec![op(add_action(&id, data))]).await.unwrap();
    assert_eq!(r, [Outcome::Done]);
    (id, file)
}

fn add_action(id: &str, data: &[u8]) -> Action {
    let f = FileRef { id: file_id(data), name: "bon.jpg".into(), kind: "image/jpeg".into(), size: data.len() as u64, ..Default::default() };
    Action::Add(NewReceipt { id: id.into(), created: 1, files: vec![f], ..Default::default() })
}

fn edit(id: &str, c: Change) -> Op {
    op(Action::Edit { receipt: id.into(), changes: vec![c] })
}

fn gone(o: &[Outcome]) -> bool {
    matches!(o, [Outcome::Refused(t)] if t.contains("gibt es nicht"))
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_gets_what_belongs_to_somebody_else() {
    let s = TestServer::new().await;
    let (anna, a, _) = s.person("Anna", false).await;
    let (bob, b, bob_device) = s.person("Bob", false).await;
    let secret = b"Annas Beleg".to_vec();
    let (receipt, file) = add(&anna, &secret).await;
    let trip = Trip { id: new_id(), title: "Annas Reise".into(), ..Default::default() };
    assert_eq!(anna.act(vec![op(Action::PutTrip(trip.clone()))]).await.unwrap(), [Outcome::Done]);

    // looking
    let c = bob.pull(0, "", false).await.unwrap();
    assert!(c.receipts.is_empty() && c.trips.is_empty());
    assert_eq!(c.people.iter().map(|p| &p.id).collect::<Vec<_>>(), [&b.id]);
    assert_eq!(code(bob.pull(0, "", true).await), Some(ErrorCode::NotAllowed));
    assert_eq!(code(bob.get_piece(&file, 0).await), Some(ErrorCode::NotAllowed));
    for id in [&receipt, &trip.id, &a.id, &new_id(), &"lists".to_string()] {
        assert_eq!(code(bob.log(id).await), Some(ErrorCode::NotAllowed));
    }
    // that the file is there is not said, and its name alone does not open it
    assert_eq!(bob.missing(vec![(file.clone(), secret.len() as u64)]).await.unwrap(), [(file.clone(), vec![0])]);
    let stolen = new_id();
    assert_eq!(bob.act(vec![op(add_action(&stolen, &secret))]).await.unwrap(), [Outcome::Missing(vec![file.clone()])]);
    assert_eq!(code(bob.get_piece(&file, 0).await), Some(ErrorCode::NotAllowed));

    // changing
    for a in [
        Action::Edit { receipt: receipt.clone(), changes: vec![Change::What("x".into())] },
        Action::Say { receipt: receipt.clone(), text: "x".into() },
        Action::AddFiles { receipt: receipt.clone(), files: vec![] },
        Action::RemoveFile { receipt: receipt.clone(), file: file.clone() },
        Action::Delete { receipt: receipt.clone() },
        Action::Restore { receipt: receipt.clone() },
        Action::Read { receipt: receipt.clone() },
        Action::SetStatus { receipt: receipt.clone(), status: Status::Checked, text: String::new() },
        Action::Answer { receipt: receipt.clone(), text: "x".into() },
        Action::PutTrip(trip.clone()),
        Action::DeleteTrip { trip: trip.id.clone() },
        Action::SetTripStatus { trip: trip.id.clone(), status: Status::Checked, text: String::new() },
        Action::AnswerTrip { trip: trip.id.clone(), text: "x".into() },
        Action::Pay(Payout { id: new_id(), person: a.id.clone(), at: 1, receipts: vec![(receipt.clone(), 1)], trips: vec![] }),
        Action::Unpay { payout: new_id() },
    ] {
        let o = bob.act(vec![op(a.clone())]).await.unwrap();
        assert!(gone(&o), "{a:?}: {o:?}");
    }
    let (own, _) = add(&bob, b"Bobs Beleg").await;
    assert!(matches!(&bob.act(vec![edit(&own, Change::Person(a.id.clone()))]).await.unwrap()[..], [Outcome::Refused(_)]));

    // ruling
    for a in [
        Admin::People,
        Admin::Accept { person: b.id.clone() },
        Admin::Reject { person: a.id.clone() },
        Admin::Assign { waiting: a.id.clone(), person: b.id.clone() },
        Admin::SetPerson { person: b.id.clone(), name: Some("Chef".into()), cost_center: None, access: None },
        Admin::RemoveDevice { device: bob_device.clone() },
        Admin::PutLists { lists: Default::default() },
        Admin::SetRate { rate: groschen_model::Rate { name: "Mond".into(), full: 100_000, ..Default::default() } },
        Admin::RemoveRate { place: String::new(), from: "2020-01-01".parse().unwrap() },
        Admin::CompanyCode,
        Admin::Invite { person: None, name: "Eve".into() },
        Admin::Invite { person: Some(a.id.clone()), name: String::new() },
        Admin::Withdraw { person: a.id.clone() },
    ] {
        assert_eq!(code(bob.call(Request::Admin(a)).await), Some(ErrorCode::NotAllowed));
    }
    let annas = anna.devices().await.unwrap()[0].id.clone();
    assert_eq!(code(bob.remove_device(&annas).await), Some(ErrorCode::NotAllowed));

    // nothing of this has changed anything
    let c = anna.pull(0, "", false).await.unwrap();
    assert_eq!((c.receipts.len(), c.receipts[0].fields.what.as_str(), c.trips.len(), c.trips[0].title.as_str()), (1, "", 1, "Annas Reise"));
    assert_eq!(anna.get_piece(&file, 0).await.unwrap(), (secret.clone(), secret.len() as u64));

    // the same file of two people: each sends it, each has it
    let (again, _) = add(&bob, &secret).await;
    assert_eq!(bob.get_piece(&file, 0).await.unwrap().0, secret);
    assert!(bob.log(&again).await.unwrap().iter().all(|l| l.who != "Anna"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_admin_sees_all_but_not_on_a_phone() {
    let s = TestServer::new().await;
    let (anna, a, _) = s.person("Anna", false).await;
    let (chef, _, _) = s.person("Chef", true).await;
    let (receipt, file) = add(&anna, b"Annas Beleg").await;
    assert!(chef.pull(0, "", false).await.unwrap().receipts.is_empty(), "only when asked for");
    let c = chef.pull(0, "", true).await.unwrap();
    assert_eq!((c.receipts.len(), c.people.len(), c.reset), (1, 2, true));
    assert_eq!(chef.get_piece(&file, 0).await.unwrap().0, b"Annas Beleg");
    assert_eq!(chef.act(vec![edit(&receipt, Change::Gross(Some(500))), op(Action::SetStatus { receipt: receipt.clone(), status: Status::Checked, text: String::new() })]).await.unwrap(), [Outcome::Done, Outcome::Done]);
    let log = anna.log(&receipt).await.unwrap();
    assert!(log.iter().any(|l| l.who == "Anna" && l.line.new == "angelegt") && log.iter().any(|l| l.who == "Chef" && l.line.what == "Betrag" && l.line.old.is_empty() && l.line.new.contains("5,00")));
    assert!(matches!(&anna.act(vec![edit(&receipt, Change::Gross(Some(900)))]).await.unwrap()[..], [Outcome::Refused(_)]));

    // the same person on a phone: a person like any other
    let (ticket, _) = chef.new_code().await.unwrap();
    let (phone, _) = s.link().await;
    let me = phone.join_own(&groschen_link::Ticket::parse(&ticket).unwrap().code, device("Chef", DeviceKind::Phone)).await.unwrap();
    assert!(me.person.unwrap().admin);
    assert_eq!(code(phone.pull(0, "", true).await), Some(ErrorCode::NotAllowed));
    assert_eq!(code(phone.get_piece(&file, 0).await), Some(ErrorCode::NotAllowed));
    assert_eq!(code(phone.log(&receipt).await), Some(ErrorCode::NotAllowed));
    assert!(gone(&phone.act(vec![op(Action::SetStatus { receipt: receipt.clone(), status: Status::Open, text: String::new() })]).await.unwrap()));
    assert!(phone.pull(0, "", false).await.unwrap().receipts.is_empty());

    // what was taken off a receipt is there for admins only, unless one has sent it oneself
    let (other, f2) = add(&chef, b"vom Chef").await;
    assert_eq!(chef.act(vec![edit(&other, Change::Person(a.id.clone()))]).await.unwrap(), [Outcome::Done]);
    assert_eq!(anna.get_piece(&f2, 0).await.unwrap().0, b"vom Chef");
    assert_eq!(chef.act(vec![op(Action::RemoveFile { receipt: other.clone(), file: f2.clone() })]).await.unwrap(), [Outcome::Done]);
    assert_eq!(code(anna.get_piece(&f2, 0).await), Some(ErrorCode::NotAllowed));
    assert!(chef.get_piece(&f2, 0).await.is_ok());
}

/// Everything a device can ask besides who it is.
fn everything(receipt: &str, file: &str) -> Vec<Request> {
    vec![
        Request::NewCode,
        Request::Devices,
        Request::RemoveDevice { device: "x".into() },
        Request::Pull { after: 0, epoch: String::new(), all: false },
        Request::Pull { after: 0, epoch: String::new(), all: true },
        Request::Do { ops: vec![op(Action::Delete { receipt: receipt.into() })] },
        Request::Missing { files: vec![(file.into(), 5)] },
        Request::PutPiece { file: file.into(), size: 5, piece: 0, data: b"Beleg".to_vec() },
        Request::GetPiece { file: file.into(), piece: 0 },
        Request::Log { id: receipt.into() },
        Request::Transcribe { audio: b"RIFF".to_vec(), language: None },
        Request::Admin(Admin::People),
        Request::Admin(Admin::Invite { person: None, name: "Eve".into() }),
        Request::Admin(Admin::CompanyCode),
    ]
}

async fn nothing(l: &Link, receipt: &str, file: &str, expected: ErrorCode) {
    for r in everything(receipt, file) {
        let name = r.name();
        assert_eq!(code(l.call(r).await), Some(expected), "{name}");
    }
    assert_eq!(l.watch(|e| panic!("heard {e:?}")).await.code(), Some(expected));
}

#[tokio::test(flavor = "multi_thread")]
async fn waiting_blocked_and_removed_devices_get_nothing() {
    let s = TestServer::new().await;
    s.store.set_company("Muster GmbH").unwrap();
    let (anna, a, device) = s.person("Anna", true).await;
    let (receipt, file) = add(&anna, b"Beleg").await;

    let (stranger, _) = s.link().await;
    assert_eq!(stranger.hello().await.unwrap(), Default::default(), "not even the name of the company");
    nothing(&stranger, &receipt, &file, ErrorCode::NotPaired).await;
    let (waiting, w, _) = s.waiting("Bob", DeviceKind::Computer).await;
    nothing(&waiting, &receipt, &file, ErrorCode::NotLetIn).await;
    assert_eq!(waiting.hello().await.unwrap().person.unwrap().access, Access::Waiting);
    anna.admin(Admin::Reject { person: w.id }).await.unwrap();
    assert_eq!(waiting.hello().await.unwrap().person, None);
    // who waits may go again, and take nobody along
    let (waiting, w, id) = s.waiting("Cleo", DeviceKind::Computer).await;
    assert_eq!(code(waiting.remove_device(&device).await), Some(ErrorCode::NotLetIn));
    waiting.remove_device(&id).await.unwrap();
    assert!(s.store.everybody().unwrap().iter().all(|p| p.person.id != w.id));

    // somebody who listens is told at once, and the connection ends
    async fn heard(l: &Link) -> (Option<ErrorCode>, Duration) {
        let t = std::time::Instant::now();
        (l.watch(|_| {}).await.code(), t.elapsed())
    }
    let store = s.store.clone();
    let block = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        store.operator_set(&a.id, None, None, Some(Access::Blocked)).unwrap();
    };
    let ((c, t), _) = tokio::join!(heard(&anna), block);
    assert!(c == Some(ErrorCode::NotLetIn) && t < Duration::from_secs(5), "{c:?} {t:?}");
    nothing(&anna, &receipt, &file, ErrorCode::NotLetIn).await;
    s.let_in(&a.id, true);
    assert_eq!(anna.pull(0, "", false).await.unwrap().receipts.len(), 1);
    let remove = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        store.operator_remove_device(&device).unwrap();
    };
    let ((c, t), _) = tokio::join!(heard(&anna), remove);
    assert!(c == Some(ErrorCode::NotPaired) && t < Duration::from_secs(5), "{c:?} {t:?}");
    nothing(&anna, &receipt, &file, ErrorCode::NotPaired).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn codes() {
    let s = TestServer::new().await;
    let (anna, a, _) = s.person("Anna", false).await;
    let t = s.ticket();
    let new = |n: &str| device(n, DeviceKind::Phone);
    // the company's code again and again, each a person of their own who waits
    let (b, _) = s.link().await;
    assert!(t.company && b.join(&t.code, "Bob", new("Bob")).await.unwrap().person.unwrap().access == Access::Waiting);
    // sent twice because the answer got lost: still one person
    b.join(&t.code, "Bobby", new("Bob")).await.unwrap();
    assert_eq!(s.store.everybody().unwrap().iter().map(|p| p.person.name.as_str()).collect::<Vec<_>>(), ["Anna", "Bobby"]);

    // one's own: once, for ten minutes, and only the latest
    let own = |t: String| groschen_link::Ticket::parse(&t).unwrap().code;
    let (old, _) = anna.new_code().await.unwrap();
    let (c, secs) = anna.new_code().await.unwrap();
    assert_eq!(secs, 600);
    let (p, _) = s.link().await;
    assert_eq!(code(p.join_own(&own(old), new("A")).await), Some(ErrorCode::BadCode));
    assert_eq!(p.join_own(&own(c.clone()), new("A")).await.unwrap().person.unwrap().id, a.id);
    let (q, _) = s.link().await;
    assert_eq!(code(q.join_own(&own(c), new("A")).await), Some(ErrorCode::BadCode));
    let (c, _) = anna.new_code().await.unwrap();
    s.store.advance(601);
    assert_eq!(code(q.join_own(&own(c), new("A")).await), Some(ErrorCode::BadCode));
    assert_eq!(anna.devices().await.unwrap().len(), 2);

    // renewed: the old one is worth nothing, who is in stays in
    s.store.renew_company_code().unwrap();
    assert_eq!(code(q.join(&t.code, "Q", new("Q")).await), Some(ErrorCode::BadCode));
    assert!(anna.pull(0, "", false).await.is_ok());

    // guessing: after a few tries not even the right one helps, until time has passed
    let right = s.ticket().code;
    let (g, _) = s.link().await;
    for _ in 0..5 {
        assert_eq!(code(g.join("AAAAAAAAAAAAAAAA", "G", new("G")).await), Some(ErrorCode::BadCode));
    }
    assert_eq!(code(g.join(&right, "G", new("G")).await), Some(ErrorCode::Limit));
    s.store.advance(601);
    assert!(g.join(&right, "G", new("G")).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_action_sent_twice_acts_once() {
    let s = TestServer::new().await;
    let (anna, ..) = s.person("Anna", false).await;
    let (id, _) = add(&anna, b"Beleg").await;
    let say = op(Action::Say { receipt: id.clone(), text: "Mit Bob".into() });
    for _ in 0..3 {
        assert_eq!(anna.act(vec![say.clone()]).await.unwrap(), [Outcome::Done]);
    }
    assert_eq!(s.store.receipt(&id).unwrap().unwrap().spoken, "Mit Bob");
    let new = op(Action::Add(NewReceipt { id: new_id(), spoken: "Taxi".into(), ..Default::default() }));
    assert_eq!(anna.act(vec![new.clone(), new.clone()]).await.unwrap(), [Outcome::Done, Outcome::Done]);
    assert_eq!(anna.act(vec![new]).await.unwrap(), [Outcome::Done]);
    assert_eq!(anna.pull(0, "", false).await.unwrap().receipts.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn files_arrive_whole_or_not_at_all() {
    let s = TestServer::new().await;
    let (anna, _, _) = s.person("Anna", false).await;
    let data = picture(1, 2 * PIECE + 5).data;
    let (file, size) = (file_id(&data), data.len() as u64);
    let piece = |p: usize| data.chunks(PIECE).nth(p).unwrap().to_vec();
    let ask = vec![(file.clone(), size)];
    assert_eq!(anna.missing(ask.clone()).await.unwrap(), [(file.clone(), vec![0, 1, 2])]);
    anna.put_piece(&file, size, 2, piece(2)).await.unwrap();
    anna.put_piece(&file, size, 0, piece(0)).await.unwrap();
    anna.put_piece(&file, size, 0, piece(0)).await.unwrap();
    assert_eq!(anna.missing(ask.clone()).await.unwrap(), [(file.clone(), vec![1])]);
    assert_eq!(code(anna.get_piece(&file, 0).await), Some(ErrorCode::NotAllowed), "not complete");
    assert_eq!(code(anna.put_piece(&file, size, 1, vec![0; 5]).await), Some(ErrorCode::Invalid));
    // a broken one is thrown away as a whole
    assert_eq!(code(anna.put_piece(&file, size, 1, vec![0; PIECE]).await), Some(ErrorCode::Invalid));
    assert_eq!(anna.missing(ask.clone()).await.unwrap(), [(file.clone(), vec![0, 1, 2])]);
    for p in 0..3 {
        anna.put_piece(&file, size, p as u32, piece(p)).await.unwrap();
    }
    assert_eq!(anna.missing(ask.clone()).await.unwrap(), []);
    assert_eq!(anna.get_piece(&file, 2).await.unwrap(), (piece(2), size));
    assert_eq!(std::fs::read(s.dir.0.join("files").join(&file[..2]).join(&file)).unwrap(), data);
    for bad in ["../../server.key", "", &"G".repeat(64)] {
        assert!(anna.missing(vec![(bad.into(), 5)]).await.is_err() && anna.get_piece(bad, 0).await.is_err() && anna.put_piece(bad, 1, 0, vec![1]).await.is_err());
    }

    // half an upload is forgotten after a week, an unused file after a month
    let half = picture(2, PIECE + 1).data;
    anna.put_piece(&file_id(&half), half.len() as u64, 0, half[..PIECE].into()).await.unwrap();
    s.store.advance(8 * 86_400);
    s.store.purge().unwrap();
    assert_eq!(anna.missing(vec![(file_id(&half), half.len() as u64)]).await.unwrap()[0].1, [0, 1]);
    assert_eq!(anna.missing(ask.clone()).await.unwrap(), []);
    s.store.advance(30 * 86_400);
    assert_eq!(s.store.purge().unwrap().files, 1);
    assert_eq!(anna.missing(ask).await.unwrap()[0].1, [0, 1, 2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_checked_is_kept_for_eight_years() {
    let s = TestServer::new().await;
    let (chef, ..) = s.person("Chef", true).await;
    let (kept, kept_file) = add(&chef, b"behalten").await;
    let (thrown, thrown_file) = add(&chef, b"weg").await;
    let set = |status| op(Action::SetStatus { receipt: kept.clone(), status, text: String::new() });
    let done = [Outcome::Done, Outcome::Done, Outcome::Done];
    assert_eq!(chef.act(vec![edit(&kept, Change::Gross(Some(100))), set(Status::Checked), set(Status::Open)]).await.unwrap(), done);
    // open again, but it was checked once
    let delete = |id: &str| op(Action::Delete { receipt: id.into() });
    let o = chef.act(vec![delete(&kept)]).await.unwrap();
    assert!(matches!(&o[..], [Outcome::Refused(t)] if t.contains("aufbewahrt")), "{o:?}");
    assert_eq!(chef.act(vec![delete(&thrown)]).await.unwrap(), [Outcome::Done]);
    s.store.advance(29 * 86_400);
    assert_eq!(s.store.purge().unwrap(), Default::default());
    s.store.advance(2 * 86_400);
    let p = s.store.purge().unwrap();
    assert_eq!((p.receipts, p.files), (1, 1));
    assert!(s.store.receipt(&thrown).unwrap().is_none() && s.store.log(&thrown).unwrap().is_empty() && s.store.load(&thrown_file).is_none());
    assert!(s.store.load(&kept_file).is_some());
    s.store.advance(9 * 366 * 86_400);
    assert_eq!(chef.act(vec![delete(&kept)]).await.unwrap(), [Outcome::Done]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_owner_has_it_and_the_old_one_has_not() {
    let s = TestServer::new().await;
    let (anna, a, _) = s.person("Anna", false).await;
    let (bob, b, _) = s.person("Bob", false).await;
    let (chef, ..) = s.person("Chef", true).await;
    let (id, _) = add(&anna, b"Beleg").await;
    anna.act(vec![edit(&id, Change::Merchant("Geheim".into()))]).await.unwrap();
    let (x, y) = (anna.pull(0, "", false).await.unwrap(), bob.pull(0, "", false).await.unwrap());
    let give = |p: &str| vec![edit(&id, Change::Person(p.into()))];
    assert!(matches!(&chef.act(give(&new_id())).await.unwrap()[..], [Outcome::Refused(_)]));
    assert_eq!(chef.act(give(&b.id)).await.unwrap(), [Outcome::Done]);
    let c = anna.pull(x.upto, &x.epoch, false).await.unwrap();
    assert!(!c.reset && c.receipts.len() == 1);
    let stub = &c.receipts[0];
    assert!(stub.deleted.is_some());
    assert_eq!(stub, &Receipt { id: id.clone(), person: a.id.clone(), status: Status::Open, deleted: stub.deleted, rev: stub.rev, ..Default::default() });
    assert_eq!(bob.pull(y.upto, &y.epoch, false).await.unwrap().receipts[0].fields.merchant, "Geheim");
    assert_eq!(code(anna.log(&id).await), Some(ErrorCode::NotAllowed));
    assert!(bob.log(&id).await.unwrap().iter().any(|l| l.line.what == "Person" && l.line.old == "Anna" && l.line.new == "Bob"));
    // and back
    assert_eq!(chef.act(give(&a.id)).await.unwrap(), [Outcome::Done]);
    assert!(anna.pull(c.upto, &c.epoch, false).await.unwrap().receipts[0].deleted.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn many_receipts_come_in_portions() {
    let s = TestServer::new().await;
    let (anna, ..) = s.person("Anna", false).await;
    for _ in 0..9 {
        let ops = (0..50).map(|i| op(Action::Add(NewReceipt { id: new_id(), changes: vec![Change::What(format!("Nr. {i}"))], ..Default::default() }))).collect();
        assert_eq!(anna.act(ops).await.unwrap().len(), 50);
    }
    let (mut after, mut epoch, mut ids, mut rounds) = (0, String::new(), std::collections::BTreeSet::new(), 0);
    let (mut lists, mut first) = (0, true);
    loop {
        let c = anna.pull(after, &epoch, false).await.unwrap();
        assert!(c.reset == first && c.upto > after);
        (after, epoch, first, rounds) = (c.upto, c.epoch, false, rounds + 1);
        lists += c.lists.iter().count();
        ids.extend(c.receipts.into_iter().map(|r| r.id));
        if !c.more {
            break;
        }
    }
    assert_eq!((ids.len(), rounds, lists), (450, 3, 1));
    let c = anna.pull(after, &epoch, false).await.unwrap();
    assert!(c.receipts.is_empty() && !c.reset && !c.more && c.lists.is_none() && c.upto == after);
}

#[tokio::test(flavor = "multi_thread")]
async fn admins_look_after_people() {
    let s = TestServer::new().await;
    let (chef, c, _) = s.person("Chef", true).await;
    let (bob, b, _) = s.waiting("Bob", DeviceKind::Phone).await;
    // somebody came: heard without asking
    let mut heard = vec![];
    let more = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        s.waiting("Cleo", DeviceKind::Phone).await
    };
    let (_, (cleo, cl, _)) = tokio::join!(tokio::time::timeout(Duration::from_secs(4), chef.watch(|e| heard.push(e))), more);
    assert!(heard.contains(&Event::People), "{heard:?}");
    chef.admin(Admin::Accept { person: b.id.clone() }).await.unwrap();
    assert!(bob.pull(0, "", false).await.is_ok());
    // Cleo is Bob with a new phone
    chef.admin(Admin::Assign { waiting: cl.id.clone(), person: b.id.clone() }).await.unwrap();
    assert_eq!(cleo.hello().await.unwrap().person.unwrap().id, b.id);
    let set = |access, center: Option<&str>| Admin::SetPerson { person: b.id.clone(), name: Some(" Bob\nB. ".into()), cost_center: center.map(Into::into), access };
    assert_eq!(code(chef.admin(set(None, Some("gibtsnicht"))).await), Some(ErrorCode::Invalid));
    let mut lists = s.store.lists().unwrap();
    lists.cost_centers.push(groschen_model::CostCenter { id: "k1".into(), number: "100".into(), name: "Vertrieb".into(), retired: false });
    chef.admin(Admin::PutLists { lists: lists.clone() }).await.unwrap();
    chef.admin(set(None, Some("k1"))).await.unwrap();
    let l = chef.people().await.unwrap();
    let p = l.iter().find(|p| p.person.id == b.id).unwrap();
    assert_eq!((p.person.name.as_str(), p.person.cost_center.as_str(), p.devices.len(), l.len()), ("BobB.", "k1", 2, 2));
    // still in use: it cannot get lost, only retired
    lists.cost_centers.clear();
    chef.admin(Admin::PutLists { lists }).await.unwrap();
    assert!(s.store.lists().unwrap().cost_centers[0].retired);
    assert_eq!(code(chef.admin(Admin::SetPerson { person: c.id.clone(), name: None, cost_center: None, access: Some(Access::Blocked) }).await), Some(ErrorCode::Invalid));
    let ticket = chef.company_code().await.unwrap();
    assert_eq!(groschen_link::Ticket::parse(&ticket).unwrap().code, s.ticket().code);
    assert!(s.store.log(&b.id).unwrap().iter().any(|l| l.who == "Chef" && l.line.what == "Zugang" && l.line.new == "aktiv"));
    assert!(matches!(chef.call(Request::Hello).await.unwrap(), Reply::Me(m) if m.person.as_ref().unwrap().admin));
}

#[tokio::test(flavor = "multi_thread")]
async fn rates_follow_each_other() {
    let s = TestServer::new().await;
    let (chef, _, _) = s.person("Chef", true).await;
    let rate = |from: &str, full| groschen_model::Rate { place: "xx-test".into(), name: "Testland".into(), from: from.parse().unwrap(), until: None, full, part: 2000, night: 9000 };
    let set = async |r| chef.admin(Admin::SetRate { rate: r }).await;
    for (from, full) in [("2027-01-01", 3000), ("2028-01-01", 3200), ("2026-01-01", 2800)] {
        set(rate(from, full)).await.unwrap();
    }
    // what the devices get, each ending before the next one begins
    let mut l: Vec<_> = chef.pull(0, "", false).await.unwrap().rates.unwrap().into_iter().filter(|r| r.place == "XX-TEST").map(|r| (r.from.to_string(), r.until.map(|u| u.to_string()), r.full)).collect();
    l.sort();
    let until = |u: &str| Some(u.to_string());
    assert_eq!(l, [("2026-01-01".into(), until("2026-12-31"), 2800), ("2027-01-01".into(), until("2027-12-31"), 3000), ("2028-01-01".into(), None, 3200)]);
    for bad in [rate("2029-01-01", -1), rate("2029-01-01", 99_999_999), groschen_model::Rate { name: " ".into(), ..rate("2029-01-01", 1) }, groschen_model::Rate { place: "X Y".into(), ..rate("2029-01-01", 1) }, groschen_model::Rate { until: "2028-12-31".parse().ok(), ..rate("2029-01-01", 1) }] {
        assert_eq!(code(set(bad).await), Some(ErrorCode::Invalid));
    }
    chef.admin(Admin::RemoveRate { place: "XX-TEST".into(), from: "2028-01-01".parse().unwrap() }).await.unwrap();
    assert_eq!(s.store.rates().unwrap().iter().filter(|r| r.place == "XX-TEST").count(), 2);
    assert!(s.store.log("rates").unwrap().iter().all(|l| l.who == "Chef"));
}

#[tokio::test(flavor = "multi_thread")]
async fn who_is_invited_is_in_at_once_and_only_they() {
    let s = TestServer::new().await;
    let (chef, c, _) = s.person("Chef", true).await;
    let new = |n: &str| device(n, DeviceKind::Phone);
    let of = |t: &str| {
        let t = groschen_link::Ticket::parse(t).unwrap();
        assert!(!t.company);
        t.code
    };
    let (ticket, secs) = chef.invite(None, " Dora ").await.unwrap();
    assert_eq!(secs, 7 * 86_400);
    let dora = chef.people().await.unwrap().into_iter().find(|p| p.person.name == "Dora").unwrap();
    assert!(dora.devices.is_empty() && dora.invited.is_some() && dora.person.access == Access::Active);
    let (phone, _) = s.link().await;
    assert_eq!(phone.join_own(&of(&ticket), new("Dora")).await.unwrap().person.unwrap().id, dora.person.id);
    assert!(phone.pull(0, "", false).await.is_ok(), "without waiting");
    // whoever finds the code later gets nothing for it
    let (thief, _) = s.link().await;
    assert_eq!(code(thief.join_own(&of(&ticket), new("Dora")).await), Some(ErrorCode::BadCode));
    assert!(chef.people().await.unwrap().iter().all(|p| p.invited.is_none()));

    // the phone is lost: blocked, let in again, and the code from before does not help
    let (before, _) = chef.invite(Some(&dora.person.id), "").await.unwrap();
    let access = |a| Admin::SetPerson { person: dora.person.id.clone(), name: None, cost_center: None, access: Some(a) };
    chef.admin(access(Access::Blocked)).await.unwrap();
    assert_eq!(code(chef.invite(Some(&dora.person.id), "").await), Some(ErrorCode::Invalid));
    chef.admin(access(Access::Active)).await.unwrap();
    assert_eq!(code(thief.join_own(&of(&before), new("Dora")).await), Some(ErrorCode::BadCode));
    let (again, _) = chef.invite(Some(&dora.person.id), "").await.unwrap();
    let (next, _) = s.link().await;
    assert_eq!(next.join_own(&of(&again), new("Dora")).await.unwrap().person.unwrap().id, dora.person.id);

    // withdrawn: somebody who never came is gone, somebody who is there stays
    let (ticket, _) = chef.invite(None, "Emil").await.unwrap();
    let emil = chef.people().await.unwrap().into_iter().find(|p| p.person.name == "Emil").unwrap().person.id;
    chef.admin(Admin::Withdraw { person: emil.clone() }).await.unwrap();
    chef.admin(Admin::Withdraw { person: dora.person.id.clone() }).await.unwrap();
    assert_eq!(code(thief.join_own(&of(&ticket), new("Emil")).await), Some(ErrorCode::BadCode));
    let names: Vec<_> = chef.people().await.unwrap().into_iter().map(|p| (p.person.name, p.devices.len())).collect();
    assert_eq!(names, [("Chef".to_string(), 1), ("Dora".to_string(), 2)]);

    // after the week it is over
    let (ticket, _) = chef.invite(None, "Fritz").await.unwrap();
    s.store.advance(7 * 86_400 + 1);
    assert_eq!(code(s.link().await.0.join_own(&of(&ticket), new("Fritz")).await), Some(ErrorCode::BadCode));
    assert_eq!(code(chef.invite(None, " ").await), Some(ErrorCode::Invalid));
    assert!(s.store.log(&c.id).is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_payout_is_booked_as_one_and_only_by_an_admin() {
    let s = TestServer::new().await;
    let (anna, a, _) = s.person("Anna", false).await;
    let (bob, b, _) = s.person("Bob", false).await;
    let (chef, ..) = s.person("Chef", true).await;
    let mut ids = vec![];
    for (l, cents) in [(&anna, 1000), (&anna, 250), (&bob, 700)] {
        let (id, _) = add(l, format!("Beleg {cents}").as_bytes()).await;
        assert_eq!(l.act(vec![edit(&id, Change::Gross(Some(cents))), edit(&id, Change::Payment(Payment::Cash))]).await.unwrap(), [Outcome::Done, Outcome::Done]);
        ids.push(id);
    }
    let status = |id: &String| s.store.receipt(id).unwrap().unwrap().status;
    let check = |id: &String| op(Action::SetStatus { receipt: id.clone(), status: Status::Checked, text: String::new() });
    let payout = |person: &str, l: &[(usize, i64)]| Payout { id: new_id(), person: person.into(), at: 1, receipts: l.iter().map(|(i, c)| (ids[*i].clone(), *c)).collect(), trips: vec![] };
    let pay = |p: &Payout| vec![op(Action::Pay(p.clone()))];
    let refused = |o: Vec<Outcome>| matches!(&o[..], [Outcome::Refused(_)]);

    chef.act(vec![check(&ids[0]), check(&ids[2])]).await.unwrap();
    let both = payout(&a.id, &[(0, 1000), (1, 250)]);
    assert!(refused(chef.act(pay(&both)).await.unwrap()) && status(&ids[0]) == Status::Checked, "one is not checked yet, so none is paid");
    chef.act(vec![check(&ids[1])]).await.unwrap();
    assert!(refused(anna.act(pay(&both)).await.unwrap()), "nobody pays themselves");
    assert!(refused(chef.act(pay(&payout(&a.id, &[(0, 1000), (2, 700)]))).await.unwrap()), "of two people");
    assert!(refused(chef.act(pay(&payout(&a.id, &[(0, 999)]))).await.unwrap()), "another amount than the admin saw");
    assert_eq!(chef.act(pay(&both)).await.unwrap(), [Outcome::Done]);
    assert_eq!([&ids[0], &ids[1], &ids[2]].map(status), [Status::Refunded, Status::Refunded, Status::Checked]);
    let seen = anna.pull(0, "", false).await.unwrap().receipts;
    assert!(seen.iter().all(|r| r.paid.as_ref().is_some_and(|p| p.payout == both.id)), "the person sees it");
    assert!(anna.log(&ids[0]).await.unwrap().iter().any(|l| l.who == "Chef" && l.line.new.contains("10,00")));
    assert!(refused(chef.act(pay(&both)).await.unwrap()), "not twice");

    assert!(gone(&bob.act(vec![op(Action::Unpay { payout: both.id.clone() })]).await.unwrap()));
    assert!(refused(anna.act(vec![op(Action::Unpay { payout: both.id.clone() })]).await.unwrap()));
    assert_eq!(chef.act(vec![op(Action::Unpay { payout: both.id.clone() })]).await.unwrap(), [Outcome::Done]);
    assert!(status(&ids[0]) == Status::Checked && s.store.receipt(&ids[0]).unwrap().unwrap().paid.is_none());

    // not accepted: with a reason, and the person may throw it away only where the admins allow that
    let (fresh, _) = add(&bob, b"Privates").await;
    let reject = |id: &String, text: &str| vec![op(Action::SetStatus { receipt: id.clone(), status: Status::Rejected, text: text.into() })];
    assert!(refused(chef.act(reject(&fresh, "")).await.unwrap()));
    for id in [&fresh, &ids[2]] {
        assert_eq!(chef.act(reject(id, "Privat")).await.unwrap(), [Outcome::Done]);
        let r = bob.pull(0, "", false).await.unwrap().receipts.into_iter().find(|r| r.id == *id).unwrap();
        assert_eq!((r.status, r.reason.as_str(), r.person == b.id), (Status::Rejected, "Privat", true));
        assert!(refused(bob.act(vec![edit(id, Change::Gross(Some(1)))]).await.unwrap()));
    }
    assert!(refused(bob.act(vec![op(Action::Delete { receipt: fresh.clone() })]).await.unwrap()));
    chef.admin(Admin::SetPolicy { policy: Policy { delete: Deletable::Unchecked, ..Default::default() } }).await.unwrap();
    assert_eq!(bob.act(vec![op(Action::Delete { receipt: fresh })]).await.unwrap(), [Outcome::Done]);
    assert!(refused(bob.act(vec![op(Action::Delete { receipt: ids[2].clone() })]).await.unwrap()), "it was in the books once");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_admins_add_categories_and_set_the_rules() {
    let s = TestServer::new().await;
    let (anna, _, _) = s.person("Anna", false).await;
    let (chef, _, _) = s.person("Chef", true).await;
    let item = |name: &str| Item { id: new_id(), name: name.into(), ..Default::default() };
    let (own, theirs) = (item("Blumen"), item("Pflanzen"));
    // not "not allowed": older apps would try that again forever
    let no = anna.add_categories(vec![own.clone()]).await;
    assert!(matches!(&no, Err(LinkError::Refused { code: ErrorCode::Invalid, text }) if text.contains("Blumen")), "{no:?}");
    chef.add_categories(vec![theirs.clone()]).await.unwrap();
    // one that is there already is no news
    anna.add_categories(vec![theirs.clone()]).await.unwrap();
    let lists = s.store.lists().unwrap();
    assert!(lists.category(&own.id).is_none() && lists.category(&theirs.id).is_some());
    // a receipt arrives without the category nobody knows, even if that is all there is
    let category = |id: &str| Change::Category(id.into());
    for (changes, gross, is) in [(vec![category(&own.id), Change::Gross(Some(500))], Some(500), ""), (vec![category(&own.id)], None, ""), (vec![category(&theirs.id)], None, theirs.id.as_str())] {
        let id = new_id();
        assert_eq!(anna.act(vec![op(Action::Add(NewReceipt { id: id.clone(), created: 1, changes, ..Default::default() }))]).await.unwrap(), [Outcome::Done]);
        assert_eq!(anna.act(vec![edit(&id, category(&own.id))]).await.unwrap(), [Outcome::Done]);
        let f = s.store.receipt(&id).unwrap().unwrap().fields;
        assert_eq!((f.gross, f.category.as_str()), (gross, is));
    }

    let set = |policy| Admin::SetPolicy { policy };
    assert_eq!(code(anna.admin(set(Policy::ALONE)).await), Some(ErrorCode::NotAllowed));
    assert_eq!(code(anna.delete_all().await), Some(ErrorCode::NotAllowed));
    for days in [0, Policy::MAX_DAYS + 1] {
        assert_eq!(code(chef.admin(set(Policy { free_after: Some(days), ..Default::default() })).await), Some(ErrorCode::Invalid));
    }
    assert_eq!(anna.hello().await.unwrap().policy, Policy::default());
    chef.admin(set(Policy { delete: Deletable::Nothing, delete_all: false, free_after: Some(30) })).await.unwrap();
    assert_eq!(anna.hello().await.unwrap().policy.free_after, Some(30));
    let log = s.store.log("company").unwrap();
    assert_eq!(log.iter().map(|l| (l.who.as_str(), l.line.what.as_str(), l.line.new.as_str())).collect::<Vec<_>>(), [("Chef", "Löschen", "Keine"), ("Chef", "Platz freigeben", "30 Tage")]);

    // an app that does not ask the rules first is refused by the server
    let (receipt, _) = add(&anna, b"Bon").await;
    let trip = Trip { id: new_id(), title: "Messe".into(), ..Default::default() };
    assert_eq!(anna.act(vec![op(Action::PutTrip(trip.clone()))]).await.unwrap(), [Outcome::Done]);
    let both = || vec![op(Action::Delete { receipt: receipt.clone() }), op(Action::DeleteTrip { trip: trip.id.clone() })];
    for o in anna.act(both()).await.unwrap() {
        assert!(matches!(&o, Outcome::Refused(t) if t.contains("nur ein Admin")), "{o:?}");
    }
    chef.admin(set(Policy::default())).await.unwrap();
    assert_eq!(anna.act(both()).await.unwrap(), [Outcome::Done, Outcome::Done]);
}
