//! What every system does differently.

pub mod instance;
pub mod keys;
pub mod presence;

use gpui_kit::App;

/// Says why the app cannot start, and ends it.
pub fn fatal(text: &str, cx: &mut App) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        use windows::core::{HSTRING, w};
        // SAFETY: both strings outlive the call
        unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Groschen"), MB_ICONERROR) };
    }
    let _ = text;
    cx.quit();
}
