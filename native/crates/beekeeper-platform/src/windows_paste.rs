//! The windows that a paste may go to, bringing one to the front, and Ctrl+C or Ctrl+V sent to it
//! (`system/pasteTarget.ts`, `inputInjector.ts`).

use std::thread;
use std::time::Duration;

use beekeeper_core::actions::{ErrorKind, SystemError};
use beekeeper_core::clipboard::{AppWindow, Pressed, Shortcut};
use beekeeper_core::dictation::controller::Target;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsIconic, IsWindow, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

use crate::process::check_change;
use crate::typing::TypingSystem;
use crate::windows::{app_pid, app_windows, class_name, owner_pid, process_name, window_title};
use crate::windows_typing::WindowsTyping;

/// How long Shift, Ctrl, Alt and Win may stay down before no key is pressed.
const HELD_MS: u64 = 1500;
const HELD_LOOK_MS: u64 = 25;

fn handle(id: u64) -> HWND {
    id as usize as HWND
}

fn read(window: HWND) -> AppWindow {
    let pid = app_pid(window);
    let (title, title_cut) = window_title(window);
    let own = std::process::id();
    AppWindow {
        id: window as u64,
        pid,
        app: process_name(pid).unwrap_or_default(),
        title,
        title_cut,
        class: class_name(window),
        // SAFETY: a handle that may be gone, which this answers.
        minimized: unsafe { IsIconic(window) } != 0,
        own: pid == own || owner_pid(window) == own,
    }
}

/// The windows of Alt+Tab, the topmost first.
pub(crate) fn windows() -> Vec<AppWindow> {
    app_windows().into_iter().map(read).collect()
}

pub(crate) fn front() -> Option<AppWindow> {
    // SAFETY: takes nothing.
    let window = unsafe { GetForegroundWindow() };
    (!window.is_null()).then(|| read(window))
}

/// The window of this handle, while it is still one of that process.
pub(crate) fn noted(id: u64, pid: u32) -> Option<AppWindow> {
    let window = handle(id);
    // SAFETY: a handle that may be gone, which this answers.
    let there = unsafe { IsWindow(window) } != 0 && owner_pid(window) == pid;
    there.then(|| read(window))
}

/// An elevated window drops the keys of a program that is not elevated.
pub(crate) fn blocks_keys(window: &AppWindow) -> bool {
    WindowsTyping.blocks_input(&Target {
        id: window.id,
        pid: window.pid,
    })
}

pub(crate) fn activate(window: &AppWindow) -> Result<(), SystemError> {
    let target = handle(window.id);
    // SAFETY: a handle that may be gone, which this answers.
    if unsafe { IsWindow(target) } == 0 || app_pid(target) != window.pid {
        return Err(SystemError::new(
            ErrorKind::NotFound,
            "That window is gone.",
        ));
    }
    check_change()?;
    // SAFETY: a window handle, which these answer even when it is gone. The bar has the keys, so it may give them away.
    unsafe {
        if IsIconic(target) != 0 {
            ShowWindow(target, SW_RESTORE);
        }
    }
    check_change()?;
    // SAFETY: as above.
    if unsafe { SetForegroundWindow(target) } == 0 {
        return Err(SystemError::new(
            ErrorKind::Failed,
            "Windows did not allow it.",
        ));
    }
    Ok(())
}

fn held() -> bool {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        // SAFETY: a virtual key.
        .any(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0)
}

fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Ctrl+C or Ctrl+V, once Shift, Ctrl, Alt and Win are up and `go_on` says so right before.
pub(crate) fn press(keys: Shortcut, go_on: &dyn Fn() -> bool) -> Pressed {
    let mut waited = 0;
    while held() {
        if waited >= HELD_MS {
            return Pressed::KeysHeld;
        }
        thread::sleep(Duration::from_millis(HELD_LOOK_MS));
        waited += HELD_LOOK_MS;
    }
    // The request's gate too: Esc, "stop" or read-only mode.
    if !go_on() || check_change().is_err() {
        return Pressed::Interrupted;
    }
    let (vk, scan) = match keys {
        Shortcut::Copy => (u16::from(b'C'), 0x2e),
        Shortcut::Paste => (u16::from(b'V'), 0x2f),
    };
    let events = [
        key(VK_CONTROL, 0x1d, 0),
        key(vk, scan, 0),
        key(vk, scan, KEYEVENTF_KEYUP),
        key(VK_CONTROL, 0x1d, KEYEVENTF_KEYUP),
    ];
    let size = size_of::<INPUT>() as i32;
    // SAFETY: four events of this size.
    let sent = unsafe { SendInput(4, events.as_ptr(), size) };
    if sent == 4 {
        return Pressed::Done;
    }
    // A key that went down is let go of, so that none stays pressed.
    let left: &[INPUT] = match sent {
        1 | 3 => &events[3..],
        2 => &events[2..],
        _ => &[],
    };
    if !left.is_empty() {
        // SAFETY: that many events of this size.
        unsafe { SendInput(left.len() as u32, left.as_ptr(), size) };
    }
    Pressed::Refused
}
