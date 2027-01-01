//! The database as a whole: a copy for the backup, and what has to happen to one that is played back.

use super::{Result, Store, set_meta};
use groschen_model::{file_id, new_id};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};

const KEY: &str = "server_key";
/// Must not be in a backup that is kept with the same target it opens.
pub(crate) const TARGET: &str = "backup_target";

impl Store {
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Copies the database as it is at this moment, while it is in use. With the server's key, so that the devices
    /// find it again, and without the login for the backup itself.
    pub fn snapshot(&self, to: &Path) -> Result<()> {
        std::fs::remove_file(to).ok();
        let key = std::fs::read(self.dir.join("server.key"))?;
        self.db().execute("VACUUM INTO ?1", [to.to_string_lossy()])?;
        let c = Connection::open(to)?;
        // one file, without others beside it
        c.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA secure_delete=ON;")?;
        c.execute("DELETE FROM meta WHERE k=?1", [TARGET])?;
        set_meta(&c, KEY, &key)?;
        c.close().map_err(|(_, e)| e)?;
        Ok(())
    }

    pub fn file_path(&self, file: &str) -> Option<PathBuf> {
        groschen_model::id::is_file_id(file).then(|| self.path(file))
    }

    /// Files that are not at the target yet, with their sizes, and how many there are in all.
    pub fn unsaved(&self) -> Result<(Vec<(String, u64)>, u64)> {
        self.read(|c| {
            let mut q = c.prepare("SELECT id, size FROM files WHERE id NOT IN (SELECT file FROM saved) ORDER BY added")?;
            let l = q.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?.collect::<rusqlite::Result<_>>()?;
            Ok((l, c.query_row("SELECT count(*) FROM files", [], |r| r.get::<_, i64>(0))? as u64))
        })
    }

    pub fn file_is_saved(&self, file: &str) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO saved VALUES(?1,NULL)", [file])?;
        Ok(())
    }

    /// Files no copy of the database at the target knows any more.
    pub fn outdated(&self, days: i64) -> Result<Vec<String>> {
        let now = self.now();
        self.write(|tx| {
            tx.execute("UPDATE saved SET gone=NULL WHERE file IN (SELECT id FROM files)", [])?;
            tx.execute("UPDATE saved SET gone=?1 WHERE gone IS NULL AND file NOT IN (SELECT id FROM files)", [now])?;
            let l = tx.prepare("SELECT file FROM saved WHERE gone<?1")?.query_map([now - days * 86_400], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(l)
        })
    }

    pub fn forget_saved(&self, file: Option<&str>) -> Result<()> {
        self.db().execute("DELETE FROM saved WHERE ?1 IS NULL OR file=?1", params![file])?;
        Ok(())
    }

    /// Bytes of the originals, their number, and the bytes of the database.
    pub fn room(&self) -> Result<(u64, u64, u64)> {
        let db = self.db();
        let (size, n) = db.query_row("SELECT coalesce(sum(size),0), count(*) FROM files", [], |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)))?;
        let of = |p: &str| db.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, i64>(0));
        Ok((size, n, (of("page_count")? * of("page_size")?) as u64))
    }
}

/// Turns a copy from a backup into a database to go on with, and returns the files it speaks of. Every device starts
/// afresh with it: the numbers it has counted to are from a future that is gone.
pub fn make_valid(db: &Path, dir: &Path) -> Result<Vec<String>> {
    let c = Connection::open(db)?;
    let check: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if check != "ok" {
        return super::invalid("Die Datenbank in der Sicherung ist beschädigt.");
    }
    c.execute_batch("PRAGMA secure_delete=ON;")?;
    c.execute("UPDATE state SET generation=?1", [new_id()])?;
    if let Some(key) = super::meta::<Vec<u8>>(&c, KEY)? {
        let path = dir.join("server.key");
        std::fs::write(&path, key)?;
        #[cfg(unix)]
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        c.execute("DELETE FROM meta WHERE k=?1", [KEY])?;
    }
    c.execute("DELETE FROM incoming", [])?;
    let l = c.prepare("SELECT id FROM files")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(l)
}

impl Store {
    /// Puts a file from a backup in its place. False when it is not the one it should be.
    pub fn put_back(dir: &Path, file: &str, part: &Path) -> Result<bool> {
        if !groschen_model::id::is_file_id(file) || file_id(&std::fs::read(part)?) != file {
            return Ok(false);
        }
        let to = dir.join("files").join(&file[..2]);
        std::fs::create_dir_all(&to)?;
        std::fs::rename(part, to.join(file))?;
        Ok(true)
    }
}
