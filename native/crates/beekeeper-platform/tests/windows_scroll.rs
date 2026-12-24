//! Scroll capture of a real window on Windows, as Capture Studio does it: a long text file in Notepad, its long picture
//! read back with Windows' own text recognition. Only on a CI machine (`GITHUB_ACTIONS`): it opens Notepad and turns the
//! mouse wheel. The long picture goes to `native-result/shots/` to be looked at.
#![cfg(windows)]

use std::collections::HashSet;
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
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    KEYEVENTF_KEYUP, VK_ESCAPE, VK_MENU, keybd_event,
};

const ROWS: usize = 150;
/// Each row is two of these, which name it: words that the recognition reads well, unlike Notepad's slashed zeros.
const WORDS: [&str; 13] = [
    "amber", "bright", "cedar", "delta", "ember", "falcon", "harbor", "island", "juniper",
    "kettle", "lantern", "meadow", "granite",
];
/// The long picture is read in parts of this height, each enlarged.
const PART: u32 = 900;

fn row(at: usize) -> String {
    format!("{} {}", WORDS[at / WORDS.len()], WORDS[at % WORDS.len()])
}

/// The row that the words name.
fn number(words: &str) -> Option<usize> {
    let mut words = words.split_whitespace();
    let place = |word: &str| WORDS.iter().position(|&known| known == word);
    let (high, low) = (place(words.next()?)?, place(words.next()?)?);
    words.next().is_none().then_some(high * WORDS.len() + low)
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

/// The row numbers read in the picture, from the top, and each part's lines as they were read, for a failure.
fn rows_read(png: &[u8], width: u32, height: u32) -> (Vec<usize>, Vec<String>) {
    let mut rows = Vec::new();
    let mut read = Vec::new();
    for y in (0..height).step_by(PART as usize) {
        let crop = Crop {
            x: 0,
            y,
            width: width.min(PART),
            height: PART.min(height - y),
        };
        let (mut lines, factor) = ocr::read_text(png, crop, 2.0).expect("the text");
        lines.sort_by(|a, b| {
            let top = |line: &beekeeper_core::circle::Line| {
                line.words.first().map_or(0.0, |word| word.bbox.y)
            };
            top(a).total_cmp(&top(b))
        });
        read.push(format!("{crop:?} x{factor:.2}: {} lines", lines.len()));
        for line in lines {
            let text: Vec<&str> = line.words.iter().map(|word| word.text.as_str()).collect();
            let text = text.join(" ").to_lowercase();
            rows.extend(number(&text));
            read.push(text);
        }
    }
    (rows, read)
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

/// The Notepads running, which the test leaves running.
fn notepads() -> HashSet<u32> {
    let listed = Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq notepad.exe", "/FO", "CSV", "/NH"])
        .output()
        .expect("the programs running");
    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(|line| line.split("\",\"").nth(1)?.parse().ok())
        .collect()
}

fn tap(key: u16) {
    // SAFETY: a key pressed and let go.
    unsafe {
        keybd_event(key as u8, 0, 0, 0);
        keybd_event(key as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

/// Ends the Notepad that the test started. One that was running takes the file as a new tab, and is left alone.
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
    let before = notepads();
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
    let _notepad = (!before.contains(&pid)).then(|| Kill(pid));
    std::thread::sleep(Duration::from_millis(2500));
    // Windows lets a program take the foreground after a key of its own: a press of Alt. It would open Notepad's menu
    // if Notepad had the keys already, so it is pressed only if not, and Esc closes a menu it opened anyway.
    if !system.activate(window) {
        tap(VK_MENU);
        assert!(system.activate(window), "Notepad did not come to the front");
        tap(VK_ESCAPE);
    }
    std::thread::sleep(Duration::from_millis(500));
    // Made now, as the app makes it for a capture: the keys pressed before do not stop it.
    let mut system = platform
        .scroll_system()
        .expect("the screen can be scrolled");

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

    let (rows, read) = rows_read(&long.png, long.width, long.height);
    let once = increasing(&rows);
    assert!(
        once >= ROWS - 6,
        "{once} of {ROWS}: {rows:?}\n{}x{} read: {:?}",
        long.width,
        long.height,
        &read[..read.len().min(30)]
    );
    assert!(rows.len() - once <= 3, "rows read twice: {rows:?}");
    let _ = fs::remove_dir_all(&folder);
}
