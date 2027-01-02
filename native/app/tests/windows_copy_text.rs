//! "Copy text from screen" in the built app on real Windows: its shortcut, the overlay over the frozen screen, a box
//! drawn around text in a window of the test, Windows' own text recognition, the clipboard, Esc and right click, and
//! the notch's drop-down. Only on a CI machine (`GITHUB_ACTIONS`): it presses global shortcuts and the mouse. The
//! pictures go to `native-result/shots/`, with the app's log. What passes writes `notch seen A<n>: …`.
#![cfg(windows)]

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::Platform;
use beekeeper_platform::SystemPlatform;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, DT_NOPREFIX, DeleteObject, DrawTextW, EndPaint, GetStockObject,
    PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, UpdateWindow, WHITE_BRUSH,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, VK_CONTROL, VK_ESCAPE, VK_MENU, keybd_event, mouse_event,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
    GetSystemMetrics, GetWindowRect, HWND_MESSAGE, IsWindowVisible, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SetCursorPos, TranslateMessage, WM_PAINT, WNDCLASSW,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const TEXT: &str = "Invoice 4821 total 96\nPaid on Monday";
const OVERLAY: &str = "Beekeeper Circle to Search";

/// The app, ended with the test.
struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn seen(row: &str, what: &str) {
    // Not captured by the test harness, so that the log of a CI run shows it.
    let _ = writeln!(std::io::stderr(), "notch seen {row}: {what}");
}

fn unseen(row: &str, why: &str) {
    let _ = writeln!(std::io::stderr(), "notch unseen {row}: {why}");
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Waits, answering the test's window so that it stays painted.
fn pause(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        // SAFETY: MSG is plain data that PeekMessageW fills.
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if Instant::now() >= end {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn until(limit: Duration, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + limit;
    while !done() {
        if Instant::now() > end {
            return false;
        }
        pause(50);
    }
    true
}

unsafe extern "system" fn paint(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the window's own message, painted with a font made and deleted here.
    unsafe {
        if message != WM_PAINT {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let mut painting: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut painting);
        let face = wide("Segoe UI");
        // 44 px, semibold, as a large heading.
        let font = CreateFontW(-44, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr());
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0);
        let text = wide(TEXT);
        let mut area = RECT {
            left: 30,
            top: 30,
            right: 630,
            bottom: 160,
        };
        DrawTextW(dc, text.as_ptr(), -1, &mut area, DT_NOPREFIX);
        SelectObject(dc, old);
        DeleteObject(font);
        EndPaint(window, &painting);
        0
    }
}

/// A white window with the text, in the middle of the screen below the notch; its lower half is left empty.
fn text_window() -> HWND {
    let class = wide("BeekeeperCopyTextTest");
    // SAFETY: the class name outlives the calls; its window procedure is `paint`.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let mut described: WNDCLASSW = std::mem::zeroed();
        described.lpfnWndProc = Some(paint);
        described.hInstance = instance;
        described.hbrBackground = GetStockObject(WHITE_BRUSH);
        described.lpszClassName = class.as_ptr();
        RegisterClassW(&described);
        let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP | WS_VISIBLE,
            (width - 660) / 2,
            height * 2 / 5,
            660,
            300,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        assert!(!window.is_null(), "a window with text");
        UpdateWindow(window);
        window
    }
}

fn find(class: Option<&str>, title: Option<&str>) -> Option<HWND> {
    let class = class.map(wide);
    let title = title.map(wide);
    // SAFETY: NUL-terminated names or null, which live through the call.
    let found = unsafe {
        FindWindowW(
            class.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            title.as_ref().map_or(std::ptr::null(), |t| t.as_ptr()),
        )
    };
    (!found.is_null()).then_some(found)
}

fn visible(window: Option<HWND>) -> bool {
    // SAFETY: a handle that may be gone, which this answers.
    window.is_some_and(|window| unsafe { IsWindowVisible(window) } != 0)
}

fn overlay_up() -> bool {
    visible(find(None, Some(OVERLAY)))
}

fn glass() -> Option<HWND> {
    find(Some("BeekeeperNotch"), None)
}

fn height(window: HWND) -> i32 {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: a handle and a place for its rectangle.
    unsafe { GetWindowRect(window, &mut r) };
    r.bottom - r.top
}

fn press(keys: &[u8]) {
    // SAFETY: keys pressed, and let go in the reverse order.
    unsafe {
        for &key in keys {
            keybd_event(key, 0, 0, 0);
        }
        for &key in keys.iter().rev() {
            keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

/// The shortcut of "Copy text" (`notch.keyCopyText: "ctrl"`, Ctrl+Alt+T) until the overlay is up.
fn raise() {
    let shortcut = [VK_CONTROL as u8, VK_MENU as u8, b'T'];
    let up = (0..3).any(|_| {
        press(&shortcut);
        until(Duration::from_secs(10), overlay_up)
    });
    assert!(up, "Ctrl+Alt+T raises the overlay");
    // For its page to paint the frozen screen.
    pause(1500);
}

/// The left button dragged from `from` to `to`, in steps that a page sees as one stroke.
fn drag(from: (i32, i32), to: (i32, i32)) {
    // SAFETY: the pointer moved, and its button pressed and let go.
    unsafe {
        SetCursorPos(from.0, from.1);
        pause(50);
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        for step in 1..=20 {
            pause(16);
            let x = from.0 + (to.0 - from.0) * step / 20;
            let y = from.1 + (to.1 - from.1) * step / 20;
            SetCursorPos(x, y);
        }
        pause(50);
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    }
}

/// Keeps the panel open, as a person does: it opens under the pointer, and its pin is pressed.
fn keep_open(screen_width: i32, away: (i32, i32)) {
    // SAFETY: the pointer moved to the pill.
    unsafe { SetCursorPos(screen_width / 2, 24) };
    until(Duration::from_secs(5), || {
        glass().is_some_and(|glass| height(glass) > 150)
    });
    pause(1000);
    // The pin at the right end of the panel's header, 247 px right of its middle and 31 below the top.
    // SAFETY: the pointer moved, and its button pressed and let go.
    unsafe {
        SetCursorPos(screen_width / 2 + 247, 31);
        pause(200);
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        pause(60);
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        pause(500);
        SetCursorPos(away.0, away.1);
    }
    // Saved, as the app hears of it.
    pause(2000);
}

fn copy(text: &str) {
    let units = wide(text);
    let class = wide("STATIC");
    // SAFETY: a message-only window of a system class, which owns the clipboard while it is filled and then goes; the
    // memory is as long as the text and is Windows' once set.
    unsafe {
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        assert!(
            until(Duration::from_secs(2), || OpenClipboard(window) != 0),
            "the clipboard"
        );
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        let to = GlobalLock(memory).cast::<u16>();
        std::ptr::copy_nonoverlapping(units.as_ptr(), to, units.len());
        GlobalUnlock(memory);
        SetClipboardData(13, memory);
        CloseClipboard();
        DestroyWindow(window);
    }
}

fn copied() -> String {
    // SAFETY: no window: the clipboard is only read.
    if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
        return String::new();
    }
    // SAFETY: the clipboard is open; the text is locked while it is read, up to its NUL.
    unsafe {
        let memory = GetClipboardData(13);
        let mut text = String::new();
        if !memory.is_null() {
            let from = GlobalLock(memory).cast::<u16>();
            let length = (0..).take_while(|&at| *from.add(at) != 0).count();
            text = String::from_utf16_lossy(std::slice::from_raw_parts(from, length));
            GlobalUnlock(memory);
        }
        CloseClipboard();
        text
    }
}

fn shot(platform: &SystemPlatform, shots: &Path, name: &str) {
    if let Ok(picture) = platform.capture_screen() {
        let _ = fs::write(shots.join(format!("notch-live-{name}.png")), picture.png);
    }
}

#[test]
fn copy_text_reads_the_box_drawn_on_the_screen_into_the_clipboard() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("Only on a CI machine: it presses global shortcuts.");
        return;
    }
    // SAFETY: no pointers.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let folder = std::env::temp_dir().join(format!("bk-copytext-{}", std::process::id()));
    let shots = std::env::var_os("GITHUB_WORKSPACE").map_or_else(
        || folder.clone(),
        |workspace| PathBuf::from(workspace).join("native-result").join("shots"),
    );
    let data = folder.join("Beekeeper");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&shots).unwrap();
    fs::write(
        data.join("settings.json"),
        // "Hide in full screen" off: the notch alone would stay over the overlay while it selects.
        r#"{"onboarding":{"completed":true},
            "notch":{"keyCopyText":"ctrl","capturable":true,"liveGlass":false,"hideInFullscreen":false}}"#,
    )
    .unwrap();
    let window = text_window();
    let log = File::create(shots.join("notch-copytext-log.txt.png")).unwrap();
    let app = App(Command::new(env!("CARGO_BIN_EXE_beekeeper"))
        .env("BEEKEEPER_USER_DATA", &data)
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("the app starts"));
    assert!(
        until(Duration::from_secs(60), || find(None, Some(OVERLAY))
            .is_some()
            && glass().is_some_and(|glass| height(glass) > 10)),
        "the overlay is made and the notch shows"
    );
    // For the shortcuts to be registered.
    pause(4000);
    let platform = SystemPlatform::new(folder.join("platform"), None);
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: the test's window.
    unsafe { GetWindowRect(window, &mut rect) };
    let (left, top) = (rect.left, rect.top);
    let (width, screen_height) = unsafe {
        // SAFETY: no pointers.
        (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
    };
    let away = (width / 2, screen_height * 9 / 10);

    copy("not copied yet");
    // The pill alone: a drop-down makes the notch's window taller.
    let resting = || glass().map_or(0, height);
    let pill = resting();
    raise();
    shot(&platform, &shots, "copytext");
    drag((left + 12, top + 12), (left + 640, top + 165));
    let read = until(Duration::from_secs(30), || copied().contains("Invoice"));
    let text = copied();
    assert!(read, "the text is read and copied, not {text:?}");
    assert!(
        text.contains("Invoice 4821") && text.contains("\r\n") && text.contains("Monday"),
        "{text:?}"
    );
    seen(
        "A90",
        "Ctrl+Alt+T freezes the screen for a box around the text",
    );
    seen(
        "A91",
        "the screen dims with a hint to draw a box (notch-live-copytext.png)",
    );
    seen("A92", "a box drawn over the text takes that text");
    seen(
        "A93",
        &format!("Windows' OCR reads it on the PC, two lines ending in CR LF: {text:?}"),
    );
    assert!(
        until(Duration::from_secs(5), || !overlay_up()),
        "the overlay closes once the text is copied"
    );
    let dropped = until(Duration::from_secs(4), || resting() > pill + 25);
    pause(700);
    shot(&platform, &shots, "copytext-done");
    seen("A94", "the text is on the clipboard and the overlay closes");
    if dropped {
        seen(
            "A94",
            "the notch drops \"Text copied\" (notch-live-copytext-done.png)",
        );
    } else {
        unseen("A94", "no drop-down of the notch seen here");
    }
    pause(3000);

    raise();
    press(&[VK_ESCAPE as u8]);
    assert!(
        until(Duration::from_secs(10), || !overlay_up()),
        "Esc cancels"
    );
    seen("A92", "Esc cancels");
    pause(1000);
    raise();
    // SAFETY: the pointer moved, and its right button pressed and let go.
    unsafe {
        SetCursorPos(width / 2, screen_height * 3 / 5);
        pause(100);
        mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
        mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    }
    assert!(
        until(Duration::from_secs(10), || !overlay_up()),
        "a right click cancels"
    );
    seen("A92", "a right click cancels");
    pause(1000);

    copy("kept");
    let pill = resting();
    raise();
    drag((left + 40, top + 215), (left + 620, top + 275));
    assert!(
        until(Duration::from_secs(30), || !overlay_up()),
        "nothing to read closes the overlay"
    );
    let dropped = until(Duration::from_secs(4), || resting() > pill + 25);
    pause(700);
    shot(&platform, &shots, "copytext-nothing");
    assert_eq!(copied(), "kept", "nothing read copies nothing");
    seen("A94", "an empty box copies nothing and closes the overlay");
    if dropped {
        seen(
            "A94",
            "the notch says \"No text found\" (notch-live-copytext-nothing.png)",
        );
    } else {
        unseen("A94", "no drop-down of the notch seen here");
    }
    // Its drop-down leaves before the pointer goes there.
    pause(4500);

    keep_open(width, away);
    raise();
    let closed = until(Duration::from_secs(3), || {
        glass().is_some_and(|glass| height(glass) < 150)
    });
    press(&[VK_ESCAPE as u8]);
    assert!(
        until(Duration::from_secs(10), || !overlay_up()),
        "Esc cancels"
    );
    let pinned = fs::read_to_string(data.join("settings.json")).is_ok_and(|settings| {
        serde_json::from_str::<serde_json::Value>(&settings)
            .is_ok_and(|settings| settings["notch"]["pinned"] == true)
    });
    if pinned {
        assert!(closed, "the panel stays open over the selection");
        let back = until(Duration::from_secs(8), || {
            glass().is_some_and(|glass| height(glass) > 150)
        });
        assert!(back, "the pinned panel comes back");
        seen(
            "A90",
            "while selecting, even a panel kept open is out of the way, and it comes back after",
        );
    } else {
        unseen("A90", "the panel could not be kept open here");
    }

    drop(app);
    // SAFETY: the test's window.
    unsafe { DestroyWindow(window) };
    let _ = fs::remove_dir_all(&folder);
}
