//! The device's half of the app without any surface.
//!
//! [`Client::state`] is everything there is to draw. [`Client::act`] changes it at once and sends it to the server as
//! soon as there is a way, exactly once. The observer says when to draw again. All functions can be called from any
//! thread and any executor.

mod demo;
mod disk;
mod sync;

use disk::Disk;
use groschen_link::proto::{Account, Admin, AiState, Device, LogEntry, Me, NewDevice, PersonDevices, Stored, Told, Turn, files_of};
use groschen_link::{Address, Link, LinkError, Ticket, net};
use groschen_model::payout;
use groschen_model::rules::{self, Refusal};
use groschen_model::{Access, Action, Actor, Change, FileRef, Item, Lists, NewReceipt, Op, Page, Person, Rate, Receipt, Trip, file_id, new_id};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use tokio::runtime::Runtime;

pub use groschen_link as link;
pub use groschen_model as model;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ClientError {
    /// No way to the server right now.
    #[error("{0}")]
    Offline(String),
    #[error("{0}")]
    Message(String),
}

impl From<LinkError> for ClientError {
    fn from(e: LinkError) -> Self {
        match e {
            LinkError::Offline(t) => Self::Offline(t),
            LinkError::Refused { text, .. } => Self::Message(text),
        }
    }
}

impl From<Refusal> for ClientError {
    fn from(r: Refusal) -> Self {
        Self::Message(r.0)
    }
}

fn broken(e: impl std::fmt::Display) -> ClientError {
    ClientError::Message(format!("Der Speicher dieses Geräts macht Probleme ({e})."))
}

/// Told after every change, whoever made it, from any thread: read [`Client::state`] again.
pub trait Observer: Send + Sync {
    fn changed(&self);
}

/// The system's store for keys.
pub trait Secrets: Send + Sync {
    fn read(&self, name: &str) -> Option<Vec<u8>>;
    /// None deletes. False when it could not be stored.
    fn write(&self, name: &str, value: Option<&[u8]>) -> bool;
}

const DEVICE_KEY: &str = "device-key";
/// The key for the worst case, on the device that had it made.
const RECOVERY_KEY: &str = "recovery-key";

/// Where this device stands with its server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Standing {
    /// No server yet, or the device was removed.
    #[default]
    New,
    /// An admin has to let the person in.
    Waiting,
    Blocked,
    Ready,
}

/// Everything there is to draw.
#[derive(Debug, Clone, Default)]
pub struct State {
    pub standing: Standing,
    /// There never was a server, or the device has left it: everything is kept here and sent once there is one.
    pub alone: bool,
    /// When the last exchange worked, since the start.
    pub synced: Option<i64>,
    /// Whether the last exchange with the server worked.
    pub online: bool,
    /// An exchange is going on.
    pub syncing: bool,
    pub me: Person,
    /// The company's name, if known.
    pub company: String,
    /// Whether the server has an AI and a speech model.
    pub ai: bool,
    pub dictation: bool,
    /// With everything this device has changed and not sent yet, without deleted ones. In no particular order.
    pub receipts: Vec<Receipt>,
    pub trips: Vec<Trip>,
    /// For admins everybody, otherwise only oneself.
    pub people: Vec<Person>,
    pub lists: Lists,
    pub rates: Vec<Rate>,
    /// Ids of the categories made here that the server does not have yet.
    pub own_categories: BTreeSet<String>,
    /// Receipts and trips with changes the server does not have yet.
    pub unsent: BTreeSet<String>,
    /// What the server did not accept. The change is gone; the person should know.
    pub failures: Vec<Failure>,
    /// Shows the receipts of everybody, see [`Client::show_all`].
    pub all: bool,
}

impl State {
    pub fn receipt(&self, id: &str) -> Option<&Receipt> {
        self.receipts.iter().find(|r| r.id == id)
    }

    pub fn trip(&self, id: &str) -> Option<&Trip> {
        self.trips.iter().find(|t| t.id == id)
    }

    /// The name of a person; empty when it is not known.
    pub fn person_name(&self, id: &str) -> &str {
        self.people.iter().find(|p| p.id == id).map_or("", |p| &p.name)
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Failure {
    /// Of the action, for [`Client::dismiss`].
    pub id: String,
    /// The receipt or trip it was about.
    pub target: String,
    pub text: String,
    pub at: i64,
}

/// What a code is good for, before it is used.
#[derive(Debug, Clone, PartialEq)]
pub struct CodeInfo {
    /// The company's code: ask for the person's name. Otherwise it is from another device of the same person.
    pub company: bool,
}

/// A file to add.
#[derive(Debug, Clone, Default)]
pub struct NewFile {
    pub name: String,
    /// "image/jpeg"; empty = from the content and the name.
    pub kind: String,
    pub data: Vec<u8>,
    /// JPEGs of the pages, for everything that is not a JPEG, PNG or WebP itself.
    pub pages: Vec<Vec<u8>>,
    /// What the device has recognised, pages separated by a form feed.
    pub text: String,
    /// Contents of QR codes.
    pub codes: Vec<String>,
}

/// Questions to the AI that belong together.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chat {
    pub id: String,
    /// When something was asked last.
    pub at: i64,
    /// About the receipts of everybody: only to be shown while those are.
    pub all: bool,
    /// A name somebody gave it. Empty: its first question.
    pub title: String,
    pub turns: Vec<Said>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Said {
    pub question: String,
    /// Receipts somebody put to the question, by their ids.
    pub about: Vec<String>,
    /// When it was asked, and how many seconds the answer took.
    pub at: i64,
    pub took: u32,
    /// None: it is still on its way, or it never came.
    pub told: Option<Told>,
    pub problem: String,
}

const MAX_CHATS: usize = 50;

pub struct Config {
    /// A folder of its own.
    pub dir: PathBuf,
    pub device: NewDevice,
    pub secrets: Arc<dyn Secrets>,
    pub observer: Arc<dyn Observer>,
}

/// The server's state as this device knows it, and what it wants to change.
#[derive(Default)]
struct Inner {
    server: Option<Address>,
    me: Me,
    epoch: String,
    upto: u64,
    /// As whom the last epoch was given, and the epoch. Another one for the same: the server started anew from a backup.
    seen: (String, String),
    all: bool,
    receipts: BTreeMap<String, Receipt>,
    trips: BTreeMap<String, Trip>,
    people: BTreeMap<String, Person>,
    lists: Lists,
    rates: Vec<Rate>,
    /// In order. `true`: the server has it, and it goes with the next state from there.
    ops: Vec<(Op, bool)>,
    failures: Vec<Failure>,
    /// Files stored here that no action speaks of yet.
    taken: BTreeSet<String>,
    /// Files that may no longer belong to any receipt here, while an answer comes in several parts.
    orphans: BTreeSet<String>,
    online: bool,
    syncing: bool,
    synced: Option<i64>,
    /// Categories made here that the server does not have yet.
    own_categories: Vec<Item>,
    chats: Vec<Chat>,
}

pub struct Client {
    config: Config,
    inner: Mutex<Inner>,
    disk: Mutex<Disk>,
    shown: Mutex<Arc<State>>,
    /// One at a time, or an older state could replace a newer one.
    drawing: Mutex<()>,
    link: tokio::sync::Mutex<Option<Arc<Link>>>,
    /// One exchange at a time.
    round: tokio::sync::Mutex<()>,
    wake: Arc<tokio::sync::Notify>,
    active: AtomicBool,
    closed: AtomicBool,
    demo: bool,
}

pub(crate) fn runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("threads"))
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs on the client's own threads, so that the caller may wait for it in any executor.
async fn here<T: Send + 'static>(f: impl Future<Output = Result<T, ClientError>> + Send + 'static) -> Result<T, ClientError> {
    runtime().spawn(f).await.unwrap_or_else(|e| Err(ClientError::Message(format!("Interner Fehler ({e})."))))
}

impl Client {
    /// Opens the copy on this device and starts exchanging with the server, if there is one.
    pub fn open(config: Config) -> Result<Arc<Self>, ClientError> {
        let disk = Disk::open(&config.dir).map_err(broken)?;
        let inner = disk.load().map_err(broken)?;
        let c = Self::with(config, disk, inner, false);
        sync::start(&c);
        Ok(c)
    }

    /// Sample receipts without a server, in a temporary folder. `ai`: as if the server had one. For screenshots and to try things out.
    pub fn demo(config: Config, admin: bool, ai: bool) -> Result<Arc<Self>, ClientError> {
        std::fs::remove_dir_all(&config.dir).ok();
        let disk = Disk::open(&config.dir).map_err(broken)?;
        let c = Self::with(config, disk, demo::inner(admin, ai), true);
        demo::files(&c);
        Ok(c)
    }

    fn with(config: Config, disk: Disk, inner: Inner, demo: bool) -> Arc<Self> {
        let c = Arc::new(Self {
            config,
            inner: Mutex::new(inner),
            disk: Mutex::new(disk),
            shown: Mutex::default(),
            drawing: Mutex::default(),
            link: tokio::sync::Mutex::new(None),
            round: tokio::sync::Mutex::new(()),
            wake: Arc::default(),
            active: AtomicBool::new(true),
            closed: AtomicBool::new(false),
            demo,
        });
        c.redraw();
        c
    }

    pub fn state(&self) -> Arc<State> {
        lock(&self.shown).clone()
    }

    pub fn is_demo(&self) -> bool {
        self.demo
    }

    /// Works out anew what is shown and tells the observer.
    fn redraw(&self) {
        {
            let _one = lock(&self.drawing);
            let s = shown(&lock(&self.inner));
            *lock(&self.shown) = Arc::new(s);
        }
        self.config.observer.changed();
    }

    // ---- changing things

    /// Does something to a receipt or trip. Visible at once; the server gets it as soon as there is a way.
    pub fn act(&self, action: Action) -> Result<(), ClientError> {
        let op = Op { id: new_id(), at: now(), action };
        if self.closed.load(Ordering::Relaxed) {
            return Err(ClientError::Message("Groschen wird gerade beendet.".into()));
        }
        {
            let mut i = lock(&self.inner);
            // refused here already: no need to bother the server
            let s = shown_all(&i);
            try_out(&i, &s, &op)?;
            if self.demo {
                demo::act(&mut i, &op);
            } else {
                lock(&self.disk).add_op(&op).map_err(broken)?;
                for (f, _) in files_of(op.action.files()) {
                    i.taken.remove(&f);
                }
                i.ops.push((op, false));
            }
        }
        self.redraw();
        self.wake.notify_one();
        Ok(())
    }

    /// Stores files on this device and describes them for [`Action::Add`] and [`Action::AddFiles`].
    pub fn take_files(&self, files: Vec<NewFile>) -> Result<Vec<FileRef>, ClientError> {
        let mut out = vec![];
        for mut f in files {
            if f.data.is_empty() {
                return Err(ClientError::Message(format!("„{}“ ist leer.", f.name)));
            }
            // the server takes no empty ones, and the original says enough without a picture
            f.pages.retain(|p| !p.is_empty() && p.len() as u64 <= rules::MAX_FILE);
            if f.data.len() as u64 > rules::MAX_FILE {
                return Err(ClientError::Message(format!("„{}“ ist größer als 100 MB.", f.name)));
            }
            let kind = if f.kind.is_empty() { kind_of(&f.name, &f.data).into() } else { f.kind };
            let store = |data: &[u8]| -> Result<String, ClientError> {
                let id = file_id(data);
                // first said, then stored: the exchange clears away what nobody needs
                lock(&self.inner).taken.insert(id.clone());
                lock(&self.disk).put_file(&id, data).map_err(broken)?;
                Ok(id)
            };
            let pages = f.pages.iter().map(|p| Ok(Page { id: store(p)?, size: p.len() as u64 })).collect::<Result<_, ClientError>>()?;
            out.push(FileRef { id: store(&f.data)?, name: f.name, kind, size: f.data.len() as u64, pages, text: f.text, codes: f.codes });
        }
        Ok(out)
    }

    /// A new receipt from files, something said, or values entered by hand. Returns its id.
    pub fn add(&self, files: Vec<NewFile>, spoken: &str, changes: Vec<Change>) -> Result<String, ClientError> {
        let id = new_id();
        let files = self.take_files(files)?;
        self.act(Action::Add(NewReceipt { id: id.clone(), created: now(), files, spoken: spoken.into(), changes }))?;
        Ok(id)
    }

    /// Whether there is or was a receipt with this id on this device, deleted ones included.
    pub fn knows(&self, id: &str) -> bool {
        shown_all(&lock(&self.inner)).receipts.contains_key(id)
    }

    /// The person has seen why something was not accepted.
    pub fn dismiss(&self, failure: &str) {
        {
            let mut i = lock(&self.inner);
            i.failures.retain(|f| f.id != failure);
            lock(&self.disk).set_json("failures", &i.failures).ok();
        }
        self.redraw();
    }

    // ---- files

    /// Where a file lies on this device; None when it has to be fetched first.
    pub fn file_here(&self, id: &str) -> Option<PathBuf> {
        lock(&self.disk).file(id)
    }

    /// Fetches a file from the server if it is not here.
    pub async fn file(self: &Arc<Self>, id: &str) -> Result<PathBuf, ClientError> {
        if let Some(p) = self.file_here(id) {
            return Ok(p);
        }
        let (c, id) = (self.clone(), id.to_string());
        here(async move { sync::fetch(&c, &id).await }).await
    }

    // ---- the server

    /// None: not one of Groschen's codes, or incomplete.
    pub fn look_at_code(text: &str) -> Option<CodeInfo> {
        Ticket::parse(text).map(|t| CodeInfo { company: t.company })
    }

    /// Whether this device belonged to another server than the one of this code.
    pub fn is_other_server(&self, code: &str) -> bool {
        let new = Ticket::parse(code);
        lock(&self.inner).server.as_ref().zip(new).is_some_and(|(s, t)| s.id != t.server.id)
    }

    /// How many receipts and trips have changes that were never sent and that joining with this code would delete:
    /// it is from another server.
    pub fn lost_with(&self, code: &str) -> usize {
        if self.is_other_server(code) { shown(&lock(&self.inner)).unsent.len() } else { 0 }
    }

    /// Connects with the server of a code. `name`: the person's, only for the company's code.
    ///
    /// A device that an admin has removed keeps what it has not sent, and sends it when it joins the same server
    /// again. With another server it is deleted.
    pub async fn join(self: &Arc<Self>, code: &str, name: &str) -> Result<(), ClientError> {
        if self.demo {
            return Ok(());
        }
        let ticket = Ticket::parse(code).ok_or(ClientError::Message("Dieser Code ist unvollständig oder nicht von Groschen.".into()))?;
        let name = name.trim().to_string();
        if ticket.company && name.is_empty() {
            return Err(ClientError::Message("Bitte den Namen eingeben.".into()));
        }
        let c = self.clone();
        here(async move { sync::join(&c, ticket, &name).await }).await
    }

    /// Takes this device off the server and deletes everything on it, unsent receipts included.
    pub async fn leave(self: &Arc<Self>) -> Result<(), ClientError> {
        let c = self.clone();
        here(async move { sync::leave(&c).await }).await
    }

    /// Exchanges with the server once. Returns when it is done; for background time and pull to refresh.
    pub async fn sync(self: &Arc<Self>) -> Result<(), ClientError> {
        if self.demo {
            return Ok(());
        }
        let c = self.clone();
        here(async move { sync::round(&c).await }).await
    }

    /// The app went to the front or the back. In the back it does not keep a connection open.
    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Relaxed);
        self.wake.notify_one();
    }

    /// Ends the exchange for good, so that the folder can be opened again.
    pub async fn close(self: &Arc<Self>) {
        self.closed.store(true, Ordering::Relaxed);
        self.wake.notify_one();
        let c = self.clone();
        here(async move {
            let _last = c.round.lock().await;
            if let Some(l) = c.link.lock().await.take() {
                l.close().await;
            }
            lock(&c.disk).release();
            Ok(())
        })
        .await
        .ok();
    }

    /// The device has another network than before.
    pub fn network_changed(self: &Arc<Self>) {
        let c = self.clone();
        runtime().spawn(async move {
            if let Some(l) = c.link.lock().await.clone() {
                l.network_changed().await;
            }
            c.wake.notify_one();
        });
    }

    /// What the admin who lets this device in should see next to it, see [`net::check_number`].
    pub fn check_number(&self) -> String {
        if self.demo {
            return self.check_number_of(demo::WAITING);
        }
        let Some(server) = lock(&self.inner).server.as_ref().map(|s| s.id.clone()) else { return String::new() };
        self.secret().map(|k| net::check_number(&server, &net::device_id(&k))).unwrap_or_default()
    }

    /// The same for the device of somebody else.
    pub fn check_number_of(&self, device: &str) -> String {
        lock(&self.inner).server.as_ref().map(|s| net::check_number(&s.id, device)).unwrap_or_default()
    }

    /// For admins on a computer: the receipts of everybody instead of only one's own.
    pub fn show_all(&self, all: bool) {
        {
            let mut i = lock(&self.inner);
            if i.all == all {
                return;
            }
            i.all = all;
            lock(&self.disk).set_json("all", &all).ok();
        }
        self.redraw();
        self.wake.notify_one();
    }

    async fn ask<T: Send + 'static, F>(self: &Arc<Self>, f: impl FnOnce(Arc<Link>) -> F + Send + 'static) -> Result<T, ClientError>
    where
        F: Future<Output = Result<T, LinkError>> + Send,
    {
        if self.demo {
            return Err(ClientError::Offline("In der Vorschau gibt es keinen Server.".into()));
        }
        let c = self.clone();
        here(async move {
            let l = sync::link(&c).await?;
            f(l).await.map_err(Into::into)
        })
        .await
    }

    /// Turns a recording (WAV, 16 kHz, mono) into text.
    pub async fn transcribe(self: &Arc<Self>, wav: Vec<u8>) -> Result<String, ClientError> {
        if self.demo {
            return Ok("Taxi vom Bahnhof zum Kunden, 23 Euro 50, bar bezahlt".into());
        }
        self.ask(|l| async move { l.transcribe(wav, Some("de")).await }).await
    }

    /// Asks the AI something about the receipts. `all`: about those of everybody.
    pub async fn ask_ai(self: &Arc<Self>, question: String, before: Vec<Turn>, all: bool) -> Result<Told, ClientError> {
        if self.demo {
            return Ok(demo::told(&self.state(), all));
        }
        self.ask(move |l| async move { l.ask(question, before, all).await }).await
    }

    /// What was asked on this device, the latest first. It is kept nowhere else.
    pub fn chats(&self) -> Vec<Chat> {
        lock(&self.inner).chats.clone()
    }

    /// Keeps a chat as it is now. The oldest make room.
    pub fn keep_chat(&self, chat: Chat) {
        self.change_chats(|l| {
            l.retain(|c| c.id != chat.id);
            l.insert(0, chat);
            l.truncate(MAX_CHATS);
        });
    }

    pub fn forget_chat(&self, id: &str) {
        self.change_chats(|l| l.retain(|c| c.id != id));
    }

    fn change_chats(&self, f: impl FnOnce(&mut Vec<Chat>)) {
        let mut i = lock(&self.inner);
        f(&mut i.chats);
        // losing one is no harm
        lock(&self.disk).set_json("chats", &i.chats).ok();
    }

    /// The history of a receipt or trip, newest last.
    pub async fn log(self: &Arc<Self>, id: &str) -> Result<Vec<LogEntry>, ClientError> {
        if self.demo {
            return Ok(demo::log(&self.state(), id));
        }
        let id = id.to_string();
        self.ask(|l| async move { l.log(&id).await }).await
    }

    /// One's own devices.
    pub async fn devices(self: &Arc<Self>) -> Result<Vec<Device>, ClientError> {
        if self.demo {
            return Ok(demo::devices());
        }
        self.ask(|l| async move { l.devices().await }).await
    }

    pub async fn remove_device(self: &Arc<Self>, id: &str) -> Result<(), ClientError> {
        let id = id.to_string();
        self.ask(|l| async move { l.remove_device(&id).await }).await
    }

    /// A code for one more device of one's own, and the seconds it is valid.
    pub async fn new_code(self: &Arc<Self>) -> Result<(String, u64), ClientError> {
        if self.demo {
            return Ok((demo::ticket(false), 600));
        }
        self.ask(|l| async move { l.new_code().await }).await
    }

    /// All people with their devices, for admins.
    pub async fn people(self: &Arc<Self>) -> Result<Vec<PersonDevices>, ClientError> {
        if self.demo {
            return Ok(demo::people(&self.state()));
        }
        self.ask(|l| async move { l.people().await }).await
    }

    /// Everything else only admins may do.
    pub async fn admin(self: &Arc<Self>, a: Admin) -> Result<(), ClientError> {
        self.ask(|l| async move { l.admin(a).await }).await?;
        self.wake.notify_one();
        Ok(())
    }

    /// What the server keeps for this person.
    pub async fn account(self: &Arc<Self>) -> Result<Account, ClientError> {
        if self.demo {
            return Ok(demo::account(&self.state()));
        }
        self.ask(|l| async move { l.account().await }).await
    }

    /// The recovery key, if it was made on this device.
    pub fn recovery_key(&self) -> Option<String> {
        self.config.secrets.read(RECOVERY_KEY).and_then(|k| String::from_utf8(k).ok())
    }

    /// Makes a new one; the old one is then worth nothing.
    pub async fn new_recovery_key(self: &Arc<Self>) -> Result<String, ClientError> {
        let key = if self.demo { demo::ticket(false) } else { self.ask(|l| async move { l.new_recovery_key().await }).await? };
        // where it cannot be stored, it is still shown this once
        self.config.secrets.write(RECOVERY_KEY, Some(key.as_bytes()));
        Ok(key)
    }

    /// Deletes what the server may delete of this person, and everything here. All devices are removed.
    pub async fn delete_all(self: &Arc<Self>) -> Result<(), ClientError> {
        if !self.demo {
            self.ask(|l| async move { l.delete_all().await }).await?;
        }
        self.leave().await
    }

    pub async fn ai_state(self: &Arc<Self>) -> Result<AiState, ClientError> {
        if self.demo {
            return Ok(demo::ai(&self.state()));
        }
        self.ask(|l| async move { l.ai().await }).await
    }

    /// Whether the AI reads one's own receipts.
    pub async fn set_ai(self: &Arc<Self>, on: bool) -> Result<(), ClientError> {
        if self.demo {
            lock(&self.inner).me.ai = on;
            self.redraw();
            return Ok(());
        }
        self.ask(move |l| async move { l.set_ai(on).await }).await?;
        self.wake.notify_one();
        Ok(())
    }

    /// Whether data goes directly or over a relay; None without a connection.
    pub async fn is_direct(&self) -> Option<bool> {
        let l = self.link.lock().await.clone()?;
        l.is_direct().await
    }

    /// A new category. Offered at once, and for everybody as soon as the server has it.
    pub fn add_category(&self, name: &str, icon: &str) -> Result<String, ClientError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ClientError::Message("Die Kategorie braucht einen Namen.".into()));
        }
        let item = Item { id: new_id(), name: name.into(), icon: icon.into(), retired: false };
        let id = item.id.clone();
        self.change_own(|own| own.push(item))?;
        self.wake.notify_one();
        Ok(id)
    }

    /// Changes one that is there. Those the server has are changed for everybody, which only an admin may do.
    pub async fn change_category(self: &Arc<Self>, new: Item) -> Result<(), ClientError> {
        if new.name.trim().is_empty() {
            return Err(ClientError::Message("Die Kategorie braucht einen Namen.".into()));
        }
        if lock(&self.inner).own_categories.iter().any(|c| c.id == new.id) {
            return self.change_own(|own| own.iter_mut().filter(|c| c.id == new.id).for_each(|c| *c = new.clone()));
        }
        let mut lists = self.state().lists.clone();
        lists.categories.iter_mut().filter(|c| c.id == new.id).for_each(|c| *c = new.clone());
        if self.demo {
            lock(&self.inner).lists = lists;
            self.redraw();
            return Ok(());
        }
        self.admin(Admin::PutLists { lists }).await
    }

    fn change_own(&self, f: impl FnOnce(&mut Vec<Item>)) -> Result<(), ClientError> {
        {
            let mut i = lock(&self.inner);
            let mut own = i.own_categories.clone();
            f(&mut own);
            lock(&self.disk).set_json("own_categories", &own).map_err(broken)?;
            i.own_categories = own;
        }
        self.redraw();
        Ok(())
    }

    /// What the files here take, and how much of that can be fetched again.
    pub fn room(&self) -> (Stored, Stored) {
        let keep = self.only_here();
        let (mut all, free) = lock(&self.disk).room(&keep).unwrap_or_default();
        all.receipts = self.state().receipts.len() as u64;
        (all, if self.demo { Stored::default() } else { free })
    }

    /// Removes the files the server has as well. They are fetched again when they are opened.
    pub fn free_room(&self) -> Result<(), ClientError> {
        if self.demo {
            return Ok(());
        }
        let keep = self.only_here();
        lock(&self.disk).empty(&keep).map_err(broken)
    }

    fn only_here(&self) -> BTreeSet<String> {
        sync::only_here(&lock(&self.inner))
    }

    /// The code to give to new colleagues.
    pub async fn company_code(self: &Arc<Self>) -> Result<String, ClientError> {
        if self.demo {
            return Ok(demo::ticket(true));
        }
        self.ask(|l| async move { l.company_code().await }).await
    }

    /// A code with which somebody gets in without waiting, and the seconds it is valid. `person`: who it is for if they
    /// are known already, otherwise `name`.
    pub async fn invite(self: &Arc<Self>, person: Option<&str>, name: &str) -> Result<(String, u64), ClientError> {
        if self.demo {
            return Ok((demo::ticket(false), 7 * 24 * 3600));
        }
        let (person, name) = (person.map(String::from), name.trim().to_string());
        self.ask(|l| async move { l.invite(person.as_deref(), &name).await }).await
    }

    fn secret(&self) -> Result<[u8; 32], ClientError> {
        if let Some(k) = self.config.secrets.read(DEVICE_KEY).and_then(|k| k.try_into().ok()) {
            return Ok(k);
        }
        let k = net::new_secret();
        if !self.config.secrets.write(DEVICE_KEY, Some(&k)) {
            return Err(ClientError::Message("Der Schlüssel dieses Geräts lässt sich nicht speichern.".into()));
        }
        Ok(k)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // the exchange sees that nobody is left
        self.wake.notify_one();
    }
}

/// Receipts and trips with everything this device wants to change, deleted ones included.
struct Shown {
    receipts: BTreeMap<String, Receipt>,
    trips: BTreeMap<String, Trip>,
    unsent: BTreeSet<String>,
}

/// Until the server has sent its own, those it starts with; and what was added here.
fn lists(i: &Inner) -> Lists {
    let mut l = if i.lists.categories.is_empty() { Lists { categories: Lists::preset().categories, ..i.lists.clone() } } else { i.lists.clone() };
    l.add_categories(&i.own_categories);
    l
}

/// Returns what has changed.
fn apply(i: &Inner, s: &mut Shown, op: &Op) -> Result<Vec<String>, Refusal> {
    let me = i.me.person.clone().unwrap_or_default();
    let (actor, id) = (Actor { person: &me.id, admin: me.admin }, op.action.target());
    if op.action.is_payout() {
        let changed = payout::apply(&op.action, &s.receipts.values().collect::<Vec<_>>(), &s.trips.values().collect::<Vec<_>>(), &i.rates, actor, op.at)?;
        let ids = changed.receipts.iter().map(|(r, _)| r.id.clone()).chain(changed.trips.iter().map(|(t, _)| t.id.clone())).collect();
        s.receipts.extend(changed.receipts.into_iter().map(|(r, _)| (r.id.clone(), r)));
        s.trips.extend(changed.trips.into_iter().map(|(t, _)| (t.id.clone(), t)));
        return Ok(ids);
    }
    if op.action.is_trip() {
        let (t, _) = rules::apply_trip(&op.action, s.trips.get(id), actor, op.at, &me.cost_center)?;
        s.trips.insert(t.id.clone(), t);
    } else {
        let theirs = rules::entered_for(&op.action).and_then(|p| i.people.get(p)).map_or(&me.cost_center, |p| &p.cost_center);
        let (r, _) = rules::apply(&op.action, s.receipts.get(id), actor, op.at, &i.lists, theirs)?;
        s.receipts.insert(r.id.clone(), r);
    }
    Ok(vec![id.into()])
}

fn shown_all(i: &Inner) -> Shown {
    let mut s = Shown { receipts: i.receipts.clone(), trips: i.trips.clone(), unsent: BTreeSet::new() };
    for (op, sent) in &i.ops {
        // what does not work any more will be refused by the server, which says so then
        if let Ok(ids) = apply(i, &mut s, op)
            && !sent
        {
            s.unsent.extend(ids);
        }
    }
    s
}

fn try_out(i: &Inner, s: &Shown, op: &Op) -> Result<(), Refusal> {
    let id = op.action.target();
    if op.action.is_payout() {
        let mut all = Shown { receipts: s.receipts.clone(), trips: s.trips.clone(), unsent: BTreeSet::new() };
        return apply(i, &mut all, op).map(|_| ());
    }
    let mut one = Shown {
        receipts: s.receipts.get(id).map(|r| (id.to_string(), r.clone())).into_iter().collect(),
        trips: s.trips.get(id).map(|t| (id.to_string(), t.clone())).into_iter().collect(),
        unsent: BTreeSet::new(),
    };
    apply(i, &mut one, op).map(|_| ())
}

fn shown(i: &Inner) -> State {
    let mut s = shown_all(i);
    let (me, alone) = (i.me.person.clone(), i.server.is_none());
    if me.is_none() && !alone {
        // what a removed device has not sent is kept, but not for everybody to see
        (s.receipts, s.trips) = Default::default();
    }
    State {
        standing: match me.as_ref().map(|p| p.access) {
            _ if alone => Standing::New,
            None => Standing::New,
            Some(Access::Waiting) => Standing::Waiting,
            Some(Access::Blocked) => Standing::Blocked,
            Some(Access::Active) => Standing::Ready,
        },
        alone,
        synced: i.synced,
        online: i.online,
        syncing: i.syncing,
        company: i.me.company.clone(),
        ai: i.me.ai,
        dictation: i.me.dictation,
        receipts: s
            .receipts
            .into_values()
            .filter(|r| r.deleted.is_none())
            // without an AI there is nothing to wait for, even before the server has said so
            .map(|r| if !i.me.ai && r.status == groschen_model::Status::Reading { Receipt { status: groschen_model::Status::Open, ..r } } else { r })
            .collect(),
        trips: s.trips.into_values().filter(|t| t.deleted.is_none()).collect(),
        people: i.people.values().cloned().collect(),
        lists: lists(i),
        own_categories: i.own_categories.iter().map(|c| c.id.clone()).collect(),
        rates: if i.rates.is_empty() { groschen_model::rates::preset() } else { i.rates.clone() },
        unsent: s.unsent,
        failures: i.failures.clone(),
        all: i.all && me.as_ref().is_some_and(|p| p.admin),
        me: me.unwrap_or_default(),
    }
}

/// From the content, and where that does not say enough, from the name.
pub fn kind_of(name: &str, data: &[u8]) -> &'static str {
    let ends = |e: &[&str]| Path::new(name).extension().and_then(|x| x.to_str()).is_some_and(|x| e.contains(&x.to_ascii_lowercase().as_str()));
    match data {
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'%', b'P', b'D', b'F', ..] => "application/pdf",
        [_, _, _, _, b'f', b't', b'y', b'p', b'h', b'e', ..] | [_, _, _, _, b'f', b't', b'y', b'p', b'm', b'i', b'f', ..] => "image/heic",
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => "image/tiff",
        _ if ends(&["xml"]) || data.trim_ascii_start().starts_with(b"<?xml") || data.starts_with(b"\xef\xbb\xbf<?xml") => "text/xml",
        _ => "application/octet-stream",
    }
}

/// Whether a file can be a receipt at all; everything else is refused before it is added.
pub fn is_receipt_file(kind: &str) -> bool {
    kind.starts_with("image/") || matches!(kind, "application/pdf" | "text/xml")
}
