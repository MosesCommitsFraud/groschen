//! Has receipts read, one after the other, and keeps at it while the AI is not there.

use crate::server::{Server, log};
use crate::store::{Context, Job, Store};
use groschen_model::Receipt;
use groschen_model::rules::Found;
use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::Semaphore;

/// Why a receipt could not be read, in words for the person.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// Trying again later may help.
    Later(String),
    Never(String),
}

/// The files of a receipt.
pub trait Files: Send + Sync {
    fn load(&self, id: &str) -> Option<Vec<u8>>;
}

impl Files for Store {
    fn load(&self, id: &str) -> Option<Vec<u8>> {
        Store::load(self, id)
    }
}

pub type Answer<'a> = Pin<Box<dyn Future<Output = Result<Found, Problem>> + Send + 'a>>;

pub trait Reader: Send + Sync {
    fn read<'a>(&'a self, receipt: &'a Receipt, files: &'a dyn Files, context: &'a Context) -> Answer<'a>;
}

/// As long as there is no AI: the receipt is open at once, to be filled in by hand.
pub struct NoReader;

impl Reader for NoReader {
    fn read<'a>(&'a self, _: &'a Receipt, _: &'a dyn Files, _: &'a Context) -> Answer<'a> {
        Box::pin(async { Err(Problem::Never("Es ist keine KI eingerichtet.".into())) })
    }
}

/// How often to look for receipts whose time has come without anybody having sent something.
const LOOK: Duration = Duration::from_secs(5);
/// Nothing takes longer; otherwise one receipt could stop all others.
const LONGEST: Duration = Duration::from_secs(900);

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
    let r = &job.receipt;
    let result = if r.files.is_empty() && r.spoken.is_empty() {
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
