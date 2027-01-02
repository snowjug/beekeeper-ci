//! The notch's shortcuts, tray icon and menus, restart, second start and settings window in the built app on real
//! Windows (native/NOTCH-PARITY.md). Only on a CI machine (`GITHUB_ACTIONS`): it takes and presses global shortcuts and
//! keys, moves and clicks the mouse, takes the screen and reaches into the tray. The pictures go to
//! `native-result/shots/`, with the app's log. What passes writes `notch seen A<n>: …`; what fails writes
//! `notch FAILED A<n>: …` and fails the test at its end.
#![cfg(windows)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::null_mut;
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::Platform;
use beekeeper_core::circle::Crop;
use beekeeper_platform::{SystemPlatform, ocr};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_HOTKEY_ALREADY_REGISTERED, FILETIME, GetLastError, HANDLE, HWND, LPARAM,
    LocalFree, RECT,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W,
    Process32FirstW, Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPPROCESS, TH32CS_SNAPTHREAD,
    THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, GetThreadDescription, GetThreadTimes, OpenProcess, OpenThread,
    PROCESS_QUERY_LIMITED_INFORMATION, THREAD_QUERY_INFORMATION,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_WIN,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    RegisterHotKey, UnregisterHotKey, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_RIGHT, VK_SPACE, VK_TAB,
    keybd_event, mouse_event,
};
use windows_sys::Win32::UI::Shell::{NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetMenuItemCount, GetMenuItemID, GetMenuState,
    GetMenuStringW, GetSystemMetrics, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    HMENU, IsWindow, IsWindowVisible, MF_BYPOSITION, MF_CHECKED, PostMessageW,
    RegisterWindowMessageW, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SendMessageW, SetCursorPos,
    SetForegroundWindow, SystemParametersInfoW, WM_CANCELMODE, WM_CLOSE, WM_COMMAND, WM_LBUTTONUP,
    WM_RBUTTONUP,
};

const SETTINGS: &str = r#"{"onboarding":{"completed":true},"notch":{"capturable":true,"liveGlass":false,
"hideInFullscreen":false,"clipboard":false,"agents":true,"agentsT3":false,"agentsAntigravity":false,
"keyPanel":"ctrl","keyNotifications":"ctrl","keyCopyText":"ctrl","keyMicrophone":"ctrl","keyAgents":"win"}}"#;
/// What the tray icon's window hears of the mouse on its icon (tray-icon).
const TRAY_MESSAGE: u32 = 6002;
/// The glass's window tells its frames, wakes and what moves it (`WM_CONTA` of beekeeper-notch's `window.rs`).
const WM_CONTA: u32 = 0x8000 + 11;
/// Asks a menu's window for its menu.
const MN_GETHMENU: u32 = 0x01E1;

#[derive(Default)]
struct Report {
    failed: Vec<String>,
}

impl Report {
    fn check(&mut self, rows: &str, ok: bool, what: &str) -> bool {
        let state = if ok { "seen" } else { "FAILED" };
        let line = format!("notch {state} {rows}: {what}");
        // Not captured by the test harness, so that the log of a CI run shows it.
        let _ = writeln!(std::io::stderr(), "{line}");
        if !ok {
            self.failed.push(line);
        }
        ok
    }

    /// Seen when `ok`; else this desktop cannot tell.
    fn if_seen(&self, rows: &str, ok: bool, what: &str, why: &str) {
        let line = if ok {
            format!("notch seen {rows}: {what}")
        } else {
            format!("notch unseen {rows}: {why}")
        };
        let _ = writeln!(std::io::stderr(), "{line}");
    }
}

struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A run of the app that is not a child of the test: the one after a restart.
struct Restarted(u32);

impl Drop for Restarted {
    fn drop(&mut self) {
        let _ = Command::new("taskkill")
            .args(["/PID", &self.0.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn pause(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    while !done() {
        if Instant::now() > end {
            return false;
        }
        pause(100);
    }
    true
}

fn press(keys: &[u16]) {
    // SAFETY: keys pressed, and let go in the reverse order.
    unsafe {
        for &key in keys {
            keybd_event(key as u8, 0, 0, 0);
        }
        for &key in keys.iter().rev() {
            keybd_event(key as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
    pause(100);
}

/// Each letter's or space's key, one after another.
fn type_words(words: &str) {
    for c in words.chars() {
        let key = if c == ' ' {
            VK_SPACE
        } else {
            u16::try_from(c.to_ascii_uppercase()).unwrap_or(VK_SPACE)
        };
        press(&[key]);
    }
}

/// Ctrl+Alt and a letter.
fn ctrl_alt(letter: u8) {
    press(&[VK_CONTROL, VK_MENU, u16::from(letter)]);
}

fn screen_size() -> (i32, i32) {
    // SAFETY: questions about the main screen.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn point(x: i32, y: i32) {
    // SAFETY: a move of the pointer.
    unsafe { SetCursorPos(x, y) };
    pause(100);
}

/// Out of the way of the notch.
fn away() {
    let (width, height) = screen_size();
    point(width / 2, height * 4 / 5);
}

fn button(down: u32, up: u32) {
    // SAFETY: a button pressed and let go.
    unsafe {
        mouse_event(down, 0, 0, 0, 0);
        pause(60);
        mouse_event(up, 0, 0, 0, 0);
    }
    pause(100);
}

fn windows() -> Vec<HWND> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> i32 {
        // SAFETY: the list of `windows`, which lives through the enumeration.
        unsafe { (*(list as *mut Vec<HWND>)).push(window) };
        1
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: the callback writes into `all` only during this call.
    unsafe { EnumWindows(Some(each), (&raw mut all) as LPARAM) };
    all
}

fn class_of(window: HWND) -> String {
    let mut class = [0u16; 64];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0).min(class.len())])
}

fn title_of(window: HWND) -> String {
    let mut title = [0u16; 128];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
    String::from_utf16_lossy(&title[..usize::try_from(length).unwrap_or(0).min(title.len())])
}

fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: a window handle and a place for the id.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn window_of(class: &str, pid: u32) -> Option<HWND> {
    windows()
        .into_iter()
        .find(|&window| pid_of(window) == pid && class_of(window) == class)
}

fn visible(window: HWND) -> bool {
    // SAFETY: a handle that may be gone, which this answers.
    unsafe { IsWindowVisible(window) != 0 }
}

fn area(window: HWND) -> RECT {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: a rectangle to write.
    unsafe { GetWindowRect(window, &mut rect) };
    rect
}

/// The main screen without its taskbar.
fn work_area() -> RECT {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: a rectangle to write, as the parameter asks.
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut rect).cast(), 0) };
    rect
}

fn post(window: HWND, message: u32, wparam: usize, lparam: isize) {
    // SAFETY: a message to a window that may be gone, which this answers.
    unsafe { PostMessageW(window, message, wparam, lparam) };
}

/// The app's settings window, while it shows.
fn settings_window(pid: u32) -> Option<HWND> {
    windows().into_iter().find(|&window| {
        pid_of(window) == pid && visible(window) && title_of(window) == "Beekeeper Settings"
    })
}

/// A menu item's words, whether it is ticked, and its id.
type Item = (String, bool, u32);

/// A popup menu on the screen, with its items.
fn menu() -> Option<(HWND, Vec<Item>)> {
    let window = windows()
        .into_iter()
        .find(|&window| visible(window) && class_of(window) == "#32768")?;
    // SAFETY: a message that a menu's window answers with its menu.
    let menu = unsafe { SendMessageW(window, MN_GETHMENU, 0, 0) } as HMENU;
    let mut items = Vec::new();
    // SAFETY: the menu of the window, read only; each buffer with its length.
    unsafe {
        for at in 0..GetMenuItemCount(menu).max(0) as u32 {
            let mut words = [0u16; 128];
            let length = GetMenuStringW(menu, at, words.as_mut_ptr(), 128, MF_BYPOSITION);
            let words = String::from_utf16_lossy(&words[..length.max(0) as usize]);
            let ticked = GetMenuState(menu, at, MF_BYPOSITION) & MF_CHECKED != 0;
            // A separator has no words.
            if !words.is_empty() {
                items.push((words, ticked, GetMenuItemID(menu, at as i32)));
            }
        }
    }
    Some((window, items))
}

fn waits_for_menu() -> Option<(HWND, Vec<Item>)> {
    let mut found = None;
    until(Duration::from_secs(5), || {
        found = menu();
        found.is_some()
    });
    found
}

/// The notch's own window and the screen, as the test reaches them.
struct Notch {
    input: HWND,
}

impl Notch {
    fn open(&self) -> bool {
        let rect = area(self.input);
        visible(self.input) && rect.bottom - rect.top > 150
    }

    fn waits_open(&self, open: bool) -> bool {
        until(Duration::from_secs(4), || self.open() == open)
    }

    /// The pointer on the pill, where a right click opens its menu.
    fn right_click(&self) {
        let (width, _) = screen_size();
        point(width / 2, 24);
        button(MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP);
    }

    /// The panel opened under the pointer, and one of its header's buttons (`right` of its middle) pressed.
    fn header(&self, right: i32) {
        let (width, _) = screen_size();
        point(width / 2, 24);
        until(Duration::from_secs(5), || self.open());
        pause(800);
        point(width / 2 + right, 31);
        button(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP);
    }
}

/// The app's tray icon: its window, and its id where Windows lets the test find it.
struct Tray {
    window: HWND,
    id: Option<u32>,
}

impl Tray {
    fn of(pid: u32) -> Option<Tray> {
        let window = window_of("tray_icon_app", pid)?;
        let mut tray = Tray { window, id: None };
        tray.id = (0..256).find(|&id| tray.has(id));
        Some(tray)
    }

    fn data(&self, id: u32) -> NOTIFYICONDATAW {
        // SAFETY: a plain struct, for which all zeros is a value.
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.window;
        data.uID = id;
        data
    }

    /// Whether Windows has the icon: a change of nothing of it works only then.
    fn has(&self, id: u32) -> bool {
        // SAFETY: the struct with its size set, which changes nothing.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data(id)) != 0 }
    }

    fn remove(&self, id: u32) {
        // SAFETY: as above.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data(id)) };
    }

    fn mouse(&self, message: u32) {
        post(self.window, TRAY_MESSAGE, 0, message as isize);
    }

    /// The menu's items, read with it open and closed again.
    fn items(&self) -> Vec<(String, bool, u32)> {
        self.mouse(WM_RBUTTONUP);
        let items = waits_for_menu().map(|(_, items)| items).unwrap_or_default();
        post(self.window, WM_CANCELMODE, 0, 0);
        until(Duration::from_secs(3), || menu().is_none());
        items
    }

    /// Chooses the item of these words, as a click on it does.
    fn choose(&self, words: &str) -> bool {
        let Some((_, _, id)) = self.items().into_iter().find(|(item, ..)| item == words) else {
            return false;
        };
        post(self.window, WM_COMMAND, id as usize, 0);
        true
    }
}

/// The words on a part of the screen, small letters and digits only.
fn read(platform: &SystemPlatform, x: i32, y: i32, width: i32, height: i32) -> String {
    let Ok(picture) = platform.capture_screen() else {
        return String::new();
    };
    // What of it is on the screen: a window's frame may reach past its edges.
    let (across, down) = screen_size();
    let (left, top) = (x.clamp(0, across - 1), y.clamp(0, down - 1));
    let crop = Crop {
        x: left as u32,
        y: top as u32,
        width: (x + width).min(across).saturating_sub(left).max(1) as u32,
        height: (y + height).min(down).saturating_sub(top).max(1) as u32,
    };
    let Ok((lines, _)) = ocr::read_text(&picture.png, crop, 2.0) else {
        return String::new();
    };
    lines
        .iter()
        .flat_map(|line| &line.words)
        .flat_map(|word| word.text.chars())
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// What the top middle of the screen says within `limit`, once it says one of `words`.
fn drops(platform: &SystemPlatform, words: &[&str], limit: Duration) -> Option<String> {
    let (width, _) = screen_size();
    let mut said = None;
    until(limit, || {
        let text = read(platform, width / 2 - 230, 0, 460, 110);
        if words.iter().any(|word| text.contains(word)) {
            said = Some(text);
        }
        said.is_some()
    });
    said
}

fn window_words(platform: &SystemPlatform, window: HWND) -> String {
    let rect = area(window);
    read(
        platform,
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn shot(platform: &SystemPlatform, shots: &Path, name: &str) {
    if let Ok(picture) = platform.capture_screen() {
        let _ = fs::write(shots.join(format!("notch-shell-{name}.png")), picture.png);
    }
}

/// Whether another program holds the shortcut: it can be had only while free.
fn held(modifiers: HOT_KEY_MODIFIERS, letter: u8) -> bool {
    const ID: i32 = 0x6BEE;
    // SAFETY: a shortcut of this thread, let go at once when it could be had.
    unsafe {
        if RegisterHotKey(null_mut(), ID, modifiers | MOD_NOREPEAT, u32::from(letter)) != 0 {
            UnregisterHotKey(null_mut(), ID);
            return false;
        }
        GetLastError() == ERROR_HOTKEY_ALREADY_REGISTERED
    }
}

fn pinned(settings: &Path) -> Option<bool> {
    saved(settings)?["notch"]["pinned"].as_bool()
}

fn saved(settings: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&fs::read_to_string(settings).ok()?).ok()
}

fn launch(user: &Path, log: &Path) -> Child {
    let log = File::options()
        .create(true)
        .append(true)
        .open(log)
        .expect("the log");
    Command::new(env!("CARGO_BIN_EXE_beekeeper"))
        .env("BEEKEEPER_USER_DATA", user)
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("the app starts")
}

fn started(pid: u32) -> Option<Notch> {
    let mut input = None;
    until(Duration::from_secs(60), || {
        input = window_of("BeekeeperNotch", pid)
            .filter(|&window| area(window).bottom - area(window).top > 10);
        input.is_some()
    });
    input.map(|input| Notch { input })
}

/// The shortcuts: held, one taken by the test said, and what the panel's and the notifications' do.
fn shortcuts(report: &mut Report, notch: &Notch, settings: &Path, trouble: &Path, before: usize) {
    let said = until(Duration::from_secs(40), || {
        fs::read_to_string(trouble).is_ok_and(|log| {
            log.get(before..)
                .is_some_and(|new| new.contains("keys: Another program uses Alt+Win+A"))
        })
    });
    report.check(
        "A140",
        said,
        "Win+Alt+A, held by another program first, is said to be used by another program (notch.log, toast)",
    );
    pause(1000);
    let ctrl = MOD_CONTROL | MOD_ALT;
    let all = b"NMTV".iter().all(|&key| held(ctrl, key));
    report.check(
        "A139",
        all,
        "the panel's, notifications', copy text's and microphone's Ctrl+Alt+N, M, T and V are registered",
    );
    let free = !held(MOD_WIN | MOD_ALT, b'J') && !held(ctrl, b'A');
    report.check("A139", free, "a combination not chosen is left free");

    away();
    ctrl_alt(b'N');
    let opened = notch.waits_open(true);
    pause(700);
    ctrl_alt(b'N');
    let closed = notch.waits_open(false);
    report.check(
        "A141",
        opened && closed,
        "Ctrl+Alt+N opens the panel and closes it again",
    );

    // Held down, the key repeats: the panel must not open and close with it.
    // SAFETY: keys pressed, the letter twice without being let go, and all let go.
    unsafe {
        for key in [VK_CONTROL, VK_MENU, u16::from(b'N'), u16::from(b'N')] {
            keybd_event(key as u8, 0, 0, 0);
            pause(300);
        }
        for key in [u16::from(b'N'), VK_MENU, VK_CONTROL] {
            keybd_event(key as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
    pause(1500);
    report.if_seen(
        "A139",
        notch.open(),
        "a held shortcut does not repeat",
        "a repeated key sent by the test was taken as a new press",
    );
    if !notch.open() {
        ctrl_alt(b'N');
        notch.waits_open(true);
    }
    pause(700);
    press(&[VK_ESCAPE]);
    report.check(
        "A141",
        notch.waits_open(false),
        "Esc closes a panel that its shortcut opened",
    );
    pause(700);

    notch.header(247);
    let kept = until(Duration::from_secs(5), || pinned(settings) == Some(true));
    report.check("A145", kept, "the header's pin keeps the panel open, saved");
    away();
    pause(2000);
    report.check(
        "A145",
        notch.open(),
        "a panel kept open stays with the pointer away",
    );
    ctrl_alt(b'M');
    pause(1200);
    ctrl_alt(b'M');
    pause(1500);
    report.check(
        "A141",
        notch.open() && pinned(settings) == Some(true),
        "Ctrl+Alt+M opens the list on a panel kept open, and closes only the list",
    );
    ctrl_alt(b'N');
    let closed = notch.waits_open(false)
        && until(Duration::from_secs(5), || pinned(settings) == Some(false));
    report.check(
        "A141",
        closed,
        "closing a panel kept open with its key lets it go",
    );
    pause(700);
    ctrl_alt(b'M');
    let listed = notch.waits_open(true);
    pause(700);
    ctrl_alt(b'M');
    report.check(
        "A141",
        listed && notch.waits_open(false),
        "Ctrl+Alt+M opens the panel on the notifications, and closes it",
    );
    away();
    pause(1000);
}

/// The notch's own right-click menu, Hide and what brings it back.
fn hidden(report: &mut Report, notch: &Notch) {
    notch.right_click();
    let items = waits_for_menu().map(|(_, items)| items).unwrap_or_default();
    let words: Vec<&str> = items.iter().map(|(words, ..)| words.as_str()).collect();
    let offered = ["Settings", "Keep open", "Hide", "Restart Beekeeper", "Quit"]
        .iter()
        .all(|word| words.contains(word));
    if words.is_empty() {
        report.if_seen("A144", false, "", "the notch's menu could not be read here");
    } else {
        report.check(
            "A144",
            offered,
            &format!("a right click on the notch offers {words:?}"),
        );
    }
    press(&[u16::from(b'H')]);
    let gone = until(Duration::from_secs(5), || !visible(notch.input));
    report.check("A146", gone, "Hide takes the notch off the screen");
    away();
    post(notch.input, WM_CLOSE, 0, 0);
    pause(1000);
    // SAFETY: a handle that may be gone, which this answers.
    let there = unsafe { IsWindow(notch.input) } != 0;
    report.check("A146", there, "a close of its window (Alt+F4) is ignored");
    ctrl_alt(b'N');
    report.check(
        "A141",
        notch.waits_open(true),
        "the panel's key brings back a hidden notch, open",
    );
    pause(700);
    ctrl_alt(b'N');
    notch.waits_open(false);
    pause(1000);
}

/// Hides the notch from its right-click menu.
fn hide(notch: &Notch) -> bool {
    notch.right_click();
    waits_for_menu();
    press(&[u16::from(b'H')]);
    let gone = until(Duration::from_secs(5), || !visible(notch.input));
    away();
    gone
}

/// The tray icon: back after the taskbar is made again, its menu, and what a click on it does.
fn tray(report: &mut Report, notch: &Notch, pid: u32, settings: &Path) -> Option<Tray> {
    let Some(tray) = Tray::of(pid) else {
        report.check("A143", false, "the app has its tray icon's window");
        return None;
    };
    let again = wide("TaskbarCreated");
    // SAFETY: a nul terminated name.
    let message = unsafe { RegisterWindowMessageW(again.as_ptr()) };
    // SAFETY: as Explorer tells every window once its taskbar is made again.
    let taskbar_made_again = || unsafe { SendMessageW(tray.window, message, 0, 0) };
    match tray.id {
        None => report.if_seen(
            "A143",
            false,
            "",
            "the tray icon cannot be reached from here",
        ),
        Some(id) => {
            tray.remove(id);
            if tray.has(id) {
                report.if_seen("A143", false, "", "the icon cannot be removed from here");
            } else {
                taskbar_made_again();
                report.check(
                    "A143",
                    until(Duration::from_secs(5), || tray.has(id)),
                    "Beekeeper's tray icon comes back after Explorer makes the taskbar again (TaskbarCreated)",
                );
            }
        }
    }

    let items = tray.items();
    let words: Vec<&str> = items.iter().map(|(words, ..)| words.as_str()).collect();
    let offered = [
        "Settings",
        "Check for updates",
        "Hide notch",
        "Keep notch open",
        "Restart Beekeeper",
        "Quit",
    ]
    .iter()
    .all(|word| words.contains(word));
    if words.is_empty() {
        report.if_seen(
            "A144",
            false,
            "",
            "the tray's menu could not be opened here",
        );
        return Some(tray);
    }
    report.check("A144", offered, &format!("the tray menu offers {words:?}"));

    if hide(notch) {
        // The entry follows what was hidden from the notch's own menu.
        let chosen = until(Duration::from_secs(5), || tray.choose("Show notch"));
        report.check(
            "A144",
            chosen && until(Duration::from_secs(5), || visible(notch.input)),
            "the tray's Show notch brings back a hidden notch",
        );
        pause(1000);
    }
    if until(Duration::from_secs(5), || tray.choose("Hide notch")) {
        let gone = until(Duration::from_secs(5), || !visible(notch.input));
        let back = until(Duration::from_secs(5), || tray.choose("Show notch"))
            && until(Duration::from_secs(5), || visible(notch.input));
        report.check(
            "A146",
            gone && back,
            "the tray's Hide notch hides it, and its Show notch brings it back",
        );
        pause(1000);
    }
    if hide(notch) {
        tray.mouse(WM_LBUTTONUP);
        report.check(
            "A145",
            until(Duration::from_secs(5), || visible(notch.input)),
            "a left click on the tray icon brings back a hidden notch",
        );
        pause(1500);
        // And once more, to put Beekeeper's bar away.
        tray.mouse(WM_LBUTTONUP);
        pause(1500);
    }
    tray.choose("Keep notch open");
    let on = until(Duration::from_secs(5), || pinned(settings) == Some(true));
    let ticked = tray
        .items()
        .iter()
        .any(|(words, ticked, _)| words == "Keep notch open" && *ticked);
    let opened = notch.waits_open(true);
    tray.choose("Keep notch open");
    let off = until(Duration::from_secs(5), || pinned(settings) == Some(false));
    report.check(
        "A144",
        on && ticked && off,
        "Keep notch open in the tray ticks and saves, and unticks",
    );
    report.if_seen(
        "A144",
        opened,
        "a notch kept open from the tray opens and stays",
        "the panel did not open under Beekeeper's bar",
    );
    away();
    notch.waits_open(false);
    pause(1000);
    Some(tray)
}

/// The microphone's key says what it did, or that there is none.
fn microphone(report: &mut Report, platform: &SystemPlatform, shots: &Path) {
    away();
    ctrl_alt(b'V');
    let said = drops(
        platform,
        &[
            "nomicrophone",
            "microphoneon",
            "microphoneoff",
            "micon",
            "micoff",
        ],
        Duration::from_secs(5),
    );
    shot(platform, shots, "microphone");
    report.if_seen(
        "A142",
        said.is_some(),
        &format!("Ctrl+Alt+V drops its answer from the notch: {said:?}"),
        "no drop-down of the notch was read here",
    );
    pause(3000);
}

/// The settings window: from the gear and the right-click menu, its search, and a new panel size shown on the notch.
fn settings_page(
    report: &mut Report,
    notch: &Notch,
    pid: u32,
    platform: &SystemPlatform,
    shots: &Path,
    settings: &Path,
) {
    away();
    notch.header(217);
    let mut window = None;
    until(Duration::from_secs(30), || {
        window = settings_window(pid);
        window.is_some()
    });
    report.check(
        "A152",
        window.is_some(),
        "the panel's gear opens the settings",
    );
    away();
    if let Some(window) = window {
        // The page loads, and goes to the Notch page.
        let notch_page = until(Duration::from_secs(20), || {
            window_words(platform, window).contains("howmuchtoshow")
        });
        shot(platform, shots, "settings");
        report.if_seen(
            "A152 A153",
            notch_page,
            "the gear lands on the Notch page of the settings (notch-shell-settings.png)",
            "the settings page could not be read",
        );
        // SAFETY: the settings window of the app.
        unsafe { SetForegroundWindow(window) };
        pause(500);
        type_words("memory");
        let found = until(Duration::from_secs(8), || {
            let words = window_words(platform, window);
            words.contains("itsown") && !words.contains("howmuchtoshow")
        });
        shot(platform, shots, "search");
        report.if_seen(
            "A154 A170",
            found,
            "typing searches the page, and shows Beekeeper's live processor and memory (notch-shell-search.png)",
            "the search's results could not be read",
        );
        press(&[VK_ESCAPE]);
        pause(500);
        press(&[VK_ESCAPE]);
        report.if_seen(
            "A154",
            until(Duration::from_secs(5), || settings_window(pid).is_none()),
            "Esc clears the search, then closes the window",
            "the window did not get the test's keys",
        );
        post(window, WM_CLOSE, 0, 0);
        until(Duration::from_secs(5), || settings_window(pid).is_none());
    }

    pause(1000);
    notch.right_click();
    waits_for_menu();
    press(&[u16::from(b'S')]);
    let mut window = None;
    until(Duration::from_secs(30), || {
        window = settings_window(pid);
        window.is_some()
    });
    report.check(
        "A152",
        window.is_some(),
        "Settings in the notch's right-click menu opens the settings",
    );
    away();
    let Some(window) = window else { return };
    until(Duration::from_secs(20), || {
        window_words(platform, window).contains("howmuchtoshow")
    });
    // SAFETY: the settings window of the app.
    unsafe { SetForegroundWindow(window) };
    pause(500);
    type_words("panel size");
    until(Duration::from_secs(8), || {
        window_words(platform, window).contains("whenitisopen")
    });
    press(&[VK_TAB]);
    press(&[VK_RIGHT]);
    let previewed = notch.waits_open(true);
    shot(platform, shots, "preview");
    let closed = previewed && notch.waits_open(false);
    let size = saved(settings).and_then(|s| s["notch"]["panelScale"].as_i64());
    report.if_seen(
        "A155 A163",
        previewed && closed && size == Some(105),
        "Tab and the arrows move the panel size, and the panel shows at it for a moment (notch-shell-preview.png)",
        &format!("the keys did not reach the slider: size {size:?}, opened {previewed}, closed {closed}"),
    );
    post(window, WM_CLOSE, 0, 0);
    until(Duration::from_secs(5), || settings_window(pid).is_none());
    pause(1000);
}

/// Restart from the tray, a second start, and Quit with the settings open.
fn lifecycle(report: &mut Report, app: &mut App, user: &Path, log: &Path, tray: &Tray) {
    let old = app.0.id();
    if !tray.choose("Restart Beekeeper") {
        report.if_seen(
            "A147",
            false,
            "",
            "the tray's menu could not be opened here",
        );
        return;
    }
    let left = until(Duration::from_secs(30), || {
        app.0.try_wait().is_ok_and(|status| status.is_some())
    });
    let mut new = None;
    until(Duration::from_secs(60), || {
        new = windows()
            .into_iter()
            .find(|&w| class_of(w) == "BeekeeperNotch" && pid_of(w) != old)
            .map(pid_of);
        new.is_some()
    });
    report.check(
        "A147",
        left && new.is_some(),
        "Restart Beekeeper ends this run and starts another, with its notch",
    );
    let Some(new) = new else { return };
    let restarted = Restarted(new);
    let Some(notch) = started(new) else { return };
    pause(5000);

    let bar = || {
        windows().into_iter().any(|window| {
            pid_of(window) == new
                && visible(window)
                && title_of(window) == "Beekeeper"
                && !class_of(window).starts_with("BeekeeperNotch")
        })
    };
    let hidden_before = !bar();
    let mut second = App(launch(user, log));
    let ended = until(Duration::from_secs(30), || {
        second.0.try_wait().is_ok_and(|status| status.is_some())
    });
    report.check(
        "A148",
        ended && visible(notch.input),
        "a second start hands over to the running app and ends",
    );
    report.if_seen(
        "A148",
        hidden_before && until(Duration::from_secs(10), bar),
        "the running app then shows its assistant",
        "its assistant's window could not be told apart here",
    );
    press(&[VK_ESCAPE]);
    pause(1000);

    let Some(tray) = Tray::of(new) else {
        report.check("A146", false, "the restarted app has its tray icon");
        return;
    };
    tray.choose("Settings");
    let open = until(Duration::from_secs(30), || settings_window(new).is_some());
    // The tray is no input of this app's: Windows would leave a new window behind.
    let front = until(Duration::from_secs(5), || {
        // SAFETY: no arguments.
        settings_window(new).is_some_and(|window| unsafe { GetForegroundWindow() } == window)
    });
    let fits = settings_window(new).is_some_and(|window| {
        let (q, work) = (area(window), work_area());
        q.bottom - q.top <= work.bottom - work.top
    });
    report.check(
        "B11",
        front && fits,
        &format!(
            "Settings from the tray opens in front and fits the screen (front {front}, fits {fits})"
        ),
    );
    tray.choose("Quit");
    let gone = until(Duration::from_secs(30), || {
        window_of("BeekeeperNotch", new).is_none() && settings_window(new).is_none()
    });
    report.check(
        "A146",
        open && gone,
        &format!("Quit ends the app, its notch and its settings window (open {open}, gone {gone})"),
    );
    if !gone {
        let before = threads(new);
        pause(2000);
        let busy = spent(&before, &threads(new));
        let _ = writeln!(
            std::io::stderr(),
            "\nnotch unseen A146 still running, ms of its busiest threads in 2 s: {busy}"
        );
        // Ended here, so that the later start is measured all the same
        drop(restarted);
    }
    pause(2000);
    let began = Instant::now();
    let later = App(launch(user, log));
    let id = later.0.id();
    let placed = until(Duration::from_secs(30), || {
        ["BeekeeperNotch", "BeekeeperNotchGlass"]
            .into_iter()
            .all(|class| {
                window_of(class, id).is_some_and(|window| {
                    let q = area(window);
                    q.bottom - q.top > 10 && q.left > 0
                })
            })
    });
    let took = began.elapsed().as_millis();
    // The row's 2 s, which the installed release build has room in: CI times the slower debug build.
    report.check(
        "B8",
        placed && took < 2000,
        &format!("a later start has both the notch's windows in place in {took} ms"),
    );
    // Idle once the windows that are made ahead of their first use are ready
    away();
    pause(20_000);
    let glass = window_of("BeekeeperNotch", id);
    // SAFETY: a window of the app; the message carries no pointer.
    let did = || glass.map_or(0, |glass| unsafe { SendMessageW(glass, WM_CONTA, 0, 0) } as u64);
    let before = did();
    let idle = footprint(id);
    let after = did();
    let figures = format!(
        "{} MB private ({} MB working set) in {} processes, {} ms of processor in 10 s, idle",
        idle.private, idle.working, idle.processes, idle.busy
    );
    let little = idle.private < 600 && idle.busy < 300;
    report.if_seen("B9", little, &figures, &figures);
    if little {
        return;
    }
    // The report keeps the lines that begin so, cut at 180 characters
    for line in [
        format!("notch unseen B9 MB/ms in 10 s: {}", idle.by_process),
        format!("notch unseen B9 threads, ms: {}", idle.by_thread),
        format!(
            "notch unseen B9 glass in 10 s or more: {} frames, {} wakes, moving {:#x}",
            ((after >> 48) as u16).wrapping_sub((before >> 48) as u16),
            ((after >> 32) as u16).wrapping_sub((before >> 32) as u16),
            after as u32,
        ),
    ] {
        let _ = writeln!(std::io::stderr(), "\n{line}");
    }
}

/// What `root` and every process it started (its web views) hold and use when idle.
struct Footprint {
    private: u64,
    working: u64,
    processes: usize,
    busy: u64,
    /// "app 300/120, view 210/400": MB private and ms of processor in 10 s, the largest first.
    by_process: String,
    /// "agents 90, notch-data 50": ms of processor in 10 s, the busiest of `root`'s threads first.
    by_thread: String,
}

/// Private and working set in MB, and processor time in ms taken in 10 s.
fn footprint(root: u32) -> Footprint {
    let family = family(root);
    let read = || {
        family
            .iter()
            .map(|(pid, _)| counted(*pid))
            .collect::<Vec<_>>()
    };
    let (before, threads_before) = (read(), threads(root));
    pause(10_000);
    let (after, threads_after) = (read(), threads(root));
    let (mut private, mut working, mut busy) = (0, 0, 0);
    let mut processes = Vec::new();
    for ((_, name), (before, after)) in family.iter().zip(before.iter().zip(&after)) {
        let Some((own, set, time)) = *after else {
            continue;
        };
        let used = time.saturating_sub(before.map_or(0, |b| b.2));
        private += own;
        working += set;
        busy += used;
        processes.push((own >> 20, used, name.as_str()));
    }
    processes.sort_by_key(|&(own, ..)| std::cmp::Reverse(own));
    Footprint {
        private: private >> 20,
        working: working >> 20,
        processes: family.len(),
        busy,
        by_process: processes
            .iter()
            .map(|(own, used, name)| format!("{name} {own}/{used}"))
            .collect::<Vec<_>>()
            .join(", "),
        by_thread: spent(&threads_before, &threads_after),
    }
}

/// "agents 90, notch-data 50": the processor time in ms that threads took between two looks, the busiest first.
fn spent(before: &HashMap<u32, (String, u64)>, after: &HashMap<u32, (String, u64)>) -> String {
    let mut threads: Vec<(u64, &str)> = after
        .iter()
        .map(|(tid, (name, time))| {
            let had = before.get(tid).map_or(0, |b| b.1);
            (time.saturating_sub(had), name.as_str())
        })
        .filter(|&(used, _)| used >= 10)
        .collect();
    threads.sort_by_key(|&(used, _)| std::cmp::Reverse(used));
    threads
        .iter()
        .take(7)
        .map(|(used, name)| format!("{name} {used}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A nul-terminated UTF-16 name.
fn wide_name(name: &[u16]) -> String {
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    String::from_utf16_lossy(&name[..end])
}

/// `root` and its descendants, each with its program's name ("app" for `root`, "view" for a web view's).
fn family(root: u32) -> Vec<(u32, String)> {
    // SAFETY: a snapshot, closed below, and an entry that says its size.
    let all = unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut all = Vec::new();
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let name = wide_name(&entry.szExeFile);
            let name = match name.trim_end_matches(".exe") {
                "msedgewebview2" => "view".to_string(),
                other => other.to_string(),
            };
            all.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        all
    };
    let mut family = vec![(root, "app".to_string())];
    let mut at = 0;
    while let Some(&(parent, _)) = family.get(at) {
        let children: Vec<(u32, String)> = all
            .iter()
            .filter(|(pid, of, _)| *of == parent && !family.iter().any(|(had, _)| had == pid))
            .map(|(pid, _, name)| (*pid, name.clone()))
            .collect();
        family.extend(children);
        at += 1;
    }
    family
}

/// The modules of a process: where each begins and ends, and its name without ".dll".
fn modules(pid: u32) -> Vec<(usize, usize, String)> {
    // SAFETY: a snapshot, closed below, and an entry that says its size.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid);
        let mut entry: MODULEENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<MODULEENTRY32W>() as u32;
        let mut found = Vec::new();
        let mut more = Module32FirstW(snapshot, &mut entry);
        while more != 0 {
            let base = entry.modBaseAddr as usize;
            let name = wide_name(&entry.szModule).to_lowercase();
            found.push((
                base,
                base + entry.modBaseSize as usize,
                name.trim_end_matches(".dll").to_string(),
            ));
            more = Module32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        found
    }
}

/// Where a thread started; 0 when Windows does not tell.
fn start_address(thread: HANDLE) -> usize {
    type Query = unsafe extern "system" fn(HANDLE, i32, *mut c_void, u32, *mut u32) -> i32;
    // SAFETY: ntdll's NtQueryInformationThread has this signature, and ThreadQuerySetWin32StartAddress (9) writes one
    // pointer.
    unsafe {
        let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        let Some(query) = GetProcAddress(ntdll, c"NtQueryInformationThread".as_ptr().cast()) else {
            return 0;
        };
        let query = std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(query);
        let mut at = 0_usize;
        query(
            thread,
            9,
            (&raw mut at).cast(),
            size_of::<usize>() as u32,
            std::ptr::null_mut(),
        );
        at
    }
}

/// The threads of a process by id, with their names (else the module they started in) and the processor time they have
/// taken, in ms.
fn threads(pid: u32) -> HashMap<u32, (String, u64)> {
    let modules = modules(pid);
    let mut found = HashMap::new();
    // SAFETY: a snapshot, closed below, and an entry that says its size; each thread's handle is closed and its name
    // freed.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snapshot, &mut entry);
        while more != 0 {
            if entry.th32OwnerProcessID == pid {
                let thread = OpenThread(THREAD_QUERY_INFORMATION, 0, entry.th32ThreadID);
                if !thread.is_null() {
                    let mut times: [FILETIME; 4] = std::mem::zeroed();
                    let [made, ended, kernel, user] = &mut times;
                    if GetThreadTimes(thread, made, ended, kernel, user) != 0 {
                        let mut named = std::ptr::null_mut();
                        let mut name = String::new();
                        if GetThreadDescription(thread, &mut named) >= 0 && !named.is_null() {
                            let len = (0..).take_while(|&i| *named.add(i) != 0).count();
                            name = String::from_utf16_lossy(std::slice::from_raw_parts(named, len));
                            LocalFree(named.cast());
                        }
                        if name.is_empty() {
                            let at = start_address(thread);
                            name = modules
                                .iter()
                                .find(|(from, to, _)| (*from..*to).contains(&at))
                                .map_or_else(|| "unnamed".to_string(), |m| m.2.clone());
                        }
                        found.insert(entry.th32ThreadID, (name, ms(&times[2]) + ms(&times[3])));
                    }
                    CloseHandle(thread);
                }
            }
            more = Thread32Next(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    found
}

/// A FILETIME duration in ms.
fn ms(t: &FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10_000
}

/// Private bytes, working set and processor time (ms) of a process, where it can be read.
fn counted(pid: u32) -> Option<(u64, u64, u64)> {
    // SAFETY: a handle opened to read its figures, closed below, and structs that say their sizes.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut memory: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let sized = GetProcessMemoryInfo(process, (&raw mut memory).cast(), size) != 0;
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let [made, ended, kernel, user] = &mut times;
        let timed = GetProcessTimes(process, made, ended, kernel, user) != 0;
        CloseHandle(process);
        (sized && timed).then(|| {
            (
                memory.PrivateUsage as u64,
                memory.WorkingSetSize as u64,
                ms(&times[2]) + ms(&times[3]),
            )
        })
    }
}

#[test]
fn the_notchs_shortcuts_tray_menus_and_settings_work_in_the_app() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("Only on a CI machine: it presses global shortcuts.");
        return;
    }
    // SAFETY: no pointers.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let folder = std::env::temp_dir().join(format!("bk-notch-shell-{}", std::process::id()));
    let user = folder.join("Beekeeper");
    fs::create_dir_all(&user).unwrap();
    let settings = user.join("settings.json");
    fs::write(&settings, SETTINGS).unwrap();
    let shots = std::env::var_os("GITHUB_WORKSPACE").map_or_else(
        || folder.clone(),
        |workspace| PathBuf::from(workspace).join("native-result").join("shots"),
    );
    fs::create_dir_all(&shots).unwrap();
    let log = shots.join("notch-shell-log.txt.png");
    let trouble = PathBuf::from(std::env::var_os("APPDATA").expect("AppData"))
        .join("com.atharv.beekeeper.native")
        .join("notch.log");
    let before = fs::read_to_string(&trouble).map_or(0, |log| log.len());
    // SAFETY: a shortcut of this thread, held until the test ends.
    let taken = unsafe {
        RegisterHotKey(
            null_mut(),
            1,
            MOD_WIN | MOD_ALT | MOD_NOREPEAT,
            u32::from(b'A'),
        )
    };
    assert!(
        taken != 0 || held(MOD_WIN | MOD_ALT, b'A'),
        "Win+Alt+A is taken"
    );

    let mut app = App(launch(&user, &log));
    let pid = app.0.id();
    away();
    let notch = started(pid).expect("the notch shows");
    let platform = SystemPlatform::new(folder.join("platform"), None);
    let mut report = Report::default();
    shortcuts(&mut report, &notch, &settings, &trouble, before);
    hidden(&mut report, &notch);
    microphone(&mut report, &platform, &shots);
    let icon = tray(&mut report, &notch, pid, &settings);
    settings_page(&mut report, &notch, pid, &platform, &shots, &settings);
    if let Some(icon) = icon {
        lifecycle(&mut report, &mut app, &user, &log, &icon);
    }
    drop(app);
    // SAFETY: the shortcut taken above.
    unsafe { UnregisterHotKey(null_mut(), 1) };
    let _ = fs::remove_dir_all(&folder);
    assert!(report.failed.is_empty(), "{:#?}", report.failed);
}
