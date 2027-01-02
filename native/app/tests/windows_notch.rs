//! The glass notch's live alerts in the built app on real Windows, end to end: something happens, the app's watcher
//! makes an alert of it, the glass drops it down (read off the screen with Windows' own text recognition and kept in
//! `native-result/shots/notch-app-alerts.png`) and a click opens the thing. Then over a game and a video. Each behaviour
//! seen writes a line `notch seen A<n>: …` (native/NOTCH-PARITY.md). Only on a CI machine (`GITHUB_ACTIONS`): it presses
//! keys and global shortcuts, writes to Downloads and the app's data, and takes the screen.
#![cfg(windows)]

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::Platform;
use beekeeper_core::circle::Crop;
use beekeeper_core::notch::agents::{ASK, DONE, OPTION};
use beekeeper_platform::notch::alerts::Places;
use beekeeper_platform::{SystemPlatform, ocr, screen};
use windows::Media::{MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls};
use windows::Win32::System::WinRT::{
    ISystemMediaTransportControlsInterop, RO_INIT_MULTITHREADED, RoInitialize,
};
use windows::core::HSTRING;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, VK_CAPITAL, VK_CONTROL, VK_MENU, keybd_event, mouse_event,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumWindows,
    FindWindowW, GWL_EXSTYLE, GetClassNameW, GetCursorInfo, GetForegroundWindow, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, MSG, PM_REMOVE,
    PeekMessageW, PostMessageW, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, WM_CLOSE,
    WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
    WTS_SESSION_UNLOCK,
};

const SETTINGS: &str = r#"{"onboarding":{"completed":true},"notch":{"capturable":true,"notifications":false,
"clipboard":false,"agents":true,"agentsT3":false,"agentsAntigravity":false,"keyMicrophone":"ctrl",
"keyAgents":"ctrl"}}"#;
const ROLE: &str = "BK_NOTCH_APP_STAND_IN";
const CLASS: &str = "BkNotchAppStandIn";
/// The part of the screen where the drop-downs show, at its top middle.
const ACROSS: usize = 460;
const DOWN: usize = 100;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn pause(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn appears<T>(within: Duration, mut look: impl FnMut() -> Option<T>) -> Option<T> {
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

fn screen_size() -> (i32, i32) {
    // SAFETY: questions about the main screen.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn point(x: i32, y: i32) {
    let (width, height) = screen_size();
    let absolute = |v: i32, of: i32| ((v * 65_535 + of - 2) / (of - 1)).max(0);
    let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE;
    // SAFETY: a move of the pointer.
    unsafe { mouse_event(flags, absolute(x, width), absolute(y, height), 0, 0) };
    pause(40);
}

/// Out of the way of the notch, on the bare desktop.
fn away() {
    let (width, height) = screen_size();
    point(width / 2, height * 3 / 5);
}

fn click() {
    // SAFETY: the left button pressed and let go.
    unsafe {
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        thread::sleep(Duration::from_millis(60));
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    }
    pause(60);
}

/// Keys pressed together, and let go in the reverse order.
fn press(keys: &[u16]) {
    // SAFETY: keys pressed and let go.
    unsafe {
        for &key in keys {
            keybd_event(key as u8, 0, 0, 0);
        }
        for &key in keys.iter().rev() {
            keybd_event(key as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

/// Every top level window, hidden ones too.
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

/// The glass's input window covers a panel, not the pill or a drop-down.
fn open_panel(input: HWND) -> bool {
    let rect = area(input);
    visible(input) && rect.bottom - rect.top > 150
}

fn cursor_shown() -> bool {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut cursor: CURSORINFO = unsafe { std::mem::zeroed() };
    cursor.cbSize = size_of::<CURSORINFO>() as u32;
    // SAFETY: the struct with its size set.
    unsafe { GetCursorInfo(&mut cursor) != 0 && cursor.flags & CURSOR_SHOWING != 0 }
}

fn close(window: HWND) {
    // SAFETY: a handle that may be gone, which this answers.
    unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
}

/// Letters and digits only, small, as the words are compared.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The screen as the test reads it, the pictures kept for the CI, and what was seen.
struct Seen {
    platform: SystemPlatform,
    shots: PathBuf,
    sheet: Vec<u8>,
    failed: Vec<String>,
}

impl Seen {
    fn report(&mut self, rows: &str, what: &str, ok: bool) {
        let state = if ok { "seen" } else { "FAILED" };
        let line = format!("notch {state} {rows}: {what}");
        let _ = writeln!(std::io::stderr(), "{line}");
        if !ok {
            self.failed.push(line);
        }
    }

    fn unseen(&self, rows: &str, why: &str) {
        let _ = writeln!(std::io::stderr(), "notch unseen {rows}: {why}");
    }

    /// The screen's width and its pixels, red first.
    fn screen(&self) -> (usize, usize, Vec<u8>, Vec<u8>) {
        let picture = self.platform.capture_screen().expect("a screenshot");
        let (width, height, pixels) = screen::rgba(&picture.png).expect("its pixels");
        (width, height, pixels, picture.png)
    }

    /// The top middle of the screen, blue first.
    fn top(&self) -> (Vec<u8>, Vec<u8>, Crop) {
        let (width, _, pixels, png) = self.screen();
        let left = (width - ACROSS) / 2;
        let mut crop = Vec::with_capacity(ACROSS * DOWN * 4);
        for row in 0..DOWN {
            let from = (row * width + left) * 4;
            for &[r, g, b, _] in pixels[from..from + ACROSS * 4].as_chunks::<4>().0 {
                crop.extend([b, g, r, 255]);
            }
        }
        let place = Crop {
            x: left as u32,
            y: 0,
            width: ACROSS as u32,
            height: DOWN as u32,
        };
        (crop, png, place)
    }

    /// Adds a piece of the screen to the CI's picture of the drop-downs.
    fn keep(&mut self, crop: &[u8]) {
        self.sheet.extend_from_slice(crop);
        let height = self.sheet.len() / (ACROSS * 4);
        let picture = screen::from_bgrx(ACROSS as u32, height as u32, &self.sheet);
        if let Ok(picture) = picture {
            let _ = fs::write(self.shots.join("notch-app-alerts.png"), picture.png);
        }
    }

    /// Whether the drop-down says one of `words` within `limit`; kept in the picture when it does.
    fn reads(&mut self, words: &[&str], limit: Duration) -> Option<String> {
        let end = Instant::now() + limit;
        let mut last = String::new();
        while Instant::now() < end {
            let (crop, png, place) = self.top();
            match ocr::read_text(&png, place, 3.0) {
                Ok((lines, _)) => {
                    let text: Vec<&str> = lines
                        .iter()
                        .flat_map(|line| &line.words)
                        .map(|word| word.text.as_str())
                        .collect();
                    last = plain(&text.join(" "));
                    if words.iter().any(|word| last.contains(word)) {
                        self.keep(&crop);
                        return Some(last);
                    }
                }
                Err(error) => self.unseen("A42", &format!("no text is read here: {error:?}")),
            }
            pause(100);
        }
        let _ = writeln!(std::io::stderr(), "read last: {last}");
        None
    }

    /// How much redder than green the middle of the glass's area is, on average.
    fn redness(&self, input: HWND) -> i32 {
        let rect = area(input);
        let (width, height, pixels, _) = self.screen();
        let clamp = |v: i32, most: usize| usize::try_from(v).unwrap_or(0).min(most);
        let (across, down) = ((rect.right - rect.left) / 4, (rect.bottom - rect.top) / 4);
        let (left, right) = (
            clamp(rect.left + across, width),
            clamp(rect.right - across, width),
        );
        let (top, bottom) = (
            clamp(rect.top + down, height),
            clamp(rect.bottom - down, height),
        );
        let mut sum = 0i64;
        let mut count = 0i64;
        for y in top..bottom {
            for x in left..right {
                let at = (y * width + x) * 4;
                sum += i64::from(pixels[at]) - i64::from(pixels[at + 1]);
                count += 1;
            }
        }
        (sum / count.max(1)) as i32
    }

    /// A click on the drop-down, then the pointer away.
    fn click_alert(input: HWND) {
        let rect = area(input);
        point((rect.left + rect.right) / 2, rect.bottom - 20);
        pause(150);
        click();
        pause(150);
        away();
    }
}

struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Not a test: what the notch test runs of a copy of this program, a red window over the whole screen, or a player of
/// songs, until ended.
#[test]
fn stand_in() {
    let Some(role) = std::env::var_os(ROLE) else {
        return;
    };
    if role == "player" {
        play_songs().expect("a player of songs");
        return;
    }
    let (width, height) = screen_size();
    own_window(WS_EX_TOPMOST, 0, 0, width, height);
    pump(Duration::from_secs(120));
}

fn own_window(extended: u32, x: i32, y: i32, width: i32, height: i32) -> HWND {
    let class = wide(CLASS);
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut described: WNDCLASSW = unsafe { std::mem::zeroed() };
    described.lpfnWndProc = Some(DefWindowProcW);
    described.lpszClassName = class.as_ptr();
    // SAFETY: the handle of this program, a brush that the class keeps and a name that lives through the calls.
    unsafe {
        described.hInstance = GetModuleHandleW(std::ptr::null());
        described.hbrBackground = CreateSolidBrush(0x0000_00FF);
        RegisterClassW(&described);
    }
    // SAFETY: nul terminated strings.
    let window = unsafe {
        CreateWindowExW(
            extended,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            x,
            y,
            width,
            height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            described.hInstance,
            std::ptr::null(),
        )
    };
    assert!(!window.is_null());
    window
}

/// This thread's messages, for that long.
fn pump(time: Duration) {
    let end = Instant::now() + time;
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while Instant::now() < end {
        // SAFETY: this thread's own messages.
        unsafe {
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
        pause(10);
    }
}

/// A player as Windows lists one: a song, and another a few seconds later.
fn play_songs() -> windows::core::Result<()> {
    // SAFETY: WinRT for this thread, for as long as the process runs.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }?;
    let window = own_window(0, 40, 200, 240, 140);
    let interop = windows::core::factory::<
        SystemMediaTransportControls,
        ISystemMediaTransportControlsInterop,
    >()?;
    // SAFETY: a window of this thread.
    let controls: SystemMediaTransportControls =
        unsafe { interop.GetForWindow(windows::Win32::Foundation::HWND(window)) }?;
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    let display = controls.DisplayUpdater()?;
    display.SetType(MediaPlaybackType::Music)?;
    let say = |title: &str| -> windows::core::Result<()> {
        let music = display.MusicProperties()?;
        music.SetTitle(&HSTRING::from(title))?;
        music.SetArtist(&HSTRING::from("The Testers"))?;
        display.Update()
    };
    say("Blue Monday")?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    pump(Duration::from_secs(5));
    say("Neon Skyline")?;
    pump(Duration::from_secs(60));
    Ok(())
}

/// The player of songs, until dropped.
struct Player(Child);

impl Player {
    fn start(program: &Path) -> Player {
        Player(
            Command::new(program)
                .args(["--exact", "stand_in", "--nocapture", "--test-threads=1"])
                .env(ROLE, "player")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("the player starts"),
        )
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A full screen window of another program in front, until dropped.
struct Stand(Child);

impl Stand {
    /// None when it cannot be brought to the front.
    fn start(program: &Path) -> Option<Stand> {
        let child = Command::new(program)
            .args(["--exact", "stand_in", "--nocapture", "--test-threads=1"])
            .env(ROLE, "full")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the stand-in starts");
        let stand = Stand(child);
        let window = appears(Duration::from_secs(10), || {
            window_of(CLASS, stand.0.id()).filter(|&window| visible(window))
        })?;
        let (width, height) = screen_size();
        (0..3)
            .any(|_| {
                point(width / 2, height / 2);
                click();
                // SAFETY: no arguments.
                appears(Duration::from_secs(2), || {
                    (unsafe { GetForegroundWindow() } == window).then_some(())
                })
                .is_some()
            })
            .then_some(stand)
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Claude Code's hook as it runs it (`ask`, or `done` once it is over): the note goes to the notch.
fn agent_hook(what: &str) {
    const INPUT: &str = r#"{"hook_event_name":"PermissionRequest","session_id":"bk-notch-test",
"cwd":"C:\\work\\demo","tool_name":"Bash","tool_input":{"command":"cargo test"}}"#;
    let mut child = Command::new(env!("CARGO_BIN_EXE_beekeeper"))
        .args([OPTION, "claude", what])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the hook runs");
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(INPUT.as_bytes());
    }
    let _ = child.wait();
}

/// The temporary folder by its long names: the runner gives it with short ones (RUNNER~1).
fn temp() -> PathBuf {
    let folder = std::env::temp_dir()
        .canonicalize()
        .expect("the temporary folder");
    match folder.to_str().and_then(|f| f.strip_prefix(r"\\?\")) {
        Some(long) => PathBuf::from(long),
        None => folder,
    }
}

#[test]
fn live_alerts_drop_from_the_glass_and_a_click_opens_the_thing() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("Only on a CI machine: it presses global shortcuts.");
        return;
    }
    let pid = std::process::id();
    let folder = temp().join(format!("bk-notch-app-{pid}"));
    let user = folder.join("Beekeeper");
    fs::create_dir_all(&user).unwrap();
    fs::write(user.join("settings.json"), SETTINGS).unwrap();
    // The app's own data: an older version was here, which is news.
    let data = PathBuf::from(std::env::var_os("APPDATA").expect("AppData"))
        .join("com.atharv.beekeeper.native");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("notch-version.txt"), "0.0.1").unwrap();
    let shots = std::env::var_os("GITHUB_WORKSPACE").map_or_else(
        || folder.clone(),
        |workspace| PathBuf::from(workspace).join("native-result").join("shots"),
    );
    fs::create_dir_all(&shots).unwrap();
    let log = folder.join("app.log");
    let app = App(Command::new(env!("CARGO_BIN_EXE_beekeeper"))
        .env("BEEKEEPER_USER_DATA", &user)
        .stdout(Stdio::null())
        .stderr(File::create(&log).unwrap())
        .spawn()
        .expect("the app starts"));
    let id = app.0.id();
    let mut seen = Seen {
        platform: SystemPlatform::new(folder.join("platform"), None),
        shots,
        sheet: Vec::new(),
        failed: Vec::new(),
    };
    away();
    let input = appears(Duration::from_secs(60), || window_of("BeekeeperNotch", id));
    let input = input.expect("the notch shows");
    let alerts = appears(Duration::from_secs(30), || {
        window_of("BeekeeperNotchAlerts", id)
    })
    .expect("the live alerts start");

    // An update since the last run.
    let updated = seen.reads(&["updatedto"], Duration::from_secs(30));
    seen.report(
        "A65",
        "'Updated to 0.1.0' drops once after an update",
        updated.is_some(),
    );
    if updated.is_some() {
        Seen::click_alert(input);
        let title = wide("Beekeeper Settings");
        let settings = appears(Duration::from_secs(30), || {
            // SAFETY: a nul terminated title.
            let window = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
            (!window.is_null() && visible(window)).then_some(window)
        });
        seen.report(
            "A49",
            "a click on it opens the settings",
            settings.is_some(),
        );
        if let Some(window) = settings {
            close(window);
            pause(1000);
        }
    }

    // Caps Lock, on and off again.
    press(&[VK_CAPITAL]);
    let on = seen.reads(&["capslock"], Duration::from_secs(5));
    seen.report("A53", "'Caps Lock on' drops from the glass", on.is_some());
    press(&[VK_CAPITAL]);
    pause(2500);

    // The microphone's key without a microphone, and the agents' key with none waiting: toasts.
    press(&[VK_CONTROL, VK_MENU, u16::from(b'V')]);
    let words = ["nomicrophone", "microphoneoff"];
    let mic = seen.reads(&words, Duration::from_secs(5));
    seen.report(
        "A68",
        "the microphone's key says what it did",
        mic.is_some(),
    );
    if mic.is_some_and(|said| said.contains("microphoneoff")) {
        press(&[VK_CONTROL, VK_MENU, u16::from(b'V')]);
    }
    pause(2500);
    press(&[VK_CONTROL, VK_MENU, u16::from(b'A')]);
    let none = seen.reads(&["noagent", "waitingforyou"], Duration::from_secs(5));
    seen.report("A68", "'No agent is waiting for you' drops", none.is_some());
    pause(2500);

    // A download, as a browser finishes one; its first moments are kept frame by frame.
    let downloads = Places::windows().downloads.expect("Downloads");
    let file = downloads.join(format!("quarterly-report-{pid}.txt"));
    let coming = downloads.join(format!("quarterly-report-{pid}.txt.crdownload"));
    fs::write(&coming, vec![b'x'; 3000]).unwrap();
    let mut mark = coming.clone().into_os_string();
    mark.push(":Zone.Identifier");
    fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    fs::rename(&coming, &file).unwrap();
    for _ in 0..8 {
        let (crop, _, _) = seen.top();
        seen.keep(&crop);
        pause(60);
    }
    let said = seen.reads(&["quarterly"], Duration::from_secs(4));
    seen.report(
        "A56 A48",
        "a finished download drops from the glass",
        said.is_some(),
    );
    let before = windows();
    if said.is_some() {
        Seen::click_alert(input);
        let explorer = appears(Duration::from_secs(20), || {
            windows()
                .into_iter()
                .find(|window| !before.contains(window) && class_of(*window) == "CabinetWClass")
        });
        match explorer {
            Some(window) => {
                seen.report(
                    "A49 A56",
                    "a click on it shows the file in File Explorer",
                    true,
                );
                close(window);
            }
            None => seen.unseen("A49", "no File Explorer window came for the click"),
        }
        pause(1000);
    }
    let _ = fs::remove_file(&file);

    // Unlocked: the message that Windows sends, to the app's watcher.
    // SAFETY: a window of the app; the message carries no pointer.
    unsafe { PostMessageW(alerts, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK as usize, 0) };
    let greeted = seen.reads(&["welcomeback"], Duration::from_secs(6));
    seen.report("A57", "'Welcome back' drops on unlock", greeted.is_some());
    if greeted.is_some() {
        Seen::click_alert(input);
        let home = appears(Duration::from_secs(5), || open_panel(input).then_some(()));
        seen.report("A49 A57", "a click on it opens Home", home.is_some());
        // In and out again, which closes it.
        let rect = area(input);
        point((rect.left + rect.right) / 2, rect.top + 40);
        pause(400);
        away();
        appears(Duration::from_secs(5), || {
            (!open_panel(input)).then_some(())
        });
    }

    // A song that a player changes: the first it plays is no news, the change drops down and leads to it.
    {
        let tall = |input: HWND| {
            let rect = area(input);
            rect.bottom - rect.top
        };
        pause(2000);
        let pill = tall(input);
        let dropped = |within| {
            appears(Duration::from_secs(within), || {
                (tall(input) > pill + 12).then_some(())
            })
            .is_some()
        };
        let player = Player::start(&std::env::current_exe().unwrap());
        let quiet = !dropped(3);
        let changed = dropped(12)
            && seen
                .reads(&["neonskyline"], Duration::from_secs(3))
                .is_some();
        seen.report(
            "A50",
            "a change of song drops down with its title; the first song seen does not",
            quiet && changed,
        );
        if changed {
            let its = appears(Duration::from_secs(5), || window_of(CLASS, player.0.id()));
            Seen::click_alert(input);
            let forward = its.is_some_and(|its| {
                appears(Duration::from_secs(5), || {
                    // SAFETY: no arguments.
                    (unsafe { GetForegroundWindow() } == its).then_some(())
                })
                .is_some()
            });
            seen.report("A50", "a click on it brings the player forward", forward);
        }
        drop(player);
        pause(2000);
    }

    // The call's key is not taken while nothing fills the screen.
    press(&[VK_CONTROL, VK_MENU, u16::from(b'N')]);
    pause(1000);
    seen.report(
        "A99",
        "Ctrl+Alt+N is not taken on the desktop",
        !open_panel(input),
    );

    // Over a game.
    let me = std::env::current_exe().unwrap();
    let game = folder.join(r"steamapps\common\BK Test Game\bkgame.exe");
    let film = folder.join(r"video\bkplayer.exe");
    for copy in [&game, &film] {
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(&me, copy).unwrap();
    }
    let mut over_game = None;
    if let Some(stand) = Stand::start(&game) {
        let gone = appears(Duration::from_secs(5), || (!visible(input)).then_some(()));
        seen.report(
            "A96",
            "a full screen game sends the notch away",
            gone.is_some(),
        );
        let through = appears(Duration::from_secs(3), || {
            // SAFETY: a window of the app.
            let style = unsafe { GetWindowLongPtrW(input, GWL_EXSTYLE) };
            (style & WS_EX_TRANSPARENT as isize != 0).then_some(())
        });
        seen.report(
            "A97 A98",
            "over a Steam game clicks pass the glass",
            through.is_some(),
        );
        if cursor_shown() {
            let (width, _) = screen_size();
            point(width / 2 - 2, 0);
            point(width / 2, 0);
            pause(2000);
            seen.report(
                "A101",
                "over a game the top edge does not call it",
                !visible(input),
            );
        }
        let (width, height) = screen_size();
        point(width / 2, height / 2);
        press(&[VK_CONTROL, VK_MENU, u16::from(b'N')]);
        let called = appears(Duration::from_secs(5), || open_panel(input).then_some(()));
        seen.report("A99", "Ctrl+Alt+N calls it over a game", called.is_some());
        if called.is_some() {
            pause(1000);
            over_game = Some(seen.redness(input));
            let (crop, _, _) = seen.top();
            seen.keep(&crop);
            press(&[VK_CONTROL, VK_MENU, u16::from(b'N')]);
            let sent = appears(Duration::from_secs(5), || (!visible(input)).then_some(()));
            seen.report("A99", "and again sends it away", sent.is_some());
        }
        // An agent in a terminal asks to run something. Once its drop-downs have left, the call's shortcut shows its
        // request instead of the panel.
        agent_hook(ASK);
        let words = ["claudecode", "waitingforyourreply"];
        let asked = seen.reads(&words, Duration::from_secs(8)).is_some();
        let left =
            asked && appears(Duration::from_secs(40), || (!visible(input)).then_some(())).is_some();
        if left {
            press(&[VK_CONTROL, VK_MENU, u16::from(b'N')]);
            let card = seen.reads(&["wantstorun", "cargotest"], Duration::from_secs(5));
            seen.report(
                "A100",
                "called over a game while an agent asks, its request shows",
                card.is_some(),
            );
        } else {
            seen.unseen("A100", "the agent's wait did not drop and leave");
        }
        // Answered: the card goes.
        agent_hook(DONE);
        drop(stand);
    } else {
        seen.unseen(
            "A96 A97 A98 A99",
            "no window could be brought to the front here",
        );
    }

    // Over a video.
    pause(1000);
    if let Some(stand) = Stand::start(&film) {
        appears(Duration::from_secs(5), || (!visible(input)).then_some(()));
        let (width, height) = screen_size();
        if cursor_shown() {
            point(width / 2 - 2, 0);
            point(width / 2, 0);
            let came = appears(Duration::from_secs(5), || visible(input).then_some(()));
            seen.report(
                "A101",
                "over a video, pushing at the top centre calls it",
                came.is_some(),
            );
            point(width / 2, height * 3 / 5);
            let left = appears(Duration::from_secs(8), || (!visible(input)).then_some(()));
            seen.report(
                "A103",
                "a called notch leaves once it is not used",
                left.is_some(),
            );
        }
        press(&[VK_CONTROL, VK_MENU, u16::from(b'N')]);
        if appears(Duration::from_secs(5), || open_panel(input).then_some(())).is_some() {
            pause(1000);
            let over_video = seen.redness(input);
            let (crop, _, _) = seen.top();
            seen.keep(&crop);
            match over_game {
                Some(over_game) if over_video > 25 => seen.report(
                    "A103",
                    &format!("no picture of a game behind the glass (red {over_game} vs {over_video} over a video)"),
                    over_game < 15,
                ),
                _ => seen.unseen("A103", "the glass shows nothing behind it here"),
            }
            press(&[VK_CONTROL, VK_MENU, u16::from(b'N')]);
        }
        drop(stand);
    }

    drop(app);
    let _ = fs::remove_file(data.join("notch-version.txt"));
    let said = fs::read_to_string(&log).unwrap_or_default();
    let _ = fs::remove_dir_all(&folder);
    assert!(
        seen.failed.is_empty(),
        "{}\nthe app said:\n{said}",
        seen.failed.join("\n")
    );
}
