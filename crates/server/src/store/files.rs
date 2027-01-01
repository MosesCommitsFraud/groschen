//! The originals: never changed, named after their content. They arrive in pieces.

use super::{Result, Refused, Store, Who, invalid, not_allowed, who};
use groschen_link::proto::{ErrorCode, PIECE, pieces};
use groschen_model::id::is_file_id;
use groschen_model::rules::MAX_FILE;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// A receipt with all its files and their pages is asked about at once.
const MAX_ASKED: usize = 11_000;
/// What one person may have half sent.
pub const ROOM: u64 = 10 * 1024 * 1024 * 1024;

pub(super) fn sizes(c: &Connection, file: &str) -> Result<Option<u64>> {
    Ok(c.query_row("SELECT size FROM files WHERE id=?1", [file], |r| r.get::<_, i64>(0)).optional()?.map(|s| s as u64))
}

/// Whether somebody may have this file: they sent it, or it is on a receipt they see. Files that were taken off a
/// receipt are there for admins only.
pub(super) fn held(c: &Connection, w: &Who, file: &str) -> Result<bool> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM uploads WHERE person=?1 AND file=?2)
             OR EXISTS(SELECT 1 FROM receipt_files f JOIN receipts r ON r.id=f.receipt WHERE f.file=?2 AND (?3 OR (r.person=?1 AND f.current)))",
        params![w.person.id, file, w.sees_all()],
        |r| r.get(0),
    )?)
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    // only Unix can, and only there a new name could get lost
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn hash_of(path: &Path) -> std::io::Result<String> {
    let (mut f, mut h, mut buf) = (File::open(path)?, Sha256::new(), vec![0; 256 * 1024]);
    loop {
        match f.read(&mut buf)? {
            0 => return Ok(super::hex(&h.finalize())),
            n => h.update(&buf[..n]),
        }
    }
}

impl Store {
    /// Only for names that were checked with [`is_file_id`].
    pub(super) fn path(&self, file: &str) -> PathBuf {
        self.dir.join("files").join(&file[..2]).join(file)
    }

    pub(super) fn part(&self, person: &str, file: &str) -> PathBuf {
        self.dir.join("incoming").join(format!("{person}-{file}"))
    }

    fn is_here(&self, file: &str, size: u64) -> bool {
        std::fs::metadata(self.path(file)).is_ok_and(|m| m.len() == size)
    }

    /// The pieces this person still has to send; files without any are left out. That somebody else has sent the same
    /// file is not said: then all of it is asked for.
    pub fn missing(&self, device: &str, files: &[(String, u64)]) -> Result<Vec<(String, Vec<u32>)>> {
        if files.len() > MAX_ASKED {
            return Err(Refused(ErrorCode::Limit, "zu viele Dateien".into()));
        }
        self.read(|c| {
            let w = who(c, device)?;
            let (mut out, mut asked) = (vec![], BTreeSet::new());
            for (file, size) in files {
                check(file, *size)?;
                if !asked.insert(file) || held(c, &w, file)? && sizes(c, file)?.is_some_and(|s| self.is_here(file, s)) {
                    continue;
                }
                let have: Option<Vec<u8>> = c.query_row("SELECT have FROM incoming WHERE person=?1 AND file=?2 AND size=?3", params![w.person.id, file, *size as i64], |r| r.get(0)).optional()?;
                let have = have.filter(|_| self.part(&w.person.id, file).exists()).unwrap_or_default();
                let mut left: Vec<u32> = (0..pieces(*size)).filter(|p| have.get(*p as usize) != Some(&1)).collect();
                if left.is_empty() {
                    // stopped between the last piece and the end: one more sets it going again
                    left.push(0);
                }
                out.push((file.clone(), left));
            }
            Ok(out)
        })
    }

    /// Takes one piece. With the last one the file is checked and put in its place, or thrown away.
    pub fn put_piece(&self, device: &str, file: &str, size: u64, piece: u32, data: &[u8]) -> Result<()> {
        check(file, size)?;
        let n = pieces(size);
        let expected = if piece + 1 == n { size - (n as u64 - 1) * PIECE as u64 } else { PIECE as u64 };
        if piece >= n || data.len() as u64 != expected {
            return invalid("Ein Stück der Datei hat die falsche Größe.");
        }
        let _one = self.files.lock().unwrap_or_else(|e| e.into_inner());
        let now = self.now();
        let (person, mut have) = self.read(|c| {
            let w = who(c, device)?;
            if held(c, &w, file)? && sizes(c, file)?.is_some_and(|s| self.is_here(file, s)) {
                return Ok((w.person.id, None));
            }
            let room: i64 = c.query_row("SELECT coalesce(sum(size),0) FROM incoming WHERE person=?1 AND file<>?2", [&w.person.id, file], |r| r.get(0))?;
            if room as u64 + size > ROOM {
                return Err(Refused(ErrorCode::Limit, "zu viele angefangene Dateien".into()));
            }
            let have: Option<Vec<u8>> = c.query_row("SELECT have FROM incoming WHERE person=?1 AND file=?2 AND size=?3", params![w.person.id, file, size as i64], |r| r.get(0)).optional()?;
            Ok((w.person.id, Some(have.unwrap_or_default())))
        })?;
        let Some(have) = &mut have else { return Ok(()) };
        let part = self.part(&person, file);
        if have.is_empty() || !part.exists() {
            *have = vec![0; n as usize];
            File::create(&part)?;
        }
        let mut f = File::options().write(true).open(&part)?;
        f.seek(SeekFrom::Start(piece as u64 * PIECE as u64))?;
        f.write_all(data)?;
        // first on the disk, then in the books
        f.sync_data()?;
        have[piece as usize] = 1;
        self.write(|tx| {
            tx.execute(
                "INSERT INTO incoming VALUES(?1,?2,?3,?4,?5) ON CONFLICT DO UPDATE SET size=?3, have=?4, at=?5",
                params![person, file, size as i64, &have[..], now],
            )?;
            Ok(())
        })?;
        if have.contains(&0) {
            return Ok(());
        }
        drop(f);
        let right = std::fs::metadata(&part)?.len() == size && hash_of(&part)? == file;
        if right {
            let path = self.path(file);
            if self.is_here(file, size) {
                std::fs::remove_file(&part)?;
            } else {
                let dir = path.parent().expect("has a folder");
                std::fs::create_dir_all(dir)?;
                std::fs::rename(&part, &path)?;
                sync_dir(dir)?;
                sync_dir(&self.dir.join("files"))?;
            }
        } else {
            std::fs::remove_file(&part).ok();
        }
        self.write(|tx| {
            tx.execute("DELETE FROM incoming WHERE person=?1 AND file=?2", [&person, file])?;
            if right {
                tx.execute("INSERT OR IGNORE INTO files VALUES(?1,?2,?3)", params![file, size as i64, now])?;
                tx.execute("INSERT INTO uploads VALUES(?1,?2,?3) ON CONFLICT DO UPDATE SET at=?3", params![person, file, now])?;
            }
            Ok(())
        })?;
        if right { Ok(()) } else { invalid("Die Datei ist beschädigt angekommen.") }
    }

    /// One piece and the size of the whole file. Whether it is not there or not for this person is not said.
    pub fn piece(&self, device: &str, file: &str, piece: u32) -> Result<(u64, Vec<u8>)> {
        let size = self.read(|c| {
            let w = who(c, device)?;
            if !is_file_id(file) || !held(c, &w, file)? {
                return not_allowed();
            }
            sizes(c, file)?.ok_or(Refused(ErrorCode::NotAllowed, String::new()))
        })?;
        if piece >= pieces(size) {
            return invalid("So viele Stücke hat die Datei nicht.");
        }
        let mut f = File::open(self.path(file))?;
        f.seek(SeekFrom::Start(piece as u64 * PIECE as u64))?;
        let mut data = vec![];
        f.take(PIECE as u64).read_to_end(&mut data)?;
        Ok((size, data))
    }

    /// For the AI and the backup.
    pub fn load(&self, file: &str) -> Option<Vec<u8>> {
        is_file_id(file).then(|| std::fs::read(self.path(file)).ok()).flatten()
    }
}

fn check(file: &str, size: u64) -> Result<()> {
    if !is_file_id(file) || size == 0 || size > MAX_FILE { invalid("Die Datei ist leer oder zu groß.") } else { Ok(()) }
}
