//! The device's side of the connection.

use crate::net::{self, Address};
use crate::proto::{self, ALPN, Account, Admin, AiState, Changes, Device, Envelope, ErrorCode, Event, LogEntry, Me, NewDevice, PersonDevices, Reply, Request, Told, Turn, VERSION};
use groschen_model::{Item, Op, Outcome};
use iroh::Endpoint;
use iroh::endpoint::Connection;
use std::time::Duration;
use tokio::sync::Mutex;

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum LinkError {
    /// No way to the server right now; trying again later helps.
    #[error("{0}")]
    Offline(String),
    #[error("{text}")]
    Refused { code: ErrorCode, text: String },
}

impl LinkError {
    pub fn code(&self) -> Option<ErrorCode> {
        match self {
            LinkError::Refused { code, .. } => Some(*code),
            LinkError::Offline(_) => None,
        }
    }
}

fn offline(e: impl std::fmt::Display) -> LinkError {
    LinkError::Offline(format!("Der Server ist nicht erreichbar ({e})."))
}

fn refused(code: ErrorCode, text: String) -> LinkError {
    let text = match code {
        ErrorCode::NotPaired => "Dieses Gerät ist nicht mehr verbunden.".into(),
        ErrorCode::NotLetIn => "Ein Admin muss dich erst bestätigen.".into(),
        ErrorCode::NotAllowed => "Dafür fehlt die Berechtigung.".into(),
        ErrorCode::BadCode => "Der Code gilt nicht. Er ist falsch, abgelaufen oder schon benutzt.".into(),
        ErrorCode::Version => "App und Server passen nicht zusammen. Bitte beide aktualisieren.".into(),
        ErrorCode::Limit => format!("Der Server hat eine Grenze erreicht ({text})."),
        ErrorCode::Ai | ErrorCode::Invalid => text,
        ErrorCode::Internal => format!("Fehler im Server ({text})."),
    };
    LinkError::Refused { code, text }
}

const CONNECT: Duration = Duration::from_secs(20);
const ANSWER: Duration = Duration::from_secs(60);
const DICTATION_ANSWER: Duration = Duration::from_secs(150);
/// Longer than the server waits for the AI.
const TOLD: Duration = Duration::from_secs(260);
/// A megabyte over a bad mobile network.
const PIECE_ANSWER: Duration = Duration::from_secs(240);

pub struct Link {
    endpoint: Endpoint,
    server: Address,
    conn: Mutex<Option<Connection>>,
}

impl Link {
    /// Prepares the connection; it is made with the first request.
    pub async fn new(secret: &[u8; 32], server: Address) -> Result<Self, LinkError> {
        let endpoint = net::bind(secret, server.reach, server.relay.as_deref(), vec![]).await.map_err(offline)?;
        Ok(Self { endpoint, server, conn: Mutex::new(None) })
    }

    pub async fn close(&self) {
        self.endpoint.close().await;
    }

    /// The device changed networks or woke up.
    pub async fn network_changed(&self) {
        self.endpoint.network_change().await;
    }

    /// Whether data currently goes directly or over the relay; None without a connection.
    pub async fn is_direct(&self) -> Option<bool> {
        let conn = self.conn.lock().await;
        let paths = conn.as_ref()?.paths();
        paths.iter().find(|p| p.is_selected()).map(|p| p.is_ip())
    }

    async fn connection(&self) -> Result<Connection, LinkError> {
        let mut slot = self.conn.lock().await;
        if let Some(c) = slot.as_ref().filter(|c| c.close_reason().is_none()) {
            return Ok(c.clone());
        }
        let addr = self.server.addr().ok_or_else(|| offline("Adresse"))?;
        let c = tokio::time::timeout(CONNECT, self.endpoint.connect(addr, ALPN)).await.map_err(|_| offline("keine Antwort"))?.map_err(offline)?;
        *slot = Some(c.clone());
        Ok(c)
    }

    /// Only this one: another request may have made a new one since.
    async fn drop_connection(&self, failed: Option<usize>) {
        let mut slot = self.conn.lock().await;
        if let Some(c) = slot.take_if(|c| Some(c.stable_id()) == failed) {
            c.close(0u32.into(), b"");
        }
    }

    pub async fn call(&self, req: Request) -> Result<Reply, LinkError> {
        let wait = match req {
            Request::Transcribe { .. } => DICTATION_ANSWER,
            Request::Ask { .. } => TOLD,
            Request::PutPiece { .. } | Request::GetPiece { .. } => PIECE_ANSWER,
            _ => ANSWER,
        };
        let msg = Envelope { v: VERSION, req };
        let used = std::sync::OnceLock::new();
        let work = async {
            let c = self.connection().await?;
            used.set(c.stable_id()).ok();
            let (mut s, mut r) = c.open_bi().await.map_err(offline)?;
            proto::send(&mut s, &msg).await.map_err(offline)?;
            s.finish().map_err(offline)?;
            match proto::receive_reply::<Reply>(&mut r).await {
                // an older server cannot read a newer request: it drops the stream but keeps the connection
                Err(_) if c.close_reason().is_none() => Ok(Reply::Error { code: ErrorCode::Version, text: String::new() }),
                r => r.map_err(offline),
            }
        };
        match tokio::time::timeout(wait, work).await {
            Ok(Ok(Reply::Error { code, text })) => Err(refused(code, text)),
            Ok(Ok(r)) => Ok(r),
            Ok(Err(e)) => {
                self.drop_connection(used.get().copied()).await;
                Err(e)
            }
            Err(_) => {
                self.drop_connection(used.get().copied()).await;
                Err(offline("keine Antwort"))
            }
        }
    }

    fn odd<T>() -> Result<T, LinkError> {
        Err(refused(ErrorCode::Version, String::new()))
    }

    async fn done(&self, req: Request) -> Result<(), LinkError> {
        match self.call(req).await? {
            Reply::Done => Ok(()),
            _ => Self::odd(),
        }
    }

    async fn me(&self, req: Request) -> Result<Me, LinkError> {
        match self.call(req).await? {
            Reply::Me(m) => Ok(m),
            _ => Self::odd(),
        }
    }

    pub async fn hello(&self) -> Result<Me, LinkError> {
        self.me(Request::Hello).await
    }

    /// With the company's code. The answer says whether the person has to wait.
    pub async fn join(&self, code: &str, name: &str, device: NewDevice) -> Result<Me, LinkError> {
        self.me(Request::Join { code: code.into(), name: name.into(), device }).await
    }

    /// With the code from another device of the same person.
    pub async fn join_own(&self, code: &str, device: NewDevice) -> Result<Me, LinkError> {
        self.me(Request::JoinOwn { code: code.into(), device }).await
    }

    /// A ticket for one more device of one's own, and the seconds it is valid.
    pub async fn new_code(&self) -> Result<(String, u64), LinkError> {
        match self.call(Request::NewCode).await? {
            Reply::Code { ticket, expires_in } => Ok((ticket, expires_in)),
            _ => Self::odd(),
        }
    }

    pub async fn devices(&self) -> Result<Vec<Device>, LinkError> {
        match self.call(Request::Devices).await? {
            Reply::Devices(d) => Ok(d),
            _ => Self::odd(),
        }
    }

    pub async fn account(&self) -> Result<Account, LinkError> {
        match self.call(Request::Account).await? {
            Reply::Account(a) => Ok(a),
            _ => Self::odd(),
        }
    }

    /// A ticket that stays valid until there is a new one.
    pub async fn new_recovery_key(&self) -> Result<String, LinkError> {
        match self.call(Request::NewRecoveryKey).await? {
            Reply::Code { ticket, .. } => Ok(ticket),
            _ => Self::odd(),
        }
    }

    pub async fn delete_all(&self) -> Result<(), LinkError> {
        self.done(Request::DeleteAll).await
    }

    pub async fn ai(&self) -> Result<AiState, LinkError> {
        match self.call(Request::Ai).await? {
            Reply::Ai(a) => Ok(a),
            _ => Self::odd(),
        }
    }

    pub async fn set_ai(&self, on: bool) -> Result<(), LinkError> {
        self.done(Request::SetAi { on }).await
    }

    pub async fn add_categories(&self, categories: Vec<Item>) -> Result<(), LinkError> {
        self.done(Request::AddCategories { categories }).await
    }

    pub async fn remove_device(&self, device: &str) -> Result<(), LinkError> {
        self.done(Request::RemoveDevice { device: device.into() }).await
    }

    pub async fn pull(&self, after: u64, epoch: &str, all: bool) -> Result<Changes, LinkError> {
        match self.call(Request::Pull { after, epoch: epoch.into(), all }).await? {
            Reply::Changes(c) => Ok(*c),
            _ => Self::odd(),
        }
    }

    pub async fn act(&self, ops: Vec<Op>) -> Result<Vec<Outcome>, LinkError> {
        match self.call(Request::Do { ops }).await? {
            Reply::Outcomes(o) => Ok(o),
            _ => Self::odd(),
        }
    }

    pub async fn missing(&self, files: Vec<(String, u64)>) -> Result<Vec<(String, Vec<u32>)>, LinkError> {
        match self.call(Request::Missing { files }).await? {
            Reply::Missing(m) => Ok(m),
            _ => Self::odd(),
        }
    }

    pub async fn put_piece(&self, file: &str, size: u64, piece: u32, data: Vec<u8>) -> Result<(), LinkError> {
        self.done(Request::PutPiece { file: file.into(), size, piece, data }).await
    }

    /// The piece and the size of the whole file.
    pub async fn get_piece(&self, file: &str, piece: u32) -> Result<(Vec<u8>, u64), LinkError> {
        match self.call(Request::GetPiece { file: file.into(), piece }).await? {
            Reply::Piece { size, data } => Ok((data, size)),
            _ => Self::odd(),
        }
    }

    pub async fn log(&self, id: &str) -> Result<Vec<LogEntry>, LinkError> {
        match self.call(Request::Log { id: id.into() }).await? {
            Reply::Log(l) => Ok(l),
            _ => Self::odd(),
        }
    }

    /// Dropping the future cancels the request at the server as well.
    pub async fn transcribe(&self, audio: Vec<u8>, language: Option<&str>) -> Result<String, LinkError> {
        match self.call(Request::Transcribe { audio, language: language.map(String::from) }).await? {
            Reply::Text { text } => Ok(text),
            _ => Self::odd(),
        }
    }

    /// Dropping the future cancels the question at the server as well.
    pub async fn ask(&self, question: String, before: Vec<Turn>, all: bool) -> Result<Told, LinkError> {
        match self.call(Request::Ask { question, before, all }).await? {
            Reply::Told(t) => Ok(t),
            _ => Self::odd(),
        }
    }

    pub async fn people(&self) -> Result<Vec<PersonDevices>, LinkError> {
        match self.call(Request::Admin(Admin::People)).await? {
            Reply::People(p) => Ok(p),
            _ => Self::odd(),
        }
    }

    /// For those of [`Admin`] that are only answered with done.
    pub async fn admin(&self, a: Admin) -> Result<(), LinkError> {
        self.done(Request::Admin(a)).await
    }

    pub async fn company_code(&self) -> Result<String, LinkError> {
        match self.call(Request::Admin(Admin::CompanyCode)).await? {
            Reply::Code { ticket, .. } => Ok(ticket),
            _ => Self::odd(),
        }
    }

    /// A ticket for one device of one person, and the seconds it is valid.
    pub async fn invite(&self, person: Option<&str>, name: &str) -> Result<(String, u64), LinkError> {
        match self.call(Request::Admin(Admin::Invite { person: person.map(Into::into), name: name.into() })).await? {
            Reply::Code { ticket, expires_in } => Ok((ticket, expires_in)),
            _ => Self::odd(),
        }
    }

    /// Reports news until the connection ends; returns why it did.
    pub async fn watch(&self, mut on: impl FnMut(Event)) -> LinkError {
        let used = std::sync::OnceLock::new();
        let work = async {
            let c = self.connection().await?;
            used.set(c.stable_id()).ok();
            let (mut s, mut r) = c.open_bi().await.map_err(offline)?;
            proto::send(&mut s, &Envelope { v: VERSION, req: Request::Watch }).await.map_err(offline)?;
            s.finish().map_err(offline)?;
            loop {
                match proto::receive_reply::<Result<Event, ErrorCode>>(&mut r).await.map_err(offline)? {
                    Ok(e) => on(e),
                    Err(code) => return Err::<(), _>(refused(code, String::new())),
                }
            }
        };
        let e = work.await.expect_err("the loop only ends with an error");
        self.drop_connection(used.get().copied()).await;
        e
    }
}
