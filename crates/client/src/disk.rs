//! What is kept on the device: a database next to a folder with files.

use crate::{Failure, Inner};
use groschen_link::proto::Stored;
use groschen_model::id::{is_file_id, is_id};
use groschen_model::{Op, Receipt, Trip, file_id};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Files that can be fetched again may take this much.
const CACHE: u64 = 500 * 1024 * 1024;
const DAY: Duration = Duration::from_secs(24 * 3600);

/// What an older version has stored may lack what this one knows: then everything is fetched once more.
const APP: &str = env!("CARGO_PKG_VERSION");

/// So many actions are remembered after the server has done them, see [`Disk::settled`].
const REMEMBERED: i64 = 1000;

pub struct Disk {
    db: Connection,
    dir: PathBuf,
    /// Only one program at a time: another one would clear away files it knows nothing about.
    lock: Option<File>,
}

impl Disk {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir.join("files"))?;
        let lock = File::options().create(true).truncate(false).write(true).open(dir.join("lock"))?;
        // where the system has no such locks, there is none
        if let Err(TryLockError::WouldBlock) = lock.try_lock() {
            return Err("Groschen läuft auf diesem Gerät schon".into());
        }
        for f in std::fs::read_dir(dir.join("files"))?.flatten() {
            // left over from a crash or a full disk
            if f.path().extension().is_some_and(|e| e.to_string_lossy().starts_with("part-")) {
                std::fs::remove_file(f.path()).ok();
            }
        }
        let db = Connection::open(dir.join("groschen.db"))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA fullfsync=ON; PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS receipts(id TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS trips(id TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS ops(n INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, v TEXT NOT NULL, sent INTEGER NOT NULL DEFAULT 0);",
        )?;
        Ok(Self { db, dir: dir.into(), lock: Some(lock) })
    }

    /// Somebody else may open the folder now.
    pub fn release(&mut self) {
        self.lock = None;
    }

    fn json<T: DeserializeOwned + Default>(&self, k: &str) -> Result<T> {
        let v: Option<String> = self.db.query_row("SELECT v FROM meta WHERE k=?1", [k], |r| r.get(0)).optional()?;
        Ok(v.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
    }

    pub fn set_json(&self, k: &str, v: &impl Serialize) -> Result<()> {
        put_json(&self.db, k, v)
    }

    pub fn load(&self) -> Result<Inner> {
        let all = |table: &str| -> Result<Vec<String>> {
            let mut q = self.db.prepare(&format!("SELECT v FROM {table}"))?;
            let rows = q.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(rows)
        };
        let (receipts, trips) = (all("receipts")?, all("trips")?);
        let stored = receipts.len() + trips.len();
        let receipts: BTreeMap<_, _> = receipts.iter().filter_map(|v| serde_json::from_str::<Receipt>(v).ok()).map(|r| (r.id.clone(), r)).collect();
        let trips: BTreeMap<_, _> = trips.iter().filter_map(|v| serde_json::from_str::<Trip>(v).ok()).map(|t| (t.id.clone(), t)).collect();
        if receipts.len() + trips.len() < stored || self.json::<String>("app")? != APP {
            let tx = self.db.unchecked_transaction()?;
            put_json(&tx, "upto", &0)?;
            put_json(&tx, "epoch", &"")?;
            put_json(&tx, "app", &APP)?;
            tx.commit()?;
        }
        let mut q = self.db.prepare("SELECT v, sent FROM ops WHERE sent<2 ORDER BY n")?;
        let (mut ops, mut taken, mut waiting) = (vec![], BTreeSet::new(), BTreeSet::new());
        for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))? {
            let (v, sent) = row?;
            match serde_json::from_str::<Op>(&v) {
                Ok(op) if !waiting.contains(op.action.target()) => ops.push((op, sent)),
                // from a newer version, which will read it again. What came after it for the same receipt would be
                // refused without it and waits as well, and its files stay
                _ => texts(&serde_json::from_str(&v).unwrap_or_default(), &mut |t| {
                    if is_file_id(t) {
                        taken.insert(t.to_string());
                    } else if is_id(t) {
                        waiting.insert(t.to_string());
                    }
                }),
            }
        }
        Ok(Inner {
            server: self.json("server")?,
            me: self.json("me")?,
            epoch: self.json("epoch")?,
            upto: self.json("upto")?,
            seen: self.json("seen")?,
            all: self.json("all")?,
            receipts,
            trips,
            people: self.json("people")?,
            lists: self.json("lists")?,
            rates: self.json("rates")?,
            ops,
            taken,
            failures: self.json("failures")?,
            own_categories: self.json("own_categories")?,
            chats: self.json("chats")?,
            ..Default::default()
        })
    }

    pub fn add_op(&self, op: &Op) -> Result<()> {
        self.db.execute("INSERT INTO ops(id, v) VALUES(?1, ?2)", params![op.id, serde_json::to_string(op)?])?;
        Ok(())
    }

    /// What the server had done and told us so, in order. Needed when it has to go back to a backup, which knows
    /// nothing of the last hours.
    pub fn settled(&self) -> Result<Vec<Op>> {
        let mut q = self.db.prepare("SELECT v FROM ops WHERE sent=2 ORDER BY n")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.iter().filter_map(|v| serde_json::from_str(v).ok()).collect())
    }

    /// Actions nobody wants any more.
    pub fn drop_ops(&mut self, ids: &[String]) -> Result<()> {
        self.write(|tx| ids.iter().try_for_each(|id| tx.execute("DELETE FROM ops WHERE id=?1", [id]).map(|_| ())).map_err(Into::into))
    }

    /// The server has done it.
    pub fn sent(&self, id: &str) -> Result<()> {
        self.db.execute("UPDATE ops SET sent=1 WHERE id=?1", [id])?;
        Ok(())
    }

    /// An action that will not be done as it is, together with the reason: neither without the other. `rest` is what
    /// can still be done of it.
    pub fn give_up(&mut self, id: &str, rest: Option<&Op>, failures: &[Failure]) -> Result<()> {
        self.write(|tx| {
            match rest {
                Some(op) => tx.execute("UPDATE ops SET v=?2 WHERE id=?1", params![id, serde_json::to_string(op)?])?,
                None => tx.execute("DELETE FROM ops WHERE id=?1", [id])?,
            };
            put_json(tx, "failures", &failures)
        })
    }

    /// Writes what came from the server in one go; `f` gets the transaction.
    pub fn write(&mut self, f: impl FnOnce(&Transaction) -> Result<()>) -> Result<()> {
        let tx = self.db.transaction()?;
        f(&tx)?;
        Ok(tx.commit()?)
    }

    pub fn path(&self, id: &str) -> Option<PathBuf> {
        is_file_id(id).then(|| self.dir.join("files").join(id))
    }

    /// For somebody who opens it, which [`Disk::tidy`] goes by.
    pub fn file(&self, id: &str) -> Option<PathBuf> {
        let path = self.path(id)?;
        let m = path.metadata().ok()?;
        // not every system notes down when something was read, and once a day is enough
        if m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|e| e > DAY)) {
            File::options().append(true).open(&path).and_then(|f| f.set_modified(SystemTime::now())).ok();
        }
        Some(path)
    }

    /// Complete or not at all.
    pub fn put_file(&self, id: &str, data: &[u8]) -> Result<PathBuf> {
        let path = self.path(id).ok_or("file name")?;
        if file_id(data) != id {
            return Err("Die Datei ist beschädigt".into());
        }
        // one that was damaged here is replaced
        if std::fs::read(&path).is_ok_and(|old| old == data) {
            return Ok(path);
        }
        let part = path.with_extension(format!("part-{}", groschen_model::new_id()));
        let write = || {
            let mut f = File::create(&part)?;
            std::io::Write::write_all(&mut f, data)?;
            f.sync_all()?;
            std::fs::rename(&part, &path)?;
            // only Unix can, and only there a new name could get lost
            #[cfg(unix)]
            File::open(self.dir.join("files"))?.sync_all()?;
            std::io::Result::Ok(())
        };
        write().inspect_err(|_| _ = std::fs::remove_file(&part))?;
        Ok(path)
    }

    /// Makes room: the files not looked at for the longest time go first, and all that nobody has opened for so many
    /// days. `keep` is not at the server yet.
    pub fn tidy(&self, keep: &BTreeSet<String>, days: Option<u16>) -> Result<()> {
        let oldest = days.and_then(|d| SystemTime::now().checked_sub(DAY * u32::from(d)));
        let mut files = vec![];
        for f in std::fs::read_dir(self.dir.join("files"))? {
            let f = f?;
            let (name, m) = (f.file_name().to_string_lossy().into_owned(), f.metadata()?);
            if !keep.contains(&name) {
                let used = m.accessed().ok().max(m.modified().ok()).ok_or("no times")?;
                files.push((used, m.len(), f.path()));
            }
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.0));
        let mut room = 0;
        for (used, size, path) in files {
            room += size;
            if room > CACHE || oldest.is_some_and(|o| used < o) {
                std::fs::remove_file(path).ok();
            }
        }
        Ok(())
    }

    /// Number and size of the files here, and of those among them that are not in `keep`.
    pub fn room(&self, keep: &BTreeSet<String>) -> Result<(Stored, Stored)> {
        let (mut all, mut free) = (Stored::default(), Stored::default());
        for f in std::fs::read_dir(self.dir.join("files"))? {
            let f = f?;
            let size = f.metadata()?.len();
            let others = if keep.contains(&*f.file_name().to_string_lossy()) { None } else { Some(&mut free) };
            for s in [Some(&mut all), others].into_iter().flatten() {
                s.files += 1;
                s.bytes += size;
            }
        }
        Ok((all, free))
    }

    /// Removes all files but those in `keep`.
    pub fn empty(&self, keep: &BTreeSet<String>) -> Result<()> {
        for f in std::fs::read_dir(self.dir.join("files"))? {
            let f = f?;
            if !keep.contains(&*f.file_name().to_string_lossy()) {
                std::fs::remove_file(f.path())?;
            }
        }
        Ok(())
    }

    pub fn remove<'a>(&self, files: impl Iterator<Item = &'a String>) {
        for p in files.filter_map(|f| self.path(f)) {
            std::fs::remove_file(p).ok();
        }
    }

    /// Everything, for a device that leaves.
    pub fn clear(&mut self) -> Result<()> {
        self.db.execute_batch("BEGIN; DELETE FROM meta; DELETE FROM receipts; DELETE FROM trips; DELETE FROM ops; COMMIT;").inspect_err(|_| _ = self.db.execute_batch("ROLLBACK"))?;
        // needs room, and nothing is left to be seen without it
        self.db.execute_batch("VACUUM").ok();
        std::fs::remove_dir_all(self.dir.join("files")).ok();
        std::fs::create_dir_all(self.dir.join("files"))?;
        Ok(())
    }
}

/// What was sent has come back with the state.
pub fn settle(tx: &Transaction) -> Result<()> {
    tx.execute("UPDATE ops SET sent=2 WHERE sent=1", [])?;
    tx.execute("DELETE FROM ops WHERE sent=2 AND n<=(SELECT max(n) FROM ops)-?1", [REMEMBERED])?;
    Ok(())
}

fn texts(v: &serde_json::Value, f: &mut impl FnMut(&str)) {
    match v {
        serde_json::Value::String(s) => f(s),
        serde_json::Value::Array(a) => a.iter().for_each(|v| texts(v, f)),
        serde_json::Value::Object(o) => o.values().for_each(|v| texts(v, f)),
        _ => {}
    }
}

pub fn put_json(db: &Connection, k: &str, v: &impl Serialize) -> Result<()> {
    db.execute("INSERT INTO meta VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", params![k, serde_json::to_string(v)?])?;
    Ok(())
}
