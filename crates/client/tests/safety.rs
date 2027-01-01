//! Nothing a person has added may get lost or arrive twice, whatever happens to the device or the way.

#[path = "../../server/tests/common/mod.rs"]
mod common;

use common::*;
use groschen_client::{ClientError, NewFile, Standing};
use groschen_link::proto::DeviceKind;
use groschen_model::{Action, Change, NewReceipt, Receipt, new_id};
use rusqlite::Connection;
use std::time::Duration;

fn amount(c: i64) -> Vec<Change> {
    vec![Change::Gross(Some(c)), Change::What("Taxi".into())]
}

/// Another hand in the database of an app.
fn db(a: &App) -> Connection {
    let c = Connection::open(a.dir.0.join("groschen.db")).unwrap();
    c.busy_timeout(Duration::from_secs(5)).unwrap();
    c
}

/// From now on this fails as on a full disk.
fn full(a: &App, what: &str) {
    db(a).execute_batch(&format!("CREATE TRIGGER full BEFORE {what} BEGIN SELECT RAISE(FAIL, 'database or disk is full'); END")).unwrap();
}

fn room(a: &App) {
    db(a).execute_batch("DROP TRIGGER full").unwrap();
}

/// What the server has of everybody.
fn at_server(s: &TestServer) -> Vec<Receipt> {
    let people = s.store.everybody().unwrap();
    let devices = people.iter().filter_map(|p| p.devices.first());
    let mut all = vec![];
    for d in devices {
        let (mut after, mut epoch) = (0, String::new());
        loop {
            let c = s.store.pull(&d.id, after, &epoch, false, false, false).unwrap();
            all.extend(c.receipts);
            (after, epoch) = (c.upto, c.epoch);
            if !c.more {
                break;
            }
        }
    }
    all
}

#[tokio::test(flavor = "multi_thread")]
async fn done_at_the_server_but_not_noted_here() {
    let s = TestServer::new().await;
    let mut a = s.app("Anna", false).await;
    full(&a, "UPDATE OF sent ON ops");
    let id = a.client.add(vec![picture(1, 1000)], "zum Flughafen", amount(100)).unwrap();
    a.client.act(Action::Say { receipt: id.clone(), text: "und zurück".into() }).unwrap();
    until(async || s.store.receipt(&id).unwrap().is_some()).await;
    assert!(a.client.sync().await.is_err());
    assert_eq!(a.client.state().unsent.len(), 1, "it cannot know yet");
    a.restart().await;
    assert_eq!(a.client.state().receipts.len(), 1);
    room(&a);
    a.client.sync().await.unwrap();
    let st = a.until(|s| s.unsent.is_empty()).await;
    assert!(st.failures.is_empty(), "{:?}", st.failures);
    let r = s.store.receipt(&id).unwrap().unwrap();
    assert_eq!(r.spoken.matches("und zurück").count(), 1, "{:?}", r.spoken);
    assert_eq!(at_server(&s).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_power_cut_right_after_adding() {
    let mut s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    s.stop().await;
    let file = picture(1, 200_000);
    let data = file.data.clone();
    let id = a.client.add(vec![file], "", amount(100)).unwrap();
    let b = a.after_power_cut();
    a.client.close().await;
    assert_eq!(b.client.state().receipt(&id).unwrap().fields.gross, Some(100));
    s.start().await;
    b.until(|s| s.unsent.is_empty()).await;
    let r = s.store.receipt(&id).unwrap().unwrap();
    assert_eq!(s.store.load(&r.files[0].id).unwrap(), data);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_is_said_and_forgotten_once_there_is_room() {
    let s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    full(&a, "INSERT ON ops");
    assert!(matches!(a.client.add(vec![], "", amount(100)), Err(ClientError::Message(t)) if t.contains("full")));
    assert!(a.client.state().receipts.is_empty(), "shown is only what is stored");
    room(&a);

    // what comes from the server cannot be stored: nothing is half there
    full(&a, "INSERT ON receipts");
    let id = a.client.add(vec![], "", amount(200)).unwrap();
    until(async || s.store.receipt(&id).unwrap().is_some()).await;
    assert!(a.client.sync().await.is_err());
    assert_eq!(a.client.state().receipts.len(), 1);
    room(&a);
    a.client.sync().await.unwrap();
    assert_eq!(a.client.state().receipts.len(), 1);
    assert_eq!(a.after_power_cut().client.state().receipts.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_app_at_a_time() {
    let s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    let again = || try_open(&a.dir, &a.keys, DeviceKind::Computer);
    assert!(matches!(again(), Err(ClientError::Message(t)) if t.contains("läuft auf diesem Gerät schon")));
    a.client.close().await;
    assert!(a.client.act(Action::Add(NewReceipt { id: new_id(), ..Default::default() })).is_err() && a.client.sync().await.is_err());
    let b = again().unwrap();
    b.add(vec![], "", amount(100)).unwrap();
    b.sync().await.unwrap();
    // nobody has closed this one, it is only gone
    drop(b);
    until(async || again().is_ok()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_file_does_not_take_the_rest_with_it() {
    let mut s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    s.stop().await;
    let id = a.client.add(vec![picture(1, 1000), picture(2, 1000), picture(3, 1000)], "", amount(100)).unwrap();
    a.client.act(Action::Say { receipt: id.clone(), text: "zum Flughafen".into() }).unwrap();
    let files: Vec<_> = a.client.state().receipts[0].files.iter().map(|f| a.client.file_here(&f.id).unwrap()).collect();
    std::fs::remove_file(&files[0]).unwrap();
    std::fs::write(&files[1], b"something else").unwrap();
    s.start().await;
    let st = a.until(|s| s.unsent.is_empty()).await;
    let r = s.store.receipt(&id).unwrap().unwrap();
    assert_eq!((r.files.len(), r.files[0].name.as_str(), r.fields.gross, r.spoken.as_str()), (1, "bon-3.jpg", Some(100), "zum Flughafen"));
    assert!(st.failures.iter().all(|f| f.target == id) && st.failures.iter().any(|f| f.text.contains("bon-1.jpg")), "{:?}", st.failures);
    assert!(st.failures.iter().any(|f| f.text.contains("bon-2.jpg")));
    // one that was damaged can be added again
    a.client.take_files(vec![picture(2, 1000)]).unwrap();
    assert_eq!(std::fs::read(&files[1]).unwrap(), picture(2, 1000).data);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_cannot_be_read_right_now_is_not_given_up() {
    use std::os::unix::fs::PermissionsExt;
    let mut s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    s.stop().await;
    let id = a.client.add(vec![picture(1, 1000)], "", vec![]).unwrap();
    let path = a.client.file_here(&a.client.state().receipts[0].files[0].id).unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o000)).unwrap();
    s.start().await;
    assert!(a.client.sync().await.is_err());
    let st = a.client.state();
    assert!(st.failures.is_empty() && st.unsent.contains(&id));
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o600)).unwrap();
    a.client.sync().await.unwrap();
    assert_eq!(s.store.receipt(&id).unwrap().unwrap().files.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_device_keeps_what_only_it_has() {
    let mut s = TestServer::new().await;
    let mut a = s.app("Anna", false).await;
    let sent = a.client.add(vec![picture(1, 1000)], "", amount(100)).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    s.stop().await;
    let id = a.client.add(vec![picture(2, 1000)], "", amount(200)).unwrap();
    let old = a.client.file_here(&a.client.state().receipt(&sent).unwrap().files[0].id).unwrap();
    let device = s.store.everybody().unwrap()[0].devices[0].id.clone();
    s.store.operator_remove_device(&device).unwrap();
    s.start().await;
    a.until(|s| s.standing == Standing::New).await;
    a.restart().await;
    let st = a.client.state();
    assert!(st.receipts.is_empty() && !old.exists(), "nothing to be seen any more");
    let elsewhere = TestServer::new().await.ticket().to_text();
    assert_eq!((st.unsent.len(), a.client.lost_with(&s.ticket().to_text()), a.client.lost_with(&elsewhere)), (1, 0, 1));
    assert!(a.client.is_other_server(&elsewhere) && !a.client.is_other_server(&s.ticket().to_text()) && !a.client.is_other_server("GR1-"));
    a.client.join(&s.ticket().to_text(), "Anna").await.unwrap();
    s.let_in(&a.client.state().me.id, false);
    a.until(|s| s.standing == Standing::Ready && s.unsent.is_empty()).await;
    let r = s.store.receipt(&id).unwrap().unwrap();
    assert!(r.fields.gross == Some(200) && s.store.load(&r.files[0].id).is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn many_receipts_come_in_portions_and_none_disappears_meanwhile() {
    let s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    let b = App::new(DeviceKind::Phone);
    b.client.join(&a.client.new_code().await.unwrap().0, "").await.unwrap();
    b.until(|s| s.standing == Standing::Ready).await;
    b.client.set_active(false);
    for i in 0..450 {
        a.client.add(vec![], "", amount(i)).unwrap();
    }
    a.until(|s| s.unsent.is_empty()).await;
    let own = b.client.add(vec![], "", amount(1_000)).unwrap();
    let c = b.client.clone();
    let round = tokio::spawn(async move { c.sync().await });
    while !round.is_finished() {
        assert!(b.client.state().receipt(&own).is_some(), "sent, and not yet back");
        tokio::task::yield_now().await;
    }
    round.await.unwrap().unwrap();
    b.until(|s| s.receipts.len() == 451 && s.unsent.is_empty()).await;
    assert_eq!(db(&b).query_row("SELECT count(*) FROM ops WHERE sent<2", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_read_here_is_fetched_again() {
    let s = TestServer::new().await;
    let mut a = s.app("Anna", false).await;
    for i in 0..3 {
        a.client.add(vec![], "", amount(i)).unwrap();
    }
    a.until(|s| s.unsent.is_empty() && s.receipts.len() == 3).await;
    a.client.close().await;
    db(&a).execute("UPDATE receipts SET v='{' WHERE id=(SELECT min(id) FROM receipts)", []).unwrap();
    a.restart().await;
    a.until(|s| s.receipts.len() == 3).await;

    // an older version did not know everything that is in a receipt
    a.client.close().await;
    db(&a).execute_batch("UPDATE meta SET v='\"0.0.1\"' WHERE k='app'; UPDATE receipts SET v=json_remove(v,'$.fields')").unwrap();
    a.restart().await;
    a.until(|s| s.receipts.len() == 3 && s.receipts.iter().all(|r| r.fields.what == "Taxi")).await;

    // something a newer version has left: the app starts, and what came after it waits with it
    a.client.close().await;
    let id = a.client.state().receipts[0].id.clone();
    let later = serde_json::json!({ "id": new_id(), "at": 0, "action": { "Delete": { "receipt": id } } });
    db(&a).execute_batch(&format!("INSERT INTO ops(id,v) VALUES('x','{{\"id\":\"x\",\"at\":0,\"action\":{{\"Dance\":{{\"with\":\"{id}\"}}}}}}'); INSERT INTO ops(id,v) VALUES('y','{later}');")).unwrap();
    a.restart().await;
    a.client.add(vec![], "", amount(3)).unwrap();
    a.client.sync().await.unwrap();
    a.until(|s| s.receipts.len() == 4 && s.unsent.is_empty()).await;
    assert_eq!(db(&a).query_row("SELECT count(*) FROM ops WHERE sent=0", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_from_yesterdays_backup_gets_todays_receipts_again() {
    let mut s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    let first = a.client.add(vec![picture(1, 1000)], "", amount(100)).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    let backup = s.dir.0.join("backup.db");
    Connection::open(s.dir.0.join("groschen.db")).unwrap().execute("VACUUM INTO ?1", [backup.to_str().unwrap()]).unwrap();

    a.client.act(Action::Say { receipt: first.clone(), text: "zum Flughafen".into() }).unwrap();
    let second = a.client.add(vec![picture(2, 1000)], "", amount(200)).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    s.stop().await;
    // as the server does it when it plays back a backup
    let c = Connection::open(&backup).unwrap();
    c.execute("UPDATE state SET generation='another'", []).unwrap();
    Connection::open(s.dir.0.join("groschen.db")).unwrap().restore("main", &backup, None::<fn(rusqlite::backup::Progress)>).unwrap();
    std::fs::remove_dir_all(s.dir.0.join("files")).unwrap();
    std::fs::create_dir(s.dir.0.join("files")).unwrap();
    assert!(s.store.receipt(&second).unwrap().is_none());
    s.start().await;

    until(async || s.store.receipt(&second).unwrap().is_some()).await;
    let st = a.until(|s| s.unsent.is_empty() && s.receipts.len() == 2).await;
    assert!(st.failures.is_empty(), "{:?}", st.failures);
    let r = s.store.receipt(&second).unwrap().unwrap();
    assert!(r.fields.gross == Some(200) && s.store.load(&r.files[0].id).is_some());
    assert_eq!(s.store.receipt(&first).unwrap().unwrap().spoken, "zum Flughafen", "once, not twice");
    assert_eq!(at_server(&s).len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn files_that_are_just_being_added_are_not_cleared_away() {
    let s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    let id = a.client.add(vec![picture(1, 1000)], "", vec![]).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    // the same picture once more, while it is taken off the other receipt
    let files = a.client.take_files(vec![picture(1, 1000)]).unwrap();
    a.client.act(Action::RemoveFile { receipt: id.clone(), file: files[0].id.clone() }).unwrap();
    a.client.sync().await.unwrap();
    a.until(|s| s.unsent.is_empty() && s.receipts[0].files.is_empty()).await;
    assert!(a.client.file_here(&files[0].id).is_some());
    a.client.act(Action::AddFiles { receipt: id, files }).unwrap();
    let st = a.until(|s| s.unsent.is_empty()).await;
    assert!(st.failures.is_empty() && st.receipts[0].files.len() == 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_page_does_not_hold_up_everything() {
    let s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    let f = NewFile { pages: vec![vec![], picture(2, 500).data], ..picture(1, 1000) };
    let id = a.client.add(vec![f], "", vec![]).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    assert_eq!(s.store.receipt(&id).unwrap().unwrap().files[0].pages.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn many_hands_at_once() {
    let s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    let hands: Vec<_> = (0..4u8)
        .map(|h| {
            let c = a.client.clone();
            std::thread::spawn(move || {
                for i in 0..10 {
                    let id = c.add(vec![picture(h * 10 + i, 1000)], "", amount(100)).unwrap();
                    c.act(Action::Say { receipt: id.clone(), text: "zum Flughafen".into() }).unwrap();
                    assert_eq!(c.state().receipt(&id).unwrap().spoken, "zum Flughafen", "seen at once");
                }
            })
        })
        .collect();
    tokio::task::spawn_blocking(move || hands.into_iter().for_each(|h| h.join().unwrap())).await.unwrap();
    let st = a.until(|s| s.unsent.is_empty()).await;
    assert!(st.failures.is_empty() && st.receipts.len() == 40);
    let all = at_server(&s);
    assert!(all.len() == 40 && all.iter().all(|r| r.spoken == "zum Flughafen" && r.files.len() == 1));
}
