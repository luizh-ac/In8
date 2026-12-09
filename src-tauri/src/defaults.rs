//! Default apps on Windows. Windows protects the choice of default apps (the registry values are
//! signed and the Open-with chooser refuses web links), so In8 only opens Settings → Apps →
//! Default apps, where the user picks them.

use crate::error::Result;

const SETTINGS_PAGE: &str = "ms-settings:defaultapps";

/// Opens Settings → Apps → Default apps.
pub fn open_settings() -> Result<()> {
    shell_open(SETTINGS_PAGE)
}

/// Opens a link the way a click on it would (`explorer.exe <link>` opens a folder instead).
#[cfg(windows)]
fn shell_open(uri: &str) -> Result<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() };
    let (verb, target) = (wide("open"), wide(uri));
    // SAFETY: both strings are NUL-terminated and outlive the call; the other pointers may be null.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Values up to 32 are errors.
    if result as isize <= 32 {
        return Err(crate::error::Error::Io(std::io::Error::other(format!(
            "Windows couldn't open {uri} (error {})",
            result as isize
        ))));
    }
    Ok(())
}

#[cfg(not(windows))]
fn shell_open(_: &str) -> Result<()> {
    Err(crate::error::Error::Io(std::io::Error::other(
        "Default apps only exist on Windows",
    )))
}
