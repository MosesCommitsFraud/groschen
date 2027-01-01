//! Has receipts read, one after the other, and keeps at it while the AI is not there.

use crate::server::{Server, log};
use crate::store::{EXCHANGE, Job, Store, local_date};
use groschen_link::ai::AiServer;
use groschen_model::Receipt;
use groschen_model::rules::Found;
pub use groschen_reading::{Context, Files, Problem};
use groschen_reading::{Rates, fetch_rates};
use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::Semaphore;

impl Files for Store {
    fn load(&self, id: &str) -> Option<Vec<u8>> {
        Store::load(self, id)
    }
}

pub type Answer<'a> = Pin<Box<dyn Future<Output = Result<Found, Problem>> + Send + 'a>>;

pub trait Reader: Send + Sync {
    fn read<'a>(&'a self, receipt: &'a Receipt, files: &'a dyn Files, context: &'a Context) -> Answer<'a>;
}

/// The company's AI. Without one only what can be read without: electronic invoices and the codes of tills.
pub struct Ai(pub Option<AiServer>);

impl Reader for Ai {
    fn read<'a>(&'a self, receipt: &'a Receipt, files: &'a dyn Files, context: &'a Context) -> Answer<'a> {
        Box::pin(async move {
            // an admin may have chosen another model than the settings name
            let ai = self.0.as_ref().filter(|_| !context.without_ai).map(|a| if context.model.is_empty() { a.clone() } else { AiServer { model: context.model.clone(), ..a.clone() } });
            groschen_reading::read(receipt, files, context, ai.as_ref()).await
        })
    }
}

/// Keeps the exchange rates of the European Central Bank; it only hands out the last 90 days.
pub async fn exchange(server: Weak<Server>) {
    loop {
        let Some(s) = server.upgrade() else { return };
        let mut all: Rates = s.store.meta(EXCHANGE).ok().flatten().unwrap_or_default();
        // those of a day come in the afternoon, and none at the weekend
        let yesterday = local_date(s.store.now() - 86_400);
        if all.until().is_none_or(|d| d < yesterday) {
            match fetch_rates().await {
                Ok(new) => {
                    all.merge(new);
                    s.store.set_meta(EXCHANGE, &all).ok();
                }
                Err(e) => log(format_args!("exchange rates: {e}")),
            }
        }
        drop(s);
        tokio::time::sleep(Duration::from_secs(4 * 3600)).await;
    }
}

/// How often to look for receipts whose time has come without anybody having sent something.
const LOOK: Duration = Duration::from_secs(5);
/// Nothing takes longer; otherwise one receipt could stop all others.
const LONGEST: Duration = Duration::from_secs(900);
/// So often the server may die while it reads the same receipt.
const DEATHS: u32 = 3;

/// Runs as long as the server does.
pub async fn run(server: Weak<Server>, reader: Arc<dyn Reader>) {
    let Some((mut news, slots)) = server.upgrade().map(|s| (s.news(), Arc::new(Semaphore::new(s.config.reading_at_once.max(1))))) else { return };
    let busy = Arc::new(Mutex::new(BTreeSet::new()));
    loop {
        let Ok(slot) = slots.clone().acquire_owned().await else { return };
        let Some(s) = server.upgrade() else { return };
        // seen from here on: what comes in while looking wakes it again
        news.mark_unchanged();
        let now_busy = busy.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let store = s.store.clone();
        let job = tokio::task::spawn_blocking(move || store.next_job(&now_busy)).await;
        let job = match job {
            Ok(Ok(j)) => j,
            Ok(Err(e)) => {
                log(format_args!("reading queue: {e}"));
                None
            }
            Err(_) => None,
        };
        let Some(job) = job else {
            drop((slot, s));
            tokio::select! {
                _ = tokio::time::sleep(LOOK) => {}
                r = news.changed() => if r.is_err() { return },
            }
            continue;
        };
        let (id, reader, busy) = (job.receipt.id.clone(), reader.clone(), busy.clone());
        busy.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone());
        tokio::spawn(async move {
            let _slot = slot;
            one(&s, &*reader, job).await;
            busy.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        });
    }
}

async fn one(s: &Arc<Server>, reader: &dyn Reader, job: Job) {
    let started = std::time::Instant::now();
    let (store, r) = (s.store.clone(), job.receipt.clone());
    let begun = match tokio::task::spawn_blocking(move || store.read_begins(&r)).await {
        Ok(Ok(n)) => n,
        // the disk may be full: then the result could not be stored either
        e => {
            log(format_args!("could not begin to read: {e:?}"));
            return tokio::time::sleep(LOOK).await;
        }
    };
    let r = &job.receipt;
    let result = if begun >= DEATHS {
        Err(Problem::Never("Beim Auslesen ist der Server mehrmals ausgefallen. Bitte von Hand ausfüllen.".into()))
    } else if r.files.is_empty() && r.spoken.is_empty() {
        Ok(Found::default())
    } else {
        tokio::time::timeout(LONGEST, reader.read(r, &*s.store, &job.context)).await.unwrap_or_else(|_| Err(Problem::Later("Die KI hat nicht rechtzeitig geantwortet.".into())))
    };
    let word = match &result {
        Ok(_) => "ok",
        Err(Problem::Later(_)) => "later",
        Err(Problem::Never(_)) => "failed",
    };
    log(format_args!("read {} {word} {} ms", &r.id[..8], started.elapsed().as_millis()));
    let store = s.store.clone();
    let stored = tokio::task::spawn_blocking(move || match result {
        Ok(f) => store.read_done(&job.receipt, &f),
        Err(Problem::Later(t)) => store.read_failed(&job.receipt, &t, true),
        Err(Problem::Never(t)) => store.read_failed(&job.receipt, &t, false),
    });
    match stored.await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            log(format_args!("could not store what was read: {e}"));
            // it stays in the queue; not at once again, as the disk may be full
            tokio::time::sleep(LOOK).await;
        }
        Err(_) => tokio::time::sleep(LOOK).await,
    }
    s.look();
}
