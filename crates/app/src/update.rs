//! New versions, from the releases of the public repository. Looked for now and then, loaded without a word, and
//! installed when the person says so: the installer waits for the app to end and starts it again.

use crate::desk::Desk;
use gpui_kit::*;
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

const RELEASES: &str = "https://api.github.com/repos/MosesCommitsFraud/groschen/releases?per_page=30";
const FILES: &str = "https://github.com/MosesCommitsFraud/groschen/releases/download/";
/// Far more than the installer ever has.
const LARGEST: u64 = 500 << 20;
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Update {
    #[default]
    None,
    Looking,
    Loading(String),
    Ready(Offer, PathBuf),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: String,
    url: String,
    sha256: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// "sha256:…", worked out by GitHub when the file was uploaded.
    #[serde(default)]
    digest: Option<String>,
}

fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

/// The newest release above `current` with an installer. Name and address have to be exactly what our releases have.
fn newest(releases: Vec<Release>, current: &str, files: &str) -> Option<Offer> {
    let now = version(current)?;
    releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let v = version(&r.tag_name).filter(|v| *v > now)?;
            let name = v.map(|n| n.to_string()).join(".");
            let file = format!("Groschen-Setup-{name}.exe");
            let a = r.assets.into_iter().find(|a| a.name == file)?;
            let sha256 = a.digest?.strip_prefix("sha256:").filter(|d| d.len() == 64)?.to_lowercase();
            (a.browser_download_url == format!("{files}v{name}/{file}")).then_some((v, Offer { version: name, url: a.browser_download_url, sha256 }))
        })
        .max_by_key(|(v, _)| *v)
        .map(|(_, o)| o)
}

fn http() -> Result<reqwest::Client, String> {
    groschen_client::link::net::init_tls();
    reqwest::Client::builder().user_agent("Groschen").connect_timeout(Duration::from_secs(20)).read_timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())
}

fn unreachable(_: reqwest::Error) -> String {
    "GitHub ist nicht erreichbar.".into()
}

async fn look(releases: &str, files: &str, current: &str) -> Result<Option<Offer>, String> {
    let r = http()?.get(releases).header("Accept", "application/vnd.github+json").send().await.map_err(unreachable)?;
    if !r.status().is_success() {
        return Err(format!("GitHub antwortet nicht wie erwartet ({}).", r.status().as_u16()));
    }
    let all: Vec<Release> = r.json().await.map_err(|_| "Die Antwort von GitHub ist unlesbar.")?;
    Ok(newest(all, current, files))
}

fn sum_of(file: &Path) -> std::io::Result<String> {
    let mut h = Sha256::new();
    std::io::copy(&mut std::fs::File::open(file)?, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Nothing but a file with the right sum ever gets the name that is started.
async fn load(o: &Offer, dir: &Path) -> Result<PathBuf, String> {
    use std::io::Write as _;
    let disk = |e: std::io::Error| format!("Das Update lässt sich nicht speichern ({e}).");
    let to = dir.join(format!("Groschen-Setup-{}.exe", o.version));
    if sum_of(&to).is_ok_and(|s| s == o.sha256) {
        return Ok(to);
    }
    // older ones are of no use any more
    std::fs::remove_dir_all(dir).ok();
    std::fs::create_dir_all(dir).map_err(disk)?;
    let part = dir.join("teil");
    let mut r = http()?.get(&o.url).send().await.and_then(|r| r.error_for_status()).map_err(unreachable)?;
    let mut out = std::fs::File::create(&part).map_err(disk)?;
    let mut n = 0;
    while let Some(b) = r.chunk().await.map_err(unreachable)? {
        n += b.len() as u64;
        if n > LARGEST {
            return Err("Das Update ist größer als erwartet.".into());
        }
        out.write_all(&b).map_err(disk)?;
    }
    out.sync_all().map_err(disk)?;
    drop(out);
    if sum_of(&part).map_err(disk)? != o.sha256 {
        std::fs::remove_file(&part).ok();
        return Err("Das Update ist beschädigt angekommen.".into());
    }
    std::fs::rename(&part, &to).map_err(disk)?;
    Ok(to)
}

/// On a thread of its own, because the HTTP client wants its own kind of runtime.
async fn apart<T: Send + 'static, F: Future<Output = Result<T, String>>>(f: impl FnOnce() -> F + Send + 'static) -> Result<T, String> {
    let (tx, rx) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let done = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string()).and_then(|r| r.block_on(f()));
        tx.send(done).ok();
    });
    rx.await.unwrap_or_else(|_| Err("Die Suche nach Updates ist abgebrochen.".into()))
}

/// Only what our installer has put there can be replaced by it.
pub fn is_installed() -> bool {
    cfg!(windows) && std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("Deinstallieren.exe").is_file())).unwrap_or(false)
}

fn start(installer: &Path) -> std::io::Result<()> {
    let mut c = std::process::Command::new(installer);
    c.args(["/S", "--updated", "--force-run"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: it outlives the app
        c.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    c.spawn().map(drop)
}

impl Desk {
    pub fn watch_updates(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.client.is_demo() || !is_installed() {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            // the start belongs to the receipts
            cx.background_executor().timer(Duration::from_secs(10)).await;
            while this
                .update_in(cx, |this, w, cx| {
                    if this.prefs.auto_update {
                        this.look_for_update(w, cx);
                    }
                })
                .is_ok()
            {
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    pub fn look_for_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.update, Update::Looking | Update::Loading(_)) {
            return;
        }
        let before = std::mem::replace(&mut self.update, Update::Looking);
        cx.notify();
        let dir = crate::prefs::home().join("update");
        cx.spawn_in(window, async move |this, cx| {
            let set = |u: Update, cx: &mut AsyncWindowContext| {
                this.update(cx, |this, cx| {
                    this.update = u;
                    cx.notify();
                })
                .ok()
            };
            let offer = match apart(|| look(RELEASES, FILES, env!("CARGO_PKG_VERSION"))).await {
                Ok(Some(o)) => o,
                Ok(None) => return set(Update::None, cx),
                // what is loaded already stays good
                Err(_) if matches!(before, Update::Ready(..)) => return set(before, cx),
                Err(e) => return set(Update::Failed(e), cx),
            };
            set(Update::Loading(offer.version.clone()), cx);
            let o = offer.clone();
            match apart(move || async move { load(&o, &dir).await }).await {
                Ok(p) => set(Update::Ready(offer, p), cx),
                Err(e) => set(Update::Failed(e), cx),
            }
        })
        .detach();
    }

    /// Ends the app; the installer starts the new one.
    pub fn install_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Update::Ready(o, file) = &self.update else { return };
        // it lay in a folder that other programs of this person can write to
        let good = sum_of(file).is_ok_and(|s| s == o.sha256);
        match if good { start(file).map_err(|e| e.to_string()) } else { Err("Datei verändert".into()) } {
            Ok(()) => {
                self.close(window, cx);
                cx.quit();
            }
            Err(e) => {
                self.update = Update::None;
                self.say(format!("Das Update lässt sich nicht starten ({e})."), cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead as _, Write as _};

    fn release(v: &str, base: &str, sum: &str) -> serde_json::Value {
        let name = format!("Groschen-Setup-{v}.exe");
        serde_json::json!({ "tag_name": format!("v{v}"), "draft": false, "assets": [{ "name": name, "browser_download_url": format!("{base}v{v}/{name}"), "digest": format!("sha256:{sum}") }] })
    }

    #[::core::prelude::v1::test]
    fn only_our_own_newer_installers_are_taken() {
        let sum = "ab".repeat(32);
        let pick = |all: serde_json::Value| newest(serde_json::from_value(all).unwrap(), "0.1.9", FILES).map(|o| o.version);
        let r = |v| release(v, FILES, &sum);
        assert_eq!(pick(serde_json::json!([r("0.1.9"), r("0.1.10"), r("0.1.8")])).as_deref(), Some("0.1.10"));
        assert_eq!(pick(serde_json::json!([r("0.1.9"), r("0.1.8")])), None);
        // from somewhere else, without a sum, not published yet, or without an installer
        assert_eq!(pick(serde_json::json!([release("0.2.0", "https://example.com/", &sum)])), None);
        assert_eq!(pick(serde_json::json!([release("0.2.0", FILES, "kurz")])), None);
        let mut draft = r("0.2.0");
        draft["draft"] = true.into();
        assert_eq!(pick(serde_json::json!([draft, { "tag_name": "v0.3.0" }, { "tag_name": "v0.3.0-beta" }])), None);
    }

    /// Answers every request with the same.
    fn serve(body: Vec<u8>) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                std::io::BufReader::new(&s).lines().map_while(Result::ok).take_while(|l| !l.is_empty()).count();
                write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).ok();
                s.write_all(&body).ok();
            }
        });
        at
    }

    #[::core::prelude::v1::test]
    fn a_damaged_installer_is_never_kept() {
        let dir = std::env::temp_dir().join(format!("groschen-update-{}", std::process::id()));
        let run = |sha256: String, dir: PathBuf| {
            let url = serve(b"MZ neu".to_vec());
            futures::executor::block_on(apart(move || async move { load(&Offer { version: "0.2.0".into(), url, sha256 }, &dir).await }))
        };
        let good: String = Sha256::digest(b"MZ neu").iter().map(|b| format!("{b:02x}")).collect();
        assert!(run("00".repeat(32), dir.clone()).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let file = run(good, dir.clone()).unwrap();
        assert_eq!(std::fs::read(file).unwrap(), b"MZ neu");
        let releases = serve(serde_json::json!([release("0.2.0", FILES, &"ab".repeat(32))]).to_string().into_bytes());
        let found = futures::executor::block_on(apart(move || async move { look(&releases, FILES, "0.1.0").await })).unwrap();
        assert_eq!(found.unwrap().version, "0.2.0");
        std::fs::remove_dir_all(dir).ok();
    }
}
