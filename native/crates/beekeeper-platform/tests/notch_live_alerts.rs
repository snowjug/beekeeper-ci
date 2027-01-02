//! The live alerts' watcher (`beekeeper_platform::notch::alerts`) on real Windows: Caps Lock pressed, a download with the
//! mark of the web, a drive that comes and goes, the unlock message, programs that use the microphone and camera, and
//! screenshots. Each behaviour seen writes a line `notch seen A<n>: …` (native/NOTCH-PARITY.md). The tests take turns,
//! as Caps Lock and the clipboard are the desktop's. Only on a CI machine (`GITHUB_ACTIONS`): it presses keys, changes
//! the clipboard and writes to Downloads.
#![cfg(windows)]

mod notch_support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use beekeeper_core::notch::alerts::{Alert, InUse, Kind, Open, Wanted};
use beekeeper_platform::notch::alerts::{self, Places, Told, Watcher};
use notch_support::{
    Heard, Key, SOON, appears, ci, explorer_after, pid_of, reg, seen, tap, temp, unseen, windows_of,
};
use serde_json::{Value, json};
use windows_sys::Win32::Storage::FileSystem::GetLogicalDrives;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CAPITAL;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SendMessageW, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK,
};

static DESKTOP: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    DESKTOP.lock().unwrap_or_else(PoisonError::into_inner)
}

fn watch(places: Places, notch: Value) -> (Watcher, Heard<Told>) {
    let (tell, told) = mpsc::channel();
    let watcher = Watcher::start_at(places, Wanted::of(&notch), move |told| {
        let _ = tell.send(told);
    })
    .expect("the watcher starts");
    (watcher, Heard::new(told))
}

fn alert(heard: &mut Heard<Told>, kinds: &[Kind], within: Duration) -> Option<Alert> {
    heard.wait(within, |told| match told {
        Told::Alert(alert) if kinds.contains(&alert.kind) => Some(alert.clone()),
        _ => None,
    })
}

fn expect(heard: &mut Heard<Told>, kind: Kind) -> Alert {
    alert(heard, &[kind], SOON).unwrap_or_else(|| panic!("no {kind:?} alert"))
}

const CAPS: [Kind; 2] = [Kind::CapsOn, Kind::CapsOff];

/// Caps Lock pressed an even number of times in all, also when an assertion fails.
struct Caps(u32);

impl Caps {
    fn tap(&mut self) {
        tap(VK_CAPITAL);
        self.0 += 1;
    }
}

impl Drop for Caps {
    fn drop(&mut self) {
        if self.0 % 2 == 1 {
            tap(VK_CAPITAL);
        }
    }
}

#[test]
fn caps_lock_is_said_when_it_changes_while_wanted() {
    if !ci() {
        return;
    }
    let _turn = turn();
    let (watcher, mut heard) = watch(Places::windows(), json!({}));
    let mut caps = Caps(0);
    assert_eq!(alert(&mut heard, &CAPS, Duration::from_millis(700)), None);
    caps.tap();
    let first = alert(&mut heard, &CAPS, SOON).expect("Caps Lock is said");
    caps.tap();
    let second = alert(&mut heard, &CAPS, SOON).expect("and again");
    assert_ne!(first.kind, second.kind);
    for said in [&first, &second] {
        assert!(said.title.starts_with("Caps Lock o"), "{}", said.title);
        assert!((said.seconds - 1.5).abs() < 1e-3 && !said.clickable());
    }
    seen(
        "A53",
        "Caps Lock on and off drop for 1.5 s, with nothing to open",
    );

    watcher.set_wanted(Wanted::of(&json!({ "alerts": false })));
    std::thread::sleep(Duration::from_millis(500));
    caps.tap();
    assert_eq!(alert(&mut heard, &CAPS, Duration::from_secs(1)), None);
    caps.tap();
    seen(
        "A42",
        "what is so at the start is no news, and the master switch stops them",
    );

    watcher.set_wanted(Wanted::of(&json!({ "alertDuration": "long" })));
    // Forgotten while off: the first look is silent.
    std::thread::sleep(Duration::from_millis(700));
    heard.clear();
    caps.tap();
    let long = alert(&mut heard, &CAPS, SOON).expect("on again");
    assert!((long.seconds - 1.5 * 1.8).abs() < 1e-3, "{}", long.seconds);
    seen("A44", "it stays 1.5 s, and 1.8 times that for Long");
    caps.tap();
}

/// The files of a test, removed with it.
struct Files(Vec<PathBuf>);

impl Drop for Files {
    fn drop(&mut self) {
        for file in &self.0 {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// The stream that marks a file from the internet.
fn mark(path: &Path) -> PathBuf {
    let mut mark = path.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    PathBuf::from(mark)
}

#[test]
fn a_download_with_the_mark_of_the_web_is_said_and_a_click_shows_it() {
    if !ci() {
        return;
    }
    let _turn = turn();
    let downloads = Places::windows().downloads.expect("a Downloads folder");
    let pid = std::process::id();
    let name = format!("bk-notch-download-{pid}.bin");
    let copy = downloads.join(format!("bk-notch-copy-{pid}.bin"));
    let coming = downloads.join(format!("{name}.crdownload"));
    let done = downloads.join(&name);
    let _files = Files(vec![copy.clone(), coming.clone(), done.clone()]);
    let (_watcher, mut heard) = watch(Places::windows(), json!({}));
    // Copied there: no mark of the web.
    std::fs::write(&copy, vec![1; 3000]).unwrap();
    // As a browser: written under a temporary name, marked, then renamed.
    std::fs::write(&coming, vec![1; 3000]).unwrap();
    std::fs::write(mark(&coming), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    std::fs::rename(&coming, &done).unwrap();
    let said = expect(&mut heard, Kind::Download);
    assert_eq!(
        (said.title.as_str(), said.detail.as_str()),
        (name.as_str(), "Downloaded · 2 KB")
    );
    assert_eq!(said.open, Some(Open::Reveal(done.clone())));
    assert!((said.seconds - 4.5).abs() < 1e-3);
    let other = alert(&mut heard, &[Kind::Download], Duration::from_secs(3));
    assert_eq!(other, None, "a copy is no download");
    seen(
        "A56",
        "a file with the mark of the web drops 'Downloaded · 2 KB' for 4.5 s, a copy does not",
    );

    let before = windows_of("CabinetWClass");
    if alerts::open(&Open::Reveal(done)) && explorer_after(&before).is_some() {
        seen("A49 A56", "a click on it shows the file in File Explorer");
    } else {
        unseen("A49 A56", "no File Explorer window came for the click");
    }
}

/// A drive letter made by `subst`, until dropped.
struct Subst(String);

impl Subst {
    fn new(letter: char, folder: &Path) -> Subst {
        let drive = format!("{letter}:");
        let done = Command::new("subst")
            .arg(&drive)
            .arg(folder)
            .status()
            .expect("subst runs");
        assert!(done.success(), "subst {drive}");
        Subst(drive)
    }
}

impl Drop for Subst {
    fn drop(&mut self) {
        let _ = Command::new("subst").arg(&self.0).arg("/d").status();
    }
}

#[test]
fn a_drive_that_comes_is_said_by_its_letter_and_when_it_goes() {
    if !ci() {
        return;
    }
    let _turn = turn();
    let folder = temp().join(format!("bk-notch-drive-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // SAFETY: no arguments.
    let used = unsafe { GetLogicalDrives() };
    let letter = ('D'..='Z')
        .rev()
        .find(|&letter| used & (1 << (letter as u8 - b'A')) == 0)
        .expect("a free drive letter");
    let (_watcher, mut heard) = watch(Places::windows(), json!({}));
    let drive = Subst::new(letter, &folder);
    let came = expect(&mut heard, Kind::Drive);
    assert_eq!(came.detail, format!("Connected as {letter}:"));
    let root = PathBuf::from(format!("{letter}:\\"));
    assert_eq!(came.open, Some(Open::Folder(root)));
    drop(drive);
    let gone = expect(&mut heard, Kind::DriveGone);
    assert_eq!(
        (gone.title, gone.detail.as_str()),
        (came.title, "Disconnected")
    );
    seen(
        "A55",
        "a new drive drops with its label and 'Connected as X:', then 'Disconnected'",
    );
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn unlocking_is_greeted_with_the_date_and_time() {
    if !ci() {
        return;
    }
    let _turn = turn();
    let (_watcher, mut heard) = watch(Places::windows(), json!({}));
    let window = appears(SOON, || {
        windows_of("BeekeeperNotchAlerts")
            .into_iter()
            .find(|&window| pid_of(window) == std::process::id())
    })
    .expect("the watcher's window");
    // The message that Windows sends on unlock; it carries no pointer.
    // SAFETY: our own window.
    unsafe { SendMessageW(window, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK as usize, 0) };
    let said = expect(&mut heard, Kind::Unlock);
    assert_eq!(said.title, "Welcome back");
    assert!(said.detail.contains(" · "), "{}", said.detail);
    assert_eq!(said.open, Some(Open::Home));
    seen(
        "A57",
        "the unlock message greets 'Welcome back · date · time', which opens Home",
    );
}

/// Now as a FILETIME (100 ns since 1601), as Windows writes it.
fn filetime() -> u64 {
    let since = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("after 1970");
    (since.as_millis() as u64 + 11_644_473_600_000) * 10_000
}

/// An entry of the ConsentStore: when the program started to use it, and stopped (0 while it uses it).
fn uses(consent: &str, app: &str, start: u64, stop: u64) {
    let key = format!(r"HKCU\{consent}\{app}");
    for (value, at) in [("LastUsedTimeStart", start), ("LastUsedTimeStop", stop)] {
        let at = at.to_string();
        reg(&["add", &key, "/v", value, "/t", "REG_QWORD", "/d", &at, "/f"]);
    }
}

#[test]
fn the_programs_that_use_the_microphone_and_camera_are_said() {
    if !ci() {
        return;
    }
    let _turn = turn();
    let root = r"Software\BeekeeperNotchTest".to_string();
    let consent = format!(r"{root}\{}\ConsentStore", std::process::id());
    let _key = Key(root);
    let own = std::env::current_exe().unwrap();
    let own = own.to_string_lossy().replace('\\', "#");
    // One left by a crash before the PC started, and Beekeeper's own: neither is said.
    uses(&consent, r"microphone\NonPackaged\C:#bk#Old.exe", 1, 0);
    uses(
        &consent,
        &format!(r"microphone\NonPackaged\{own}"),
        filetime(),
        0,
    );
    reg(&["add", &format!(r"HKCU\{consent}\webcam"), "/f"]);
    let places = Places {
        consent: consent.clone(),
        ..Places::windows()
    };
    let (_watcher, mut heard) = watch(places, json!({}));
    let both = [Kind::Microphone, Kind::Camera];
    assert_eq!(alert(&mut heard, &both, Duration::from_secs(1)), None);

    let recorder = r"microphone\NonPackaged\C:#bk#FakeRecorder.exe";
    let camera = r"webcam\Microsoft.WindowsCamera_8wekyb3d8bbwe";
    let since = filetime();
    uses(&consent, recorder, since, 0);
    let dots = heard
        .wait(SOON, |told| match told {
            Told::InUse(dots) if dots.microphone.is_some() => Some(dots.clone()),
            _ => None,
        })
        .expect("the dots");
    assert_eq!(dots.microphone.as_deref(), Some("FakeRecorder"));
    let said = expect(&mut heard, Kind::Microphone);
    assert_eq!(
        (said.title.as_str(), said.detail.as_str()),
        ("FakeRecorder", "Is using the microphone")
    );
    let program = Open::Program {
        key: "C:#bk#FakeRecorder.exe".into(),
        camera: false,
    };
    assert_eq!(said.open, Some(program));
    uses(&consent, camera, since, 0);
    let said = expect(&mut heard, Kind::Camera);
    assert_eq!(
        (said.title.as_str(), said.detail.as_str()),
        ("Camera", "Is using the camera")
    );
    uses(&consent, recorder, since, filetime());
    uses(&consent, camera, since, filetime());
    let gone = heard.wait(SOON, |told| {
        (*told == Told::InUse(InUse::default())).then_some(())
    });
    assert!(gone.is_some(), "the dots go");
    seen(
        "A58",
        "a program's use of the microphone or camera drops its name; old entries and its own do not",
    );
    seen("A59", "the pill's dots are told while in use, and go after");
}

/// A PNG of a plain picture.
fn png(width: u32, height: u32) -> Vec<u8> {
    let pixels = vec![0x80; (width * height * 4) as usize];
    beekeeper_platform::screen::from_bgrx(width, height, &pixels)
        .expect("a PNG")
        .png
}

/// A picture put on the clipboard, as a screenshot tool does.
fn copy_picture(width: usize, height: usize) {
    let pixels = vec![0x80; width * height * 4];
    let end = Instant::now() + SOON;
    // Another program may hold the clipboard for a moment.
    loop {
        let copied = arboard::Clipboard::new().and_then(|mut clipboard| {
            clipboard.set_image(arboard::ImageData {
                width,
                height,
                bytes: pixels.as_slice().into(),
            })
        });
        match copied {
            Ok(()) => return,
            Err(error) => assert!(Instant::now() < end, "the clipboard: {error}"),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_screenshot_is_said_with_its_picture_and_saved_on_a_click() {
    if !ci() {
        return;
    }
    let _turn = turn();
    let pid = std::process::id();
    let root = temp().join(format!("bk-notch-shots-{pid}"));
    let pictures = root.join("Pictures");
    let screenshots = pictures.join("Screenshots");
    let package = root.join("ScreenSketch");
    let snips = package.join("TempState").join("Snips");
    std::fs::create_dir_all(&screenshots).unwrap();
    std::fs::create_dir_all(&snips).unwrap();
    let places = Places {
        screenshots: Some(screenshots.clone()),
        pictures: Some(pictures),
        snips: Some(package),
        ..Places::windows()
    };
    let (_watcher, mut heard) = watch(places, json!({}));

    let shot = screenshots.join(format!("bk-shot-{pid}.png"));
    copy_picture(200, 100);
    std::fs::write(&shot, png(200, 100)).unwrap();
    let said = expect(&mut heard, Kind::Screenshot);
    assert_eq!(said.detail, "Saved to Pictures · click to view");
    assert_eq!(said.open, Some(Open::Picture(shot.clone())));
    assert!((said.seconds - 6.0).abs() < 1e-3);
    let (width, height, bgra) = alerts::preview(&shot).expect("its miniature");
    assert!(width <= 104 && height <= 72, "{width} × {height}");
    assert_eq!(bgra.len(), (width * height * 4) as usize);
    // Copied again: the same file is no new screenshot.
    copy_picture(200, 100);
    let again = alert(&mut heard, &[Kind::Screenshot], Duration::from_secs(2));
    assert_eq!(again, None);
    seen(
        "A60",
        "a copied picture and its new PNG drop a screenshot with a miniature, once",
    );

    // The Snipping Tool's temporary copy, not saved.
    let snip = snips.join(format!("bk-snip-{pid}.png"));
    copy_picture(160, 90);
    std::fs::write(&snip, png(160, 90)).unwrap();
    let said = expect(&mut heard, Kind::Screenshot);
    assert_eq!(said.detail, "On the clipboard · click to save");
    let folder = Places::windows()
        .screenshots
        .expect("the screenshots folder");
    let saved = folder.join(snip.file_name().unwrap());
    let _saved = Files(vec![saved.clone()]);
    let before = windows_of("CabinetWClass");
    let shown = alerts::open(said.open.as_ref().expect("a click"));
    assert!(saved.is_file(), "saved to {}", saved.display());
    if shown && explorer_after(&before).is_some() {
        seen(
            "A61",
            "a click saves the temporary snip into Pictures\\Screenshots and shows it there",
        );
    } else {
        seen(
            "A61",
            "a click saves the temporary snip into Pictures\\Screenshots",
        );
        unseen("A61", "no File Explorer window came for the click");
    }
    let _ = std::fs::remove_dir_all(root);
}
