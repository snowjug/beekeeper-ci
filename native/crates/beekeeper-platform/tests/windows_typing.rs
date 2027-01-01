//! Typing into a real window on Windows, as dictation does: the words arrive as they are, in order and quickly.
#![cfg(windows)]

use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use beekeeper_platform::SystemPlatform;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    KEYEVENTF_KEYUP, SetFocus, VK_MENU, keybd_event,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetWindowTextLengthW,
    GetWindowTextW, MSG, PM_REMOVE, PeekMessageW, SetForegroundWindow, TranslateMessage,
    WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

/// `ES_MULTILINE | ES_AUTOVSCROLL` of an edit control.
const MULTILINE: u32 = 0x0004 | 0x0040;

/// An unassigned key: pressed while Alt is held, its release opens no window's menu.
const MASK_KEY: u8 = 0xE8;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

struct Edit(HWND);

impl Drop for Edit {
    fn drop(&mut self) {
        // SAFETY: the window that was made here.
        unsafe { DestroyWindow(self.0) };
    }
}

/// A text box in front, with the keyboard.
fn edit() -> Edit {
    let (class, title) = (wide("EDIT"), wide(""));
    // SAFETY: a system class and strings that end in a nul.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | MULTILINE,
            40,
            40,
            640,
            400,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        )
    };
    assert!(!window.is_null(), "no window");
    // Only the process that had the last input takes the foreground: a press of Alt makes that this one. Alt alone would
    // open this window's menu, whose own loop never returns to the test.
    // SAFETY: keys pressed and let go, and the window made above.
    unsafe {
        keybd_event(VK_MENU as u8, 0, 0, 0);
        keybd_event(MASK_KEY, 0, 0, 0);
        keybd_event(MASK_KEY, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
        SetForegroundWindow(window);
        SetFocus(window);
    }
    Edit(window)
}

fn pump() {
    // SAFETY: a zeroed MSG is a valid place for a message.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: the messages of this thread's windows.
    unsafe {
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn text_of(window: &Edit) -> String {
    // SAFETY: the window made above, and a buffer of the length given.
    unsafe {
        let length = GetWindowTextLengthW(window.0);
        let mut buffer = vec![0u16; usize::try_from(length).unwrap_or(0) + 1];
        let got = GetWindowTextW(window.0, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..usize::try_from(got).unwrap_or(0)])
    }
}

#[test]
fn types_what_was_said_into_the_window_with_the_keyboard() {
    let platform = SystemPlatform::new(std::env::temp_dir().join("bk-typing"), None);
    let mut typing = platform.typing_system().expect("Windows types");
    let window = edit();
    pump();
    // SAFETY: no arguments.
    if unsafe { GetForegroundWindow() } != window.0 {
        eprintln!("skipped: the test window could not take the keyboard");
        return;
    }
    assert_eq!(typing.front().map(|t| t.pid), Some(std::process::id()));

    let said = format!(
        "Hello, how are you? नमस्ते 🙂\nSecond\tline. {}",
        "Fast and correct. ".repeat(40)
    );
    let started = Instant::now();
    assert_eq!(typing.type_text(&said, &|| true), said.chars().count());
    let want = said.replace('\n', "\r\n");
    while text_of(&window) != want && started.elapsed() < Duration::from_secs(10) {
        pump();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(text_of(&window), want);
    let took = started.elapsed();
    eprintln!("typed {} characters in {took:?}", said.chars().count());
    assert!(took < Duration::from_secs(5), "{took:?}");
}
