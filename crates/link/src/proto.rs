//! The messages between device and server: CBOR, each with its length in front. Every request has its own stream.

use chrono::NaiveDate;
use groschen_model::{Access, FileRef, Item, Lists, LogLine, Op, Outcome, Person, Policy, Rate, Receipt, Trip};
use iroh::endpoint::{RecvStream, SendStream};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub const ALPN: &[u8] = b"groschen/1";
/// Raised when the meaning of a message changes. New optional fields and requests do not need it.
pub const VERSION: u16 = 1;

/// A dictated recording: ten minutes of 16 kHz, 16 bit, mono.
pub const MAX_AUDIO: usize = 20 * 1024 * 1024;
/// Files travel in pieces of this size: nobody has to hold a whole file in memory, and a broken upload goes on where it was.
pub const PIECE: usize = 1024 * 1024;
/// Actions in one request.
pub const MAX_OPS: usize = 50;
/// Bytes of one question, and how many earlier ones go along.
pub const MAX_QUESTION: usize = 4_000;
pub const MAX_BEFORE: usize = 4;
/// Receipts in one answer; the device asks again while there are more.
pub const MAX_CHANGES: usize = 200;
const MAX_REQUEST: usize = MAX_AUDIO + 64 * 1024;
const MAX_REPLY: usize = 64 * 1024 * 1024;

/// How many pieces a file of this size has.
pub fn pieces(size: u64) -> u32 {
    size.div_ceil(PIECE as u64).max(1) as u32
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Envelope {
    pub v: u16,
    pub req: Request,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    /// Who this device is to the server. Answered for strangers, too.
    Hello,
    /// The company's code: a new person with their first device. Waits for an admin.
    Join { code: String, name: String, device: NewDevice },
    /// A code another device of the same person showed.
    JoinOwn { code: String, device: NewDevice },
    /// From here on the device has to be let in. A short-lived code for one more device of one's own.
    NewCode,
    /// One's own devices.
    Devices,
    /// Removes one of one's own devices, this one included.
    RemoveDevice { device: String },
    /// Everything that changed after a number. `epoch` is from the last answer, empty the first time.
    /// `all`: the receipts of everybody; for admins on a computer only.
    Pull { after: u64, epoch: String, all: bool },
    /// In this order. Stops at the first one that misses files.
    Do { ops: Vec<Op> },
    /// Keeps the stream open and reports news.
    Watch,
    /// Which pieces of these files have to be sent.
    Missing { files: Vec<(String, u64)> },
    /// One piece of a file, `size` being that of the whole file. In any order, and twice does no harm.
    PutPiece { file: String, size: u64, piece: u32, #[serde(with = "serde_bytes")] data: Vec<u8> },
    /// Only of files that belong to a receipt this person may see.
    GetPiece { file: String, piece: u32 },
    /// The history of a receipt or trip.
    Log { id: String },
    /// Turns a recording (WAV) into text.
    Transcribe { #[serde(with = "serde_bytes")] audio: Vec<u8>, language: Option<String> },
    /// A question to the AI about the receipts this person may see. `before`: what was asked earlier in the same talk.
    /// `all`: about those of everybody; for admins on a computer only.
    Ask { question: String, before: Vec<Turn>, all: bool },
    /// What the server keeps for this person.
    Account,
    /// A new key with which the person gets back in when all devices are lost. The one before no longer works.
    NewRecoveryKey,
    /// Deletes everything of this person that may be deleted, and removes all of their devices. For admins, and for
    /// everybody where the [`Policy`] allows it.
    DeleteAll,
    /// How the AI is doing, and whether this person uses it.
    Ai,
    /// Whether the AI reads this person's receipts.
    SetAi { on: bool },
    /// New categories for everybody, from admins only. Those whose id is there already stay as they are.
    AddCategories { categories: Vec<Item> },
    Admin(Admin),
}

/// A question with its answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Turn {
    pub question: String,
    pub answer: String,
}

/// What the AI says about the receipts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    /// Markdown; a receipt is named as `[[id]]`.
    pub text: String,
    /// Further receipts it is based on.
    pub cites: Vec<String>,
    /// Amounts in it that are in no receipt and no sum.
    pub doubtful: Vec<String>,
    /// Receipts it knows nothing of, because their people do not use the AI.
    pub left_out: u64,
    pub model: String,
}

/// Refused with [`ErrorCode::NotAllowed`] for everybody else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Admin {
    /// All people with their devices.
    People,
    /// Lets a person in with the devices that are waiting.
    Accept { person: String },
    /// Turns away a person who is waiting.
    Reject { person: String },
    /// The person who is waiting is somebody known with a new device: gives the devices to them.
    Assign { waiting: String, person: String },
    SetPerson { person: String, name: Option<String>, cost_center: Option<String>, access: Option<Access> },
    RemoveDevice { device: String },
    PutLists { lists: Lists },
    /// A per diem rate, new or in place of the one for the same place from the same day on.
    SetRate { rate: Rate },
    RemoveRate { place: String, from: NaiveDate },
    /// What everybody else may delete, and when the devices free storage.
    SetPolicy { policy: Policy },
    /// The company's code as [`crate::Ticket`] text.
    CompanyCode,
    /// A code with which one device gets in without waiting. `person`: who it is for, such as somebody with a new phone;
    /// None = somebody new with this name. It replaces the person's code before.
    Invite { person: Option<String>, name: String },
    /// Forgets somebody who was invited and never came.
    Withdraw { person: String },
    /// The model that reads the receipts of everybody. Empty = the one from the settings of the server.
    SetModel { model: String },
    /// The same for one of the things the AI does. Empty = chosen by the server.
    SetModelFor { job: Job, model: String },
}

/// What the AI is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Job {
    /// Reading receipts.
    Read,
    /// Answering questions about them.
    Ask,
    /// Writing down what was said.
    Listen,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewDevice {
    /// "iPhone von Anna", "BUERO-PC"
    pub name: String,
    pub kind: DeviceKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceKind {
    Phone,
    Computer,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    Done,
    Me(Me),
    /// A [`crate::Ticket`] as text.
    Code { ticket: String, expires_in: u64 },
    Devices(Vec<Device>),
    Changes(Box<Changes>),
    /// One for every action that was looked at; fewer than sent when one misses files.
    Outcomes(Vec<Outcome>),
    /// File and the pieces the server does not have.
    Missing(Vec<(String, Vec<u32>)>),
    /// `size` is that of the whole file.
    Piece { size: u64, #[serde(with = "serde_bytes")] data: Vec<u8> },
    Log(Vec<LogEntry>),
    Text { text: String },
    Told(Told),
    People(Vec<PersonDevices>),
    Account(Account),
    Ai(AiState),
    Error { code: ErrorCode, text: String },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    /// When the recovery key was made; None = there is none.
    pub recovery: Option<i64>,
    pub own: Stored,
    /// Of everybody, for admins.
    pub all: Option<Stored>,
}

/// Receipts at the server, without deleted ones, and their files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stored {
    pub receipts: u64,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiState {
    /// The server has one.
    pub there: bool,
    /// This person uses it.
    pub on: bool,
    /// The model that is used.
    pub model: String,
    /// What can be chosen, for admins.
    pub models: Vec<String>,
    /// Why it does not answer; empty = it does.
    pub problem: String,
    /// What admins have chosen; None for everybody else, and from a server that only knows one model for everything.
    pub chosen: Option<Chosen>,
    /// What can be chosen for dictation, for admins.
    pub speech_models: Vec<String>,
}

/// A model for each [`Job`]; empty = none was chosen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chosen {
    pub read: String,
    /// Without one the questions go to the model that reads.
    pub ask: String,
    pub listen: String,
}

/// What the server makes of this device.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Me {
    /// None: a stranger, or a device that was removed.
    pub person: Option<Person>,
    /// The company's name, if the admin has entered it.
    pub company: String,
    pub ai: bool,
    pub dictation: bool,
    /// What the admins allow everybody else.
    pub policy: Policy,
    /// Version of the server.
    pub version: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Changes {
    /// Ask for everything after this number next time.
    pub upto: u64,
    /// There is more; ask again at once.
    pub more: bool,
    /// What this device may see is not the same as before: forget everything, this is the beginning.
    pub reset: bool,
    pub epoch: String,
    pub me: Me,
    /// Whole receipts, deleted ones included.
    pub receipts: Vec<Receipt>,
    pub trips: Vec<Trip>,
    /// For admins everybody, otherwise only oneself.
    pub people: Vec<Person>,
    /// When they have changed.
    pub lists: Option<Lists>,
    pub rates: Option<Vec<Rate>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub added: i64,
    pub seen: i64,
    /// The device that asks.
    pub this: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersonDevices {
    pub person: Person,
    pub devices: Vec<Device>,
    /// Until when a code for this person is valid, if there is one.
    #[serde(default)]
    pub invited: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogEntry {
    pub at: i64,
    /// Name of the person, or "KI".
    pub who: String,
    pub line: LogLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// There are changes up to this number.
    Changes(u64),
    /// Somebody waits to be let in, or this device was let in or removed: say [`Request::Hello`] again.
    People,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    /// The server does not know this device (any more).
    NotPaired,
    /// An admin has not let the person in yet, or has blocked them.
    NotLetIn,
    /// Only for admins, or somebody else's. Says no more than that.
    NotAllowed,
    /// The code is wrong, used or out of date.
    BadCode,
    /// The other side speaks another version.
    Version,
    /// Too much, too large or too often.
    Limit,
    /// No AI is set up, or it failed; the text says why.
    Ai,
    /// The text says what was wrong with the request.
    Invalid,
    Internal,
}

impl Request {
    /// For the server's log: never contents.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Hello => "hello",
            Self::Join { .. } => "join",
            Self::JoinOwn { .. } => "join-own",
            Self::NewCode => "new-code",
            Self::Devices => "devices",
            Self::RemoveDevice { .. } => "remove-device",
            Self::Pull { .. } => "pull",
            Self::Do { .. } => "do",
            Self::Watch => "watch",
            Self::Missing { .. } => "missing",
            Self::PutPiece { .. } => "put-piece",
            Self::GetPiece { .. } => "get-piece",
            Self::Log { .. } => "log",
            Self::Transcribe { .. } => "transcribe",
            Self::Ask { .. } => "ask",
            Self::Account => "account",
            Self::NewRecoveryKey => "new-recovery-key",
            Self::DeleteAll => "delete-all",
            Self::Ai => "ai",
            Self::SetAi { .. } => "set-ai",
            Self::AddCategories { .. } => "add-categories",
            Self::Admin(a) => match a {
                Admin::People => "people",
                Admin::Accept { .. } => "accept",
                Admin::Reject { .. } => "reject",
                Admin::Assign { .. } => "assign",
                Admin::SetPerson { .. } => "set-person",
                Admin::RemoveDevice { .. } => "remove-any-device",
                Admin::PutLists { .. } => "put-lists",
                Admin::SetRate { .. } => "set-rate",
                Admin::RemoveRate { .. } => "remove-rate",
                Admin::SetPolicy { .. } => "set-policy",
                Admin::CompanyCode => "company-code",
                Admin::Invite { .. } => "invite",
                Admin::Withdraw { .. } => "withdraw",
                Admin::SetModel { .. } => "set-model",
                Admin::SetModelFor { .. } => "set-model-for",
            },
        }
    }
}

/// All files an action needs, with their sizes, for [`Request::Missing`].
pub fn files_of(files: &[FileRef]) -> Vec<(String, u64)> {
    files.iter().flat_map(|f| f.parts().map(|(id, size)| (id.to_string(), size)).collect::<Vec<_>>()).collect()
}

pub async fn send<T: Serialize>(s: &mut SendStream, msg: &T) -> std::io::Result<()> {
    let mut buf = vec![0; 4];
    ciborium::into_writer(msg, &mut buf).map_err(std::io::Error::other)?;
    let len = (buf.len() - 4) as u32;
    buf[..4].copy_from_slice(&len.to_be_bytes());
    s.write_all(&buf).await.map_err(std::io::Error::other)
}

async fn receive<T: DeserializeOwned>(r: &mut RecvStream, max: usize) -> std::io::Result<T> {
    let mut len = [0; 4];
    r.read_exact(&mut len).await.map_err(std::io::Error::other)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > max {
        return Err(std::io::Error::other("message too large"));
    }
    // grows with what really arrives, not with what was announced
    let mut buf = Vec::with_capacity(len.min(64 * 1024));
    while buf.len() < len {
        let Some(c) = r.read_chunk(len - buf.len()).await.map_err(std::io::Error::other)? else {
            return Err(std::io::Error::other("message cut off"));
        };
        buf.extend_from_slice(&c);
    }
    ciborium::from_reader(&buf[..]).map_err(std::io::Error::other)
}

/// `known`: whether the sender has been let in. Strangers only get to send small messages.
pub async fn receive_request(r: &mut RecvStream, known: bool) -> std::io::Result<Envelope> {
    receive(r, if known { MAX_REQUEST } else { 4096 }).await
}

pub async fn receive_reply<T: DeserializeOwned>(r: &mut RecvStream) -> std::io::Result<T> {
    receive(r, MAX_REPLY).await
}
