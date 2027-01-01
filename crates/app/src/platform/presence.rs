//! Whether the person at the computer is the one it belongs to: Windows Hello, Touch ID.

/// Asks. True also when nothing is set up that could be asked, because then the computer itself is the only lock.
/// Waits for the person: not on the thread that draws. `window` is the one to ask in front of, on Windows.
#[cfg(windows)]
pub fn confirm(window: isize, why: &str) -> bool {
    use windows_future::IAsyncOperation;
    use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::{IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    use windows::core::{HSTRING, Result, factory};
    // SAFETY: paired with the uninitialisation below
    let ready = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let ask = || -> Result<bool> {
        use UserConsentVerifierAvailability as Is;
        // busy or switched off by the company is not the same as not set up
        match UserConsentVerifier::CheckAvailabilityAsync()?.join()? {
            Is::Available => {}
            Is::DeviceNotPresent | Is::NotConfiguredForUser => return Ok(true),
            _ => return Ok(false),
        }
        let verifier: IUserConsentVerifierInterop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        // SAFETY: a window that is gone by now only leads to an error
        let asked: IAsyncOperation<UserConsentVerificationResult> = unsafe { verifier.RequestVerificationForWindowAsync(HWND(window as _), &HSTRING::from(why))? };
        Ok(asked.join()? == UserConsentVerificationResult::Verified)
    };
    let said = ask().unwrap_or(false);
    if ready {
        unsafe { RoUninitialize() };
    }
    said
}

#[cfg(target_os = "macos")]
pub fn confirm(_: isize, why: &str) -> bool {
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAPolicy};
    // Touch ID, the watch, or the password of the account
    let policy = LAPolicy::DeviceOwnerAuthentication;
    // SAFETY: a new object, used as documented; the answer comes on a thread of the system
    unsafe {
        let c = LAContext::new();
        if c.canEvaluatePolicy_error(policy).is_err() {
            return true;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let answer = RcBlock::new(move |yes: Bool, _: *mut NSError| {
            tx.send(yes.as_bool()).ok();
        });
        c.evaluatePolicy_localizedReason_reply(policy, &NSString::from_str(why), &answer);
        rx.recv().unwrap_or(false)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn confirm(_: isize, _: &str) -> bool {
    true
}

/// The native window, for [`confirm`].
pub fn handle(window: &gpui_kit::Window) -> isize {
    #[cfg(windows)]
    if let Ok(raw_window_handle::RawWindowHandle::Win32(h)) = raw_window_handle::HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        return h.hwnd.get();
    }
    let _ = window;
    0
}
