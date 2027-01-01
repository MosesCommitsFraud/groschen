//! What the setup window installs with: the installer it came from, started silently. Files, registry and shortcuts
//! stay in installer/groschen.nsi, which updates take as well; this only starts it and follows its progress.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// The installer reads these instead of command line options, which have no quoting rules there.
const ENV_PROGRESS: &str = "GROSCHEN_SETUP_PROGRESS";
const ENV_NO_DESKTOP: &str = "GROSCHEN_SETUP_NO_DESKTOP";
const APP: &str = "Groschen";
const EXE: &str = "Groschen.exe";

/// How the installer started us: `--setup <setup.exe> <folder> <version>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Args {
    /// None: an installation is played and nothing is written. Only debug builds get here.
    pub installer: Option<PathBuf>,
    pub dir: PathBuf,
    /// The installer's, which is what gets installed.
    pub version: String,
}

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    /// The app itself.
    App,
    Setup(Args),
    /// `--setup` without what the installer passes along. Nothing is shown, and the installer goes on by itself.
    Incomplete,
}

pub fn call() -> Call {
    parse(std::env::args_os().skip(1), cfg!(debug_assertions))
}

fn parse(mut args: impl Iterator<Item = OsString>, play: bool) -> Call {
    if args.next().is_none_or(|a| a != "--setup") {
        return Call::App;
    }
    let mut next = || args.next().filter(|a| !a.is_empty());
    match (next(), next(), next()) {
        (Some(installer), Some(dir), version) => {
            let version = version.map_or_else(|| env!("CARGO_PKG_VERSION").into(), |v| v.to_string_lossy().into_owned());
            Call::Setup(Args { installer: Some(installer.into()), dir: dir.into(), version })
        }
        (None, ..) if play => Call::Setup(Args { installer: None, dir: sample_dir(), version: env!("CARGO_PKG_VERSION").into() }),
        _ => Call::Incomplete,
    }
}

/// Where the installer puts the app by itself. Made up where there is no such place, for pictures.
fn sample_dir() -> PathBuf {
    match dirs::data_local_dir() {
        Some(d) if cfg!(windows) => d.join("Programs").join(APP),
        _ => r"C:\Users\Muster\AppData\Local\Programs\Groschen".into(),
    }
}

/// Tells the installer that the window is open; without this file it goes on with its own plain page.
pub fn mark_opened() {
    if let Ok(own) = std::env::current_exe() {
        let _ = std::fs::write(own.with_file_name("ui-opened"), "");
    }
}

/// An installation that is already there.
#[derive(Clone, Debug, PartialEq)]
pub struct Existing {
    pub dir: PathBuf,
    pub version: Option<String>,
}

#[cfg(windows)]
pub fn existing() -> Option<Existing> {
    let dir = PathBuf::from(registry_text(r"Software\Groschen", "InstallLocation")?);
    if !dir.join(EXE).is_file() {
        return None;
    }
    Some(Existing { dir, version: registry_text(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Groschen", "DisplayVersion") })
}

#[cfg(not(windows))]
pub fn existing() -> Option<Existing> {
    None
}

/// A text below HKEY_CURRENT_USER.
#[cfg(windows)]
fn registry_text(key: &str, name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::HSTRING;
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let mut bytes = 0u32;
    // SAFETY: the first call only asks for the size; the second writes at most `bytes` into a buffer of that size
    let text = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, None, Some(&mut bytes)).ok().ok()?;
        let mut text = vec![0u16; bytes as usize / 2 + 1];
        bytes = (text.len() * 2) as u32;
        RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut bytes)).ok().ok()?;
        text
    };
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end])).filter(|t| !t.is_empty())
}

pub fn has_desktop_shortcut() -> bool {
    dirs::desktop_dir().is_some_and(|d| d.join("Groschen.lnk").exists())
}

/// The folder to install into for a picked one: always one of our own, so that nothing of ours lies between the
/// files of somebody else. Only a "Groschen" folder that is empty or new, or that already holds the app, is taken
/// as it is.
pub fn app_folder(picked: &Path) -> PathBuf {
    let named = picked.file_name().is_some_and(|n| n.eq_ignore_ascii_case(APP));
    let ours = picked.join(EXE).is_file() || std::fs::read_dir(picked).map_or(true, |mut d| d.next().is_none());
    if named && ours { picked.to_path_buf() } else { picked.join(APP) }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Running,
    Done,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Progress {
    /// 0 to 1.
    pub part: f32,
    pub step: &'static str,
    pub outcome: Outcome,
}

/// Copying is the long stretch, from `FILES` to `FILES_END`, filled by how much of the app is on the disk.
const FILES: f32 = 0.12;
const FILES_END: f32 = 0.82;

/// Where the bar stands when the installer enters a step, and what the window says meanwhile.
fn step(name: &str) -> Option<(f32, &'static str)> {
    Some(match name {
        "wait" => (0.04, "Vorbereiten"),
        "files" => (FILES, "Dateien kopieren"),
        "links" => (0.88, "Verknüpfungen anlegen"),
        "done" => (1., "Abschließen"),
        _ => return None,
    })
}

pub fn preparing() -> &'static str {
    step("wait").expect("known step").1
}

/// The bar for what the installer has written so far; `copied` is the part of the app that has arrived.
fn standing(log: &str, copied: f32) -> Option<(f32, &'static str)> {
    let (part, label) = log.lines().rev().find_map(|l| step(l.trim()))?;
    Some((if part == FILES { FILES + (FILES_END - FILES) * copied.clamp(0., 1.) } else { part }, label))
}

/// Size and age of a file.
type Stamp = (u64, Option<SystemTime>);

fn stamp(file: &Path) -> Option<Stamp> {
    file.metadata().ok().map(|m| (m.len(), m.modified().ok()))
}

/// How much of the app has arrived. The one of an installation that is being replaced counts for nothing until
/// the installer has touched it, or the bar would be at the end before anything was copied.
fn copied(before: Option<Stamp>, now: Option<Stamp>, full: u64) -> f32 {
    match now {
        Some(n) if Some(n) != before => (n.0 as f32 / full.max(1) as f32).min(1.),
        _ => 0.,
    }
}

/// Starts the installation on a thread of its own; the window asks the returned progress.
pub fn start(args: &Args, dir: PathBuf, desktop: bool) -> Arc<Mutex<Progress>> {
    let state = Arc::new(Mutex::new(Progress { part: 0.02, step: preparing(), outcome: Outcome::Running }));
    let (shared, installer) = (state.clone(), args.installer.clone());
    std::thread::spawn(move || {
        let outcome = match installer {
            Some(setup) => run(&setup, &dir, desktop, &shared).map_or_else(Outcome::Failed, |_| Outcome::Done),
            None => play(&shared),
        };
        if let Ok(mut p) = shared.lock() {
            if outcome == Outcome::Done {
                p.part = 1.;
            }
            p.outcome = outcome;
        }
    });
    state
}

/// The bar never goes back.
fn set(state: &Mutex<Progress>, part: f32, step: &'static str) {
    if let Ok(mut p) = state.lock() {
        p.part = p.part.max(part);
        p.step = step;
    }
}

/// Fails before anything is started, with a sentence the person can act on.
fn check_writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(".groschen-setup");
    std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&probe, "")).map_err(|_| "In diesen Ordner kann nicht geschrieben werden. Bitte einen anderen wählen.".to_string())?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

/// The one step at which the person has something to do.
pub const PLEASE_CLOSE: &str = "Groschen läuft noch. Bitte schließen.";
const STILL_RUNNING: &str = "Groschen läuft noch. Bitte schließen und erneut versuchen.";
/// After this long in the first step the installer can only be waiting for the app to end.
const PATIENCE: Duration = Duration::from_secs(2);

fn run(setup: &Path, dir: &Path, desktop: bool, state: &Mutex<Progress>) -> Result<(), String> {
    check_writable(dir)?;
    let unreadable = |e: std::io::Error| format!("Die Installation lässt sich nicht starten ({e}).");
    // this process runs the very program that gets installed
    let own = std::env::current_exe().map_err(unreadable)?;
    let full = own.metadata().map_err(unreadable)?.len().max(1);
    let log = own.with_file_name("progress.txt");
    let _ = std::fs::remove_file(&log);
    let target = dir.join(EXE);
    let before = stamp(&target);

    let mut cmd = std::process::Command::new(setup);
    cmd.env(ENV_PROGRESS, &log);
    if !desktop {
        cmd.env(ENV_NO_DESKTOP, "1");
    }
    // the installer wants /D= last and without quotes, even with spaces in the folder
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.raw_arg(format!("/S /D={}", dir.display()));
    }
    let mut child = cmd.spawn().map_err(unreadable)?;
    let started = Instant::now();
    let status = loop {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        if let Some((part, label)) = standing(&text, copied(before, stamp(&target), full)) {
            let waiting = label == preparing() && started.elapsed() > PATIENCE;
            set(state, part, if waiting { PLEASE_CLOSE } else { label });
        }
        if let Some(status) = child.try_wait().map_err(unreadable)? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    match status.code() {
        Some(0) if target.metadata().is_ok_and(|m| m.len() == full) => Ok(()),
        Some(0) => Err("Die Installation ist unvollständig. Bitte erneut versuchen.".into()),
        Some(2) => Err(STILL_RUNNING.into()),
        Some(3) => Err("Groschen wird gerade schon installiert. Bitte kurz warten und erneut versuchen.".into()),
        code => Err(format!("Die Installation wurde nicht abgeschlossen (Code {}).", code.unwrap_or(-1))),
    }
}

/// An installation for looking at, which writes nothing.
fn play(state: &Mutex<Progress>) -> Outcome {
    for (name, ms) in [("wait", 500), ("files", 2600), ("links", 500), ("done", 0)] {
        for i in 0..=20 {
            let Some((part, label)) = standing(name, i as f32 / 20.) else { break };
            set(state, part, label);
            std::thread::sleep(Duration::from_millis(ms / 20));
        }
    }
    Outcome::Done
}

/// Starts the installed app, apart from this process and its temporary folder.
pub fn launch(dir: &Path) -> Result<(), String> {
    std::process::Command::new(dir.join(EXE)).current_dir(dir).spawn().map(drop).map_err(|e| format!("Groschen lässt sich nicht starten ({e})."))
}

/// Whether the person has asked the system for less movement.
pub fn calm() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
        let mut on = windows::core::BOOL(1);
        // SAFETY: this parameter is answered with one BOOL
        let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        asked.is_ok() && !on.as_bool()
    }
    #[cfg(not(windows))]
    false
}

/// What the window shows when it is only looked at.
pub fn sample_failure() -> String {
    STILL_RUNNING.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call_of(args: &[&str], play: bool) -> Call {
        parse(args.iter().map(OsString::from), play)
    }

    #[test]
    fn only_a_complete_call_from_the_installer_is_a_setup() {
        assert_eq!(call_of(&[], true), Call::App);
        assert_eq!(call_of(&["groschen:abc"], true), Call::App);
        assert_eq!(call_of(&["x", "--setup"], true), Call::App);
        let all = call_of(&["--setup", r"C:\Temp\Groschen-Setup-0.2.0.exe", r"C:\Program Files\Groschen", "0.2.0"], false);
        assert_eq!(all, Call::Setup(Args { installer: Some(r"C:\Temp\Groschen-Setup-0.2.0.exe".into()), dir: r"C:\Program Files\Groschen".into(), version: "0.2.0".into() }));
        // an older installer that does not say its version
        let Call::Setup(a) = call_of(&["--setup", "setup.exe", "dir"], false) else { panic!() };
        assert_eq!(a.version, env!("CARGO_PKG_VERSION"));
        // never the app itself out of the installer's temporary folder, and no played installation for a person
        assert_eq!(call_of(&["--setup"], false), Call::Incomplete);
        assert_eq!(call_of(&["--setup", "setup.exe"], false), Call::Incomplete);
        assert_eq!(call_of(&["--setup", "setup.exe"], true), Call::Incomplete);
        assert_eq!(call_of(&["--setup", "", "dir"], false), Call::Incomplete);
        let Call::Setup(a) = call_of(&["--setup"], true) else { panic!() };
        assert_eq!(a.installer, None);
    }

    #[test]
    fn installs_into_a_folder_of_its_own() {
        let root = std::env::temp_dir().join(format!("groschen-setup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let own = root.join("groschen");
        std::fs::create_dir_all(&own).unwrap();
        assert_eq!(app_folder(&root), root.join(APP));
        assert_eq!(app_folder(&own), own, "an empty folder of that name");
        assert_eq!(app_folder(&root.join("Neu").join(APP)), root.join("Neu").join(APP), "one that is not there yet");
        std::fs::write(own.join("fremd.dll"), "").unwrap();
        assert_eq!(app_folder(&own), own.join(APP), "the files of somebody else");
        std::fs::write(own.join(EXE), "").unwrap();
        assert_eq!(app_folder(&own), own, "an installation");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn steps_move_forward() {
        let parts: Vec<f32> = ["wait", "files", "links", "done"].iter().map(|s| step(s).unwrap().0).collect();
        assert!(parts.windows(2).all(|w| w[0] < w[1]) && FILES_END < parts[2] && parts[3] == 1.);
        // the last line the installer wrote counts, whatever else is in the file
        assert_eq!(standing("", 0.5), None);
        assert_eq!(standing("wait\r\nfiles\r\n", 0.).unwrap().0, FILES);
        assert_eq!(standing("wait\nfiles\n", 1.).unwrap().0, FILES_END);
        assert_eq!(standing("wait\nfiles\nlinks\nsomething new\n", 1.).unwrap().1, "Verknüpfungen anlegen");
        let state = Mutex::new(Progress { part: 0.5, step: "", outcome: Outcome::Running });
        set(&state, 0.3, "zurück");
        assert_eq!(state.lock().unwrap().part, 0.5);
    }

    #[test]
    fn what_is_replaced_does_not_count_as_copied() {
        let old = Some((1000, Some(SystemTime::UNIX_EPOCH)));
        let later = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(60));
        assert_eq!(copied(None, None, 1000), 0.);
        assert_eq!(copied(None, Some((250, later)), 1000), 0.25);
        assert_eq!(copied(old, old, 1000), 0., "untouched");
        assert_eq!(copied(old, Some((0, later)), 1000), 0., "emptied");
        assert_eq!(copied(old, Some((500, later)), 1000), 0.5);
        assert_eq!(copied(old, Some((1000, later)), 1000), 1.);
        assert_eq!(copied(old, Some((4000, later)), 1000), 1.);
    }
}
