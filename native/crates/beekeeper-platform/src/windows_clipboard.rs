//! What Windows says of the clipboard without opening it (its change number, who put the copy there and whether it is
//! marked as not to be recorded), and its text (`system/clipboardProbe.ts`).

use std::sync::atomic::{AtomicU32, Ordering};

use beekeeper_core::actions::{ErrorKind, SystemError};
use beekeeper_core::clipboard::{CopyApp, CopySource};
use windows_sys::Win32::System::DataExchange::{
    GetClipboardOwner, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
    RegisterClipboardFormatW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::windows::{app_pid, owner_pid, process_name, window_title};

/// A program sets one of these on a copy that is not to be recorded: password managers the first, and a program that
/// keeps a copy out of Windows' own history or cloud clipboard one of the others. A copy that names any is left alone.
const EXCLUDING: [&str; 3] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];

/// The clipboard's number after this app's own last copy; 0 before any.
static OWN_COPY: AtomicU32 = AtomicU32::new(0);

/// Called right after this app put something on the clipboard.
pub(crate) fn copied() {
    OWN_COPY.store(sequence().unwrap_or(0), Ordering::SeqCst);
}

/// None while Windows will not tell (it answers 0).
pub(crate) fn sequence() -> Option<u32> {
    // SAFETY: takes nothing.
    let number = unsafe { GetClipboardSequenceNumber() };
    (number != 0).then_some(number)
}

/// None when it cannot be told.
fn excluded() -> Option<bool> {
    let mut any = false;
    for name in EXCLUDING {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: a name ended by a zero, which is only read.
        let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
        if format == 0 {
            return None;
        }
        // SAFETY: a format's number.
        any |= unsafe { IsClipboardFormatAvailable(format) } != 0;
    }
    Some(any)
}

fn program(pid: u32, (title, title_cut): (String, bool)) -> CopyApp {
    CopyApp {
        pid,
        name: process_name(pid),
        title,
        title_cut,
    }
}

fn owner() -> Option<CopyApp> {
    // SAFETY: takes nothing; a window of some program, or none.
    let window = unsafe { GetClipboardOwner() };
    if window.is_null() {
        let own = OWN_COPY.load(Ordering::SeqCst);
        return (own != 0 && sequence() == Some(own)).then(|| CopyApp {
            pid: std::process::id(),
            name: Some("beekeeper".to_string()),
            ..CopyApp::default()
        });
    }
    let pid = owner_pid(window);
    (pid != 0).then(|| program(pid, (String::new(), false)))
}

fn front() -> Option<CopyApp> {
    // SAFETY: takes nothing.
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return None;
    }
    let pid = app_pid(window);
    (pid != 0).then(|| program(pid, window_title(window)))
}

pub(crate) fn source() -> CopySource {
    CopySource {
        owner: owner(),
        front: front(),
        excluded: excluded(),
    }
}

pub(crate) fn text() -> Result<Option<String>, SystemError> {
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
        Ok(text) => Ok(Some(text)),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(_) => Err(SystemError::new(
            ErrorKind::Failed,
            "Another program had the clipboard open.",
        )),
    }
}
