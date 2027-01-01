//! Where the key of this device lives: on Windows in files only the same Windows user can open, on a Mac in the
//! keychain.

use groschen_client::Secrets;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Only as long as the app runs. For the preview and for builds that are not installed: a changing program would
/// make the keychain ask for the password every time.
#[derive(Default)]
struct Memory(Mutex<HashMap<String, Vec<u8>>>);

impl Secrets for Memory {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        self.0.lock().ok()?.get(name).cloned()
    }

    fn write(&self, name: &str, value: Option<&[u8]>) -> bool {
        let Ok(mut m) = self.0.lock() else { return false };
        match value {
            Some(v) => m.insert(name.into(), v.into()),
            None => m.remove(name),
        };
        true
    }
}

pub fn store(dir: &Path, demo: bool) -> Arc<dyn Secrets> {
    if demo || cfg!(not(windows)) && cfg!(debug_assertions) { Arc::new(Memory::default()) } else { system(dir) }
}

#[cfg(windows)]
fn system(dir: &Path) -> Arc<dyn Secrets> {
    Arc::new(sealed::Files(dir.join("keys")))
}

#[cfg(target_os = "macos")]
fn system(_: &Path) -> Arc<dyn Secrets> {
    Arc::new(keychain::Keychain)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system(_: &Path) -> Arc<dyn Secrets> {
    Arc::new(Memory::default())
}

#[cfg(target_os = "macos")]
mod keychain {
    use security_framework::passwords as p;

    const SERVICE: &str = "de.groschen.app";

    pub struct Keychain;

    impl super::Secrets for Keychain {
        fn read(&self, name: &str) -> Option<Vec<u8>> {
            p::get_generic_password(SERVICE, name).ok()
        }

        fn write(&self, name: &str, value: Option<&[u8]>) -> bool {
            match value {
                Some(v) => p::set_generic_password(SERVICE, name, v).is_ok(),
                None => p::delete_generic_password(SERVICE, name).is_ok() || p::get_generic_password(SERVICE, name).is_err(),
            }
        }
    }
}

#[cfg(windows)]
mod sealed {
    use std::path::PathBuf;
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
    use windows::core::PCWSTR;

    /// One file per key, encrypted with the Windows account.
    pub struct Files(pub PathBuf);

    impl super::Secrets for Files {
        fn read(&self, name: &str) -> Option<Vec<u8>> {
            open(&std::fs::read(self.0.join(format!("{name}.key"))).ok()?)
        }

        fn write(&self, name: &str, value: Option<&[u8]>) -> bool {
            let file = self.0.join(format!("{name}.key"));
            let Some(v) = value else { return std::fs::remove_file(&file).is_ok() || !file.exists() };
            // beside it first: half a key would be worse than the old one
            let new = file.with_extension("new");
            seal(v).is_some_and(|s| std::fs::create_dir_all(&self.0).is_ok() && std::fs::write(&new, s).is_ok() && std::fs::rename(&new, &file).is_ok())
        }
    }

    fn blob(b: &[u8]) -> Option<CRYPT_INTEGER_BLOB> {
        Some(CRYPT_INTEGER_BLOB { cbData: b.len().try_into().ok()?, pbData: b.as_ptr().cast_mut() })
    }

    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: Windows filled `out` with a buffer of this length, which is ours to free
        unsafe {
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(out.pbData.cast())));
            v
        }
    }

    fn seal(plain: &[u8]) -> Option<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: the input is only read, and `plain` outlives the call
        unsafe { CryptProtectData(&blob(plain)?, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.ok()?;
        Some(take(out))
    }

    fn open(sealed: &[u8]) -> Option<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: as above
        unsafe { CryptUnprotectData(&blob(sealed)?, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.ok()?;
        Some(take(out))
    }

    #[test]
    fn keys_are_stored_encrypted() {
        use super::Secrets as _;
        let dir = std::env::temp_dir().join(format!("groschen-keys-{}", std::process::id()));
        let k = Files(dir.clone());
        assert!(k.read("device").is_none());
        assert!(k.write("device", Some(b"alter Schluessel")) && k.write("device", Some(b"sehr geheimer Schluessel")));
        let raw = std::fs::read(dir.join("device.key")).unwrap();
        assert!(!raw.windows(8).any(|w| w == b"geheimer"));
        assert_eq!(k.read("device").as_deref(), Some(&b"sehr geheimer Schluessel"[..]));
        std::fs::write(dir.join("device.key"), &raw[..raw.len() - 4]).unwrap();
        assert!(k.read("device").is_none(), "a damaged file is no key");
        assert!(k.write("device", None) && k.write("device", None) && k.read("device").is_none());
        std::fs::remove_dir_all(dir).ok();
    }
}
