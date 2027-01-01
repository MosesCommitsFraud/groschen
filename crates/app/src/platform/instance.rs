//! One app at a time: a second start hands its link to the running one and ends. A Mac does that by itself.

use futures::channel::mpsc::UnboundedReceiver;

/// What a second start wants. Empty: only to come to the front.
pub type Request = String;

pub enum Claim {
    First(UnboundedReceiver<Request>),
    /// Another one is running and knows.
    #[cfg_attr(not(windows), allow(dead_code))]
    Handed,
}

#[cfg(not(windows))]
pub fn claim(_: &str, _: &str) -> Claim {
    Claim::First(futures::channel::mpsc::unbounded().1)
}

#[cfg(windows)]
pub use imp::claim;

#[cfg(windows)]
mod imp {
    use super::{Claim, Request};
    use futures::channel::mpsc::{UnboundedSender, unbounded};
    use std::io::{Read, Write};
    use std::os::windows::io::FromRawHandle;
    use std::time::Duration;
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Mailslots::CreateMailslotW;
    use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    use windows::core::HSTRING;

    const LARGEST: u32 = 32 * 1024;

    /// `id`: one app per id and Windows session.
    pub fn claim(id: &str, request: &str) -> Claim {
        let (tx, rx) = unbounded();
        // the session keeps users of one computer apart, and the name of the mutex does so by itself
        let slot = format!(r"\\.\mailslot\{id}.{}", session());
        // SAFETY: only strings that outlive the call are passed
        let first = unsafe { CreateMutexW(None, false, &HSTRING::from(format!("Local\\{id}"))).is_err() || GetLastError() != ERROR_ALREADY_EXISTS };
        if first {
            listen(slot, tx);
            return Claim::First(rx);
        }
        // the running one may come to the front because we, whom the person has just started, allow it
        unsafe { AllowSetForegroundWindow(ASFW_ANY) }.ok();
        for _ in 0..40 {
            // it may still be starting
            if std::fs::OpenOptions::new().write(true).open(&slot).and_then(|mut f| f.write_all(format!("{request}\n").as_bytes())).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        Claim::Handed
    }

    fn session() -> u32 {
        use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
        let mut s = 0;
        // SAFETY: `s` is valid for the call
        unsafe { ProcessIdToSessionId(std::process::id(), &mut s) }.ok();
        s
    }

    fn listen(slot: String, tx: UnboundedSender<Request>) {
        // SAFETY: the handle is checked by the wrapper and belongs to the file from here on
        let Ok(handle) = (unsafe { CreateMailslotW(&HSTRING::from(slot), LARGEST, INFINITE, None) }) else { return };
        let mut file = unsafe { std::fs::File::from_raw_handle(handle.0) };
        std::thread::spawn(move || {
            let mut buf = vec![0; LARGEST as usize];
            while let Ok(n) = file.read(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..n]).trim().to_string();
                if n == 0 || tx.unbounded_send(text).is_err() {
                    break;
                }
            }
        });
    }

    #[test]
    fn a_second_start_hands_over() {
        const CHILD: &str = "GROSCHEN_TEST_HANDOVER";
        let link = format!("groschen:{}", "a".repeat(8000));
        if let Ok(id) = std::env::var(CHILD) {
            assert!(matches!(claim(&id, &link), Claim::Handed));
            return;
        }
        let id = format!("groschen.test.{}", std::process::id());
        let Claim::First(mut rx) = claim(&id, "") else { panic!("there is no other one") };
        let done = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "platform::instance::imp::a_second_start_hands_over"]).env(CHILD, id).status().unwrap();
        assert!(done.success());
        for _ in 0..100 {
            if let Ok(got) = rx.try_recv() {
                assert_eq!(got, link);
                return;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        panic!("nothing arrived");
    }
}
