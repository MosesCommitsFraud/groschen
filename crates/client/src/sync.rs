//! The exchange with the server: first everything this device has done, then everything that is new there.

use crate::disk::{put_json, settle};
use crate::{Client, ClientError, DEVICE_KEY, Failure, RECOVERY_KEY, Inner, broken, lock, now, runtime, shown_all};
use groschen_link::proto::{Changes, ErrorCode, Event, MAX_OPS, Me, PIECE, files_of, pieces};
use groschen_link::{Link, LinkError, Ticket, net};
use groschen_model::{Access, Action, FileRef, Op, Outcome, Person, file_id};
use rusqlite::params;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::sync::Notify;

/// How long to wait after a failure, doubling up to the second.
const RETRY: (Duration, Duration) = (Duration::from_secs(3), Duration::from_secs(300));
/// How often a waiting device asks whether it has been let in, and a blocked one.
const KNOCK: Duration = Duration::from_secs(5);
const KNOCK_BLOCKED: Duration = Duration::from_secs(300);

pub fn start(c: &Arc<Client>) {
    runtime().spawn(run(Arc::downgrade(c), c.wake.clone()));
}

async fn run(weak: Weak<Client>, wake: Arc<Notify>) {
    let mut wait = RETRY.0;
    let mut lower = None;
    loop {
        let Some(c) = weak.upgrade() else { return };
        if c.closed.load(Ordering::Relaxed) {
            return;
        }
        if lock(&c.inner).server.is_none() {
            drop(c);
            wake.notified().await;
            continue;
        }
        let result = round(&c).await;
        let access = lock(&c.inner).me.person.as_ref().map(|p| p.access);
        let active = c.active.load(Ordering::Relaxed);
        let listen = match &result {
            Ok(()) if active && access == Some(Access::Active) => link(&c).await.ok().map(|l| (l, lock(&c.inner).upto)),
            _ => None,
        };
        // nothing is held while waiting, so that the client can go
        drop(c);
        if result.is_err() {
            tokio::select! { _ = tokio::time::sleep(wait) => {}, _ = wake.notified() => {} }
            wait = (wait * 2).min(RETRY.1);
            continue;
        }
        wait = RETRY.0;
        if !active {
            wake.notified().await;
        } else if let Some((l, upto)) = listen {
            tokio::select! { _ = news(&l, upto, &mut lower) => {}, _ = wake.notified() => {} }
        } else {
            let pause = if access == Some(Access::Blocked) { KNOCK_BLOCKED } else { KNOCK };
            tokio::select! { _ = tokio::time::sleep(pause) => {}, _ = wake.notified() => {} }
        }
    }
}

/// Returns when there is something the device does not know yet, or the connection is gone.
/// `lower`: the last number below one's own that was looked into. The server starts anew from a backup with a lower one,
/// but also has one after it has cleared away old receipts, and then asking again changes nothing.
async fn news(l: &Link, upto: u64, lower: &mut Option<u64>) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let watch = l.watch(|e| _ = tx.send(e));
    tokio::pin!(watch);
    loop {
        tokio::select! {
            e = &mut watch => {
                // shut out: to be found out at once. Otherwise not too often, should only listening not work
                if !matches!(e.code(), Some(ErrorCode::NotLetIn | ErrorCode::NotPaired)) {
                    tokio::time::sleep(RETRY.0).await;
                }
                return;
            }
            e = rx.recv() => match e {
                Some(Event::Changes(n)) if n == upto || n < upto && lower.replace(n) == Some(n) => {}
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
        // what was made for another server stays with it, and what somebody else has made is not sent in this name.
        // What was made before there was any server comes along
        let same = i.server.as_ref().is_none_or(|s| s.id == ticket.server.id);
        // whoever still waits under another name is the same person, who has found a better code
        let other = matches!((&i.me.person, &me.person), (Some(a), Some(b)) if a.id != b.id && a.access != Access::Waiting);
        if !same || other {
            lock(&c.disk).clear().map_err(broken)?;
            *i = Inner::default();
        }
        if i.server.is_none() {
            forget_deleted(c, &mut i).map_err(broken)?;
        }
        let store = |tx: &rusqlite::Transaction| {
            put_json(tx, "server", &ticket.server)?;
            put_json(tx, "me", &me)
        };
        lock(&c.disk).write(store).map_err(broken)?;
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
    {
        let mut i = lock(&c.inner);
        lock(&c.disk).clear().map_err(broken)?;
        *i = Inner::default();
    }
    c.config.secrets.write(DEVICE_KEY, None);
    c.config.secrets.write(RECOVERY_KEY, None);
    c.redraw();
    Ok(())
}

pub async fn round(c: &Arc<Client>) -> Result<(), ClientError> {
    let _one = c.round.lock().await;
    if c.closed.load(Ordering::Relaxed) {
        // the folder may already belong to somebody else
        return Err(ClientError::Offline("Groschen wird gerade beendet.".into()));
    }
    let access = || lock(&c.inner).me.person.as_ref().map(|p| p.access);
    let before = access();
    lock(&c.inner).syncing = true;
    c.redraw();
    let result = exchange(c).await;
    if before != access() {
        // somebody else asked for this round: the loop that listens for news waits for something else
        c.wake.notify_one();
    }
    if let Err(LinkOr::Link(e)) = &result
        && e.code() == Some(ErrorCode::NotPaired)
    {
        // removed by an admin or from another device: the receipts here are no longer one's own to see. What only
        // exists here stays, and the server is remembered: the device can be given to the same person again
        forget(c, &Me::default()).ok();
    }
    {
        let mut i = lock(&c.inner);
        i.syncing = false;
        if result.is_ok() {
            i.synced = Some(now());
        }
        i.online = !matches!(result, Err(LinkOr::Link(LinkError::Offline(_))));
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
        send_categories(c, &l).await?;
        send(c, &l).await?;
        if fetch_changes(c, &l).await? {
            send(c, &l).await?;
            fetch_changes(c, &l).await?;
        }
        Ok(())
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

/// What was made and deleted again before there was a server is nobody else's business. Sent, it could even come back:
/// the company may not let it be deleted.
fn forget_deleted(c: &Client, i: &mut Inner) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let s = shown_all(i);
    let gone = |id: &str| s.receipts.get(id).is_some_and(|r| r.deleted.is_some()) || s.trips.get(id).is_some_and(|t| t.deleted.is_some());
    let before = files(i);
    let ops: Vec<String> = i.ops.iter().filter(|(o, _)| gone(o.action.target())).map(|(o, _)| o.id.clone()).collect();
    lock(&c.disk).drop_ops(&ops)?;
    i.ops.retain(|(o, _)| !ops.contains(&o.id));
    lock(&c.disk).remove(before.difference(&files(i)));
    Ok(())
}

/// Keeps only what this device has made itself and not sent yet.
fn forget(c: &Client, me: &Me) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut i = lock(&c.inner);
    let old = files(&i);
    lock(&c.disk).write(|tx| {
        tx.execute_batch("DELETE FROM receipts; DELETE FROM trips; DELETE FROM ops WHERE sent>0; DELETE FROM meta WHERE k IN ('upto','epoch','seen','people','lists','rates','chats');")?;
        put_json(tx, "me", me)
    })?;
    (i.receipts, i.trips, i.people, i.lists, i.rates) = Default::default();
    // they speak of the receipts
    i.chats.clear();
    // what was sent belongs to the server now; otherwise the receipt would be drawn from it again
    i.ops.retain(|(_, sent)| !sent);
    (i.upto, i.epoch, i.seen, i.me) = (0, String::new(), Default::default(), me.clone());
    lock(&c.disk).remove(old.difference(&files(&i)));
    Ok(())
}

/// Every file the receipts and unsent actions on this device speak of.
fn files(i: &Inner) -> BTreeSet<String> {
    let mut all = only_here(i);
    all.extend(i.receipts.values().flat_map(|r| files_of(&r.files)).map(|(f, _)| f));
    all
}

/// Files the server may not have yet.
pub fn only_here(i: &Inner) -> BTreeSet<String> {
    i.ops.iter().flat_map(|(o, _)| files_of(o.action.files())).map(|(f, _)| f).chain(i.taken.iter().cloned()).collect()
}

/// Before the receipts that use them. They go from here once the server's lists have come back with them.
async fn send_categories(c: &Arc<Client>, l: &Link) -> Result<(), LinkOr> {
    let own = lock(&c.inner).own_categories.clone();
    if own.is_empty() {
        return Ok(());
    }
    match l.add_categories(own.clone()).await {
        // an older server: they stay here until it is a newer one
        Err(e) if e.code() == Some(ErrorCode::Version) => return Ok(()),
        // will not be taken next time either
        Err(LinkError::Refused { code: ErrorCode::Invalid | ErrorCode::Limit, text }) => {
            let mut i = lock(&c.inner);
            i.failures.push(Failure { id: groschen_model::new_id(), target: String::new(), text, at: now() });
            i.own_categories.retain(|o| !own.contains(o));
            lock(&c.disk)
                .write(|tx| {
                    put_json(tx, "failures", &i.failures)?;
                    put_json(tx, "own_categories", &i.own_categories)
                })
                .map_err(broken)?;
        }
        r => r?,
    }
    Ok(())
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
                if has_files {
                    let missing = match l.missing(files.clone()).await {
                        // will not be taken next time either
                        Err(LinkError::Refused { code: ErrorCode::Invalid, text }) => {
                            fail(c, &op, None, &text)?;
                            break;
                        }
                        r => r?,
                    };
                    let lost = upload(c, l, &files, missing).await?;
                    if !lost.is_empty() {
                        let (rest, text) = without(&op, &lost);
                        fail(c, &op, rest, &text)?;
                        break;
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
                    lock(&c.disk).sent(&op.id).map_err(broken)?;
                    lock(&c.inner).ops.iter_mut().filter(|(o, _)| o.id == op.id).for_each(|(_, sent)| *sent = true);
                }
                Outcome::Refused(text) => fail(c, op, None, &text)?,
                // arrived damaged or was cleared away meanwhile: once more in the next round
                Outcome::Missing(_) => return Err(LinkOr::Link(LinkError::Offline("Dateien fehlen noch".into()))),
            }
        }
        c.redraw();
    }
}

/// The person is told, and the action is gone, or only `rest` of it is left.
fn fail(c: &Client, op: &Op, rest: Option<Op>, text: &str) -> Result<(), ClientError> {
    {
        let mut i = lock(&c.inner);
        let mut failures = i.failures.clone();
        failures.push(Failure { id: op.id.clone(), target: op.action.target().into(), text: text.into(), at: now() });
        lock(&c.disk).give_up(&op.id, rest.as_ref(), &failures).map_err(broken)?;
        i.failures = failures;
        match rest {
            Some(rest) => i.ops.iter_mut().filter(|(o, _)| o.id == op.id).for_each(|(o, _)| *o = rest.clone()),
            None => i.ops.retain(|(o, _)| o.id != op.id),
        }
    }
    c.redraw();
    Ok(())
}

/// What is left of an action when files of it no longer exist: what was entered must not be lost with them. And what
/// to tell the person.
fn without(op: &Op, lost: &BTreeSet<String>) -> (Option<Op>, String) {
    let mut rest = op.clone();
    let names = |f: &FileRef| if f.name.is_empty() { "Eine Datei".into() } else { format!("„{}“", f.name) };
    let gone = op.action.files().iter().filter(|f| lost.contains(&f.id)).map(names).collect::<Vec<_>>().join(", ");
    let strip = |files: &mut Vec<FileRef>| {
        files.retain(|f| !lost.contains(&f.id));
        files.iter_mut().for_each(|f| f.pages.retain(|p| !lost.contains(&p.id)));
        files.is_empty()
    };
    let empty = match &mut rest.action {
        Action::Add(n) => strip(&mut n.files) && n.spoken.is_empty() && n.changes.is_empty(),
        Action::AddFiles { files, .. } => strip(files),
        _ => true,
    };
    let text = if gone.is_empty() { "Die Vorschau einer Datei ist auf diesem Gerät verloren gegangen.".into() } else { format!("{gone} ist auf diesem Gerät nicht mehr vorhanden oder beschädigt.") };
    ((!empty).then_some(rest), text)
}

/// Sends the pieces the server does not have yet. Returns the files that can never be sent.
async fn upload(c: &Client, l: &Link, files: &[(String, u64)], missing: Vec<(String, Vec<u32>)>) -> Result<BTreeSet<String>, LinkOr> {
    let mut lost = BTreeSet::new();
    'files: for (id, missing) in missing {
        let size = files.iter().find(|(f, _)| *f == id).map_or(0, |(_, s)| *s);
        let path = lock(&c.disk).path(&id);
        let Some(path) = path else {
            lost.insert(id);
            continue;
        };
        // only what is surely gone is given up. A phone that is locked, or a virus scanner, may just not let it be read
        if !path.try_exists().map_err(broken)? {
            lost.insert(id);
            continue;
        }
        for piece in missing {
            let data = read_piece(&path, piece).map_err(broken)?;
            match l.put_piece(&id, size, piece, data).await {
                // damaged on the way: again in the next round. Damaged here: never
                Err(e) if e.code() == Some(ErrorCode::Invalid) && file_id(&std::fs::read(&path).map_err(broken)?) != id => {
                    lost.insert(id);
                    continue 'files;
                }
                r => r?,
            }
        }
    }
    Ok(lost)
}

fn read_piece(path: &PathBuf, piece: u32) -> std::io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(path)?;
    f.seek(SeekFrom::Start(piece as u64 * PIECE as u64))?;
    let mut data = vec![];
    f.take(PIECE as u64).read_to_end(&mut data)?;
    Ok(data)
}

/// Returns whether there is something to send again.
async fn fetch_changes(c: &Arc<Client>, l: &Link) -> Result<bool, LinkOr> {
    let mut again = false;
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
            return Ok(false);
        }
        let more = changes.more;
        again |= store(c, changes, all).map_err(broken)?;
        c.redraw();
        if !more {
            break;
        }
    }
    // held until it is done: a receipt that is just being added must not lose its files
    let i = lock(&c.inner);
    lock(&c.disk).tidy(&only_here(&i), i.me.policy.free_after).ok();
    Ok(again)
}

/// `all`: what was asked for. Returns whether the server has gone back to a backup. Then everything this device
/// remembers is sent once more: what the server still knows it does not do twice, and what was lost is there again.
fn store(c: &Client, n: Changes, all: bool) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
    let mut i = lock(&c.inner);
    let seen = (n.me.person.as_ref().map(|p| format!("{} {} {all}", p.id, p.admin)).unwrap_or_default(), n.epoch.clone());
    let back = i.seen.0 == seen.0 && !i.seen.1.is_empty() && i.seen.1 != seen.1;
    let settled = if back { lock(&c.disk).settled()? } else { vec![] };
    let before = files(&i);
    // always all there are: who was turned away is not among them
    let people: BTreeMap<String, Person> = n.people.into_iter().map(|p| (p.id.clone(), p)).collect();
    // those the server has by now
    let own_categories: Vec<_> = i.own_categories.iter().filter(|o| n.lists.as_ref().is_none_or(|l| l.category(&o.id).is_none())).cloned().collect();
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
        if back {
            tx.execute("UPDATE ops SET sent=0", [])?;
        }
        // what was sent is part of this state; but only the last portion is sure to have all of it
        if !n.more {
            settle(tx)?;
        }
        put_json(tx, "seen", &seen)?;
        put_json(tx, "upto", &n.upto)?;
        put_json(tx, "epoch", &n.epoch)?;
        put_json(tx, "me", &n.me)?;
        put_json(tx, "people", &people)?;
        if let Some(l) = &n.lists {
            put_json(tx, "lists", l)?;
            put_json(tx, "own_categories", &own_categories)?;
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
    i.people = people;
    if back {
        i.ops.iter_mut().for_each(|(_, sent)| *sent = false);
        i.ops.splice(0..0, settled.into_iter().map(|o| (o, false)));
    }
    if !n.more {
        i.ops.retain(|(_, sent)| !sent);
    }
    i.seen = seen;
    (i.upto, i.epoch, i.me) = (n.upto, n.epoch, n.me);
    if let Some(l) = n.lists {
        (i.lists, i.own_categories) = (l, own_categories);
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
    Ok(back)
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
