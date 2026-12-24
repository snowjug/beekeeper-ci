//! Scroll capture of a real window on Windows, as Capture Studio does it: a long text file in Notepad, its long picture
//! read back with Windows' own text recognition. Only on a CI machine (`GITHUB_ACTIONS`): it opens Notepad and turns the
//! mouse wheel. The long picture goes to `native-result/shots/` to be looked at.
#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use beekeeper_core::actions::Platform;
use beekeeper_core::circle::Crop;
use beekeeper_core::scroll::engine::ScrollEnd;
use beekeeper_core::scroll::service::{Outcome, ScrollSystem, capture};
use beekeeper_core::settings;
use beekeeper_platform::{SystemPlatform, ocr, picture_of};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_MENU, keybd_event};

const ROWS: usize = 150;
const WORDS: [&str; 7] = [
    "amber", "bright", "cedar", "delta", "ember", "falcon", "harbor",
];
/// The long picture is read in parts of this height, each enlarged.
const PART: u32 = 900;

fn row(at: usize) -> String {
    let word = |n: usize| WORDS[n % WORDS.len()];
    format!("Row {at:03} of {ROWS}: {} {}", word(at), word(at * 3))
}

/// The window of the file, once Notepad shows it.
fn window_of(system: &mut dyn ScrollSystem, title: &str) -> (u64, u32) {
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        let screen = system.screen().expect("the screen");
        if let Some(window) = screen
            .windows
            .iter()
            .find(|window| window.title.contains(title))
        {
            return (window.id, window.pid);
        }
        assert!(Instant::now() < deadline, "Notepad did not show {title}");
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// The row numbers read in the picture, from the top.
fn rows_read(png: &[u8], width: u32, height: u32) -> Vec<usize> {
    let mut rows = Vec::new();
    for y in (0..height).step_by(PART as usize) {
        let crop = Crop {
            x: 0,
            y,
            width: width.min(PART),
            height: PART.min(height - y),
        };
        let (mut lines, _) = ocr::read_text(png, crop, 2.0).expect("the text");
        lines.sort_by(|a, b| {
            let top = |line: &beekeeper_core::circle::Line| {
                line.words.first().map_or(0.0, |word| word.bbox.y)
            };
            top(a).total_cmp(&top(b))
        });
        for line in lines {
            let text: Vec<&str> = line.words.iter().map(|word| word.text.as_str()).collect();
            let text = text.join(" ").to_lowercase().replace("r0w", "row");
            if let Some(at) = text.find("row ") {
                let digits: String = text[at + 4..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                if let Ok(number) = digits.parse() {
                    rows.push(number);
                }
            }
        }
    }
    rows
}

/// The longest run of strictly increasing numbers that can be picked out, in order.
fn increasing(numbers: &[usize]) -> usize {
    let mut tails: Vec<usize> = Vec::new();
    for &value in numbers {
        match tails.binary_search(&value) {
            Ok(_) => {}
            Err(at) if at == tails.len() => tails.push(value),
            Err(at) => tails[at] = value,
        }
    }
    tails.len()
}

fn reg(arguments: &[&str]) {
    let _ = Command::new("reg").args(arguments).output();
}

/// Ends the Notepad of the test, and no other.
struct Kill(u32);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = Command::new("taskkill")
            .args(["/PID", &self.0.to_string(), "/T", "/F"])
            .output();
    }
}

fn shot(png: &[u8]) {
    let Some(workspace) = std::env::var_os("GITHUB_WORKSPACE") else {
        return;
    };
    let shots = Path::new(&workspace).join("native-result").join("shots");
    if fs::create_dir_all(&shots).is_ok() {
        let _ = fs::write(shots.join("rust-scroll-notepad.png"), png);
    }
}

#[test]
fn a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("Only on a CI machine: it opens Notepad and turns the mouse wheel.");
        return;
    }
    let folder: PathBuf = std::env::temp_dir().join(format!("bk-scroll-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let name = format!("beekeeper-rust-scroll-{}", std::process::id());
    let file = folder.join(format!("{name}.txt"));
    let text: Vec<String> = (1..=ROWS).map(row).collect();
    fs::write(&file, text.join("\r\n")).unwrap();
    // Writing that the text recognition reads well (the classic Notepad takes its size from here).
    reg(&[
        "add",
        r"HKCU\Software\Microsoft\Notepad",
        "/v",
        "iPointSize",
        "/t",
        "REG_DWORD",
        "/d",
        "160",
        "/f",
    ]);
    Command::new("cmd")
        .args(["/d", "/c", "start", "", "/max", "notepad.exe"])
        .arg(&file)
        .status()
        .unwrap();

    let platform = SystemPlatform::new(folder.join("data"), Some(folder.join("pictures")));
    let mut system = platform
        .scroll_system()
        .expect("the screen can be scrolled");
    let (window, pid) = window_of(system.as_mut(), &name);
    let _notepad = Kill(pid);
    std::thread::sleep(Duration::from_millis(2500));
    // Windows lets a program take the foreground after a key of its own: a press of Alt.
    // SAFETY: a key pressed and let go.
    unsafe {
        keybd_event(VK_MENU as u8, 0, 0, 0);
        keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
    }
    assert!(system.activate(window), "Notepad did not come to the front");
    std::thread::sleep(Duration::from_millis(500));

    let picture = platform.capture_screen().expect("a screenshot");
    let target = picture
        .shows
        .and_then(|shows| shows.target)
        .expect("the window under the screenshot");
    assert_eq!(target.id, window, "{target:?}");
    let settings = settings::defaults();
    let outcome = capture(system.as_mut(), &target, &|| settings.clone(), 1.0, &|| {
        false
    });
    // The other outcomes hold no picture, whose pixels would fill the report.
    let (frame, end) = match outcome {
        Outcome::Picture { frame, end } => (frame, end),
        other => panic!("no long picture: {other:?}"),
    };
    let long = picture_of(&frame).unwrap();
    shot(&long.png);
    assert_eq!(end, ScrollEnd::End);

    let rows = rows_read(&long.png, long.width, long.height);
    let once = increasing(&rows);
    assert!(once >= ROWS - 6, "{once} of {ROWS}: {rows:?}");
    assert!(rows.len() - once <= 3, "rows read twice: {rows:?}");
    let _ = fs::remove_dir_all(&folder);
}
