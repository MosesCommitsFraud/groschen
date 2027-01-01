//! A backup is only one if it has been played back.

mod common;

use common::*;
use groschen_model::{Action, Change, file_id};
use groschen_server::backup::{self, Kind, Target};
use groschen_server::store::Store;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const SECRET: &str = "ganz-geheim";

/// Enough of WebDAV and of S3 to put, get, look at, list and delete.
#[derive(Default)]
struct Shelf {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    folders: Mutex<BTreeSet<String>>,
    puts: Mutex<Vec<String>>,
    s3: bool,
}

impl Shelf {
    async fn open(s3: bool) -> (Arc<Self>, Target) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let s = Arc::new(Self { s3, ..Default::default() });
        s.folders.lock().unwrap().insert("/dav".into());
        let me = s.clone();
        tokio::spawn(async move {
            while let Ok((c, _)) = l.accept().await {
                let s = me.clone();
                tokio::spawn(async move { s.answer(c).await });
            }
        });
        let t = Target { user: "anna".into(), secret: SECRET.into(), ..Default::default() };
        let t = if s3 { Target { kind: Kind::S3, url, bucket: "belege".into(), folder: "firma/spesen".into(), ..t } } else { Target { url: format!("{url}/dav"), ..t } };
        (s, t)
    }

    async fn answer(&self, mut c: TcpStream) {
        let mut buf = vec![];
        let end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i;
            }
            if c.read_buf(&mut buf).await.unwrap_or(0) == 0 {
                return;
            }
        };
        let head = String::from_utf8(buf[..end].to_vec()).unwrap();
        let mut body = buf[end + 4..].to_vec();
        let header = |n: &str| head.lines().find_map(|l| l.split_once(": ").filter(|(k, _)| k.eq_ignore_ascii_case(n)).map(|x| x.1.to_string())).unwrap_or_default();
        let size: usize = header("content-length").parse().unwrap_or(0);
        while body.len() < size {
            if c.read_buf(&mut body).await.unwrap_or(0) == 0 {
                return;
            }
        }
        let mut first = head.lines().next().unwrap().split(' ');
        let (method, path) = (first.next().unwrap(), first.next().unwrap());
        let (status, out) = self.serve(method, path, &header("authorization"), &header("x-amz-content-sha256"), body);
        let length = out.len();
        let out = if method == "HEAD" { vec![] } else { out };
        c.write_all(format!("HTTP/1.1 {status} x\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n").as_bytes()).await.ok();
        c.write_all(&out).await.ok();
        c.shutdown().await.ok();
    }

    fn serve(&self, method: &str, path: &str, auth: &str, hash: &str, body: Vec<u8>) -> (u16, Vec<u8>) {
        use base64::Engine;
        let basic = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("anna:{SECRET}")));
        let right = if self.s3 { auth.starts_with("AWS4-HMAC-SHA256 Credential=anna/") && hash == file_id(&body) } else { auth == basic };
        if !right {
            return (401, vec![]);
        }
        let (mut files, mut folders) = (self.files.lock().unwrap(), self.folders.lock().unwrap());
        let names = |prefix: &str| files.keys().filter(|k| k.starts_with(prefix)).map(|k| format!("<Key>{k}</Key><x/>")).collect::<String>().into_bytes();
        let parent = |p: &str| p.rsplit_once('/').unwrap().0.to_string();
        match method {
            "GET" if path.contains("?list-type=2&prefix=") => {
                let (bucket, prefix) = path.split_once("?list-type=2&prefix=").unwrap();
                (200, names(&format!("{bucket}/{}", prefix.replace("%2F", "/"))))
            }
            "PROPFIND" => (207, names(path)),
            "MKCOL" if folders.contains(path) => (405, vec![]),
            "MKCOL" if !folders.contains(&parent(path)) => (409, vec![]),
            "MKCOL" => {
                folders.insert(path.into());
                (201, vec![])
            }
            "PUT" if !self.s3 && !folders.contains(&parent(path)) => (409, vec![]),
            "PUT" => {
                self.puts.lock().unwrap().push(path.into());
                files.insert(path.into(), body);
                (201, vec![])
            }
            "DELETE" => (if files.remove(path).is_some() { 204 } else { 404 }, vec![]),
            _ => files.get(path).map_or((404, vec![]), |f| (200, f.clone())),
        }
    }

    fn count(&self, part: &str) -> usize {
        self.files.lock().unwrap().keys().filter(|k| k.contains(part)).count()
    }
}

async fn there_and_back(s3: bool) {
    let (shelf, target) = Shelf::open(s3).await;
    let mut s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    let (one, two) = (picture(1, 2_500_000), picture(2, 1000));
    let (data, file) = (one.data.clone(), file_id(&one.data));
    let id = a.client.add(vec![one], "", vec![Change::What("Hotel".into())]).unwrap();
    a.client.add(vec![two], "", vec![Change::What("Taxi".into())]).unwrap();
    a.until(|s| s.unsent.is_empty() && s.receipts.len() == 2).await;

    backup::set_target(&s.store, Some(target.clone())).unwrap();
    backup::run(&s.store, target.clone(), "").await.unwrap();
    assert_eq!((shelf.count("/files/"), shelf.count("/db/"), backup::status(&s.store).unwrap().files), (2, 1, 2));
    // the login for the backup is not in the backup
    assert!(!shelf.files.lock().unwrap().values().any(|f| f.windows(SECRET.len()).any(|w| w == SECRET.as_bytes())));
    // the second time only what is new
    shelf.puts.lock().unwrap().clear();
    backup::run(&s.store, target.clone(), "").await.unwrap();
    assert!(shelf.puts.lock().unwrap().iter().all(|p| !p.contains("/files/")));

    // what comes after the backup is lost with the disk, but the device remembers it
    a.client.act(Action::Edit { receipt: id.clone(), changes: vec![Change::What("danach".into())] }).unwrap();
    a.until(|s| s.unsent.is_empty() && s.receipt(&id).unwrap().fields.what == "danach").await;
    s.stop().await;
    let fresh = TempDir::new();
    let (_, n, missing) = backup::restore(&fresh.0, target.clone(), "", None, false).await.unwrap();
    assert_eq!((n, missing.len()), (2, 0));
    assert!(backup::restore(&fresh.0, target.clone(), "", None, false).await.is_err(), "not over something that is there");

    // the app finds the new server by itself, with the same key, and shows what the server has
    s.store = Arc::new(Store::open(&fresh.0).unwrap());
    s.dir = fresh;
    s.start().await;
    let st = a.until(|s| s.online && s.receipt(&id).is_some_and(|r| r.fields.what == "danach") && s.unsent.is_empty()).await;
    assert!(st.receipts.len() == 2 && st.failures.is_empty(), "{:?}", st.failures);
    until(async || s.store.receipt(&id).unwrap().unwrap().fields.what == "danach").await;
    assert_eq!(s.store.load(&file).unwrap(), data);
    // and everything goes on
    a.client.act(Action::Edit { receipt: id.clone(), changes: vec![Change::What("weiter".into())] }).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    assert_eq!(s.store.receipt(&id).unwrap().unwrap().fields.what, "weiter");
}

#[tokio::test(flavor = "multi_thread")]
async fn webdav_there_and_back() {
    there_and_back(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s3_there_and_back() {
    there_and_back(true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn old_copies_go_and_so_do_files_nobody_knows() {
    let (shelf, target) = Shelf::open(false).await;
    let s = TestServer::new().await;
    let a = s.app("Anna", false).await;
    let id = a.client.add(vec![picture(1, 1000)], "", vec![Change::What("Taxi".into())]).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    backup::run(&s.store, target.clone(), "").await.unwrap();
    a.client.act(Action::Delete { receipt: id }).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    for _ in 0..66 {
        s.store.advance(86_400);
        s.store.purge().unwrap();
        backup::run(&s.store, target.clone(), "").await.unwrap();
        // as long as a copy may speak of it, the file stays
        assert!(s.store.load(&file_id(&picture(1, 1000).data)).is_none() || shelf.count("/files/") == 1);
    }
    assert_eq!((shelf.count("/db/"), shelf.count("/files/")), (30, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn problems_are_named_and_secrets_stay() {
    let (shelf, target) = Shelf::open(false).await;
    let s = TestServer::new().await;
    let wrong = Target { secret: "falsch".into(), ..target.clone() };
    assert!(backup::run(&s.store, wrong, "").await.is_err());
    let st = backup::status(&s.store).unwrap();
    assert!(st.done.is_none() && st.problem.contains("lehnt den Zugang ab"), "{}", st.problem);

    backup::set_target(&s.store, Some(target.clone())).unwrap();
    // without entering it again the secret is kept, but never for another place
    let empty = |t: Target| Target { secret: String::new(), ..t };
    backup::set_target(&s.store, Some(empty(target.clone()))).unwrap();
    assert_eq!(backup::target(&s.store, None).unwrap().unwrap().secret, SECRET);
    backup::set_target(&s.store, Some(empty(Target { url: "https://woanders.example/dav".into(), ..target.clone() }))).unwrap();
    assert_eq!(backup::target(&s.store, None).unwrap().unwrap().secret, "");

    // everything was deleted over there: it is sent again
    backup::set_target(&s.store, Some(target.clone())).unwrap();
    let a = s.app("Anna", false).await;
    a.client.add(vec![picture(1, 1000)], "", vec![Change::What("Taxi".into())]).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    backup::run(&s.store, target.clone(), "").await.unwrap();
    shelf.files.lock().unwrap().clear();
    backup::run(&s.store, target, "").await.unwrap();
    assert_eq!(shelf.count("/files/"), 1);
}
