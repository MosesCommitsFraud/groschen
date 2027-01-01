//! PDFs are read in a process of their own. The libraries have no limits: a few kilobytes can unpack to gigabytes, and
//! every few bytes become an object. That process may only take so much memory and time; if it wants more, it ends, and
//! the server goes on.

use crate::pdf::{self, Content};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{OnceLock, mpsc};
use std::time::Duration;

const NAME: &str = "--read-pdf";
/// Of the 512 MB of the container. The rest is for the server itself.
#[cfg(target_os = "linux")]
const MEMORY: u64 = 256 * 1024 * 1024;
const TIME: Duration = Duration::from_secs(20);
const MAX_ANSWER: u64 = 32 * 1024 * 1024;

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

/// To be called first in `main`. Without it PDFs are read in the same process, as in the tests.
pub fn isolate() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some(NAME) {
        let size = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        std::process::exit(if answer(size).is_some() { 0 } else { 1 });
    }
    if let Ok(p) = std::env::current_exe() {
        PROGRAM.set(p).ok();
    }
}

/// The other process: the PDF comes in, what is in it goes out.
fn answer(size: usize) -> Option<()> {
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{Resource, Rlimit, setrlimit};
        let most = |n| Rlimit { current: Some(n), maximum: Some(n) };
        setrlimit(Resource::Data, most(MEMORY)).ok()?;
        setrlimit(Resource::Core, most(0)).ok()?;
    }
    let mut data = Vec::with_capacity(size.min(pdf::MAX_SIZE));
    std::io::stdin().take(pdf::MAX_SIZE as u64).read_to_end(&mut data).ok()?;
    let out = pack(&pdf::here(data)?);
    let mut to = std::io::stdout().lock();
    to.write_all(&out).ok()?;
    to.flush().ok()
}

fn pack(c: &Content) -> Vec<u8> {
    let mut out = vec![];
    let mut put = |b: &[u8]| {
        out.extend((b.len() as u64).to_le_bytes());
        out.extend(b);
    };
    put(c.text.as_bytes());
    c.xml.iter().for_each(|x| put(x));
    // the length comes last: a library may have printed something before
    let len = out.len() as u64;
    out.extend((c.pages as u64).to_le_bytes());
    out.extend(len.to_le_bytes());
    out
}

fn understand(all: &[u8]) -> Option<Content> {
    let number = |b: &[u8]| Some(u64::from_le_bytes(b.try_into().ok()?) as usize);
    let (rest, len) = all.split_last_chunk::<8>()?;
    let (rest, pages) = rest.split_last_chunk::<8>()?;
    let mut rest = &rest[rest.len().checked_sub(number(len)?)?..];
    let mut parts = vec![];
    while !rest.is_empty() {
        let (n, r) = rest.split_first_chunk::<8>()?;
        let (part, r) = r.split_at_checked(number(n)?)?;
        parts.push(part.to_vec());
        rest = r;
    }
    let text = String::from_utf8(parts.first()?.clone()).ok()?;
    Some(Content { text, xml: parts.split_off(1), pages: number(pages)? })
}

/// None when the file is broken, encrypted or wants too much.
pub fn read(data: Vec<u8>) -> Option<Content> {
    if data.len() > pdf::MAX_SIZE {
        return None;
    }
    let Some(program) = PROGRAM.get() else { return pdf::read(data) };
    // what it gets to see is the file, not the settings of the server
    let mut child = Command::new(program)
        .args([NAME, &data.len().to_string()])
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (mut to, from) = (child.stdin.take()?, child.stdout.take()?);
    std::thread::spawn(move || to.write_all(&data).ok());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut all = vec![];
        let ok = from.take(MAX_ANSWER).read_to_end(&mut all).is_ok();
        tx.send(ok.then_some(all)).ok();
    });
    let all = rx.recv_timeout(TIME).ok().flatten();
    // it has either said everything or is not to go on
    let ended = if all.is_some() { child.wait().ok() } else { None };
    if ended.is_none() {
        child.kill().ok();
        child.wait().ok();
    }
    understand(&all.filter(|_| ended.is_some_and(|e| e.success()))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_back_is_understood() {
        let c = Content { text: "Summe 9,20 €".into(), xml: vec![b"<a/>".to_vec(), vec![]], pages: 3 };
        let mut out = b"a library says something\n".to_vec();
        out.extend(pack(&c));
        assert_eq!(understand(&out), Some(c));
        for n in 0..out.len() {
            understand(&out[n..]);
            understand(&out[..n]);
        }
        assert_eq!(understand(&[255; 40]), None);
    }
}
