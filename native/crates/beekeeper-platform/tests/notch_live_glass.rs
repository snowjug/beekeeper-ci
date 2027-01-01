//! The notch's shelf and clipboard on the real glass and a real desktop (the Windows CI has one), driven as a person
//! drives it: files dragged onto it and off it with Windows' own drag and drop, tiles clicked, the wheel turned, and
//! pictures of it saved with the CI's. What passes writes `notch seen A<n>: …`.
#![cfg(windows)]

use std::ffi::OsString;
use std::io::Write as _;
use std::mem::{ManuallyDrop, size_of};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use beekeeper_core::notch::shelf::Shelf;
use beekeeper_core::panel::{self, Action, Panel};
use beekeeper_notch::Notch;
use beekeeper_notch::view::{self, Event, ItemAction};
use beekeeper_platform::screen;
use windows::Win32::Foundation::{HGLOBAL, HWND, POINTL};
use windows::Win32::System::Com::{
    DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
    IDropSource, IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
    RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, DragQueryFileW, FD_FILESIZE, FILEDESCRIPTORW, FILEGROUPDESCRIPTORW, HDROP,
    ILFree, SHCreateDataObject, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
    SHParseDisplayName,
};
use windows::core::{HSTRING, Ref, implement};
use windows_sys::Win32::Foundation::{HWND as Window, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetStockObject, ReleaseDC, SRCCOPY,
    SelectObject, WHITE_BRUSH,
};
use windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    SendInput, VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetSystemMetrics, GetWindowRect, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SM_CXSCREEN,
    SM_CYSCREEN, TranslateMessage, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};

fn unseen(row: &str, why: &str) {
    let _ = writeln!(std::io::stderr(), "notch unseen {row}: {why}");
}

#[derive(Default)]
struct Report(Vec<String>);

impl Report {
    fn check(&mut self, row: &str, what: &str, ok: bool) {
        let seen = if ok { "seen" } else { "FAILED" };
        let line = format!("notch {seen} {row}: {what}");
        // Not captured by the test harness, so that the log of a CI run shows it.
        let _ = writeln!(std::io::stderr(), "{line}");
        if !ok {
            self.0.push(line);
        }
    }
}

// ── The pointer ──────────────────────────────────────────────────────────────

fn pump() {
    // SAFETY: MSG is plain data that PeekMessageW fills.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// Waits, answering this thread's windows (a drop target is called through them).
fn pause(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        pump();
        if Instant::now() >= end {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn until(limit: Duration, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + limit;
    while !done() {
        if Instant::now() > end {
            return false;
        }
        pause(30);
    }
    true
}

fn send(input: INPUT) {
    // SAFETY: one input of its size.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

fn mouse(flags: u32, dx: i32, dy: i32, data: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn screen_size() -> (i32, i32) {
    // SAFETY: no pointers.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn move_to((x, y): (i32, i32)) {
    let (width, height) = screen_size();
    let absolute =
        |v: i32, of: i32| ((i64::from(v) * 65_535 + i64::from(of - 2)) / i64::from(of - 1)) as i32;
    let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE;
    send(mouse(flags, absolute(x, width), absolute(y, height), 0));
}

fn down() {
    send(mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0));
}

fn up() {
    send(mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0));
}

fn click(at: (i32, i32)) {
    move_to(at);
    pause(150);
    down();
    pause(60);
    up();
    pause(150);
}

/// A wheel's or a touchpad's step; 120 is one notch.
fn wheel(delta: i32) {
    send(mouse(MOUSEEVENTF_WHEEL, 0, 0, delta as u32));
    pause(60);
}

fn escape() {
    for flags in [0, KEYEVENTF_KEYUP] {
        send(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_ESCAPE,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
}

/// Moves in steps, as a hand does.
fn glide(from: (i32, i32), to: (i32, i32)) {
    for step in 1..=12 {
        let x = from.0 + (to.0 - from.0) * step / 12;
        let y = from.1 + (to.1 - from.1) * step / 12;
        move_to((x, y));
        pause(25);
    }
}

// ── Windows ──────────────────────────────────────────────────────────────────

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A window of the test's own, on top, that takes the mouse.
fn window(x: i32, y: i32, width: i32, height: i32) -> Window {
    let class = wide("BeekeeperNotchTest");
    // SAFETY: the class name outlives the calls, its window procedure is Windows' own, and the other pointers may be
    // null.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let mut described: WNDCLASSW = std::mem::zeroed();
        described.lpfnWndProc = Some(DefWindowProcW);
        described.hInstance = instance;
        described.hbrBackground = GetStockObject(WHITE_BRUSH);
        described.lpszClassName = class.as_ptr();
        // Fails the second time, which is as well.
        RegisterClassW(&described);
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP | WS_VISIBLE,
            x,
            y,
            width,
            height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        assert!(!window.is_null(), "a window");
        window
    }
}

fn rect_of(window: Window) -> RECT {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: a handle and a place for its rectangle.
    unsafe { GetWindowRect(window, &mut rect) };
    rect
}

fn centre(window: Window) -> (i32, i32) {
    let r = rect_of(window);
    ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
}

fn height(window: Window) -> i32 {
    let r = rect_of(window);
    r.bottom - r.top
}

fn width(window: Window) -> i32 {
    let r = rect_of(window);
    r.right - r.left
}

/// The window of the notch that takes the mouse: as large as what shows.
fn input_window() -> Option<Window> {
    let class = wide("BeekeeperNotch");
    // SAFETY: a NUL-terminated class name.
    let window = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
    (!window.is_null()).then_some(window)
}

/// The open panel on the screen: its middle, its top and its scale. The places below are in the glass's own units,
/// from its middle and its top (552 × 238, the shelf's tiles 96 wide, the clipboard's 120.5).
#[derive(Clone, Copy)]
struct Layout {
    middle: f64,
    top: f64,
    scale: f64,
}

/// The shelf's third tile of five and its ×, "Drag all", the header's trash.
const TILE: (f64, f64) = (0.0, 143.0);
const TILE_X: (f64, f64) = (34.0, 91.0);
const DRAG_ALL: (f64, f64) = (167.0, 57.0);
const TRASH: (f64, f64) = (245.0, 57.0);
/// The clipboard's second tile of four and its ×.
const CLIP: (f64, f64) = (-65.0, 143.0);
const CLIP_X: (f64, f64) = (-19.0, 91.0);
/// "Aa" in the Snip tile of the Controls page.
const AA: (f64, f64) = (91.0, 194.0);

impl Layout {
    fn of(window: Window) -> Layout {
        let r = rect_of(window);
        // SAFETY: a handle.
        let dpi = unsafe { GetDpiForWindow(window) };
        let scale = f64::from(dpi.max(96)) / 96.0;
        // Kept open, the input window starts at the screen's top, the panel floats a few units below it and the window
        // reaches 10 past the panel's 238.
        let gap = f64::from(r.bottom - r.top) / scale - 238.0 - 10.0;
        let gap = if (0.0..=20.0).contains(&gap) {
            gap
        } else {
            7.0
        };
        Layout {
            middle: f64::from(r.left + r.right) / 2.0,
            top: f64::from(r.top) + gap * scale,
            scale,
        }
    }

    fn at(&self, (x, y): (f64, f64)) -> (i32, i32) {
        (
            (self.middle + x * self.scale).round() as i32,
            (self.top + y * self.scale).round() as i32,
        )
    }
}

// ── Pictures ─────────────────────────────────────────────────────────────────

fn grab(x: i32, y: i32, width: i32, height: i32) -> Option<Vec<u8>> {
    // SAFETY: a bitmap of the size asked for, read before it is deleted.
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(dc);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            memory,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        let old = SelectObject(memory, bitmap);
        let copied = BitBlt(memory, 0, 0, width, height, dc, x, y, SRCCOPY | CAPTUREBLT) != 0;
        let pixels = (copied && !bits.is_null()).then(|| {
            std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize)
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0], 255])
                .collect()
        });
        SelectObject(memory, old);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), dc);
        pixels
    }
}

/// The top middle of the screen, where the notch is, among the CI's pictures (`notch-live-<name>.png`).
fn shot(name: &str, tall: i32) {
    let dir = std::env::var_os("BEEKEEPER_NOTCH_PICTURES")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("GITHUB_WORKSPACE")
                .map(|repo| PathBuf::from(repo).join("native-result").join("shots"))
        });
    let Some(dir) = dir else { return };
    let (screen_width, screen_height) = screen_size();
    let (across, down) = (screen_width.min(900), screen_height.min(tall));
    let png = grab((screen_width - across) / 2, 0, across, down)
        .and_then(|rgba| screen::png_of(across as u32, down as u32, &rgba));
    if let Some(png) = png
        && std::fs::create_dir_all(&dir).is_ok()
    {
        let _ = std::fs::write(dir.join(format!("notch-live-{name}.png")), png);
    }
}

// ── Drag and drop ────────────────────────────────────────────────────────────

/// The object that Explorer would drag.
fn shell_object(paths: &[PathBuf]) -> IDataObject {
    let mut lists: Vec<*const ITEMIDLIST> = Vec::new();
    for path in paths {
        let name = HSTRING::from(path.as_os_str());
        let mut list: *mut ITEMIDLIST = std::ptr::null_mut();
        // SAFETY: the name lives through the call, and the list is freed below.
        unsafe { SHParseDisplayName(&name, None, &mut list, 0, None) }
            .expect("a path the shell knows");
        lists.push(list);
    }
    // SAFETY: the lists are whole and live until they are freed below.
    let data = unsafe {
        SHCreateShellItemArrayFromIDLists(&lists)
            .and_then(|items| items.BindToHandler::<_, IDataObject>(None, &BHID_DataObject))
    };
    for list in lists {
        // SAFETY: made by SHParseDisplayName, and freed once.
        unsafe { ILFree(Some(list)) };
    }
    data.expect("a data object")
}

fn set(data: &IDataObject, format: &str, index: i32, bytes: &[u8]) {
    let name = wide(format);
    // SAFETY: a NUL-terminated name.
    let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    let format = FORMATETC {
        cfFormat: format as u16,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: index,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: memory as long as the bytes, which the object owns once it takes it (release: true).
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        let to = GlobalLock(memory).cast::<u8>();
        assert!(!to.is_null(), "memory");
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
        GlobalUnlock(memory);
        let medium = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 {
                hGlobal: HGLOBAL(memory),
            },
            pUnkForRelease: ManuallyDrop::new(None),
        };
        data.SetData(&format, &medium, true)
            .expect("the format is set");
    }
}

/// What a browser gives for a picture dragged out of a page: no file on the disk, only its name and bytes.
fn virtual_object(name: &str, bytes: &[u8]) -> IDataObject {
    // SAFETY: an empty data object of the shell's, which takes the formats set below.
    let data: IDataObject =
        unsafe { SHCreateDataObject(None, None, None::<&IDataObject>) }.expect("a data object");
    let mut file_name = [0u16; 260];
    for (to, from) in file_name.iter_mut().zip(name.encode_utf16().take(259)) {
        *to = from;
    }
    let file = FILEDESCRIPTORW {
        dwFlags: FD_FILESIZE.0 as u32,
        nFileSizeLow: bytes.len() as u32,
        cFileName: file_name,
        ..Default::default()
    };
    let group = FILEGROUPDESCRIPTORW {
        cItems: 1,
        fgd: [file],
    };
    // SAFETY: a plain struct, read as its bytes while it lives.
    let group = unsafe {
        std::slice::from_raw_parts(
            (&raw const group).cast::<u8>(),
            size_of::<FILEGROUPDESCRIPTORW>(),
        )
    };
    set(&data, "FileGroupDescriptorW", -1, group);
    set(&data, "FileContents", 0, bytes);
    data
}

fn hdrop(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: the medium is the object's answer, read and released here.
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else {
            return Vec::new();
        };
        let files = HDROP(medium.u.hGlobal.0);
        let paths = (0..DragQueryFileW(files, u32::MAX, None))
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(files, i, None) as usize + 1];
                let len = DragQueryFileW(files, i, Some(&mut name)) as usize;
                PathBuf::from(OsString::from_wide(&name[..len]))
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        paths
    }
}

/// What the test's other program took.
#[derive(Clone, Default)]
struct Taken {
    drops: Arc<Mutex<Vec<Vec<PathBuf>>>>,
    /// Moves what is dropped and answers "nothing", as Explorer's move does.
    moving: Arc<AtomicBool>,
}

impl Taken {
    fn drops(&self) -> Vec<Vec<PathBuf>> {
        self.drops
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[implement(IDropTarget)]
struct Target {
    taken: Taken,
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        _: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        // SAFETY: OLE's own place for the answer.
        unsafe { *effect = DROPEFFECT_COPY };
        Ok(())
    }

    fn DragOver(
        &self,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        // SAFETY: as above.
        unsafe { *effect = DROPEFFECT_COPY };
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let paths = data.as_ref().map(hdrop).unwrap_or_default();
        let moving = self.taken.moving.load(Ordering::SeqCst);
        if moving {
            for path in &paths {
                let _ = std::fs::rename(path, path.with_extension("moved"));
            }
        }
        // SAFETY: as above.
        unsafe {
            *effect = if moving {
                DROPEFFECT_NONE
            } else {
                DROPEFFECT_COPY
            };
        }
        let mut drops = self
            .taken
            .drops
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        drops.push(paths);
        Ok(())
    }
}

/// Drags `data` out of the test's window `source`, as a person drags out of Explorer: `route` moves the pointer while
/// the drag goes on, the button is let go where it ends, and the pointer goes back; what the drop answered.
fn drag(
    source: Window,
    data: &IDataObject,
    allowed: DROPEFFECT,
    route: impl FnOnce() + Send,
) -> DROPEFFECT {
    let home = centre(source);
    move_to(home);
    pause(150);
    down();
    pause(150);
    let done = AtomicBool::new(false);
    let effect = std::thread::scope(|threads| {
        threads.spawn(|| {
            std::thread::sleep(Duration::from_millis(200));
            route();
            up();
            std::thread::sleep(Duration::from_millis(100));
            move_to(home);
            // A drag that did not end is broken off, and failing that the test, so that CI does not wait on it.
            let end = Instant::now() + Duration::from_secs(5);
            while !done.load(Ordering::SeqCst) {
                if Instant::now() > end + Duration::from_secs(15) {
                    let _ = writeln!(std::io::stderr(), "the drag did not end");
                    std::process::abort();
                }
                if Instant::now() > end {
                    escape();
                    up();
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        // SAFETY: the source window is this thread's, and `data` lives through the drag.
        let effect =
            unsafe { SHDoDragDrop(Some(HWND(source)), data, None::<&IDropSource>, allowed) };
        done.store(true, Ordering::SeqCst);
        effect
    });
    pause(300);
    effect.unwrap_or(DROPEFFECT_NONE)
}

// ── The notch ────────────────────────────────────────────────────────────────

struct Silent;

impl Panel for Silent {
    fn act(&self, _: Action) {}

    fn showing(&self, _: Option<panel::Page>) {}
}

/// What the glass told the app.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<Event>>>);

impl Heard {
    fn lock(&self) -> MutexGuard<'_, Vec<Event>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn mark(&self) -> usize {
        self.lock().len()
    }

    fn since(&self, mark: usize) -> Vec<Event> {
        self.lock()[mark..].to_vec()
    }

    /// The first event after `mark` that `is` takes, waiting a few seconds for it.
    fn wait(&self, mark: usize, is: impl Fn(&Event) -> bool) -> Option<Event> {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let found = self.lock()[mark..].iter().find(|e| is(e)).cloned();
            if found.is_some() || Instant::now() > end {
                return found;
            }
            pause(30);
        }
    }

    /// A click, and what it did to a file or a copy.
    fn click(&self, at: (i32, i32)) -> Option<Event> {
        let mark = self.mark();
        click(at);
        self.wait(mark, |e| {
            matches!(e, Event::Shelf(..) | Event::Clipboard(..))
        })
    }
}

/// The app's settings, with the notch in pictures.
fn config(notch: &Notch, change: impl FnOnce(&mut view::Config)) {
    let mut config = view::Config {
        capturable: true,
        live_glass: false,
        ..view::Config::default()
    };
    change(&mut config);
    notch.config(config);
    pause(300);
}

/// The panel at `page`, kept open and drawn.
fn open(notch: &Notch, glass: Window, page: view::Page) -> Layout {
    config(notch, |c| c.pinned = true);
    notch.open(Some(page));
    until(Duration::from_secs(5), || height(glass) > 150);
    pause(1500);
    Layout::of(glass)
}

/// Closes the panel: not kept open, and the pointer moved off it.
fn close(notch: &Notch, glass: Window, away: (i32, i32)) {
    config(notch, |_| {});
    let r = rect_of(glass);
    move_to(((r.left + r.right) / 2, r.top + 20));
    pause(100);
    move_to(away);
    until(Duration::from_secs(5), || height(glass) < 100);
    pause(600);
}

/// What the app does as the shelf changes.
fn push(notch: &Notch, shelf: &Shelf) {
    let items = shelf.items().into_iter().map(|item| view::ShelfItem {
        id: item.id,
        name: item.name,
        path: item.path,
        folder: item.folder,
    });
    notch.shelf(items.collect());
}

/// `count` new files on the shelf, and nothing else.
fn refill(shelf: &Shelf, folder: &Path, count: usize) {
    let files: Vec<PathBuf> = (1..=count)
        .map(|n| {
            let path = folder.join(format!("tile {n}.txt"));
            std::fs::write(&path, "x").unwrap();
            path
        })
        .collect();
    shelf.clear();
    shelf.drop_files(&files);
}

/// Drags from `from` on the panel to `to`, by pressing and moving as a person does.
fn pull(from: (i32, i32), to: (i32, i32)) {
    move_to(from);
    pause(300);
    down();
    pause(100);
    let start = (from.0 + 14, from.1);
    move_to(start);
    pause(300);
    glide(start, to);
    pause(300);
}

#[test]
fn files_are_dragged_onto_the_real_glass_and_off_it_and_its_tiles_clicked() {
    // SAFETY: no pointers.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    move_to((200, 200));
    pause(100);
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: a place for the position.
    unsafe { GetCursorPos(&mut at) };
    if (at.x - 200).abs() > 2 || (at.y - 200).abs() > 2 {
        unseen("A69", "this session takes no mouse input");
        return;
    }
    // SAFETY: the test's own thread, on which drag and drop needs OLE.
    unsafe { OleInitialize(None) }.expect("OLE");
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("notch-glass-{}", std::process::id()));
    let tiles = root.join("tiles");
    std::fs::create_dir_all(&tiles).unwrap();

    let (screen_width, screen_height) = screen_size();
    let source = window(40, screen_height * 3 / 5, 180, 90);
    let target = window(screen_width - 300, screen_height * 3 / 5, 240, 120);
    let taken = Taken::default();
    let taker: IDropTarget = Target {
        taken: taken.clone(),
    }
    .into();
    // SAFETY: the window is this thread's, and `taker` lives until it is revoked.
    unsafe { RegisterDragDrop(HWND(target), &taker) }.expect("a drop target");
    pause(500);
    let home = centre(source);

    // Drag and drop itself, between two windows of the test: without it here, nothing below can tell.
    let probe = root.join("probe.txt");
    std::fs::write(&probe, "x").unwrap();
    // Window handles stay on this thread: the route gets their places.
    let there = centre(target);
    let effect = drag(source, &shell_object(&[probe]), DROPEFFECT_COPY, || {
        glide(home, there);
    });
    if effect != DROPEFFECT_COPY || taken.drops().len() != 1 {
        unseen("A69", "this session cannot drag and drop");
        return;
    }

    let heard = Heard::default();
    let sink = heard.clone();
    let notch = beekeeper_notch::start(
        Arc::new(Silent),
        Arc::new(move |event: Event| sink.lock().push(event)),
    )
    .expect("the notch starts");
    config(&notch, |_| {});
    assert!(
        until(Duration::from_secs(20), || input_window()
            .is_some_and(|w| height(w) > 10)),
        "the notch shows"
    );
    let glass = input_window().expect("the notch's window");
    pause(1500);
    let mut report = Report::default();
    let shelf = Shelf::open(
        root.join("shelf.json"),
        root.join("copies"),
        std::env::temp_dir(),
    );
    let pill = || {
        let r = rect_of(glass);
        (screen_width / 2, (r.top + r.bottom) / 2)
    };
    let opened_shelf = |mark| {
        heard
            .wait(mark, |e| *e == Event::Opened(view::Page::Shelf))
            .is_some()
    };

    // The empty shelf.
    notch.shelf(Vec::new());
    let mark = heard.mark();
    open(&notch, glass, view::Page::Shelf);
    let shown = opened_shelf(mark);
    shot("shelf-empty", 300);
    report.check(
        "A77",
        "the empty shelf opens on its drop zone (notch-live-shelf-empty.png)",
        shown,
    );
    close(&notch, glass, home);

    // Files dragged onto the closed pill.
    let temporary = std::env::temp_dir().join(format!("bk-glass-{}", std::process::id()));
    std::fs::create_dir_all(&temporary).unwrap();
    let extracted = temporary.join("from archive.txt");
    std::fs::write(&extracted, "x").unwrap();
    let kept = root.join("report.txt");
    std::fs::write(&kept, "x").unwrap();
    let files = shell_object(&[extracted, kept.clone()]);
    let every = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
    let opened = AtomicBool::new(false);
    let mark = heard.mark();
    let to = pill();
    let effect = drag(source, &files, every, || {
        glide(home, to);
        opened.store(opened_shelf(mark), Ordering::SeqCst);
        glide(to, (to.0, 150));
        pause(600);
        shot("shelf-drop", 300);
    });
    let still_open = {
        pause(500);
        height(glass) > 150
    };
    report.check(
        "A69",
        "files dragged over the closed pill open the panel on the shelf, with Windows' drag image (notch-live-shelf-drop.png)",
        opened.load(Ordering::SeqCst),
    );
    report.check(
        "A70",
        "a drop is taken as a copy, though the source would let it move",
        effect == DROPEFFECT_COPY,
    );
    let dropped = heard
        .wait(mark, |e| matches!(e, Event::Dropped(_)))
        .and_then(|event| match event {
            Event::Dropped(paths) => Some(paths),
            _ => None,
        })
        .unwrap_or_default();
    report.check(
        "A69",
        "the notch hears of the two files dropped on it",
        dropped.len() == 2,
    );
    if still_open {
        report.check("A69", "the panel stays open after the drop", true);
    } else {
        unseen(
            "A69",
            "the panel closed as the pointer left it after the drop",
        );
    }
    shelf.drop_files(&dropped);
    let copied = shelf
        .items()
        .into_iter()
        .find(|item| item.name == "from archive.txt")
        .is_some_and(|item| {
            let mark = format!("{}:Zone.Identifier", item.path.display());
            item.path.starts_with(root.join("copies"))
                && std::fs::read_to_string(mark).is_ok_and(|zone| zone.contains("ZoneId=3"))
        });
    report.check(
        "A71",
        "a dropped file of the temporary folder is copied into Beekeeper's data and marked Zone 3",
        copied,
    );
    push(&notch, &shelf);
    close(&notch, glass, home);

    // A source that only moves gets nothing.
    let files = shell_object(std::slice::from_ref(&kept));
    let mark = heard.mark();
    let to = pill();
    let effect = drag(source, &files, DROPEFFECT_MOVE, || {
        glide(home, to);
        pause(1200);
    });
    let dropped_since = |mark| {
        heard
            .since(mark)
            .iter()
            .any(|e| matches!(e, Event::Dropped(_) | Event::DroppedBytes(_)))
    };
    report.check(
        "A70",
        "a drag that could only move is refused",
        effect == DROPEFFECT_NONE && !dropped_since(mark),
    );
    close(&notch, glass, home);

    // The shelf switched off.
    config(&notch, |c| c.pages.shelf = false);
    pause(800);
    let mark = heard.mark();
    let to = pill();
    let effect = drag(source, &files, every, || {
        glide(home, to);
        pause(1500);
    });
    let shut = !heard
        .since(mark)
        .contains(&Event::Opened(view::Page::Shelf));
    report.check(
        "A72",
        "with the shelf switched off a drop is refused and the panel stays shut",
        effect == DROPEFFECT_NONE && !dropped_since(mark) && shut,
    );
    config(&notch, |_| {});
    pause(800);

    // A picture of a browser: only its name and bytes.
    let picture = screen::png_of(2, 2, &[200; 16]).expect("a picture");
    let files = virtual_object("..\\holiday?.png", &picture);
    let mark = heard.mark();
    let to = pill();
    drag(source, &files, DROPEFFECT_COPY, || {
        glide(home, to);
        opened_shelf(mark);
        glide(to, (to.0, 150));
        pause(300);
    });
    let bytes = heard
        .wait(mark, |e| matches!(e, Event::DroppedBytes(_)))
        .and_then(|event| match event {
            Event::DroppedBytes(files) => Some(files),
            _ => None,
        })
        .unwrap_or_default();
    let named = bytes.len() == 1 && bytes[0].data == picture;
    shelf.drop_bytes(
        bytes
            .into_iter()
            .map(|file| (file.name, file.data))
            .collect(),
    );
    let saved = shelf.items().first().is_some_and(|item| {
        let mark = format!("{}:Zone.Identifier", item.path.display());
        item.name == "holiday_.png"
            && std::fs::read_to_string(mark).is_ok_and(|zone| zone.contains("ZoneId=3"))
    });
    report.check(
        "A71",
        "a picture that is only inside its program (FileGroupDescriptorW) is taken, saved under a safe name, Zone 3",
        named && saved,
    );
    push(&notch, &shelf);
    close(&notch, glass, home);

    // A drag that leaves goes back to the tab it found.
    let panel = open(&notch, glass, view::Page::Clipboard);
    let files = shell_object(std::slice::from_ref(&kept));
    let mark = heard.mark();
    let over = panel.at(TILE);
    drag(source, &files, DROPEFFECT_COPY, || {
        glide(home, over);
        opened_shelf(mark);
        pause(300);
        glide(over, home);
        pause(600);
    });
    let events = heard.since(mark);
    let restored = events
        .iter()
        .position(|e| *e == Event::Opened(view::Page::Shelf))
        .is_some_and(|at| events[at..].contains(&Event::Opened(view::Page::Clipboard)));
    report.check(
        "A69",
        "a drag over the open panel shows the shelf, and leaving goes back to the tab before",
        restored,
    );
    close(&notch, glass, home);

    // Five tiles: one is pressed and let go.
    refill(&shelf, &tiles, 5);
    push(&notch, &shelf);
    let panel = open(&notch, glass, view::Page::Shelf);
    move_to(panel.at(TILE));
    pause(700);
    shot("shelf", 300);
    let third = shelf.items()[2].clone();
    let mark = heard.mark();
    down();
    pause(500);
    let early = heard
        .since(mark)
        .iter()
        .any(|e| matches!(e, Event::Shelf(..)));
    up();
    let opened = heard
        .wait(mark, |e| *e == Event::Shelf(third.id, ItemAction::Open))
        .is_some();
    report.check(
        "A79",
        "a tile opens when the button is let go, not before",
        !early && opened,
    );
    report.check(
        "A74",
        "five tiles with icons and names side by side (notch-live-shelf.png)",
        opened,
    );

    // A tile dragged onto another program.
    let drops = taken.drops().len();
    let mark = heard.mark();
    pull(panel.at(TILE), centre(target));
    up();
    until(Duration::from_secs(5), || taken.drops().len() > drops);
    let got = taken
        .drops()
        .get(drops)
        .is_some_and(|paths| paths.len() == 1 && paths[0].file_name() == third.path.file_name());
    let gone = heard
        .wait(mark, |e| *e == Event::Shelf(third.id, ItemAction::Remove))
        .is_some();
    report.check(
        "A78",
        "a tile dragged out gives its file to the other program (a copy) and leaves the shelf",
        got && gone,
    );
    shelf.remove(third.id);
    push(&notch, &shelf);
    pause(800);

    // Explorer moving a file answers "nothing" and moves it itself.
    let third = shelf.items()[2].clone();
    taken.moving.store(true, Ordering::SeqCst);
    let mark = heard.mark();
    pull(panel.at(TILE), centre(target));
    up();
    let gone = heard
        .wait(mark, |e| *e == Event::Shelf(third.id, ItemAction::Remove))
        .is_some();
    taken.moving.store(false, Ordering::SeqCst);
    report.check(
        "A78",
        "a file that the other program moved, answering \"nothing\", leaves once it is gone",
        gone && !third.path.exists(),
    );
    shelf.remove(third.id);
    push(&notch, &shelf);
    pause(800);

    // Dragged back onto the notch itself.
    let mark = heard.mark();
    pull(panel.at(TILE), panel.at((-104.0, 143.0)));
    up();
    pause(1500);
    let quiet = !heard
        .since(mark)
        .iter()
        .any(|e| matches!(e, Event::Dropped(_) | Event::Shelf(_, ItemAction::Remove)));
    report.check(
        "A70",
        "a tile dragged onto the notch itself is not taken again and stays",
        quiet,
    );

    // "Drag all", with the panel not kept open: it gets out of the way.
    let count = shelf.items().len();
    move_to(panel.at(TILE));
    pause(200);
    config(&notch, |_| {});
    let drops = taken.drops().len();
    let mark = heard.mark();
    pull(panel.at(DRAG_ALL), centre(target));
    let closed = until(Duration::from_secs(3), || height(glass) < 150);
    up();
    until(Duration::from_secs(5), || taken.drops().len() > drops);
    pause(500);
    let got = taken
        .drops()
        .get(drops)
        .is_some_and(|paths| paths.len() == count);
    let removed = heard
        .since(mark)
        .iter()
        .filter(|e| matches!(e, Event::Shelf(_, ItemAction::Remove)))
        .count();
    report.check(
        "A78",
        "\"Drag all\" drags every file and the panel closes meanwhile",
        got && removed == count && closed,
    );
    close(&notch, glass, home);

    // The × of a tile.
    refill(&shelf, &tiles, 5);
    push(&notch, &shelf);
    let panel = open(&notch, glass, view::Page::Shelf);
    let third = shelf.items()[2].clone();
    let removed = heard.click(panel.at(TILE_X)) == Some(Event::Shelf(third.id, ItemAction::Remove));
    report.check(
        "A74",
        "the × takes a tile off the shelf and leaves its file",
        removed && third.path.exists(),
    );

    // The wheel, and a touchpad's small steps.
    refill(&shelf, &tiles, 12);
    push(&notch, &shelf);
    pause(1200);
    let items = shelf.items();
    let open_of = |item: usize| Some(Event::Shelf(items[item].id, ItemAction::Open));
    let first = heard.click(panel.at(TILE)) == open_of(2);
    wheel(-30);
    wheel(-30);
    pause(700);
    let still = heard.click(panel.at(TILE)) == open_of(2);
    wheel(-30);
    wheel(-30);
    pause(900);
    let next = heard.click(panel.at(TILE)) == open_of(3);
    report.check(
        "A76",
        "the wheel scrolls whole tiles; a touchpad's small steps add up, and tiles stay clickable",
        first && still && next,
    );
    shot("shelf-scrolled", 300);
    let new = root.join("new.txt");
    std::fs::write(&new, "x").unwrap();
    shelf.drop_files(std::slice::from_ref(&new));
    push(&notch, &shelf);
    pause(1200);
    let back =
        heard.click(panel.at(TILE)) == Some(Event::Shelf(shelf.items()[2].id, ItemAction::Open));
    report.check(
        "A76",
        "a new file scrolls the shelf back to the start",
        back,
    );

    // The trash, and its way back.
    let count = shelf.items().len();
    let cleared = heard.click(panel.at(TRASH)) == Some(Event::Shelf(0, ItemAction::Clear));
    shelf.clear();
    let files_stay = items.iter().all(|item| item.path.exists());
    let restored = shelf.restore() == count;
    report.check(
        "A75",
        "the header's trash empties the list, leaves the files and can be undone",
        cleared && files_stay && restored,
    );
    close(&notch, glass, home);

    // The bubble beside the pill.
    push(&notch, &shelf);
    pause(1500);
    let with = width(glass);
    config(&notch, |c| c.bubbles.shelf = false);
    pause(1500);
    let without = width(glass);
    config(&notch, |_| {});
    pause(1500);
    report.check(
        "A81",
        "a bubble for the shelf beside the pill, which its switch hides",
        with > without + 20,
    );
    let r = rect_of(glass);
    let bubble = (r.right - 20, (r.top + r.bottom) / 2);
    move_to(bubble);
    pause(900);
    shot("shelf-bubble", 100);
    let mark = heard.mark();
    down();
    pause(60);
    up();
    let opened = opened_shelf(mark);
    report.check(
        "A81",
        "pointing at the bubble names the files (notch-live-shelf-bubble.png) and a click opens the shelf",
        opened,
    );
    close(&notch, glass, home);

    // The clipboard's page.
    notch.clipboard(Vec::new());
    let mark = heard.mark();
    open(&notch, glass, view::Page::Clipboard);
    let shown = heard
        .wait(mark, |e| *e == Event::Opened(view::Page::Clipboard))
        .is_some();
    shot("clipboard-empty", 300);
    report.check(
        "A89",
        "nothing copied yet says so (notch-live-clipboard-empty.png)",
        shown,
    );
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    let texts = [
        "See you at 9 in front of the cinema?",
        "184 726",
        "https://example.com/a/long/page?with=parameters",
        "fn main() {\nprintln!(\"hello\");\n}",
        "Five",
        "Six",
    ];
    let clips: Vec<view::Clip> = (1u64..)
        .zip(texts)
        .map(|(id, text)| view::Clip {
            id,
            text: text.into(),
            picture: None,
            copied: Some(now - 60 * id as i64),
        })
        .collect();
    notch.clipboard(clips);
    let panel = open(&notch, glass, view::Page::Clipboard);
    shot("clipboard", 300);
    let copied = heard.click(panel.at(CLIP)) == Some(Event::Clipboard(2, ItemAction::Open));
    pause(300);
    shot("clipboard-copied", 300);
    pause(1500);
    let removed = heard.click(panel.at(CLIP_X)) == Some(Event::Clipboard(2, ItemAction::Remove));
    report.check(
        "A87",
        "a click on a tile asks to copy it back and covers it with \"Copied\" (notch-live-clipboard-copied.png); the × removes it",
        copied && removed,
    );
    move_to(panel.at(CLIP));
    pause(200);
    wheel(-30);
    wheel(-30);
    wheel(-30);
    wheel(-30);
    pause(900);
    let scrolled = heard.click(panel.at(CLIP)) == Some(Event::Clipboard(3, ItemAction::Open));
    pause(1500);
    let trashed = heard.click(panel.at(TRASH)) == Some(Event::Clipboard(0, ItemAction::Clear));
    report.check(
        "A88",
        "the wheel scrolls whole tiles and the header's trash clears",
        scrolled && trashed,
    );
    close(&notch, glass, home);

    // "Aa" in the Snip tile.
    let panel = open(&notch, glass, view::Page::Data(panel::Page::Controls));
    move_to(panel.at(AA));
    pause(300);
    config(&notch, |_| {});
    let mark = heard.mark();
    let pressed = Instant::now();
    down();
    pause(60);
    up();
    let asked = heard.wait(mark, |e| *e == Event::CopyText).is_some();
    let waited = pressed.elapsed() >= Duration::from_millis(300);
    let closed = until(Duration::from_secs(2), || height(glass) < 150);
    report.check(
        "A90",
        "the Aa button in the Snip tile closes the panel, and copy text is asked for 320 ms later",
        asked && waited && closed,
    );
    close(&notch, glass, home);
    let panel = open(&notch, glass, view::Page::Data(panel::Page::Controls));
    config(&notch, |c| {
        c.pinned = true;
        c.copy_text = false;
    });
    pause(500);
    let mark = heard.mark();
    click(panel.at(AA));
    pause(1000);
    report.check(
        "A94",
        "with copy text switched off the Aa button is gone",
        !heard.since(mark).contains(&Event::CopyText),
    );

    notch.quit();
    // SAFETY: the windows are this thread's.
    unsafe {
        let _ = RevokeDragDrop(HWND(target));
        DestroyWindow(target);
        DestroyWindow(source);
    }
    let _ = std::fs::remove_dir_all(&temporary);
    assert!(report.0.is_empty(), "\n{}", report.0.join("\n"));
}
