//! The capture shortcuts of the built app on real Windows: Alt+Shift+S puts Capture Studio on the screen and
//! Alt+Shift+C Circle to Search, each is photographed, and Esc takes it away again. The first time, a region is also
//! circled, for Windows to read its text. Only on a CI machine (`GITHUB_ACTIONS`): it presses global shortcuts and the
//! mouse. The pictures go to `native-result/shots/`, with the app's log, its own stage times and the time until each
//! window was up (of a debug build, its PNG encoder optimised); the log is named as a picture, as CI keeps only
//! pictures from there.
#![cfg(windows)]

use std::fs::{self, File};
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::Platform;
use beekeeper_platform::SystemPlatform;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, VK_ESCAPE, VK_MENU, VK_SHIFT,
    keybd_event, mouse_event,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetSystemMetrics, IsWindowVisible, SM_CXSCREEN, SM_CYSCREEN, SetCursorPos,
};

/// The budget is 150 ms from the shortcut. CI times a debug build, so what it fails over is wider: either time over a
/// second, or the better of the two over 300 ms (measured 82 to 143 ms). Tighten it as the app gets faster.
const EACH_WITHIN: Duration = Duration::from_millis(1000);
const BETTER_WITHIN: Duration = Duration::from_millis(300);

/// Name, window title and the key of its Alt+Shift shortcut.
const OVERLAYS: [(&str, &str, u8); 2] = [
    ("studio", "Beekeeper Capture Studio", b'S'),
    ("circle", "Beekeeper Circle to Search", b'C'),
];

/// The app, ended with the test.
struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn window(title: &str) -> Option<HWND> {
    let wide: Vec<u16> = title.encode_utf16().chain([0]).collect();
    // SAFETY: the title ends with a zero and lives through the call.
    let found = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
    (!found.is_null()).then_some(found)
}

fn visible(title: &str) -> bool {
    // SAFETY: a handle that may be gone, which this answers.
    window(title).is_some_and(|window| unsafe { IsWindowVisible(window) } != 0)
}

fn wait(what: &str, limit: Duration, done: impl Fn() -> bool) -> Duration {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < limit, "{what} within {limit:?}");
        thread::sleep(Duration::from_millis(5));
    }
    started.elapsed()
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

/// The left button dragged over the middle of the screen, in steps that a page sees as one stroke.
fn drag() {
    // SAFETY: questions about the screen, then the pointer moved and its button pressed and let go.
    unsafe {
        let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let (from_x, from_y) = (width / 16, height / 5);
        let (across, down) = (width * 5 / 8, height * 7 / 20);
        SetCursorPos(from_x, from_y);
        thread::sleep(Duration::from_millis(50));
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        for step in 1..=20 {
            thread::sleep(Duration::from_millis(16));
            SetCursorPos(from_x + across * step / 20, from_y + down * step / 20);
        }
        thread::sleep(Duration::from_millis(50));
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    }
}

#[test]
fn the_shortcuts_put_capture_studio_and_circle_to_search_on_the_screen_and_esc_takes_them_away() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("Only on a CI machine: it presses global shortcuts.");
        return;
    }
    let folder = std::env::temp_dir().join(format!("bk-capture-{}", std::process::id()));
    let shots = std::env::var_os("GITHUB_WORKSPACE").map_or_else(
        || folder.clone(),
        |workspace| PathBuf::from(workspace).join("native-result").join("shots"),
    );
    let data = folder.join("Beekeeper");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&shots).unwrap();
    fs::write(
        data.join("settings.json"),
        r#"{"onboarding":{"completed":true}}"#,
    )
    .unwrap();
    let log_path = shots.join("rust-capture-log.txt.png");
    let log = File::create(&log_path).unwrap();
    let mut times = Vec::new();
    let mut app = App(Command::new(env!("CARGO_BIN_EXE_beekeeper"))
        .env("BEEKEEPER_USER_DATA", &data)
        .env("BEEKEEPER_LATENCY", "1")
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("the app starts"));
    // Both windows are made a moment after the start, before the first time.
    wait("the overlays' windows", Duration::from_secs(60), || {
        OVERLAYS.iter().all(|(_, title, _)| window(title).is_some())
    });
    thread::sleep(Duration::from_secs(3));

    let platform = SystemPlatform::new(folder.join("platform"), None);
    // The better and the worse time of each overlay.
    let mut up = [(Duration::MAX, Duration::ZERO); OVERLAYS.len()];
    for round in 1..=2 {
        for (at, (name, title, key)) in OVERLAYS.into_iter().enumerate() {
            assert!(!visible(title), "{title} is up before its shortcut");
            press(&[VK_MENU as u8, VK_SHIFT as u8, key]);
            let took = wait(title, Duration::from_secs(15), || visible(title));
            up[at] = (up[at].0.min(took), up[at].1.max(took));
            // For its page to paint.
            thread::sleep(Duration::from_millis(1500));
            let picture = platform.capture_screen().expect("a screenshot");
            fs::write(shots.join(format!("rust-{name}-{round}.png")), picture.png).unwrap();
            if name == "circle" && round == 1 {
                drag();
                // For Windows to read the text, and the page to show what it read.
                thread::sleep(Duration::from_secs(3));
                let picture = platform.capture_screen().expect("a screenshot");
                fs::write(shots.join("rust-circle-read.png"), picture.png).unwrap();
            }
            assert!(visible(title), "{title} did not stay");
            press(&[VK_ESCAPE as u8]);
            wait(
                &format!("Esc closes {title}"),
                Duration::from_secs(10),
                || !visible(title),
            );
            let line = format!("{title} {round}: window up after {} ms", took.as_millis());
            // Not captured by the test harness, so that the log of a CI run shows it.
            let _ = writeln!(std::io::stdout(), "{line}");
            times.push(line);
            thread::sleep(Duration::from_millis(1500));
        }
    }
    assert!(
        app.0.try_wait().expect("the app's state").is_none(),
        "the app ended"
    );
    drop(app);
    let mut log = File::options().append(true).open(&log_path).unwrap();
    writeln!(log, "{}", times.join("\n")).unwrap();
    let _ = fs::remove_dir_all(&folder);
    for ((_, title, _), (better, worse)) in OVERLAYS.into_iter().zip(up) {
        assert!(
            better <= BETTER_WITHIN && worse <= EACH_WITHIN,
            "{title} was up after {better:?} and {worse:?}: too slow"
        );
    }
}
