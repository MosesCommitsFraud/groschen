//! A real server in this process, and devices that reach it over localhost.
#![allow(dead_code)]

use groschen_client::{Client, ClientError, Config as ClientConfig, NewFile, Observer, Secrets, State};
use groschen_link::proto::{DeviceKind, NewDevice};
use groschen_link::{Link, Ticket, net};
use groschen_model::{Access, Person, new_id};
use groschen_server::config::Config;
use groschen_server::reading::{Ai, Reader};
use groschen_server::server::{self, Server};
use groschen_server::store::Store;
use iroh::protocol::Router;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let d = std::env::temp_dir().join(format!("groschen-test-{}", new_id()));
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

pub struct TestServer {
    pub dir: TempDir,
    pub store: Arc<Store>,
    pub running: Option<(Router, Arc<Server>)>,
    reader: Arc<dyn Reader>,
    /// Whether the settings name an AI.
    ai: bool,
    /// Where it is, if somebody asks it.
    pub ai_url: String,
}

impl TestServer {
    pub async fn new() -> Self {
        Self::start_with(Arc::new(Ai(None)), false).await
    }

    /// With something that reads.
    pub async fn with(reader: Arc<dyn Reader>) -> Self {
        Self::start_with(reader, true).await
    }

    async fn start_with(reader: Arc<dyn Reader>, ai: bool) -> Self {
        let dir = TempDir::new();
        let store = Arc::new(Store::open(&dir.0).unwrap());
        let mut s = Self { dir, store, running: None, reader, ai, ai_url: "http://127.0.0.1:9".into() };
        s.start().await;
        s
    }

    pub fn config(&self) -> Config {
        let mut c = Config { data: self.dir.0.clone(), reach: net::Reach::Direct, admin_tools: true, reading_at_once: 1, ..Default::default() };
        if self.ai {
            c.ai.base_url = self.ai_url.clone();
            c.ai.model = "m".into();
        }
        c
    }

    pub async fn start(&mut self) {
        self.running = Some(server::start(self.config(), self.store.clone(), self.reader.clone()).await.unwrap());
    }

    /// Like pulling the plug, only that the port is free afterwards.
    pub async fn stop(&mut self) {
        let (r, _) = self.running.take().unwrap();
        r.shutdown().await.unwrap();
    }

    pub fn ticket(&self) -> Ticket {
        server::company_ticket(&self.store).unwrap()
    }

    /// A stranger.
    pub async fn link(&self) -> (Link, String) {
        let key = net::new_secret();
        (Link::new(&key, self.ticket().server).await.unwrap(), net::device_id(&key))
    }

    /// A person who waits, with one device.
    pub async fn waiting(&self, name: &str, kind: DeviceKind) -> (Link, Person, String) {
        let (l, id) = self.link().await;
        let me = l.join(&self.ticket().code, name, device(name, kind)).await.unwrap();
        (l, me.person.unwrap(), id)
    }

    /// A person who was let in.
    pub async fn person(&self, name: &str, admin: bool) -> (Link, Person, String) {
        let (l, p, id) = self.waiting(name, DeviceKind::Computer).await;
        self.let_in(&p.id, admin);
        let p = l.hello().await.unwrap().person.unwrap();
        (l, p, id)
    }

    pub fn let_in(&self, person: &str, admin: bool) {
        self.store.operator_set(person, None, None, Some(Access::Active)).unwrap();
        self.store.set_admin(person, admin).unwrap();
    }

    /// The whole app behind a surface, waiting.
    pub async fn join(&self, name: &str) -> App {
        let a = App::new(DeviceKind::Computer);
        a.client.join(&self.ticket().to_text(), name).await.unwrap();
        a
    }

    /// The same, let in.
    pub async fn app(&self, name: &str, admin: bool) -> App {
        let a = self.join(name).await;
        let id = a.client.state().me.id.clone();
        self.let_in(&id, admin);
        a.until(|s| s.standing == groschen_client::Standing::Ready && s.me.admin == admin).await;
        a
    }
}

pub fn device(name: &str, kind: DeviceKind) -> NewDevice {
    NewDevice { name: format!("Gerät von {name}"), kind }
}

#[derive(Default)]
pub struct Keys(Mutex<HashMap<String, Vec<u8>>>);

impl Secrets for Keys {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        self.0.lock().unwrap().get(name).cloned()
    }
    fn write(&self, name: &str, value: Option<&[u8]>) -> bool {
        match value {
            Some(v) => _ = self.0.lock().unwrap().insert(name.into(), v.into()),
            None => _ = self.0.lock().unwrap().remove(name),
        }
        true
    }
}

struct Nobody;
impl Observer for Nobody {
    fn changed(&self) {}
}

pub struct App {
    pub client: Arc<Client>,
    pub dir: TempDir,
    pub keys: Arc<Keys>,
    kind: DeviceKind,
}

impl App {
    pub fn new(kind: DeviceKind) -> Self {
        let (dir, keys) = (TempDir::new(), Arc::new(Keys::default()));
        let client = open(&dir, &keys, kind);
        Self { client, dir, keys, kind }
    }

    /// The app was closed and is started again.
    pub async fn restart(&mut self) {
        self.client.close().await;
        self.client = open(&self.dir, &self.keys, self.kind);
    }

    /// What is on the disk right now, as after a power cut, opened by the next start.
    pub fn after_power_cut(&self) -> Self {
        let dir = TempDir::new();
        std::fs::create_dir(dir.0.join("files")).unwrap();
        for f in ["groschen.db", "groschen.db-wal"] {
            std::fs::copy(self.dir.0.join(f), dir.0.join(f)).unwrap();
        }
        for f in std::fs::read_dir(self.dir.0.join("files")).unwrap().flatten() {
            std::fs::copy(f.path(), dir.0.join("files").join(f.file_name())).unwrap();
        }
        let client = open(&dir, &self.keys, self.kind);
        Self { client, dir, keys: self.keys.clone(), kind: self.kind }
    }

    /// Waits for something to show up, as a person in front of it would.
    pub async fn until(&self, what: impl Fn(&State) -> bool) -> Arc<State> {
        for _ in 0..600 {
            let s = self.client.state();
            if what(&s) {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let s = self.client.state();
        panic!("did not happen within 30 s: {:?} online {} receipts {:?} unsent {:?} failures {:?}", s.standing, s.online, s.receipts, s.unsent, s.failures);
    }
}

fn open(dir: &TempDir, keys: &Arc<Keys>, kind: DeviceKind) -> Arc<Client> {
    try_open(dir, keys, kind).unwrap()
}

pub fn try_open(dir: &TempDir, keys: &Arc<Keys>, kind: DeviceKind) -> Result<Arc<Client>, ClientError> {
    Client::open(ClientConfig { dir: dir.0.clone(), device: device("Test", kind), secrets: keys.clone(), observer: Arc::new(Nobody) })
}

/// A picture nobody else has.
pub fn picture(seed: u8, size: usize) -> NewFile {
    let mut data = vec![0xff, 0xd8, 0xff, seed];
    data.extend((data.len()..size).map(|i| (i as u32).wrapping_mul(2_654_435_761).to_le_bytes()[3] ^ seed));
    NewFile { name: format!("bon-{seed}.jpg"), data, ..Default::default() }
}

/// Waits for something at the server.
pub async fn until(what: impl AsyncFn() -> bool) {
    for _ in 0..600 {
        if what().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("did not happen within 30 s");
}
