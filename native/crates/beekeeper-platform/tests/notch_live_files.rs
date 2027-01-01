//! The notch's clipboard history, shelf and "copy text" on real Windows (the CI runner): the real clipboard and what the
//! history keeps of it, what the shelf keeps of a file and what a click does with it, and Windows' own text recognition.
//! What passes writes `notch seen A<n>: …`.
#![cfg(windows)]

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use beekeeper_core::actions::Platform;
use beekeeper_core::circle::{Crop, Line};
use beekeeper_core::notch::alerts::{Alert, Open};
use beekeeper_core::notch::clipboard::{Clips, Content, Entry, Keeping};
use beekeeper_core::notch::shelf::Shelf;
use beekeeper_platform::notch::{alerts, clipboard, shelf};
use beekeeper_platform::{SystemPlatform, ocr, screen};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS,
    DT_CALCRECT, DT_NOPREFIX, DeleteDC, DeleteObject, DrawTextW, GdiFlush, OUT_DEFAULT_PRECIS,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::Storage::FileSystem::GetLongPathNameW;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, EnumWindows, GetClassNameW, GetWindowTextW,
    GetWindowThreadProcessId, HWND_MESSAGE, IsWindowVisible, PostMessageW, WM_CLOSE,
};

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

fn seen(row: &str, what: &str) {
    // Not captured by the test harness, so that the log of a CI run shows it.
    let _ = writeln!(std::io::stderr(), "notch seen {row}: {what}");
}

fn unseen(row: &str, why: &str) {
    let _ = writeln!(std::io::stderr(), "notch unseen {row}: {why}");
}

fn wait_for<T>(within: Duration, mut get: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + within;
    loop {
        if let Some(value) = get() {
            return Some(value);
        }
        if Instant::now() > end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("notch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

// ── The clipboard ────────────────────────────────────────────────────────────

/// 0 on, 1 a private session, 2 switched off.
static KEEPING: AtomicU8 = AtomicU8::new(0);
static CLIPBOARD: Mutex<()> = Mutex::new(());

/// The history that watches the real clipboard, empty, for one test at a time.
fn history() -> (MutexGuard<'static, ()>, Arc<Clips>) {
    static CLIPS: OnceLock<Arc<Clips>> = OnceLock::new();
    let one = CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner);
    KEEPING.store(0, Ordering::SeqCst);
    let clips = CLIPS.get_or_init(|| {
        let clips = Arc::new(Clips::new(|| match KEEPING.load(Ordering::SeqCst) {
            0 => Keeping::On,
            1 => Keeping::Private,
            _ => Keeping::Off,
        }));
        assert!(clipboard::watch(clips.clone()), "the clipboard is watched");
        clips
    });
    // The test before may still be read: its copy settles before this one starts empty.
    std::thread::sleep(Duration::from_millis(500));
    clips.clear();
    (one, clips.clone())
}

fn open_clipboard(window: HWND) {
    // Another program may hold it a moment.
    let opened = (0..100).any(|_| {
        // SAFETY: a window of this thread, or none.
        let opened = unsafe { OpenClipboard(window) } != 0;
        if !opened {
            std::thread::sleep(Duration::from_millis(20));
        }
        opened
    });
    assert!(opened, "the clipboard");
}

/// A message-only window of a system class, to own the clipboard while a test holds it.
fn message_window() -> HWND {
    let class = wide("STATIC");
    // SAFETY: a system class; the other pointers may be null.
    let window = unsafe {
        CreateWindowExW(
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
        )
    };
    assert!(!window.is_null(), "a window to copy from");
    window
}

/// Puts these formats on the clipboard at once, as a program that copies does and then ends: its window goes, so that
/// the next copy does not wait for this thread to answer it.
fn put(formats: &[(u32, Vec<u8>)]) {
    let window = message_window();
    open_clipboard(window);
    // SAFETY: the clipboard is open; each block of memory is as long as its bytes, and is Windows' once set.
    unsafe {
        assert_ne!(EmptyClipboard(), 0);
        for (format, bytes) in formats {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            let to = GlobalLock(memory).cast::<u8>();
            assert!(!to.is_null(), "memory");
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
            GlobalUnlock(memory);
            assert!(
                !SetClipboardData(*format, memory).is_null(),
                "format {format}"
            );
        }
        CloseClipboard();
        DestroyWindow(window);
    }
}

fn get(format: u32) -> Option<Vec<u8>> {
    open_clipboard(std::ptr::null_mut());
    // SAFETY: the clipboard is open; the handle is its own, locked while it is copied.
    unsafe {
        let memory = GetClipboardData(format);
        let bytes = (!memory.is_null()).then(|| {
            let data = GlobalLock(memory).cast::<u8>();
            let bytes = std::slice::from_raw_parts(data, GlobalSize(memory)).to_vec();
            GlobalUnlock(memory);
            bytes
        });
        CloseClipboard();
        bytes
    }
}

fn utf16(text: &str) -> Vec<u8> {
    wide(text).into_iter().flat_map(u16::to_le_bytes).collect()
}

fn registered(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: a NUL-terminated name.
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

/// A 32-bit picture, as programs put one on the clipboard.
fn dib(width: u32, height: u32) -> Vec<u8> {
    let mut dib = Vec::new();
    dib.extend(40u32.to_le_bytes());
    dib.extend((width as i32).to_le_bytes());
    dib.extend((height as i32).to_le_bytes());
    dib.extend(1u16.to_le_bytes());
    dib.extend(32u16.to_le_bytes());
    dib.extend([0; 24]);
    let pixels =
        (0..width * height).flat_map(|i| [(i % 251) as u8, (i / width % 241) as u8, 200, 255]);
    dib.extend(pixels);
    dib
}

/// A copied file, as Explorer puts it.
fn hdrop(path: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend(20u32.to_le_bytes());
    bytes.extend([0; 12]);
    bytes.extend(1u32.to_le_bytes());
    bytes.extend(path.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes));
    bytes
}

fn newest(clips: &Clips) -> Option<Entry> {
    clips.entries().into_iter().next()
}

fn is_text(entry: &Entry, wanted: &str) -> bool {
    matches!(&entry.content, Content::Text(text) if &**text == wanted)
}

/// Waits until the newest copy is the text `wanted`.
fn kept(clips: &Clips, wanted: &str) -> bool {
    wait_for(Duration::from_secs(10), || {
        newest(clips).filter(|entry| is_text(entry, wanted))
    })
    .is_some()
}

/// Copies `formats`, gives the history time to read them, then copies a marker: whether only the marker was kept.
fn left_alone(clips: &Clips, formats: &[(u32, Vec<u8>)]) -> bool {
    static MARKERS: AtomicU32 = AtomicU32::new(0);
    let before = clips.entries().len();
    put(formats);
    std::thread::sleep(Duration::from_millis(1000));
    let marker = format!("marker {}", MARKERS.fetch_add(1, Ordering::Relaxed));
    put(&[(CF_UNICODETEXT, utf16(&marker))]);
    kept(clips, &marker) && clips.entries().len() == before + 1
}

#[test]
fn what_is_copied_is_kept_as_the_notch_shows_it() {
    let (_one, clips) = history();

    put(&[(CF_UNICODETEXT, utf16("Grocery list"))]);
    assert!(kept(&clips, "Grocery list"), "{:?}", clips.entries());
    seen("A82", "text copied by another program is kept");

    let cells = [(CF_UNICODETEXT, utf16("cells")), (CF_DIB, dib(20, 10))];
    put(&cells);
    assert!(kept(&clips, "cells"), "{:?}", clips.entries());
    seen("A82", "text is preferred to the picture that comes with it");

    put(&[(CF_DIB, dib(320, 200))]);
    let picture = wait_for(Duration::from_secs(10), || {
        newest(&clips).filter(|entry| matches!(entry.content, Content::Picture { .. }))
    })
    .expect("the picture is kept");
    let Content::Picture {
        width,
        height,
        thumbnail,
        ..
    } = &picture.content
    else {
        panic!("{picture:?}");
    };
    assert_eq!(
        (*width, *height, &*picture.preview),
        (320, 200, "320 × 200")
    );
    assert_eq!((thumbnail.width, thumbnail.height), (260, 162));
    seen(
        "A82",
        "a copied 32-bit picture is kept with its size and a thumbnail of at most 260 px",
    );

    assert!(left_alone(
        &clips,
        &[(CF_HDROP, hdrop(r"C:\Windows\win.ini"))]
    ));
    seen("A82", "copied files are left alone");

    let long = "x".repeat(600_000);
    assert!(left_alone(&clips, &[(CF_UNICODETEXT, utf16(&long))]));
    seen(
        "A82",
        "a text of more than 524288 UTF-16 units is left alone",
    );

    // Its program holds the clipboard a moment after it copied: read once it is let go.
    put(&[(CF_UNICODETEXT, utf16("held a moment"))]);
    let holder = message_window();
    open_clipboard(holder);
    std::thread::sleep(Duration::from_millis(150));
    // SAFETY: opened just above; the window is this thread's.
    unsafe {
        CloseClipboard();
        DestroyWindow(holder);
    }
    assert!(kept(&clips, "held a moment"), "{:?}", clips.entries());
    seen(
        "A82",
        "a clipboard held by its program a moment is read all the same",
    );
}

#[test]
fn what_a_password_manager_marks_is_never_kept() {
    let (_one, clips) = history();
    for name in [
        "ExcludeClipboardContentFromMonitorProcessing",
        "Clipboard Viewer Ignore",
        "CanIncludeInClipboardHistory",
        "CanUploadToCloudClipboard",
    ] {
        let marked = [
            (CF_UNICODETEXT, utf16("hunter2")),
            (registered(name), 0u32.to_le_bytes().to_vec()),
        ];
        assert!(left_alone(&clips, &marked), "{name}");
        seen("A83", &format!("a copy marked {name} is not kept"));
    }
    assert!(
        !clips
            .entries()
            .iter()
            .any(|entry| is_text(entry, "hunter2")),
        "the password is not kept"
    );
    let allowed = [
        (CF_UNICODETEXT, utf16("not secret")),
        (
            registered("CanIncludeInClipboardHistory"),
            1u32.to_le_bytes().to_vec(),
        ),
    ];
    put(&allowed);
    assert!(kept(&clips, "not secret"), "{:?}", clips.entries());
    seen("A83", "a copy marked as one to keep (1) is kept");
}

#[test]
fn a_copy_made_again_comes_to_the_top_and_a_click_puts_it_back() {
    let (_one, clips) = history();
    let picture = dib(640, 480);
    put(&[(CF_DIB, picture.clone())]);
    assert!(
        wait_for(Duration::from_secs(10), || newest(&clips)).is_some(),
        "the picture is kept"
    );
    for text in ["one", "two", "one"] {
        put(&[(CF_UNICODETEXT, utf16(text))]);
        assert!(kept(&clips, text), "{:?}", clips.entries());
    }
    assert_eq!(clips.entries().len(), 3, "{:?}", clips.entries());
    seen("A84", "copying the same text again moves it to the top");

    let entries = clips.entries();
    assert!(clipboard::copy_again(&entries[2].content), "put back");
    let back = get(CF_DIB).expect("the picture is on the clipboard");
    assert!(back.starts_with(&picture), "the same picture");
    seen(
        "A87",
        "a click puts a picture back on the clipboard, byte for byte (packed with XPRESS Huffman meanwhile)",
    );
    let two = entries.iter().find(|entry| is_text(entry, "two")).unwrap();
    assert!(clipboard::copy_again(&two.content), "put back");
    let back = get(CF_UNICODETEXT).expect("the text is on the clipboard");
    assert!(back.starts_with(&utf16("two")), "{back:?}");
    assert!(kept(&clips, "two"), "{:?}", clips.entries());
    seen("A87", "a click puts a text back, which comes to the top");
}

#[test]
fn switched_off_it_forgets_and_a_private_session_keeps_nothing() {
    let (_one, clips) = history();
    put(&[(CF_UNICODETEXT, utf16("before"))]);
    assert!(kept(&clips, "before"), "{:?}", clips.entries());

    KEEPING.store(1, Ordering::SeqCst);
    put(&[(CF_UNICODETEXT, utf16("during"))]);
    std::thread::sleep(Duration::from_millis(1000));
    assert!(clips.entries().is_empty(), "nothing is shown");
    KEEPING.store(0, Ordering::SeqCst);
    assert_eq!(clips.entries().len(), 1, "{:?}", clips.entries());
    assert!(newest(&clips).is_some_and(|entry| is_text(&entry, "before")));
    seen("A85", "a private session neither keeps nor shows anything");

    KEEPING.store(2, Ordering::SeqCst);
    put(&[(CF_UNICODETEXT, utf16("while off"))]);
    std::thread::sleep(Duration::from_millis(1000));
    KEEPING.store(0, Ordering::SeqCst);
    assert!(clips.entries().is_empty(), "{:?}", clips.entries());
    seen(
        "A85",
        "switched off, the history is forgotten and nothing is kept",
    );
}

#[test]
fn text_that_copy_text_copies_goes_into_the_history() {
    let (_one, clips) = history();
    let platform = SystemPlatform::new(folder("copy-text"), None);
    assert!(platform.copy_text("Read off the screen\r\nin two lines"));
    assert!(
        kept(&clips, "Read off the screen\r\nin two lines"),
        "{:?}",
        clips.entries()
    );
    seen(
        "A94",
        "what copy text puts on the clipboard goes into the history",
    );
}

// ── The shelf ────────────────────────────────────────────────────────────────

fn running(image: &str) -> HashSet<u32> {
    let listed = Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {image}"), "/FO", "CSV", "/NH"])
        .output()
        .expect("the programs running");
    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(|line| line.split("\",\"").nth(1)?.parse().ok())
        .collect()
}

fn end(pid: u32) {
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .output();
}

unsafe extern "system" fn list(window: HWND, windows: LPARAM) -> windows_sys::core::BOOL {
    // SAFETY: the list of `top_windows`, alive while it is filled.
    unsafe { (*(windows as *mut Vec<HWND>)).push(window) };
    1
}

fn top_windows() -> Vec<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: `list` writes into `windows`, which outlives the call.
    unsafe { EnumWindows(Some(list), (&raw mut windows) as LPARAM) };
    windows
}

fn title(window: HWND) -> String {
    let mut text = [0u16; 512];
    // SAFETY: a buffer of its length.
    let len = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..len.max(0) as usize])
}

fn class(window: HWND) -> String {
    let mut text = [0u16; 128];
    // SAFETY: a buffer of its length.
    let len = unsafe { GetClassNameW(window, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..len.max(0) as usize])
}

fn shown_window(is: impl Fn(HWND) -> bool) -> Option<HWND> {
    wait_for(Duration::from_secs(20), || {
        // SAFETY: a handle that may be gone, which this answers.
        top_windows()
            .into_iter()
            .find(|&window| unsafe { IsWindowVisible(window) } != 0 && is(window))
    })
}

fn close(window: HWND) {
    // SAFETY: a message number to a window.
    unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
}

#[test]
fn a_click_opens_only_what_runs_nothing() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("Only on a CI machine: it opens Notepad and Explorer.");
        return;
    }
    let root = folder("open");
    let name = format!("notch-open-{}", std::process::id());
    let text = root.join(format!("{name}.txt"));
    std::fs::write(&text, "opened by a click on the shelf").unwrap();
    let mark = root.join("ran.txt");
    let script = root.join("run.cmd");
    let echo = format!("@echo off\r\necho ran> \"{}\"\r\n", mark.display());
    std::fs::write(&script, echo).unwrap();
    // Run, the script leaves its mark.
    Command::new("cmd")
        .args(["/d", "/c"])
        .arg(&script)
        .status()
        .unwrap();
    assert!(mark.exists(), "the script works");
    std::fs::remove_file(&mark).unwrap();

    let before = running("notepad.exe");
    assert!(shelf::open(&text), "the text file opens");
    let window =
        shown_window(|window| title(window).contains(&name)).expect("a window with the text file");
    seen("A79", "a click opens a text file with its default app");
    let mut pid = 0;
    // SAFETY: a window, and a place for its process.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    close(window);
    std::thread::sleep(Duration::from_secs(1));
    if !before.contains(&pid) {
        end(pid);
    }

    assert!(shelf::open(&script), "the script is shown");
    let folder_name = root.file_name().unwrap().to_string_lossy().into_owned();
    let explorer = shown_window(|window| {
        class(window) == "CabinetWClass" && title(window).contains(&folder_name)
    });
    std::thread::sleep(Duration::from_secs(2));
    assert!(!mark.exists(), "the script was run");
    seen("A80", "a click on a script runs nothing");
    match explorer {
        Some(window) => {
            seen("A80", "a click on a script shows it in its folder");
            close(window);
        }
        None => unseen("A80", "no Explorer window showed here"),
    }
}

fn long_name(path: &Path) -> PathBuf {
    let short = wide(&path.to_string_lossy());
    let mut long = [0u16; 1024];
    // SAFETY: a NUL-terminated path and a buffer of its length.
    let len = unsafe { GetLongPathNameW(short.as_ptr(), long.as_mut_ptr(), long.len() as u32) };
    assert!(len > 0 && (len as usize) < long.len(), "{path:?}");
    PathBuf::from(String::from_utf16_lossy(&long[..len as usize]))
}

fn zone(path: &Path) -> String {
    std::fs::read_to_string(format!("{}:Zone.Identifier", path.display())).unwrap_or_default()
}

#[test]
fn the_shelf_keeps_copies_of_what_would_go_and_the_paths_of_what_stays() {
    let root = folder("shelf");
    let temporary = std::env::temp_dir();
    let open = || {
        Shelf::open(
            root.join("shelf.json"),
            root.join("copies"),
            temporary.clone(),
        )
    };
    let shelf = open();

    // A file of the temporary folder, as an archive gives it: by its long name, even where %TEMP% is an 8.3 one.
    let extracted_in = temporary.join(format!("bk-extracted-{}", std::process::id()));
    std::fs::create_dir_all(&extracted_in).unwrap();
    let extracted = extracted_in.join("from archive.txt");
    std::fs::write(&extracted, "x").unwrap();
    shelf.drop_files(&[long_name(&extracted)]);
    std::fs::remove_dir_all(&extracted_in).unwrap();
    let item = shelf.items().remove(0);
    assert!(item.path.starts_with(root.join("copies")), "{item:?}");
    assert!(item.path.is_file() && zone(&item.path).contains("ZoneId=3"));
    seen(
        "A71",
        &format!(
            "a file of the temporary folder ({}) is copied into Beekeeper's data, marked Zone 3",
            temporary.display()
        ),
    );

    shelf.drop_bytes(vec![("..\\holiday?.png".into(), b"\x89PNG".to_vec())]);
    let item = shelf.items().remove(0);
    assert_eq!(item.name, "holiday_.png");
    assert!(item.path.starts_with(root.join("copies")) && zone(&item.path).contains("ZoneId=3"));
    seen(
        "A71",
        "what is only inside its program is written under a safe name, marked Zone 3",
    );

    let away = ('D'..='Z')
        .rev()
        .find(|letter| !Path::new(&format!("{letter}:\\")).exists())
        .map(|letter| PathBuf::from(format!("{letter}:\\plan.txt")))
        .expect("a drive letter with no drive");
    let here = root.join("here.txt");
    std::fs::write(&here, "x").unwrap();
    shelf.drop_files(&[away.clone(), here.clone()]);
    std::fs::remove_file(&here).unwrap();
    shelf.prune();
    let has = |shelf: &Shelf, path: &Path| shelf.items().iter().any(|item| item.path == path);
    assert!(
        has(&shelf, &away) && !has(&shelf, &here),
        "{:?}",
        shelf.items()
    );
    assert!(has(&open(), &away), "kept between runs");
    seen(
        "A73",
        "a file on a drive that is away stays, also after a restart; a deleted one leaves",
    );

    let plan = root.join("Plan.txt");
    std::fs::write(&plan, "x").unwrap();
    let count = shelf.items().len();
    shelf.drop_files(std::slice::from_ref(&plan));
    shelf.drop_files(&[root.join("PLAN.TXT")]);
    assert_eq!(shelf.items().len(), count + 1, "{:?}", shelf.items());
    assert_eq!(shelf.items()[0].name, "PLAN.TXT");
    seen(
        "A73",
        "the same path in another case is one file, moved to the top",
    );
}

// ── Copy text ────────────────────────────────────────────────────────────────

/// `text` written as a screen shows it, with `pad` of room around it: its PNG, width and height.
fn written(text: &str, size: i32, dark: bool, pad: i32) -> (Vec<u8>, u32, u32) {
    let face = wide("Segoe UI");
    let words = wide(text);
    let length = words.len() as i32 - 1;
    // SAFETY: a memory context with a font and a bitmap of the measured size, all deleted before it returns.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            u32::from(DEFAULT_CHARSET),
            u32::from(OUT_DEFAULT_PRECIS),
            u32::from(CLIP_DEFAULT_PRECIS),
            u32::from(ANTIALIASED_QUALITY),
            0,
            face.as_ptr(),
        );
        let old_font = SelectObject(dc, font);
        let mut area = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        DrawTextW(
            dc,
            words.as_ptr(),
            length,
            &mut area,
            DT_CALCRECT | DT_NOPREFIX,
        );
        let (width, height) = (area.right + 2 * pad, area.bottom + 2 * pad);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            dc,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        assert!(!bitmap.is_null(), "a bitmap");
        let old_bitmap = SelectObject(dc, bitmap);
        let bytes = (width * height * 4) as usize;
        std::slice::from_raw_parts_mut(bits.cast::<u8>(), bytes).fill(if dark { 28 } else { 255 });
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, if dark { 0x00E8_E8E8 } else { 0x0020_2020 });
        let mut place = RECT {
            left: pad,
            top: pad,
            right: width,
            bottom: height,
        };
        DrawTextW(dc, words.as_ptr(), length, &mut place, DT_NOPREFIX);
        GdiFlush();
        let rgba: Vec<u8> = std::slice::from_raw_parts(bits.cast::<u8>(), bytes)
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], 255])
            .collect();
        SelectObject(dc, old_bitmap);
        SelectObject(dc, old_font);
        DeleteObject(bitmap);
        DeleteObject(font);
        DeleteDC(dc);
        let (width, height) = (width as u32, height as u32);
        let png = screen::png_of(width, height, &rgba).expect("a PNG");
        (png, width, height)
    }
}

fn text_of(lines: &[Line]) -> String {
    let line = |line: &Line| {
        let words: Vec<&str> = line.words.iter().map(|word| word.text.as_str()).collect();
        words.join(" ")
    };
    lines.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn read(text: &str, size: i32, dark: bool, pad: i32) -> (Vec<Line>, f64) {
    let (png, width, height) = written(text, size, dark, pad);
    let whole = Crop {
        x: 0,
        y: 0,
        width,
        height,
    };
    ocr::read_text(&png, whole, 2.0).expect("Windows reads it")
}

#[test]
fn small_screen_text_and_text_at_the_edges_are_read() {
    for (size, dark) in [(14, false), (16, true), (20, false)] {
        let (lines, _) = read("Invoice 4821 total 96\nsecond line here", size, dark, 12);
        let text = text_of(&lines).to_lowercase();
        assert!(
            text.contains("invoice 4821") && text.contains("second line"),
            "{size} px, dark {dark}: {text:?}"
        );
    }
    seen(
        "A93",
        "14 to 20 px screen text, light on dark and dark on light, is read on the PC line by line",
    );

    let (lines, _) = read("Meeting moved to Friday", 18, false, 0);
    let text = text_of(&lines).to_lowercase();
    assert!(text.contains("meeting moved to friday"), "{text:?}");
    let (lines, factor) = read("Edges", 24, false, 30);
    let first = lines
        .first()
        .and_then(|line| line.words.first())
        .expect("a word");
    assert!(
        (first.bbox.x - 30.0 * factor).abs() < 14.0,
        "{first:?} x{factor}"
    );
    seen(
        "A93",
        "text that touches the edges is read (24 px margin), its boxes placed in the part given",
    );
}

#[test]
fn the_missing_language_alert_opens_windows_language_settings() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("Only on a CI machine: it opens Windows' Settings.");
        return;
    }
    let before = running("SystemSettings.exe");
    let Some(Open::Settings(page)) = Alert::cannot_read_text().open else {
        panic!("the alert opens a page of Settings");
    };
    assert!(alerts::open(&Open::Settings(page)), "Windows opens {page}");
    let started = wait_for(Duration::from_secs(20), || {
        running("SystemSettings.exe")
            .into_iter()
            .find(|pid| !before.contains(pid))
    });
    match started {
        Some(pid) => {
            seen("A95", "the alert's click opens Windows' language settings");
            std::thread::sleep(Duration::from_secs(1));
            end(pid);
        }
        None => unseen("A95", "Settings did not start here"),
    }
}
