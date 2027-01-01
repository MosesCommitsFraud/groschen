//! What is kept on the device: a database next to a folder with files.

use crate::Inner;
use groschen_model::id::is_file_id;
use groschen_model::{Op, Receipt, Trip, file_id};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Files that can be fetched again may take this much.
const CACHE: u64 = 500 * 1024 * 1024;

pub struct Disk {
    db: Connection,
    dir: PathBuf,
}

impl Disk {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir.join("files"))?;
        let db = Connection::open(dir.join("groschen.db"))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS receipts(id TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS trips(id TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS ops(n INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, v TEXT NOT NULL, sent INTEGER NOT NULL DEFAULT 0);",
        )?;
        Ok(Self { db, dir: dir.into() })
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
        let receipts = all("receipts")?.iter().filter_map(|v| serde_json::from_str::<Receipt>(v).ok()).map(|r| (r.id.clone(), r)).collect();
        let trips = all("trips")?.iter().filter_map(|v| serde_json::from_str::<Trip>(v).ok()).map(|t| (t.id.clone(), t)).collect();
        let mut q = self.db.prepare("SELECT v, sent FROM ops ORDER BY n")?;
        let mut ops = vec![];
        for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))? {
            let (v, sent) = row?;
            ops.push((serde_json::from_str::<Op>(&v)?, sent));
        }
        Ok(Inner {
            server: self.json("server")?,
            me: self.json("me")?,
            epoch: self.json("epoch")?,
            upto: self.json("upto")?,
            all: self.json("all")?,
            receipts,
            trips,
            people: self.json("people")?,
            lists: self.json("lists")?,
            rates: self.json("rates")?,
            ops,
            failures: self.json("failures")?,
            ..Default::default()
        })
    }

    pub fn add_op(&self, op: &Op) -> Result<()> {
        self.db.execute("INSERT INTO ops(id, v) VALUES(?1, ?2)", params![op.id, serde_json::to_string(op)?])?;
        Ok(())
    }

    /// The server has done these.
    pub fn sent(&self, ids: &[String]) -> Result<()> {
        for id in ids {
            self.db.execute("UPDATE ops SET sent=1 WHERE id=?1", [id])?;
        }
        Ok(())
    }

    pub fn drop_op(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM ops WHERE id=?1", [id])?;
        Ok(())
    }

    /// Writes what came from the server in one go; `f` gets the transaction.
    pub fn write(&mut self, f: impl FnOnce(&Transaction) -> Result<()>) -> Result<()> {
        let tx = self.db.transaction()?;
        f(&tx)?;
        Ok(tx.commit()?)
    }

    fn path(&self, id: &str) -> Option<PathBuf> {
        is_file_id(id).then(|| self.dir.join("files").join(id))
    }

    pub fn file(&self, id: &str) -> Option<PathBuf> {
        self.path(id).filter(|p| p.exists())
    }

    /// Complete or not at all.
    pub fn put_file(&self, id: &str, data: &[u8]) -> Result<PathBuf> {
        let path = self.path(id).ok_or("file name")?;
        if file_id(data) != id {
            return Err("Die Datei ist beschädigt".into());
        }
        if !path.exists() {
            let part = path.with_extension(format!("part-{}", groschen_model::new_id()));
            let mut f = std::fs::File::create(&part)?;
            std::io::Write::write_all(&mut f, data)?;
            f.sync_all()?;
            std::fs::rename(&part, &path)?;
        }
        Ok(path)
    }

    /// Makes room: the files not looked at for the longest time go first. `keep` is not at the server yet.
    pub fn tidy(&self, keep: &BTreeSet<String>) -> Result<()> {
        let mut files = vec![];
        for f in std::fs::read_dir(self.dir.join("files"))? {
            let f = f?;
            let (name, m) = (f.file_name().to_string_lossy().into_owned(), f.metadata()?);
            if !keep.contains(&name) {
                files.push((m.accessed().or(m.modified())?, m.len(), f.path()));
            }
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.0));
        let mut room = 0;
        for (_, size, path) in files {
            room += size;
            if room > CACHE {
                std::fs::remove_file(path).ok();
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
        self.db.execute_batch("DELETE FROM meta; DELETE FROM receipts; DELETE FROM trips; DELETE FROM ops; VACUUM;")?;
        std::fs::remove_dir_all(self.dir.join("files")).ok();
        std::fs::create_dir_all(self.dir.join("files"))?;
        Ok(())
    }
}

pub fn put_json(db: &Connection, k: &str, v: &impl Serialize) -> Result<()> {
    db.execute("INSERT INTO meta VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", params![k, serde_json::to_string(v)?])?;
    Ok(())
}
