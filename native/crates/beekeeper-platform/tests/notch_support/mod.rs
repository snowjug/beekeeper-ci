//! What the notch's tests on real Windows share: the keys and the mouse, windows, the registry and the notes of what was
//! seen (rows of native/NOTCH-PARITY.md), which go straight to standard error so that the test harness keeps them.
#![allow(dead_code)] // Each test uses some of it.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId,
    IsWindowVisible, PostMessageW, SM_CXSCREEN, SM_CYSCREEN, WM_CLOSE,
};

/// Long enough for a slow runner.
pub const SOON: Duration = Duration::from_secs(10);

/// Only on a CI machine: the tests press keys, move the mouse and take the screen.
pub fn ci() -> bool {
    let ci = std::env::var_os("GITHUB_ACTIONS").is_some();
    if !ci {
        eprintln!("Only on a CI machine: it presses keys and takes the screen.");
    }
    ci
}

pub fn seen(rows: &str, what: &str) {
    let _ = writeln!(std::io::stderr(), "notch seen {rows}: {what}");
}

/// Where this desktop cannot tell, which is no failure.
pub fn unseen(rows: &str, why: &str) {
    let _ = writeln!(std::io::stderr(), "notch unseen {rows}: {why}");
}

pub fn pause(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

/// What `look` finds, as soon as it does.
pub fn appears<T>(within: Duration, mut look: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + within;
    loop {
        if let Some(found) = look() {
            return Some(found);
        }
        if Instant::now() >= end {
            return None;
        }
        pause(50);
    }
}

/// What a watcher told, in the order it came; what a wait passes over is kept for the next.
pub struct Heard<T> {
    told: Receiver<T>,
    kept: Vec<T>,
}

impl<T> Heard<T> {
    pub fn new(told: Receiver<T>) -> Self {
        Heard {
            told,
            kept: Vec::new(),
        }
    }

    pub fn wait<U>(
        &mut self,
        within: Duration,
        mut pick: impl FnMut(&T) -> Option<U>,
    ) -> Option<U> {
        if let Some(at) = self.kept.iter().position(|heard| pick(heard).is_some()) {
            return pick(&self.kept.remove(at));
        }
        let end = Instant::now() + within;
        while let Ok(heard) = self
            .told
            .recv_timeout(end.saturating_duration_since(Instant::now()))
        {
            match pick(&heard) {
                Some(found) => return Some(found),
                None => self.kept.push(heard),
            }
        }
        None
    }

    /// Forgets what was told until now.
    pub fn clear(&mut self) {
        self.kept.clear();
        while self.told.try_recv().is_ok() {}
    }
}

fn send(inputs: &[INPUT]) {
    // SAFETY: as many inputs as the length says, of the size given.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    assert_eq!(sent as usize, inputs.len(), "the desktop takes input");
}

fn key(vk: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn tap(vk: u16) {
    send(&[key(vk, 0), key(vk, KEYEVENTF_KEYUP)]);
}

pub fn screen() -> (i32, i32) {
    // SAFETY: questions about the main screen.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn mouse(flags: u32, x: i32, y: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Moves the pointer there, as a person's mouse does.
pub fn point(x: i32, y: i32) {
    let (width, height) = screen();
    let absolute =
        |v: i32, of: i32| ((i64::from(v) * 65_535 + i64::from(of - 2)) / i64::from(of - 1)) as i32;
    send(&[mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
        absolute(x, width),
        absolute(y, height),
    )]);
    pause(40);
}

pub fn click() {
    send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0, 0)]);
    pause(60);
    send(&[mouse(MOUSEEVENTF_LEFTUP, 0, 0)]);
    pause(60);
}

pub fn foreground() -> HWND {
    // SAFETY: no arguments.
    unsafe { GetForegroundWindow() }
}

pub fn class_of(window: HWND) -> String {
    let mut class = [0u16; 64];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0).min(class.len())])
}

/// Every top level window of the class, hidden ones too.
pub fn windows_of(class: &str) -> Vec<HWND> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> i32 {
        // SAFETY: the list of `windows_of`, which lives through the enumeration.
        unsafe { (*(list as *mut Vec<HWND>)).push(window) };
        1
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: the callback writes into `all` only during this call.
    unsafe { EnumWindows(Some(each), (&raw mut all) as LPARAM) };
    all.into_iter()
        .filter(|&window| class_of(window) == class)
        .collect()
}

pub fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: a window handle and a place for the id.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

pub fn visible(window: HWND) -> bool {
    // SAFETY: a handle that may be gone, which this answers.
    unsafe { IsWindowVisible(window) != 0 }
}

pub fn close(window: HWND) {
    // SAFETY: a handle that may be gone, which this answers.
    unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
}

/// The File Explorer window that a click opened, closed again; None when none came.
pub fn explorer_after(before: &[HWND]) -> Option<()> {
    let window = appears(SOON, || {
        windows_of("CabinetWClass")
            .into_iter()
            .find(|window| !before.contains(window))
    })?;
    close(window);
    Some(())
}

/// The temporary folder by its long names: the runner gives it with short ones (RUNNER~1).
pub fn temp() -> PathBuf {
    let folder = std::env::temp_dir()
        .canonicalize()
        .expect("the temporary folder");
    match folder.to_str().and_then(|f| f.strip_prefix(r"\\?\")) {
        Some(long) => PathBuf::from(long),
        None => folder,
    }
}

pub fn reg(args: &[&str]) {
    let done = Command::new("reg")
        .args(args)
        .output()
        .expect("reg.exe runs");
    assert!(
        done.status.success(),
        "reg {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// A key of the current user that a test made, removed with it.
pub struct Key(pub String);

impl Drop for Key {
    fn drop(&mut self) {
        let _ = Command::new("reg")
            .args(["delete", &format!(r"HKCU\{}", self.0), "/f"])
            .output();
    }
}
