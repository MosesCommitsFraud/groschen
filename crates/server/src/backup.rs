//! The nightly backup to a second place: an S3-compatible bucket or a WebDAV folder.
//!
//! Originals never change, so each is sent once. Of the database there is a whole copy for every day. The copy goes
//! last: whatever it speaks of is already there.

use crate::server::{Server, log};
use crate::store::{OPERATOR, Store, local_date};
use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, NaiveDate, Timelike, Utc};
use groschen_link::ai::http_client;
use groschen_model::{file_id, new_id};
use reqwest::{Client, Method, Response, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, Weak};
use std::time::Duration;

/// Copies of the database that are kept.
const COPIES: usize = 30;
/// After this hour (UTC) the day's backup is due: at night in Germany.
const HOUR: u32 = 1;
const TIMEOUT: Duration = Duration::from_secs(1800);
const MARK: &str = "groschen.txt";

const TARGET: &str = "backup_target";
const STATUS: &str = "backup_status";
const WANTED: &str = "backup_wanted";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Webdav,
    S3,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Target {
    pub kind: Kind,
    /// The folder for WebDAV, the address of the service for S3.
    pub url: String,
    /// S3 only.
    pub bucket: String,
    pub region: String,
    /// Inside the bucket.
    pub folder: String,
    /// Name, or access key.
    pub user: String,
    pub secret: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    /// Of the last one that worked.
    pub done: Option<i64>,
    /// Of the last try.
    pub tried: Option<i64>,
    /// Why the last try failed.
    pub problem: String,
    pub files: u64,
}

impl Target {
    pub fn check(&self) -> Result<()> {
        let url = reqwest::Url::parse(&self.url).ok().filter(|u| matches!(u.scheme(), "http" | "https") && u.has_host());
        let Some(url) = url else { bail!("Die Adresse muss mit https:// beginnen.") };
        if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
            bail!("Name und Passwort gehören nicht in die Adresse.");
        }
        if self.kind == Kind::S3 {
            let plain = |s: &str, more: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c));
            if self.bucket.is_empty() || !plain(&self.bucket, ".-_") {
                bail!("Der Bucket fehlt oder enthält ungültige Zeichen.");
            }
            if !plain(&self.folder, "._-/") || self.folder.split('/').any(|p| p == "..") || !plain(&self.region, "-") {
                bail!("Ordner und Region dürfen nur Buchstaben, Ziffern und Striche enthalten.");
            }
            if self.user.is_empty() || self.secret.is_empty() {
                bail!("Der Zugangsschlüssel fehlt.");
            }
        }
        Ok(())
    }

    /// Whether the files of one are also those of the other.
    fn same_place(&self, o: &Target) -> bool {
        (self.kind, self.url.trim_end_matches('/'), &self.bucket, self.folder.trim_matches('/')) == (o.kind, o.url.trim_end_matches('/'), &o.bucket, o.folder.trim_matches('/'))
    }
}

/// The target entered on the page, else the one from the settings.
pub fn target(store: &Store, preset: Option<&Target>) -> Result<Option<Target>> {
    Ok(store.meta::<Option<Target>>(TARGET)?.flatten().or_else(|| preset.cloned()))
}

/// None: no backup any more. What is at the target stays there. An empty secret keeps the one that is set, but only for
/// the same place: otherwise it could be sent to somebody else's server.
pub fn set_target(store: &Store, new: Option<Target>) -> Result<()> {
    let old: Option<Target> = store.meta::<Option<Target>>(TARGET)?.flatten();
    let new = match new {
        None => None,
        Some(mut t) => {
            (t.url, t.folder) = (t.url.trim().trim_end_matches('/').to_string(), t.folder.trim().trim_matches('/').to_string());
            (t.bucket, t.region, t.user) = (t.bucket.trim().into(), t.region.trim().into(), t.user.trim().into());
            if t.secret.is_empty()
                && let Some(o) = &old
                && t.same_place(o)
                && t.user == o.user
            {
                t.secret = o.secret.clone();
            }
            t.check()?;
            Some(t)
        }
    };
    if !matches!((&old, &new), (Some(a), Some(b)) if a.same_place(b)) {
        store.forget_saved(None)?;
        store.set_meta(STATUS, &Status::default())?;
    }
    let place = |t: &Option<Target>| t.as_ref().map(|t| format!("{} {}", t.url, t.bucket).trim().to_string()).unwrap_or_default();
    store.note("backup", OPERATOR, "Sicherungsziel", &place(&old), &place(&new))?;
    store.set_meta(TARGET, &new)?;
    Ok(())
}

pub fn status(store: &Store) -> Result<Status> {
    Ok(store.meta(STATUS)?.unwrap_or_default())
}

/// The server that runs picks it up within seconds, also when somebody asks from another process.
pub fn ask_for_one(store: &Store) -> Result<()> {
    Ok(store.set_meta(WANTED, &true)?)
}

pub fn is_wanted(store: &Store) -> Result<bool> {
    Ok(store.meta(WANTED)?.unwrap_or(false))
}

// ---- the other side

struct Remote {
    target: Target,
    base: String,
    http: Client,
    /// Folders known to be there.
    folders: Mutex<BTreeSet<String>>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn hmac(key: &[u8], text: &str) -> [u8; 32] {
    let mut k = [0; 64];
    if key.len() > 64 { k[..32].copy_from_slice(&Sha256::digest(key)) } else { k[..key.len()].copy_from_slice(key) }
    let inner = Sha256::new().chain_update(k.map(|b| b ^ 0x36)).chain_update(text).finalize();
    Sha256::new().chain_update(k.map(|b| b ^ 0x5c)).chain_update(inner).finalize().into()
}

/// The `Authorization` of a request to S3 (Signature Version 4). `headers`: lower case, sorted, and all of them.
fn sign(t: &Target, method: &str, path: &str, query: &str, headers: &[(&str, &str)], content: &str, at: DateTime<Utc>) -> String {
    let (day, time) = (at.format("%Y%m%d").to_string(), at.format("%Y%m%dT%H%M%SZ").to_string());
    let names = headers.iter().map(|h| h.0).collect::<Vec<_>>().join(";");
    let lines: String = headers.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let request = format!("{method}\n{path}\n{query}\n{lines}\n{names}\n{content}");
    let region = if t.region.is_empty() { "us-east-1" } else { &t.region };
    let scope = format!("{day}/{region}/s3/aws4_request");
    let text = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{}", file_id(request.as_bytes()));
    let key = ["s3", "aws4_request"].iter().fold(hmac(&hmac(format!("AWS4{}", t.secret).as_bytes(), &day), region), |k, p| hmac(&k, p));
    format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={names}, Signature={}", t.user, hex(&hmac(&key, &text)))
}

impl Remote {
    async fn new(target: Target, ca_cert: &str) -> Result<Self> {
        target.check()?;
        let mut base = target.url.trim_end_matches('/').to_string();
        if target.kind == Kind::S3 {
            base = format!("{base}/{}", target.bucket);
            if !target.folder.is_empty() {
                base = format!("{base}/{}", target.folder);
            }
        }
        let http = http_client(&base, ca_cert, TIMEOUT).await.map_err(anyhow::Error::msg)?;
        Ok(Self { target, base, http, folders: Mutex::default() })
    }

    /// `content`: the hash of the body, which S3 wants signed.
    async fn send(&self, method: &str, url: &str, content: &str, body: Option<(reqwest::Body, u64)>, depth: bool) -> Result<Response> {
        let url = reqwest::Url::parse(url)?;
        let mut r = self.http.request(Method::from_bytes(method.as_bytes())?, url.clone());
        match self.target.kind {
            Kind::Webdav => {
                if !self.target.user.is_empty() {
                    r = r.basic_auth(&self.target.user, Some(&self.target.secret));
                }
                if depth {
                    r = r.header("depth", "1");
                }
            }
            Kind::S3 => {
                let at = Utc::now();
                let time = at.format("%Y%m%dT%H%M%SZ").to_string();
                let host = match url.port() {
                    Some(p) => format!("{}:{p}", url.host_str().unwrap_or_default()),
                    None => url.host_str().unwrap_or_default().to_string(),
                };
                let headers = [("host", host.as_str()), ("x-amz-content-sha256", content), ("x-amz-date", time.as_str())];
                r = r.header("authorization", sign(&self.target, method, url.path(), url.query().unwrap_or(""), &headers, content, at));
                r = r.header("x-amz-content-sha256", content).header("x-amz-date", &time);
            }
        }
        if let Some((b, size)) = body {
            r = r.header("content-length", size).body(b);
        }
        r.send().await.map_err(|e| {
            let mut c: &dyn std::error::Error = &e;
            while let Some(s) = c.source() {
                c = s;
            }
            anyhow!("Das Sicherungsziel ist nicht erreichbar ({c}).")
        })
    }

    fn fail<T>(r: &Response, what: &str) -> Result<T> {
        Err(match r.status().as_u16() {
            401 | 403 => anyhow!("Das Sicherungsziel lehnt den Zugang ab (HTTP {}).", r.status().as_u16()),
            413 | 507 => anyhow!("Am Sicherungsziel ist nicht genug Platz."),
            n => anyhow!("Das Sicherungsziel meldet HTTP {n} ({what})."),
        })
    }

    /// WebDAV has folders, and they do not come by themselves.
    async fn folder(&self, name: &str) -> Result<()> {
        if self.target.kind == Kind::S3 || self.folders.lock().unwrap_or_else(|e| e.into_inner()).contains(name) {
            return Ok(());
        }
        let r = self.send("MKCOL", &format!("{}/{name}", self.base), "", None, false).await?;
        // 405: it is there already
        if !r.status().is_success() && r.status() != StatusCode::METHOD_NOT_ALLOWED {
            return Self::fail(&r, "Ordner anlegen");
        }
        self.folders.lock().unwrap_or_else(|e| e.into_inner()).insert(name.into());
        Ok(())
    }

    async fn put(&self, name: &str, from: &Path, hash: &str) -> Result<()> {
        let parts: Vec<_> = name.split('/').collect();
        for i in 1..parts.len() {
            self.folder(&parts[..i].join("/")).await?;
        }
        let f = tokio::fs::File::open(from).await?;
        let size = f.metadata().await?.len();
        let r = self.send("PUT", &format!("{}/{name}", self.base), hash, Some((f.into(), size)), false).await?;
        if r.status().is_success() { Ok(()) } else { Self::fail(&r, "Schreiben") }
    }

    /// None when it is not there.
    async fn size(&self, name: &str) -> Result<Option<u64>> {
        let r = self.send("HEAD", &format!("{}/{name}", self.base), &file_id(b""), None, false).await?;
        match r.status() {
            StatusCode::NOT_FOUND => Ok(None),
            s if s.is_success() => Ok(r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok())),
            _ => Self::fail(&r, "Nachsehen"),
        }
    }

    async fn get(&self, name: &str, to: &Path) -> Result<bool> {
        let mut r = self.send("GET", &format!("{}/{name}", self.base), &file_id(b""), None, false).await?;
        if r.status() == StatusCode::NOT_FOUND {
            return Ok(false);
        }
        if !r.status().is_success() {
            return Self::fail(&r, "Lesen");
        }
        let mut f = tokio::fs::File::create(to).await?;
        while let Some(c) = r.chunk().await? {
            tokio::io::AsyncWriteExt::write_all(&mut f, &c).await?;
        }
        f.sync_all().await?;
        Ok(true)
    }

    async fn delete(&self, name: &str) -> Result<()> {
        let r = self.send("DELETE", &format!("{}/{name}", self.base), &file_id(b""), None, false).await?;
        if r.status().is_success() || r.status() == StatusCode::NOT_FOUND { Ok(()) } else { Self::fail(&r, "Löschen") }
    }

    /// The days there are copies of, oldest first.
    async fn copies(&self) -> Result<Vec<NaiveDate>> {
        let r = match self.target.kind {
            Kind::Webdav => self.send("PROPFIND", &format!("{}/db/", self.base), "", None, true).await?,
            Kind::S3 => {
                let t = &self.target;
                let prefix = if t.folder.is_empty() { "db/".into() } else { format!("{}/db/", t.folder) };
                let url = format!("{}/{}?list-type=2&prefix={}", t.url.trim_end_matches('/'), t.bucket, prefix.replace('/', "%2F"));
                self.send("GET", &url, &file_id(b""), None, false).await?
            }
        };
        if r.status() == StatusCode::NOT_FOUND {
            return Ok(vec![]);
        }
        if !r.status().is_success() {
            return Self::fail(&r, "Auflisten");
        }
        // both answer in XML of different kinds; the names are easy to tell
        let text = r.text().await?;
        let days: BTreeSet<NaiveDate> = text.match_indices(".db").filter_map(|(i, _)| text.get(i.checked_sub(10)?..i)?.parse().ok()).collect();
        Ok(days.into_iter().collect())
    }
}

fn copy_name(day: NaiveDate) -> String {
    format!("db/{day}.db")
}

// ---- backing up

/// A file that goes away whatever happens.
struct Temp(std::path::PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

/// Backs up once. Goes on where the last one stopped.
pub async fn run(store: &Store, target: Target, ca_cert: &str) -> Result<()> {
    let result = copy(store, target, ca_cert).await;
    let (now, mut s) = (store.now(), status(store)?);
    s.tried = Some(now);
    match &result {
        Ok(files) => (s.done, s.files, s.problem) = (Some(now), *files, String::new()),
        Err(e) => s.problem = e.to_string(),
    }
    store.set_meta(STATUS, &s)?;
    result.map(|_| ())
}

async fn copy(store: &Store, target: Target, ca_cert: &str) -> Result<u64> {
    let r = Remote::new(target, ca_cert).await?;
    // a place that was emptied or changed behind our back gets everything again
    if r.size(MARK).await?.is_none() {
        store.forget_saved(None)?;
    }
    let db = Temp(store.dir().join("backup.tmp"));
    store.snapshot(&db.0)?;
    let (files, all) = store.unsaved()?;
    let mut lost = 0;
    for (f, size) in files {
        let Some(path) = store.file_path(&f).filter(|p| p.exists()) else {
            lost += 1;
            continue;
        };
        let name = format!("files/{}/{f}", &f[..2]);
        if r.size(&name).await? != Some(size) {
            r.put(&name, &path, &f).await?;
        }
        store.file_is_saved(&f)?;
    }
    let hash = hash_of(&db.0).await?;
    r.put(&copy_name(local_date(store.now())), &db.0, &hash).await?;
    let mark = Temp(store.dir().join("backup-mark.tmp"));
    let text = "Sicherung von Groschen. Zurückspielen mit: groschen-server restore\n";
    tokio::fs::write(&mark.0, text).await?;
    r.put(MARK, &mark.0, &file_id(text.as_bytes())).await?;
    let days = r.copies().await?;
    for d in &days[..days.len().saturating_sub(COPIES)] {
        r.delete(&copy_name(*d)).await?;
    }
    for f in store.outdated(COPIES as i64 + 1)? {
        r.delete(&format!("files/{}/{f}", &f[..2])).await?;
        store.forget_saved(Some(&f))?;
    }
    if lost > 0 {
        bail!("{lost} Dateien fehlen auf dem Server selbst und sind nicht in der Sicherung.");
    }
    Ok(all)
}

async fn hash_of(path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    Ok(tokio::task::spawn_blocking(move || -> std::io::Result<String> {
        let (mut f, mut h) = (std::fs::File::open(path)?, Sha256::new());
        std::io::copy(&mut f, &mut h)?;
        Ok(hex(&h.finalize()))
    })
    .await??)
}

/// Backs up every night, and when somebody asks for it. After a failure once an hour.
pub async fn nightly(server: Weak<Server>) {
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let Some(s) = server.upgrade() else { return };
        match due(&s.store) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(e) => {
                log(format_args!("backup: {e:#}"));
                continue;
            }
        }
        s.store.set_meta(WANTED, &false).ok();
        let Ok(Some(t)) = target(&s.store, s.config.backup.as_ref()) else { continue };
        let started = std::time::Instant::now();
        match run(&s.store, t, &s.config.ai.ca_cert).await {
            Ok(()) => log(format_args!("backup ok {} ms", started.elapsed().as_millis())),
            Err(e) => log(format_args!("backup failed: {e:#}")),
        }
    }
}

fn due(store: &Store) -> Result<bool> {
    if is_wanted(store)? {
        return Ok(true);
    }
    let (s, now) = (status(store)?, DateTime::from_timestamp(store.now(), 0).unwrap_or_default());
    // the night a moment belongs to
    let night = |t: DateTime<Utc>| (t - chrono::TimeDelta::hours(HOUR as i64)).date_naive();
    let done = s.done.and_then(|t| DateTime::from_timestamp(t, 0)).is_some_and(|t| night(t) >= night(now));
    let just_tried = s.tried.is_some_and(|t| now.timestamp() - t < 3600);
    // the very first one does not wait for the night
    let time = s.done.is_none() || now.hour() >= HOUR;
    Ok(!done && !just_tried && time)
}

// ---- playing back

/// Plays a backup back into an empty data folder, or beside what is there with `replace`. Returns its day, the number
/// of files and those that are missing.
pub async fn restore(dir: &Path, target: Target, ca_cert: &str, day: Option<NaiveDate>, replace: bool) -> Result<(NaiveDate, usize, Vec<String>)> {
    std::fs::create_dir_all(dir)?;
    let old: Vec<_> = ["groschen.db", "groschen.db-wal", "groschen.db-shm", "server.key"].into_iter().filter(|f| dir.join(f).exists()).collect();
    if old.contains(&"groschen.db") && !replace {
        bail!("Hier liegt schon eine Datenbank. Mit --replace wird sie beiseitegelegt.");
    }
    let r = Remote::new(target, ca_cert).await?;
    let days = r.copies().await?;
    let day = match day {
        Some(d) if days.contains(&d) => d,
        Some(d) => bail!("Vom {d} gibt es keine Sicherung. Es gibt: {}", days.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(", ")),
        None => *days.last().context("An diesem Ort liegt keine Sicherung.")?,
    };
    // everything beside the old one first; it is only moved once the new one is complete
    let stage = dir.join(format!("restore-{}", new_id()));
    std::fs::create_dir_all(&stage)?;
    let result = async {
        let db = stage.join("groschen.db");
        if !r.get(&copy_name(day), &db).await? {
            bail!("Die Sicherung vom {day} ist nicht mehr da.");
        }
        let files = crate::store::make_valid(&db, &stage)?;
        let mut missing = vec![];
        for f in &files {
            if !groschen_model::id::is_file_id(f) {
                continue;
            }
            let here = dir.join("files").join(&f[..2]).join(f);
            let p = here.clone();
            if tokio::task::spawn_blocking(move || std::fs::read(&p).is_ok_and(|d| file_id(&d) == *p.file_name().unwrap_or_default().to_string_lossy())).await? {
                continue;
            }
            let part = stage.join("part");
            if !(r.get(&format!("files/{}/{f}", &f[..2]), &part).await? && Store::put_back(dir, f, &part)?) {
                missing.push(f.clone());
            }
        }
        Ok((files.len(), missing))
    }
    .await;
    let (n, missing) = match result {
        Ok(x) => x,
        Err(e) => {
            std::fs::remove_dir_all(&stage).ok();
            return Err(e);
        }
    };
    if !old.is_empty() {
        let aside = dir.join(format!("before-restore-{}", Utc::now().format("%Y%m%d-%H%M%S")));
        std::fs::create_dir_all(&aside)?;
        for f in old {
            std::fs::rename(dir.join(f), aside.join(f))?;
        }
    }
    for f in ["server.key", "groschen.db"] {
        if stage.join(f).exists() {
            std::fs::rename(stage.join(f), dir.join(f))?;
        }
    }
    std::fs::remove_dir_all(&stage).ok();
    Ok((day, n, missing))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from Amazon's documentation.
    #[test]
    fn signature() {
        let t = Target { kind: Kind::S3, user: concat!("AKIA", "IOSFODNN7EXAMPLE").into(), secret: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(), ..Default::default() };
        let at = DateTime::parse_from_rfc3339("2013-05-24T00:00:00Z").unwrap().to_utc();
        let empty = file_id(b"");
        let headers = [("host", "examplebucket.s3.amazonaws.com"), ("range", "bytes=0-9"), ("x-amz-content-sha256", &empty), ("x-amz-date", "20130524T000000Z")];
        let s = sign(&t, "GET", "/test.txt", "", &headers, &empty, at);
        assert!(s.ends_with("Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"), "{s}");
    }

    #[test]
    fn targets() {
        let t = |url: &str| Target { url: url.into(), ..Default::default() };
        assert!(t("https://nas.example/dav").check().is_ok());
        for bad in ["nas.example", "ftp://x", "https://a:b@nas.example", "https://nas.example/?x=1", ""] {
            assert!(t(bad).check().is_err(), "{bad}");
        }
        let s3 = Target { kind: Kind::S3, bucket: "belege".into(), user: "u".into(), secret: "s".into(), ..t("https://s3.example") };
        assert!(s3.check().is_ok() && Target { folder: "../x".into(), ..s3.clone() }.check().is_err() && Target { bucket: "a/b".into(), ..s3 }.check().is_err());
    }
}
