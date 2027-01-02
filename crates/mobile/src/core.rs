//! The object behind the app.

use crate::edit::{self, FieldText, TaxEntry};
use crate::view::{self, CalendarMonth, Category, Choices, Field, Home, Overview, Query, ReceiptInfo};
use groschen_client::link::proto::{Admin, DeviceKind, NewDevice};
use groschen_client::model::{Action, Item, NewReceipt, format, overview};
use groschen_client::{Client, ClientError, Config, Standing};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    /// No way to the server right now.
    #[error("{text}")]
    Offline { text: String },
    #[error("{text}")]
    Message { text: String },
}

impl From<ClientError> for CoreError {
    fn from(e: ClientError) -> Self {
        match e {
            ClientError::Offline(text) => Self::Offline { text },
            ClientError::Message(text) => Self::Message { text },
        }
    }
}

pub(crate) fn message(text: &str) -> CoreError {
    CoreError::Message { text: text.into() }
}

/// Told after every change, whoever made it, from any thread: read everything that is shown again.
#[uniffi::export(with_foreign)]
pub trait Observer: Send + Sync {
    fn changed(&self);
}

/// The keychain.
#[uniffi::export(with_foreign)]
pub trait Secrets: Send + Sync {
    fn read(&self, name: String) -> Option<Vec<u8>>;
    /// None deletes. False when it could not be stored.
    fn write(&self, name: String, value: Option<Vec<u8>>) -> bool;
}

struct Watching(Arc<dyn Observer>);

impl groschen_client::Observer for Watching {
    fn changed(&self) {
        self.0.changed();
    }
}

struct Keeping(Arc<dyn Secrets>);

impl groschen_client::Secrets for Keeping {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        self.0.read(name.into())
    }
    fn write(&self, name: &str, value: Option<&[u8]>) -> bool {
        self.0.write(name.into(), value.map(Into::into))
    }
}

/// A file to add. The content is read from disk, so that it does not have to go through the app's memory twice.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct NewFile {
    pub name: String,
    /// "image/jpeg"; empty = from the content and the name.
    pub kind: String,
    pub path: String,
    /// JPEGs of the pages.
    pub pages: Vec<String>,
    /// What the device has recognised, pages separated by a form feed.
    pub text: String,
    /// Contents of QR codes.
    pub codes: Vec<String>,
}

fn load(files: Vec<NewFile>) -> Result<Vec<groschen_client::NewFile>, CoreError> {
    let read = |path: &str| std::fs::read(path).map_err(|e| message(&format!("Die Datei lässt sich nicht lesen ({e}).")));
    files
        .into_iter()
        .map(|f| {
            let data = read(&f.path)?;
            let kind = if f.kind.is_empty() { groschen_client::kind_of(&f.name, &data).into() } else { f.kind };
            if !groschen_client::is_receipt_file(&kind) {
                return Err(message(&format!("„{}“ ist weder Bild noch PDF noch XML.", f.name)));
            }
            let pages = f.pages.iter().map(|p| read(p)).collect::<Result<_, _>>()?;
            Ok(groschen_client::NewFile { name: f.name, kind, data, pages, text: f.text, codes: f.codes })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CodeInfo {
    /// The company's code: ask for the person's name. Otherwise it is from another device of the same person.
    pub company: bool,
    /// It is from another server than before: what that one does not have yet would be deleted.
    pub other_server: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PairingCode {
    /// Opens the app where it is installed.
    pub link: String,
    pub text: String,
    pub seconds: u64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub is_phone: bool,
    /// Seconds since 1970.
    pub seen: i64,
    pub this: bool,
}

/// Receipts and their files, at the server or here.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Stored {
    pub receipts: u64,
    pub files: u64,
    /// "2,4 MB"
    pub size: String,
    pub bytes: u64,
}

impl From<groschen_client::link::proto::Stored> for Stored {
    fn from(s: groschen_client::link::proto::Stored) -> Self {
        Self { receipts: s.receipts, files: s.files, size: format::size(s.bytes), bytes: s.bytes }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccountInfo {
    /// When the recovery key was made, in seconds since 1970.
    pub recovery: Option<i64>,
    pub own: Stored,
    /// Of everybody, for admins.
    pub all: Option<Stored>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiInfo {
    pub there: bool,
    pub on: bool,
    pub model: String,
    /// What an admin can choose from; empty for everybody else.
    pub models: Vec<String>,
    /// Why it does not answer; empty = it does.
    pub problem: String,
}

/// What is on this device.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Room {
    pub all: Stored,
    /// Can be removed here, because the server has it as well.
    pub free: Stored,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HistoryLine {
    pub at: i64,
    pub who: String,
    pub what: String,
    pub old: String,
    pub new: String,
}

#[derive(uniffi::Object)]
pub struct Core {
    pub(crate) client: Arc<Client>,
}

fn config(folder: String, device: String, observer: Arc<dyn Observer>, secrets: Arc<dyn Secrets>) -> Config {
    Config { dir: folder.into(), device: NewDevice { name: device, kind: DeviceKind::Phone }, secrets: Arc::new(Keeping(secrets)), observer: Arc::new(Watching(observer)) }
}

#[uniffi::export]
impl Core {
    /// Opens the copy on this device and starts exchanging with the server, if there is one.
    #[uniffi::constructor]
    pub fn open(folder: String, device: String, observer: Arc<dyn Observer>, secrets: Arc<dyn Secrets>) -> Result<Arc<Self>, CoreError> {
        Ok(Arc::new(Self { client: Client::open(config(folder, device, observer, secrets))? }))
    }

    /// Made-up receipts without a server, which has an AI or not. The folder is emptied first.
    #[uniffi::constructor]
    pub fn demo(folder: String, ai: bool, observer: Arc<dyn Observer>, secrets: Arc<dyn Secrets>) -> Result<Arc<Self>, CoreError> {
        Ok(Arc::new(Self { client: Client::demo(config(folder, "iPhone".into(), observer, secrets), false, ai)? }))
    }

    // ---- what is shown

    pub fn home(&self) -> Home {
        // shown to a waiting device only, and worked out from its key
        let state = self.client.state();
        let number = if state.standing == Standing::Waiting { self.client.check_number() } else { String::new() };
        view::home(&state, self.client.is_demo(), number)
    }

    /// One's own receipts that fit, by month, with their sums.
    pub fn overview(&self, query: Query) -> Overview {
        view::overview(&self.client.state(), query)
    }

    /// None: there is none (any more).
    pub fn receipt(&self, id: &str) -> Option<ReceiptInfo> {
        let s = self.client.state();
        s.receipt(id).map(|r| view::receipt(&s, r))
    }

    /// What can be picked for the fields of a receipt.
    pub fn choices(&self) -> Choices {
        view::choices(&self.client.state())
    }

    /// The month this day ("2027-01-13") is in. None: that is no day.
    pub fn calendar(&self, day: &str) -> Option<CalendarMonth> {
        Some(view::calendar(&self.client.state(), day.parse().ok()?))
    }

    /// All of them, those no longer offered included.
    pub fn categories(&self) -> Vec<Category> {
        view::categories(&self.client.state())
    }

    /// Returns its id. `icon`: the name of a Phosphor icon.
    pub fn add_category(&self, name: &str, icon: &str) -> Result<String, CoreError> {
        Ok(self.client.add_category(name, icon)?)
    }

    /// For everybody; only an admin may do that, or whoever has just made it.
    pub async fn change_category(&self, category: Category) -> Result<(), CoreError> {
        let Category { id, name, icon, retired, .. } = category;
        Ok(self.client.change_category(Item { id, name: name.trim().into(), icon, retired }).await?)
    }

    // ---- changing things: visible at once, sent as soon as there is a way

    /// A new id for [`Core::add`].
    pub fn new_id(&self) -> String {
        groschen_client::model::new_id()
    }

    /// Whether this receipt was added before, so that nothing that was shared arrives twice.
    pub fn knows(&self, id: &str) -> bool {
        self.client.knows(id)
    }

    /// A new receipt from files, something said, or values entered by hand.
    pub fn add(&self, id: String, created: i64, files: Vec<NewFile>, spoken: String, values: Vec<FieldText>) -> Result<(), CoreError> {
        let changes = edit::changes(values, "")?;
        let files = self.client.take_files(load(files)?)?;
        Ok(self.client.act(Action::Add(NewReceipt { id, created, files, spoken, changes }))?)
    }

    pub fn add_files(&self, receipt: String, files: Vec<NewFile>) -> Result<(), CoreError> {
        let files = self.client.take_files(load(files)?)?;
        Ok(self.client.act(Action::AddFiles { receipt, files })?)
    }

    pub fn remove_file(&self, receipt: String, file: String) -> Result<(), CoreError> {
        Ok(self.client.act(Action::RemoveFile { receipt, file })?)
    }

    /// Sets a field to what was typed or picked; empty text empties it. Setting it to what it is confirms it.
    pub fn edit(&self, receipt: String, values: Vec<FieldText>) -> Result<(), CoreError> {
        let currency = self.client.state().receipt(&receipt).map(|r| r.currency().to_string()).unwrap_or_default();
        let changes = edit::changes(values, &currency)?;
        Ok(self.client.act(Action::Edit { receipt, changes })?)
    }

    pub fn edit_taxes(&self, receipt: String, taxes: Vec<TaxEntry>) -> Result<(), CoreError> {
        let currency = self.client.state().receipt(&receipt).map(|r| r.currency().to_string()).unwrap_or_default();
        Ok(self.client.act(Action::Edit { receipt, changes: vec![edit::taxes(taxes, &currency)?] })?)
    }

    /// The value is right as it is.
    pub fn confirm(&self, receipt: String, field: Field) -> Result<(), CoreError> {
        let change = self.client.state().receipt(&receipt).map(|r| r.get(field));
        let change = change.ok_or_else(|| message("Diesen Beleg gibt es nicht."))?;
        Ok(self.client.act(Action::Edit { receipt, changes: vec![change] })?)
    }

    pub fn say(&self, receipt: String, text: String) -> Result<(), CoreError> {
        Ok(self.client.act(Action::Say { receipt, text })?)
    }

    pub fn answer(&self, receipt: String, text: String) -> Result<(), CoreError> {
        Ok(self.client.act(Action::Answer { receipt, text })?)
    }

    pub fn read_again(&self, receipt: String) -> Result<(), CoreError> {
        Ok(self.client.act(Action::Read { receipt })?)
    }

    pub fn delete(&self, receipt: String) -> Result<(), CoreError> {
        Ok(self.client.act(Action::Delete { receipt })?)
    }

    pub fn restore(&self, receipt: String) -> Result<(), CoreError> {
        Ok(self.client.act(Action::Restore { receipt })?)
    }

    /// The person has seen why something was not accepted.
    pub fn dismiss(&self, failure: &str) {
        self.client.dismiss(failure);
    }

    // ---- files

    /// Where a file lies on this device; None when it has to be fetched first.
    pub fn file_here(&self, id: &str) -> Option<String> {
        self.client.file_here(id).map(|p| p.to_string_lossy().into_owned())
    }

    /// Fetches a file from the server if it is not here.
    pub async fn file(&self, id: String) -> Result<String, CoreError> {
        Ok(self.client.file(&id).await?.to_string_lossy().into_owned())
    }

    // ---- the server

    /// None: not one of Groschen's codes, or incomplete.
    pub fn look_at_code(&self, text: &str) -> Option<CodeInfo> {
        Client::look_at_code(text).map(|c| CodeInfo { company: c.company, other_server: self.client.is_other_server(text) })
    }

    /// `name`: the person's, only for the company's code.
    pub async fn join(&self, code: String, name: String) -> Result<(), CoreError> {
        Ok(self.client.join(&code, &name).await?)
    }

    /// Takes this device off the server and deletes everything on it, unsent receipts included.
    pub async fn leave(&self) -> Result<(), CoreError> {
        Ok(self.client.leave().await?)
    }

    /// Exchanges with the server once and returns when that is done.
    pub async fn sync(&self) -> Result<(), CoreError> {
        if self.client.state().standing == Standing::New {
            return Ok(());
        }
        Ok(self.client.sync().await?)
    }

    pub fn set_active(&self, active: bool) {
        self.client.set_active(active);
    }

    pub fn network_changed(&self) {
        self.client.network_changed();
    }

    /// Turns a recording (WAV, 16 kHz, mono) into text.
    pub async fn transcribe(&self, wav: Vec<u8>) -> Result<String, CoreError> {
        Ok(self.client.transcribe(wav).await?)
    }

    /// Newest first.
    pub async fn history(&self, id: String) -> Result<Vec<HistoryLine>, CoreError> {
        let mut l: Vec<_> = self.client.log(&id).await?.into_iter().map(|e| HistoryLine { at: e.at, who: e.who, what: e.line.what, old: e.line.old, new: e.line.new }).collect();
        l.reverse();
        Ok(l)
    }

    pub async fn devices(&self) -> Result<Vec<DeviceInfo>, CoreError> {
        // the made-up ones are those of a computer
        let demo = self.client.is_demo();
        let info = |d: groschen_client::link::proto::Device| {
            let is_phone = d.kind == DeviceKind::Phone;
            DeviceInfo { id: d.id, name: d.name, is_phone, seen: d.seen, this: if demo { is_phone } else { d.this } }
        };
        Ok(self.client.devices().await?.into_iter().map(info).collect())
    }

    pub async fn account(&self) -> Result<AccountInfo, CoreError> {
        let a = self.client.account().await?;
        Ok(AccountInfo { recovery: a.recovery, own: a.own.into(), all: a.all.map(Into::into) })
    }

    /// The recovery key, if it was made on this device.
    pub fn recovery_key(&self) -> Option<String> {
        self.client.recovery_key()
    }

    /// The one before is then worth nothing.
    pub async fn new_recovery_key(&self) -> Result<String, CoreError> {
        Ok(self.client.new_recovery_key().await?)
    }

    /// Deletes everything that does not have to be kept, at the server and here, and removes all devices.
    pub async fn delete_all(&self) -> Result<(), CoreError> {
        Ok(self.client.delete_all().await?)
    }

    pub async fn ai(&self) -> Result<AiInfo, CoreError> {
        let a = self.client.ai_state().await?;
        Ok(AiInfo { there: a.there, on: a.on, model: a.model, models: a.models, problem: a.problem })
    }

    pub async fn set_ai(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.client.set_ai(on).await?)
    }

    /// For everybody; only for admins.
    pub async fn set_model(&self, model: String) -> Result<(), CoreError> {
        Ok(self.client.admin(Admin::SetModel { model }).await?)
    }

    pub fn room(&self) -> Room {
        let (all, free) = self.client.room();
        Room { all: all.into(), free: free.into() }
    }

    pub fn free_room(&self) -> Result<(), CoreError> {
        Ok(self.client.free_room()?)
    }

    /// Whether data goes directly to the server or over a relay; None without a connection.
    pub async fn is_direct(&self) -> Option<bool> {
        self.client.is_direct().await
    }

    pub async fn remove_device(&self, id: String) -> Result<(), CoreError> {
        Ok(self.client.remove_device(&id).await?)
    }

    /// For one more device of one's own.
    pub async fn new_code(&self) -> Result<PairingCode, CoreError> {
        let (text, seconds) = self.client.new_code().await?;
        Ok(PairingCode { link: format!("groschen:{text}"), text, seconds })
    }
}

/// "Mi, 13. Januar"
#[uniffi::export]
pub fn format_day(seconds: i64) -> String {
    format::day(overview::local_day(seconds), chrono::Local::now().date_naive())
}
