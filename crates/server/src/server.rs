//! Answers the devices. Log lines carry time, device, request and duration, never contents.

use crate::backup;
use crate::config::Config;
use crate::reading::{self, Reader};
use crate::store::{Marks, Refused, Store};
use anyhow::{Context, Result};
use groschen_link::ai::AiServer;
use groschen_link::proto::{self, ALPN, Admin, AiState, ErrorCode, Event, Job, MAX_AUDIO, Reply, Request, VERSION};
use groschen_link::{Address, Ticket, net};
use groschen_model::Access;
use iroh::Endpoint;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, watch};

const DICTATIONS_AT_ONCE: usize = 4;
const DICTATIONS_PER_HOUR: usize = 120;
const DICTATION_TIMEOUT: Duration = Duration::from_secs(120);
/// How often to look for what another process (the command line, a second server) has changed.
const LOOK: Duration = Duration::from_secs(2);
/// Whoever knows the address can connect. Strangers get a few places of their own, so that they cannot take the
/// server away from the devices, and little time: they only have a code to say. Who waits to be let in has others.
const STRANGERS: usize = 64;
const WAITING: usize = 512;
const IDLE: Duration = Duration::from_secs(60);
const STRANGER_REQUEST: Duration = Duration::from_secs(10);
const REQUESTS_AT_ONCE: usize = 16;

/// When each device did something that costs the AI time.
#[derive(Default)]
pub(crate) struct Often(Mutex<HashMap<String, Vec<Instant>>>);

impl Often {
    /// Notes it, or says that it was too often within the last hour.
    pub fn once_more(&self, device: &str, most: usize, what: &str) -> Result<(), Refused> {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let l = all.entry(device.into()).or_default();
        l.retain(|t| t.elapsed() < Duration::from_secs(3600));
        if l.len() >= most {
            return Err(Refused(ErrorCode::Limit, format!("{most} {what} pro Stunde")));
        }
        l.push(Instant::now());
        Ok(())
    }
}

pub struct Server {
    pub config: Config,
    pub store: Arc<Store>,
    news: watch::Sender<Marks>,
    strangers: Arc<Semaphore>,
    waiting: Arc<Semaphore>,
    dictations: Semaphore,
    /// When each device dictated.
    dictated: Often,
    pub(crate) questions: Semaphore,
    /// When each device asked something.
    pub(crate) asked: Often,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Server")
    }
}

/// The server's own key: created at the first start, readable by its user only.
fn secret(dir: &Path) -> Result<[u8; 32]> {
    let path = dir.join("server.key");
    match std::fs::read(&path) {
        Ok(b) => return b.try_into().map_err(|_| anyhow::anyhow!("{} ist beschädigt", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("{} lesen", path.display())),
    }
    let key = net::new_secret();
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&path).with_context(|| format!("{} schreiben", path.display()))?;
    f.write_all(&key)?;
    f.sync_all()?;
    Ok(key)
}

pub fn log(text: std::fmt::Arguments) {
    eprintln!("{} {text}", chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ"));
}

const ADDRESS: &str = "address";
/// The UDP port, kept only without a relay.
const PORT: &str = "port";

/// Without a relay the devices only know the address from their code, so the port has to stay the same.
async fn bind(key: &[u8; 32], config: &Config, store: &Store) -> Result<Endpoint> {
    let on = async |port| net::bind_to(key, config.reach, config.relay.as_deref(), vec![ALPN.to_vec()], port).await.map_err(anyhow::Error::msg);
    if config.reach != net::Reach::Direct {
        return on(0).await;
    }
    let port = match store.meta::<u16>(PORT)? {
        Some(p) => p,
        // chosen here and not by iroh, which would take a different one for IPv6
        None => std::net::UdpSocket::bind(("0.0.0.0", 0))?.local_addr()?.port(),
    };
    // kept even if it is taken this time: the devices know it
    store.set_meta(PORT, &port)?;
    let mut bound = on(port).await;
    for _ in 0..20 {
        if bound.is_ok() {
            break;
        }
        // the one before may still be closing
        tokio::time::sleep(Duration::from_millis(250)).await;
        bound = on(port).await;
    }
    match bound {
        Ok(e) => Ok(e),
        Err(e) => {
            log(format_args!("UDP port {port} is not free ({e}). Using another one: devices do not find the server until it is started again with port {port} free"));
            on(0).await
        }
    }
}

/// Starts answering. Dropping the router ends it.
pub async fn start(config: Config, store: Arc<Store>, reader: Arc<dyn Reader>) -> Result<(Router, Arc<Server>)> {
    let key = secret(&config.data)?;
    let endpoint = bind(&key, &config, &store).await?;
    let server = Arc::new(Server {
        news: watch::channel(store.marks()?).0,
        store,
        strangers: Arc::new(Semaphore::new(STRANGERS)),
        waiting: Arc::new(Semaphore::new(WAITING)),
        dictations: Semaphore::new(DICTATIONS_AT_ONCE),
        dictated: Often::default(),
        questions: Semaphore::new(crate::ask::AT_ONCE),
        asked: Often::default(),
        config,
    });
    let router = Router::builder(endpoint.clone()).accept(ALPN, Handler(server.clone())).spawn();
    if server.config.reach != net::Reach::Direct && tokio::time::timeout(Duration::from_secs(20), endpoint.online()).await.is_err() {
        log(format_args!("no relay reached yet, still trying; is outgoing HTTPS allowed?"));
    }
    server.publish(&endpoint)?;
    // all of these end with the endpoint, or they would keep the port and the data from the next start
    let (s, e) = (Arc::downgrade(&server), endpoint.clone());
    tokio::spawn(endpoint.closed().run_until(async move {
        // the address changes with the network; codes need the current one
        for round in 1u64.. {
            tokio::time::sleep(LOOK).await;
            let Some(s) = s.upgrade() else { return };
            s.look();
            if round.is_multiple_of(15) {
                s.publish(&e).ok();
            }
        }
    }));
    tokio::spawn(endpoint.closed().run_until(reading::run(Arc::downgrade(&server), reader)));
    if server.config.exchange_rates {
        tokio::spawn(endpoint.closed().run_until(reading::exchange(Arc::downgrade(&server))));
    }
    tokio::spawn(endpoint.closed().run_until(backup::nightly(Arc::downgrade(&server))));
    let s = Arc::downgrade(&server);
    tokio::spawn(endpoint.closed().run_until(async move {
        loop {
            let Some(store) = s.upgrade().map(|s| s.store.clone()) else { return };
            match tokio::task::spawn_blocking(move || store.purge()).await {
                Ok(Ok(p)) if p != Default::default() => log(format_args!("cleared away {} receipts, {} trips, {} files", p.receipts, p.trips, p.files)),
                Ok(Err(e)) => log(format_args!("clearing away: {e}")),
                _ => {}
            }
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    }));
    Ok((router, server))
}

impl Server {
    fn publish(&self, e: &Endpoint) -> Result<()> {
        let a = Address::from_addr(&e.addr(), self.config.reach);
        if self.store.meta::<Address>(ADDRESS)?.as_ref() != Some(&a) {
            self.store.set_meta(ADDRESS, &a)?;
        }
        Ok(())
    }

    /// Follows the numbers of the database, whoever has changed it.
    pub(crate) fn news(&self) -> watch::Receiver<Marks> {
        self.news.subscribe()
    }

    /// Tells everybody who listens if something has changed.
    pub(crate) fn look(&self) {
        if let Ok(m) = self.store.marks() {
            self.news.send_if_modified(|old| *old != m && { *old = m; true });
        }
    }

    /// Everything that is answered from the disk. Runs where it may block.
    fn answer(&self, device: &str, req: Request) -> Result<Reply, Refused> {
        let s = &self.store;
        let (ai, dictation) = (self.config.has_ai(), self.config.has_dictation());
        let code = |code: String, company: bool, secs: i64| -> Result<Reply, Refused> { Ok(Reply::Code { ticket: ticket(s, code, company)?.to_text(), expires_in: secs as u64 }) };
        let done = |()| Reply::Done;
        Ok(match req {
            Request::Hello => Reply::Me(s.me(device, ai, dictation)?),
            Request::Join { code, name, device: d } => {
                s.join(device, &code, &name, &d)?;
                Reply::Me(s.me(device, ai, dictation)?)
            }
            Request::JoinOwn { code, device: d } => {
                s.join_own(device, &code, &d)?;
                Reply::Me(s.me(device, ai, dictation)?)
            }
            Request::NewCode => {
                let (c, secs) = s.new_code(device)?;
                code(c, false, secs)?
            }
            Request::Devices => Reply::Devices(s.devices(device)?),
            Request::RemoveDevice { device: other } => s.remove_own_device(device, &other).map(done)?,
            Request::Pull { after, epoch, all } => Reply::Changes(Box::new(s.pull(device, after, &epoch, all, ai, dictation)?)),
            Request::Do { ops } => Reply::Outcomes(s.act(device, &ops)?),
            Request::Missing { files } => Reply::Missing(s.missing(device, &files)?),
            Request::PutPiece { file, size, piece, data } => s.put_piece(device, &file, size, piece, &data).map(done)?,
            Request::GetPiece { file, piece } => {
                let (size, data) = s.piece(device, &file, piece)?;
                Reply::Piece { size, data }
            }
            Request::Log { id } => Reply::Log(s.log_for(device, &id)?),
            Request::Account => Reply::Account(s.account(device)?),
            Request::NewRecoveryKey => code(s.new_recovery_key(device)?, false, 0)?,
            Request::DeleteAll => s.delete_all(device).map(done)?,
            Request::SetAi { on } => s.set_ai(device, on).map(done)?,
            Request::AddCategories { categories } => s.add_categories(device, categories).map(done)?,
            Request::Admin(a) => match a {
                Admin::SetModel { model } => s.set_model(device, Job::Read, &model).map(done)?,
                Admin::SetModelFor { job, model } => s.set_model(device, job, &model).map(done)?,
                Admin::People => Reply::People(s.people_for(device)?),
                Admin::Accept { person } => s.accept(device, &person).map(done)?,
                Admin::Reject { person } => s.reject(device, &person).map(done)?,
                Admin::Assign { waiting, person } => s.assign(device, &waiting, &person).map(done)?,
                Admin::SetPerson { person, name, cost_center, access } => s.set_person(device, &person, name.as_deref(), cost_center.as_deref(), access).map(done)?,
                Admin::RemoveDevice { device: other } => s.remove_any_device(device, &other).map(done)?,
                Admin::PutLists { lists } => s.put_lists(device, lists).map(done)?,
                Admin::SetRate { rate } => s.set_rate(device, rate).map(done)?,
                Admin::RemoveRate { place, from } => s.remove_rate(device, &place, from).map(done)?,
                Admin::SetPolicy { policy } => s.set_policy(device, policy).map(done)?,
                Admin::CompanyCode => {
                    s.is_admin(device)?;
                    code(s.company_code()?, true, 0)?
                }
                Admin::Invite { person, name } => {
                    let (c, secs) = s.invite(device, person.as_deref(), &name)?;
                    code(c, false, secs)?
                }
                Admin::Withdraw { person } => s.withdraw(device, &person).map(done)?,
            },
            Request::Watch | Request::Transcribe { .. } | Request::Ask { .. } | Request::Ai => return Err(Refused(ErrorCode::Internal, "answered elsewhere".into())),
        })
    }

    /// Asks the AI for its models: if it knows them, it is there.
    async fn ai(&self, device: &str) -> Result<Reply, Refused> {
        let (w, on) = (self.store.who(device)?, self.store.uses_ai(device)?);
        let chosen = self.store.chosen()?;
        let admin = w.person.admin;
        let speech = async {
            if admin && self.config.has_dictation() { self.config.dictation.models().await.unwrap_or_default() } else { vec![] }
        };
        if !self.config.has_ai() {
            return Ok(Reply::Ai(AiState { speech_models: speech.await, chosen: admin.then_some(chosen), ..Default::default() }));
        }
        let (found, speech_models) = tokio::join!(self.config.ai.models(), speech);
        let (mut models, problem) = match found {
            Ok(m) => (m, String::new()),
            Err(e) => (vec![], e),
        };
        let model = [&chosen.read, &self.config.ai.model].into_iter().find(|m| !m.is_empty()).or(models.first()).cloned().unwrap_or_default();
        if !admin {
            models.clear();
        }
        Ok(Reply::Ai(AiState { there: true, on, model, models, problem, chosen: admin.then_some(chosen), speech_models }))
    }

    /// The recording is passed on and forgotten: it is neither stored nor logged.
    async fn transcribe(&self, device: &str, audio: &[u8], language: Option<&str>) -> Result<Reply, Refused> {
        self.store.who(device)?;
        if !self.config.has_dictation() {
            return Err(Refused(ErrorCode::Ai, "Auf dem Server ist kein Sprachmodell eingerichtet.".into()));
        }
        if audio.len() > MAX_AUDIO {
            return Err(Refused(ErrorCode::Limit, "20 MB".into()));
        }
        // it becomes a field of the form that goes to the model
        if !audio.starts_with(b"RIFF") || language.is_some_and(|l| l.len() > 8 || !l.chars().all(|c| c.is_ascii_alphabetic() || c == '-')) {
            return Err(Refused(ErrorCode::Invalid, "Die Aufnahme ist beschädigt.".into()));
        }
        self.dictated.once_more(device, DICTATIONS_PER_HOUR, "Diktate")?;
        let _slot = self.dictations.acquire().await.map_err(|e| Refused(ErrorCode::Internal, e.to_string()))?;
        let chosen = self.store.chosen()?.listen;
        let ai = if chosen.is_empty() { self.config.dictation.clone() } else { AiServer { model: chosen, ..self.config.dictation.clone() } };
        let (text, _) = ai.transcribe(audio, language, DICTATION_TIMEOUT).await.map_err(|e| Refused(ErrorCode::Ai, e))?;
        Ok(Reply::Text { text })
    }

    async fn stream(self: Arc<Self>, device: String, mut tx: SendStream, mut rx: RecvStream) -> std::io::Result<()> {
        let known = self.store.who(&device).is_ok();
        let request = proto::receive_request(&mut rx, known);
        let env = if known { request.await? } else { tokio::time::timeout(STRANGER_REQUEST, request).await?? };
        let (name, started) = (env.req.name(), Instant::now());
        if env.v != VERSION {
            proto::send(&mut tx, &Reply::Error { code: ErrorCode::Version, text: String::new() }).await?;
            return tx.finish().map_err(std::io::Error::other);
        }
        let result = match env.req {
            Request::Watch => {
                self.watch(&device, &mut tx).await?;
                return tx.finish().map_err(std::io::Error::other);
            }
            // a device that gives up on a dictation ends it at the model as well
            Request::Transcribe { audio, language } => tokio::select! {
                r = self.transcribe(&device, &audio, language.as_deref()) => r,
                _ = tx.stopped() => { log(format_args!("{} {name} cancelled", short(&device))); return Ok(()) }
            },
            Request::Ask { question, before, all } => tokio::select! {
                r = self.ask(&device, &question, &before, all) => r,
                _ = tx.stopped() => { log(format_args!("{} {name} cancelled", short(&device))); return Ok(()) }
            },
            Request::Ai => self.ai(&device).await,
            req => {
                let (s, d) = (self.clone(), device.clone());
                tokio::task::spawn_blocking(move || {
                    let r = s.answer(&d, req);
                    s.store.seen(&d).ok();
                    r
                })
                .await
                .unwrap_or_else(|_| Err(Refused(ErrorCode::Internal, "panic".into())))
            }
        };
        self.look();
        let word = match &result {
            Ok(_) => "ok".into(),
            Err(Refused(c, _)) => format!("{c:?}"),
        };
        log(format_args!("{} {name} {word} {} ms", short(&device), started.elapsed().as_millis()));
        let reply = result.unwrap_or_else(|Refused(code, text)| {
            if code == ErrorCode::Internal {
                // may name folders of this machine
                log(format_args!("{} {name}: {text}", short(&device)));
                return Reply::Error { code, text: "siehe Protokoll des Servers".into() };
            }
            Reply::Error { code, text }
        });
        proto::send(&mut tx, &reply).await?;
        tx.finish().map_err(std::io::Error::other)
    }

    async fn watch(&self, device: &str, tx: &mut SendStream) -> std::io::Result<()> {
        // listen first, then read the numbers: nothing slips through in between
        let mut news = self.news();
        let (mut last, mut people) = (None, None);
        loop {
            let marks = *news.borrow_and_update();
            let (who, latest) = match self.store.latest(device) {
                Ok(x) => x,
                Err(Refused(code, _)) => return proto::send(tx, &Err::<Event, _>(code)).await,
            };
            // only admins have to know that somebody came or went
            if who.person.admin && people.replace(marks.people).is_some_and(|p| p != marks.people) {
                proto::send(tx, &Ok::<_, ErrorCode>(Event::People)).await?;
            }
            if last.replace(latest) != Some(latest) {
                proto::send(tx, &Ok::<_, ErrorCode>(Event::Changes(latest))).await?;
            }
            tokio::select! {
                n = news.changed() => if n.is_err() { return Ok(()) },
                _ = tx.stopped() => return Ok(()),
            }
        }
    }

    fn access(&self, device: &str) -> Option<Access> {
        self.store.person_of(device).ok().flatten().map(|p| p.access)
    }
}

fn short(device: &str) -> &str {
    &device[..device.len().min(10)]
}

#[derive(Debug, Clone)]
struct Handler(Arc<Server>);

impl ProtocolHandler for Handler {
    async fn accept(&self, conn: Connection) -> std::result::Result<(), AcceptError> {
        let (s, device) = (&self.0, conn.remote_id().to_string());
        let open = Arc::new(Semaphore::new(REQUESTS_AT_ONCE));
        let mut news = s.news();
        // None: let in, and may stay as long as they like
        let place = |a: Option<Access>| match a {
            Some(Access::Active) => Ok(None),
            Some(_) => s.waiting.clone().try_acquire_owned().map(Some),
            None => s.strangers.clone().try_acquire_owned().map(Some),
        };
        let mut access = s.access(&device);
        let Ok(mut seat) = place(access) else {
            conn.close(2u32.into(), b"too many strangers");
            return Ok(());
        };
        let mut heard = tokio::time::Instant::now();
        loop {
            let streams = tokio::select! {
                b = conn.accept_bi() => match b {
                    Ok(b) => Some(b),
                    Err(_) => break,
                },
                _ = tokio::time::sleep_until(heard + IDLE), if seat.is_some() => {
                    conn.close(0u32.into(), b"");
                    break;
                }
                n = news.changed() => if n.is_ok() { None } else { break },
            };
            let now = s.access(&device);
            if now != access {
                if access == Some(Access::Active) {
                    // shut out: what runs may still say so, then nothing more goes through this connection
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    conn.close(3u32.into(), b"no longer let in");
                    break;
                }
                let Ok(p) = place(now) else {
                    conn.close(2u32.into(), b"too many strangers");
                    break;
                };
                (access, seat) = (now, p);
            }
            let Some((tx, rx)) = streams else { continue };
            heard = tokio::time::Instant::now();
            let Ok(slot) = open.clone().try_acquire_owned() else {
                conn.close(1u32.into(), b"too many requests at once");
                break;
            };
            let (s, d) = (s.clone(), device.clone());
            tokio::spawn(async move {
                let _slot = slot;
                // a connection that breaks is normal for a phone
                s.stream(d, tx, rx).await.ok();
            });
        }
        Ok(())
    }
}

fn ticket(store: &Store, code: String, company: bool) -> Result<Ticket, Refused> {
    let server = store.meta::<Address>(ADDRESS)?.ok_or(Refused(ErrorCode::Internal, "Der Server ist noch nie gelaufen.".into()))?;
    Ok(Ticket { server, code, company })
}

/// Lets somebody in who has no device yet.
pub fn add_person(store: &Store, name: &str) -> Result<Ticket, Refused> {
    // nobody is created whose code could not be shown
    let t = ticket(store, String::new(), false)?;
    let (_, code) = store.operator_add(name)?;
    Ok(Ticket { code, ..t })
}

/// The company's code for the administration page and the command line.
pub fn company_ticket(store: &Store) -> Result<Ticket, Refused> {
    ticket(store, store.company_code()?, true)
}
