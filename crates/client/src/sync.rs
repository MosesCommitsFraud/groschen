//! The exchange with the server: first everything this device has done, then everything that is new there.

use crate::disk::put_json;
use crate::{Client, ClientError, DEVICE_KEY, Failure, Inner, broken, lock, now, runtime};
use groschen_link::proto::{Changes, ErrorCode, Event, MAX_OPS, Me, PIECE, files_of, pieces};
use groschen_link::{Link, LinkError, Ticket, net};
use groschen_model::{Access, Op, Outcome, file_id};
use rusqlite::params;
use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

/// How long to wait after a failure, doubling up to the second.
const RETRY: (Duration, Duration) = (Duration::from_secs(3), Duration::from_secs(300));
/// How often a waiting device asks whether it has been let in, and a blocked one.
const KNOCK: Duration = Duration::from_secs(5);
const KNOCK_BLOCKED: Duration = Duration::from_secs(300);

pub fn start(c: &Arc<Client>) {
    let weak = Arc::downgrade(c);
    runtime().spawn(run(weak));
}

async fn run(weak: Weak<Client>) {
    let mut wait = RETRY.0;
    loop {
        let Some(c) = weak.upgrade() else { return };
        if c.closed.load(Ordering::Relaxed) {
            return;
        }
        if lock(&c.inner).server.is_none() {
            c.wake.notified().await;
            continue;
        }
        let result = round(&c).await;
        let access = lock(&c.inner).me.person.as_ref().map(|p| p.access);
        if result.is_err() {
            tokio::select! { _ = tokio::time::sleep(wait) => {}, _ = c.wake.notified() => {} }
            wait = (wait * 2).min(RETRY.1);
            continue;
        }
        wait = RETRY.0;
        if !c.active.load(Ordering::Relaxed) {
            c.wake.notified().await;
        } else if access != Some(Access::Active) {
            let pause = if access == Some(Access::Blocked) { KNOCK_BLOCKED } else { KNOCK };
            tokio::select! { _ = tokio::time::sleep(pause) => {}, _ = c.wake.notified() => {} }
        } else {
            tokio::select! { _ = news(&c) => {}, _ = c.wake.notified() => {} }
        }
    }
}

/// Returns when there is something the device does not know yet, or the connection is gone.
async fn news(c: &Arc<Client>) {
    let Ok(l) = link(c).await else { return };
    let upto = lock(&c.inner).upto;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let watch = l.watch(|e| _ = tx.send(e));
    tokio::pin!(watch);
    loop {
        tokio::select! {
            _ = &mut watch => return,
            e = rx.recv() => match e {
                Some(Event::Changes(n)) if n <= upto => {}
                _ => return,
            }
        }
    }
}

pub async fn link(c: &Arc<Client>) -> Result<Arc<Link>, ClientError> {
    let mut slot = c.link.lock().await;
    if let Some(l) = slot.as_ref() {
        return Ok(l.clone());
    }
    let server = lock(&c.inner).server.clone().ok_or(ClientError::Message("Dieses Gerät ist mit keinem Server verbunden.".into()))?;
    let l = Arc::new(Link::new(&c.secret()?, server).await?);
    *slot = Some(l.clone());
    Ok(l)
}

pub async fn join(c: &Arc<Client>, ticket: Ticket, name: &str) -> Result<(), ClientError> {
    let _one = c.round.lock().await;
    let l = Arc::new(Link::new(&c.secret()?, ticket.server.clone()).await?);
    let device = c.config.device.clone();
    let me = if ticket.company { l.join(&ticket.code, name, device).await? } else { l.join_own(&ticket.code, device).await? };
    if let Some(old) = c.link.lock().await.replace(l) {
        old.close().await;
    }
    {
        let mut i = lock(&c.inner);
        // what was made for another server stays with it
        let same = i.server.as_ref().is_some_and(|s| s.id == ticket.server.id);
        if !same {
            lock(&c.disk).clear().map_err(broken)?;
            *i = Inner::default();
        }
        lock(&c.disk).set_json("server", &ticket.server).map_err(broken)?;
        lock(&c.disk).set_json("me", &me).map_err(broken)?;
        (i.server, i.me, i.online) = (Some(ticket.server), me, true);
    }
    c.redraw();
    c.wake.notify_one();
    Ok(())
}

pub async fn leave(c: &Arc<Client>) -> Result<(), ClientError> {
    let _one = c.round.lock().await;
    if !c.demo
        && let Ok(l) = link(c).await
    {
        // without a connection an admin can remove the device later; what is here goes anyway
        if let Ok(k) = c.secret() {
            tokio::time::timeout(Duration::from_secs(10), l.remove_device(&net::device_id(&k))).await.ok();
        }
        l.close().await;
    }
    c.link.lock().await.take();
    lock(&c.disk).clear().map_err(broken)?;
    *lock(&c.inner) = Inner::default();
    c.config.secrets.write(DEVICE_KEY, None);
    c.redraw();
    Ok(())
}

pub async fn round(c: &Arc<Client>) -> Result<(), ClientError> {
    let _one = c.round.lock().await;
    let access = || lock(&c.inner).me.person.as_ref().map(|p| p.access);
    let before = access();
    lock(&c.inner).syncing = true;
    c.redraw();
    let result = exchange(c).await;
    if before != access() {
        // somebody else asked for this round: the loop that listens for news waits for something else
        c.wake.notify_one();
    }
    {
        let mut i = lock(&c.inner);
        i.syncing = false;
        i.online = !matches!(result, Err(LinkOr::Link(LinkError::Offline(_))));
        // removed by an admin or from another device: the receipts here are no longer one's own to see
        if let Err(LinkOr::Link(e)) = &result
            && e.code() == Some(ErrorCode::NotPaired)
        {
            let server = i.server.clone();
            lock(&c.disk).clear().ok();
            *i = Inner::default();
            // remembered, so that an admin can give the device to the same person again
            lock(&c.disk).set_json("server", &server).ok();
        }
    }
    c.redraw();
    result.map_err(|e| match e {
        LinkOr::Link(e) => e.into(),
        LinkOr::Own(e) => e,
    })
}

enum LinkOr {
    Link(LinkError),
    Own(ClientError),
}

impl From<LinkError> for LinkOr {
    fn from(e: LinkError) -> Self {
        Self::Link(e)
    }
}

impl From<ClientError> for LinkOr {
    fn from(e: ClientError) -> Self {
        Self::Own(e)
    }
}

async fn exchange(c: &Arc<Client>) -> Result<(), LinkOr> {
    let l = link(c).await?;
    let waiting = lock(&c.inner).me.person.as_ref().is_none_or(|p| p.access != Access::Active);
    if waiting {
        let me = l.hello().await?;
        if me.person.is_none() {
            return Err(LinkOr::Link(LinkError::Refused { code: ErrorCode::NotPaired, text: "Dieses Gerät ist nicht mehr verbunden.".into() }));
        }
        let active = me.person.as_ref().is_some_and(|p| p.access == Access::Active);
        if !active {
            forget(c, &me).map_err(broken)?;
            return Ok(());
        }
        lock(&c.disk).set_json("me", &me).map_err(broken)?;
        lock(&c.inner).me = me;
    }
    let result = async {
        send(c, &l).await?;
        fetch_changes(c, &l).await
    }
    .await;
    match &result {
        Err(LinkOr::Link(e)) if e.code() == Some(ErrorCode::NotLetIn) => {
            // blocked since the last time: what was here is no longer theirs to see, what was not sent stays
            let me = l.hello().await?;
            forget(c, &me).map_err(broken)?;
            Ok(())
        }
        _ => result,
    }
}

/// Keeps only what this device has made itself and not sent yet.
fn forget(c: &Client, me: &Me) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut i = lock(&c.inner);
    let old = files(&i);
    lock(&c.disk).write(|tx| {
        tx.execute_batch("DELETE FROM receipts; DELETE FROM trips; DELETE FROM ops WHERE sent=1; DELETE FROM meta WHERE k IN ('upto','epoch','people');")?;
        put_json(tx, "me", me)
    })?;
    // what was sent belongs to the server now; otherwise the receipt would be drawn from it again
    i.ops.retain(|(_, sent)| !sent);
    (i.receipts, i.trips, i.people) = Default::default();
    (i.upto, i.epoch, i.me) = (0, String::new(), me.clone());
    lock(&c.disk).remove(old.difference(&files(&i)));
    Ok(())
}

/// Every file the receipts and unsent actions on this device speak of.
fn files(i: &Inner) -> BTreeSet<String> {
    let receipts = i.receipts.values().flat_map(|r| files_of(&r.files));
    receipts.chain(i.ops.iter().flat_map(|(o, _)| files_of(o.action.files()))).map(|(f, _)| f).collect()
}

/// Everything this device has done and the server does not have, in order.
async fn send(c: &Arc<Client>, l: &Link) -> Result<(), LinkOr> {
    loop {
        let ops: Vec<Op> = lock(&c.inner).ops.iter().filter(|(_, sent)| !sent).map(|(o, _)| o.clone()).take(MAX_OPS).collect();
        if ops.is_empty() {
            return Ok(());
        }
        // file by file, so that a receipt that is ready does not wait for the pictures of the next one
        let mut batch = vec![];
        for op in ops {
            let files = files_of(op.action.files());
            let first = batch.is_empty();
            if files.is_empty() || first {
                let has_files = !files.is_empty();
                if has_files && let Err(e) = upload(c, l, files).await {
                    match e {
                        // can never be sent: the file is gone from this device
                        LinkOr::Own(e) => {
                            fail(c, &op, &e.to_string())?;
                            break;
                        }
                        e => return Err(e),
                    }
                }
                batch.push(op);
                if has_files {
                    break;
                }
            } else {
                break;
            }
        }
        if batch.is_empty() {
            continue;
        }
        let outcomes = l.act(batch.clone()).await?;
        if outcomes.is_empty() {
            return Err(LinkOr::Link(LinkError::Offline("keine Antwort".into())));
        }
        for (op, o) in batch.iter().zip(outcomes) {
            match o {
                Outcome::Done => {
                    lock(&c.disk).sent(std::slice::from_ref(&op.id)).map_err(broken)?;
                    lock(&c.inner).ops.iter_mut().filter(|(o, _)| o.id == op.id).for_each(|(_, sent)| *sent = true);
                }
                Outcome::Refused(text) => fail(c, op, &text)?,
                // arrived damaged or was cleared away meanwhile: once more in the next round
                Outcome::Missing(_) => return Err(LinkOr::Link(LinkError::Offline("Dateien fehlen noch".into()))),
            }
        }
        c.redraw();
    }
}

fn fail(c: &Client, op: &Op, text: &str) -> Result<(), ClientError> {
    lock(&c.disk).drop_op(&op.id).map_err(broken)?;
    {
        let mut i = lock(&c.inner);
        i.ops.retain(|(o, _)| o.id != op.id);
        i.failures.push(Failure { id: op.id.clone(), target: op.action.target().into(), text: text.into(), at: now() });
    }
    c.keep_failures();
    c.redraw();
    Ok(())
}

/// Sends the pieces the server does not have yet.
async fn upload(c: &Client, l: &Link, files: Vec<(String, u64)>) -> Result<(), LinkOr> {
    for (id, missing) in l.missing(files.clone()).await? {
        if missing.is_empty() {
            continue;
        }
        let size = files.iter().find(|(f, _)| *f == id).map_or(0, |(_, s)| *s);
        let path = lock(&c.disk).file(&id).ok_or_else(|| ClientError::Message("Die Datei ist auf diesem Gerät nicht mehr vorhanden.".into()))?;
        for piece in missing {
            let data = read_piece(&path, piece).map_err(broken)?;
            match l.put_piece(&id, size, piece, data).await {
                // damaged on the way: again in the next round. Damaged here: never
                Err(e) if e.code() == Some(ErrorCode::Invalid) && std::fs::read(&path).map_or(true, |d| file_id(&d) != id) => {
                    return Err(ClientError::Message("Die Datei ist auf diesem Gerät beschädigt.".into()).into());
                }
                r => r?,
            }
        }
    }
    Ok(())
}

fn read_piece(path: &PathBuf, piece: u32) -> std::io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(path)?;
    f.seek(SeekFrom::Start(piece as u64 * PIECE as u64))?;
    let mut data = vec![];
    f.take(PIECE as u64).read_to_end(&mut data)?;
    Ok(data)
}

async fn fetch_changes(c: &Arc<Client>, l: &Link) -> Result<(), LinkOr> {
    loop {
        let (upto, epoch, all) = {
            let i = lock(&c.inner);
            (i.upto, i.epoch.clone(), i.all)
        };
        let changes = match l.pull(upto, &epoch, all).await {
            // no admin any more: back to one's own, which also forgets those of the others
            Err(e) if all && e.code() == Some(ErrorCode::NotAllowed) => {
                lock(&c.inner).all = false;
                lock(&c.disk).set_json("all", &false).map_err(broken)?;
                continue;
            }
            r => r?,
        };
        // blocked just while the server was putting this together: nothing of it is theirs to see any more
        if changes.me.person.as_ref().is_none_or(|p| p.access != Access::Active) {
            forget(c, &changes.me).map_err(broken)?;
            return Ok(());
        }
        let more = changes.more;
        store(c, changes).map_err(broken)?;
        c.redraw();
        if !more {
            break;
        }
    }
    let keep: BTreeSet<String> = lock(&c.inner).ops.iter().flat_map(|(o, _)| files_of(o.action.files())).map(|(f, _)| f).collect();
    lock(&c.disk).tidy(&keep).ok();
    Ok(())
}

fn store(c: &Client, n: Changes) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut i = lock(&c.inner);
    let before = files(&i);
    lock(&c.disk).write(|tx| {
        if n.reset {
            tx.execute_batch("DELETE FROM receipts; DELETE FROM trips;")?;
        }
        for r in &n.receipts {
            tx.execute("INSERT OR REPLACE INTO receipts VALUES(?1,?2)", params![r.id, serde_json::to_string(r)?])?;
        }
        for t in &n.trips {
            tx.execute("INSERT OR REPLACE INTO trips VALUES(?1,?2)", params![t.id, serde_json::to_string(t)?])?;
        }
        // what was sent is part of this state; but only the last portion is sure to have all of it
        if !n.more {
            tx.execute("DELETE FROM ops WHERE sent=1", [])?;
        }
        put_json(tx, "upto", &n.upto)?;
        put_json(tx, "epoch", &n.epoch)?;
        put_json(tx, "me", &n.me)?;
        if let Some(l) = &n.lists {
            put_json(tx, "lists", l)?;
        }
        if let Some(r) = &n.rates {
            put_json(tx, "rates", r)?;
        }
        Ok(())
    })?;
    if n.reset {
        (i.receipts, i.trips, i.people) = Default::default();
    }
    i.receipts.extend(n.receipts.into_iter().map(|r| (r.id.clone(), r)));
    i.trips.extend(n.trips.into_iter().map(|t| (t.id.clone(), t)));
    // always all there are: who was turned away is not among them
    i.people = n.people.into_iter().map(|p| (p.id.clone(), p)).collect();
    lock(&c.disk).set_json("people", &i.people)?;
    if !n.more {
        i.ops.retain(|(_, sent)| !sent);
    }
    (i.upto, i.epoch, i.me) = (n.upto, n.epoch, n.me);
    if let Some(l) = n.lists {
        i.lists = l;
    }
    if let Some(r) = n.rates {
        i.rates = r;
    }
    // pictures of receipts that are no longer here. After a new beginning only once all of it is there
    i.orphans.extend(before);
    if !n.more {
        let old = std::mem::take(&mut i.orphans);
        lock(&c.disk).remove(old.difference(&files(&i)));
    }
    Ok(())
}

pub async fn fetch(c: &Arc<Client>, id: &str) -> Result<PathBuf, ClientError> {
    let l = link(c).await?;
    let (mut data, size) = l.get_piece(id, 0).await?;
    for p in 1..pieces(size) {
        data.extend(l.get_piece(id, p).await?.0);
    }
    if file_id(&data) != id {
        return Err(ClientError::Message("Die Datei ist beschädigt angekommen.".into()));
    }
    lock(&c.disk).put_file(id, &data).map_err(broken)
}
