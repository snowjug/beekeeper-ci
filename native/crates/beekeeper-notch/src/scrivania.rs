// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! The real window on a real desktop (the Windows CI has one), driven by the mouse and the keyboard as a person drives
//! it: what no picture can show, and how fast it answers. A child of `window`, so that it can look at the window's
//! state. What it saw goes, with the rows of `native/NOTCH-PARITY.md`, into `native-result/notch.txt` (notch-release.txt
//! when built as the app is), which the CI puts into its report, and a picture of the glass over the desktop into
//! `native-result/shots`.

use std::ffi::c_void;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use beekeeper_core::panel::{self, Action, Panel};
use windows::Win32::Foundation::{
    COLORREF, FILETIME, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ROP_CODE, ReleaseDC, SRCCOPY,
    SelectObject, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{DROPEFFECT_COPY, OleInitialize, OleUninitialize};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput, VIRTUAL_KEY, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::Shell::SHDoDragDrop;
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    FindWindowW, GWL_EXSTYLE, GetCursorInfo, GetCursorPos, GetForegroundWindow,
    GetLayeredWindowAttributes, GetMenuItemCount, GetMenuStringW, GetSystemMetrics,
    GetWindowDisplayAffinity, GetWindowLongPtrW, GetWindowRect, HMENU, HWND_TOPMOST, IsWindow,
    IsWindowVisible, MF_BYPOSITION, MN_GETHMENU, MSG, PM_REMOVE, PeekMessageW, RegisterClassW,
    SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SW_MINIMIZE, SW_RESTORE, SWP_NOMOVE, SWP_NOSIZE,
    SendMessageW, SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage,
    WDA_EXCLUDEFROMCAPTURE, WINDOW_STYLE, WM_CANCELMODE, WM_CLOSE, WM_DISPLAYCHANGE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_MAXIMIZE, WS_OVERLAPPEDWINDOW, WS_POPUP,
    WS_THICKFRAME, WS_VISIBLE, WindowFromPoint,
};
use windows::core::{Interface as _, PCWSTR, w};

use super::UiState;
use crate::animation::HitId;
use crate::state::ActiveTab;
use crate::view::{self, Event};

#[path = "scrivania_dati.rs"]
mod dati;

/// The window's state, as it saw it at its last look.
#[derive(Clone, Default)]
struct Visto {
    vetro: isize,
    mouse: isize,
    aperto: bool,
    tab: ActiveTab,
    nascosto: bool,
    /// The shape that takes the mouse, on the screen: left, top, right, bottom.
    area: (i32, i32, i32, i32),
    /// Each click target's middle, on the screen.
    zone: Vec<(HitId, i32, i32)>,
    /// The notifications list shows.
    notices: bool,
    /// The per-app volume mixer shows.
    mixer: bool,
    scrive: Option<String>,
    /// Frames are running.
    frames: bool,
    /// The live picture is being taken.
    capture: bool,
    /// How far up above the screen it is, 0..=1.
    up: f32,
    ripple: bool,
    /// How far the volume bar is stretched past an end, in DIP.
    stretch: f32,
    /// How far the panel has grown, 0..=1.
    grown: f32,
    /// Where the notifications, the shelf and the clipboard are scrolled to.
    scroll: [f32; 3],
    /// A spot on the pill near its right side, on the screen.
    side: (i32, i32),
    /// The timer's length and what is left of it, as the glass has them.
    timer: (u32, u32),
    /// When the last drop-down's time ran out.
    finito: Option<Instant>,
    /// How many looks there have been, what is left of the drop-down, and whether the pointer is on the window.
    looks: u32,
    left: f32,
    inside: bool,
    /// The picture of the screen that the glass has.
    frame: Option<u64>,
    speed: super::Speed,
    /// The frames of the screen's glass so far, and when they were counted.
    rim: (u32, Option<Instant>),
    /// Whether the processor draws the glass (WARP, as on the CI), not a graphics card.
    software: bool,
    /// The screen's refreshes that are skipped between two frames.
    skipping: u8,
}

impl Visto {
    fn has(&self, id: HitId) -> bool {
        self.zone.iter().any(|z| z.0 == id)
    }
}

static VISTO: Mutex<Option<Visto>> = Mutex::new(None);

/// Called by the window at each of its looks, every 180 ms.
pub(super) fn guarda(ui: &UiState) {
    let (pinned, frame) = {
        let d = super::blocca(&ui.data);
        (d.config.pinned, d.backdrop.frame.as_ref().map(|f| f.id))
    };
    let zone = ui
        .renderer
        .hit_zones
        .iter()
        .map(|z| {
            let q = z.rect;
            let (x, y) = ui
                .renderer
                .pixel((q.left + q.right) * 0.5, (q.top + q.bottom) * 0.5);
            (z.id, ui.win_x + x, ui.win_y + y)
        })
        .collect();
    let a = ui.area;
    let m = &ui.motion;
    let (x, y) = ui
        .renderer
        .pixel(crate::theme::CANVAS_W * 0.5 + m.w.target * 0.5 - 20.0, 25.0);
    *super::blocca(&VISTO) = Some(Visto {
        vetro: ui.vetro.0 as isize,
        mouse: ui.hwnd.0 as isize,
        aperto: ui.is_expanded(pinned),
        tab: ui.tab,
        nascosto: ui.nascosto(),
        area: (a.left, a.top, a.right, a.bottom),
        zone,
        notices: ui.notif_panel_open,
        mixer: ui.mixer_open,
        scrive: m.scrive.as_ref().map(|s| s.testo.clone()),
        frames: ui.anim_timer_on,
        capture: ui.sfondo_attivo,
        up: m.su.pos,
        ripple: m.ripples.iter().any(|r| r.active),
        stretch: m.tiro[0].pos,
        grown: m.expand_t.pos,
        scroll: [
            m.notif_scroll.target,
            m.rip_scroll.target,
            m.rit_scroll.target,
        ],
        side: (ui.win_x + x, ui.win_y + y),
        speed: ui.speed,
        rim: (
            ui.bordo.as_ref().map_or(0, crate::rim::Rim::frames),
            Some(Instant::now()),
        ),
        software: ui
            .renderer
            .gpu
            .dispositivo()
            .0
            .cast::<IDXGIDevice>()
            // SAFETY: the glass's own device.
            .and_then(|d| unsafe { d.GetAdapter()?.GetDesc() })
            // Microsoft's software adapter
            .is_ok_and(|a| a.VendorId == 0x1414 && a.DeviceId == 0x8c),
        skipping: ui.lento,
        timer: {
            let d = super::blocca(&ui.data);
            (d.timer.total_secs, d.timer.remaining_secs)
        },
        finito: m.finito.map(|f| f.1),
        looks: LOOKS.fetch_add(1, Ordering::Relaxed) + 1,
        left: m.hud_remaining,
        inside: ui.cursor_inside,
        frame,
    });
    dati::guarda(ui);
}

static LOOKS: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct Registro {
    actions: Mutex<Vec<Action>>,
    events: Mutex<Vec<Event>>,
}

impl Panel for Registro {
    fn act(&self, action: Action) {
        super::blocca(&self.actions).push(action);
    }

    fn showing(&self, _: Option<panel::Page>) {}
}

#[derive(Default)]
struct Report {
    lines: Vec<String>,
    failed: bool,
}

impl Report {
    fn check(&mut self, rows: &str, what: &str, ok: bool) {
        let seen = if ok { "seen" } else { "FAILED" };
        self.lines.push(format!("notch {seen} {rows}: {what}"));
        self.failed |= !ok;
    }

    /// Where this desktop cannot tell, which is no failure.
    fn unseen(&mut self, rows: &str, why: &str) {
        self.lines.push(format!("notch unseen {rows}: {why}"));
    }
}

/// Handles this thread's messages while it waits: its full screen window is clicked.
fn pump() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn pause(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        pump();
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn until(secs: u64, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if done() {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        pause(30);
    }
}

fn wait(secs: u64, seen: impl Fn(&Visto) -> bool) -> bool {
    until(secs, || super::blocca(&VISTO).as_ref().is_some_and(&seen))
}

fn look() -> Visto {
    super::blocca(&VISTO).clone().unwrap_or_default()
}

fn zone(id: HitId) -> Option<(i32, i32)> {
    look().zone.iter().find(|z| z.0 == id).map(|z| (z.1, z.2))
}

fn screen() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs, size_of::<INPUT>() as i32);
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn point((x, y): (i32, i32)) {
    let (w, h) = screen();
    let absolute =
        |v: i32, of: i32| ((i64::from(v) * 65_535 + i64::from(of - 2)) / i64::from(of - 1)) as i32;
    let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE;
    send(&[mouse(flags, absolute(x, w), absolute(y, h), 0)]);
    pause(40);
}

fn press() {
    send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0)]);
    pause(60);
}

fn release() {
    send(&[mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0)]);
    pause(60);
}

fn click() {
    press();
    release();
}

fn wheel(up: bool) {
    let notch = if up { 120 } else { -120_i32 as u32 };
    send(&[mouse(MOUSEEVENTF_WHEEL, 0, 0, notch)]);
    pause(60);
}

fn key(vk: VIRTUAL_KEY, unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: unit,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn tap(vk: VIRTUAL_KEY) {
    send(&[
        key(vk, 0, KEYBD_EVENT_FLAGS(0)),
        key(vk, 0, KEYEVENTF_KEYUP),
    ]);
    pause(60);
}

fn type_and_enter(text: &str) {
    for unit in text.encode_utf16() {
        send(&[
            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ]);
        pause(40);
    }
    tap(VK_RETURN);
}

/// The middle of the shape that takes the mouse.
fn pill() -> (i32, i32) {
    let (l, t, r, b) = look().area;
    ((l + r) / 2, (t + b) / 2)
}

/// A spot that has nothing of ours.
fn away() -> (i32, i32) {
    let (w, h) = screen();
    (w / 6, h * 3 / 5)
}

/// Out of the way, and closed.
fn leave() -> bool {
    point(away());
    wait(4, |v| !v.aperto)
}

fn style(window: isize) -> u32 {
    unsafe { GetWindowLongPtrW(HWND(window as *mut c_void), GWL_EXSTYLE) as u32 }
}

fn excluded(window: isize) -> bool {
    let mut affinity = 0;
    unsafe { GetWindowDisplayAffinity(HWND(window as *mut c_void), &mut affinity) }.is_ok()
        && affinity == WDA_EXCLUDEFROMCAPTURE.0
}

/// A piece of the screen as straight RGBA.
fn grab(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    grab_as(x, y, w, h, SRCCOPY | CAPTUREBLT)
}

fn grab_as(x: i32, y: i32, w: i32, h: i32, how: ROP_CODE) -> Option<Vec<u8>> {
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let picture = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .ok()
            .and_then(|bitmap| {
                let old = SelectObject(mem, bitmap.into());
                let copied = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, how);
                let pixels = copied.is_ok().then(|| {
                    std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize)
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|p| [p[2], p[1], p[0], 255])
                        .collect()
                });
                SelectObject(mem, old);
                let _ = DeleteObject(bitmap.into());
                pixels
            });
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        picture
    }
}

/// The mean red, green and blue of the pill on the screen, away from its edges.
fn pill_colour() -> Option<[u32; 3]> {
    let (l, t, r, b) = look().area;
    let (w, h) = (r - l - 12, b - t - 12);
    if w <= 0 || h <= 0 {
        return None;
    }
    let pixels = grab(l + 6, t + 6, w, h)?;
    let mut sum = [0u64; 3];
    for p in pixels.as_chunks::<4>().0 {
        for (s, c) in sum.iter_mut().zip(p) {
            *s += u64::from(*c);
        }
    }
    let n = (w * h) as u64;
    Some(sum.map(|s| (s / n) as u32))
}

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// A window of one colour (0x00BBGGRR) that takes clicks, which a `STATIC` control would let through.
fn plain_window(colour: u32, style: WINDOW_STYLE, x: i32, y: i32, w: i32, h: i32) -> Option<HWND> {
    let name: Vec<u16> = format!("beekeeper-notch-test-{colour:06x}")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        let instance = GetModuleHandleW(None).ok()?.into();
        // Registering the same name again fails, which is as good
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(plain),
            hInstance: instance,
            hbrBackground: CreateSolidBrush(COLORREF(colour)),
            lpszClassName: PCWSTR(name.as_ptr()),
            ..Default::default()
        });
        let window = CreateWindowExW(
            Default::default(),
            PCWSTR(name.as_ptr()),
            PCWSTR(name.as_ptr()),
            style,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(instance),
            None,
        )
        .ok()?;
        let _ = UpdateWindow(window);
        Some(window)
    }
}

fn destroy(window: HWND) {
    unsafe {
        let _ = DestroyWindow(window);
    }
}

/// Above whatever this desktop has open.
fn raise(window: HWND) {
    let (top, how) = (Some(HWND_TOPMOST), SWP_NOMOVE | SWP_NOSIZE);
    let _ = unsafe { SetWindowPos(window, top, 0, 0, 0, 0, how) };
}

/// Clicked so that it is in front, or destroyed.
fn in_front(window: HWND) -> Option<HWND> {
    raise(window);
    pause(300);
    point(away());
    click();
    pause(200);
    if unsafe { GetForegroundWindow() } == window {
        Some(window)
    } else {
        destroy(window);
        None
    }
}

/// A window over the whole main screen, in front, as a video or a game.
fn full_screen() -> Option<HWND> {
    let (w, h) = screen();
    in_front(plain_window(0, WS_POPUP | WS_VISIBLE, 0, 0, w, h)?)
}

/// A maximized window with its title bar, in front; None without a taskbar, which it would leave no room for.
fn maximized() -> Option<HWND> {
    let mut work = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut work).cast()),
            Default::default(),
        )
    }
    .ok()?;
    if work.bottom - work.top >= screen().1 {
        return None;
    }
    let style = WS_OVERLAPPEDWINDOW | WS_MAXIMIZE | WS_VISIBLE;
    in_front(plain_window(0x0040_4040, style, 0, 0, 800, 600)?)
}

fn acted(registro: &Registro, is: impl Fn(&Action) -> bool) -> bool {
    until(2, || super::blocca(&registro.actions).iter().any(&is))
}

fn told(registro: &Registro, is: impl Fn(&Event) -> bool) -> bool {
    until(2, || super::blocca(&registro.events).iter().any(&is))
}

fn settings(notch: &super::Notch, change: impl FnOnce(&mut view::Config)) {
    let mut config = view::Config::default();
    change(&mut config);
    notch.config(config);
    pause(500);
}

fn agent(id: &str, state: view::AgentState, ask: Option<view::Ask>) -> view::Agent {
    view::Agent {
        id: id.into(),
        name: "Claude".into(),
        logo: "claude".into(),
        state,
        detail: "Landing page".into(),
        seconds: 30,
        ask,
        ..Default::default()
    }
}

fn drop_down(id: u64, title: &str, seconds: f32) -> view::Alert {
    view::Alert {
        id,
        icon: "camera".into(),
        title: title.into(),
        detail: "Click to save".into(),
        seconds,
        clickable: true,
        ..Default::default()
    }
}

fn open(notch: &super::Notch, page: panel::Page) {
    notch.open(Some(view::Page::Data(page)));
}

#[test]
fn on_a_real_desktop_the_notch_behaves() {
    let _alone = crate::ALONE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut report = Report::default();
    point((200, 200));
    let mut at = POINT::default();
    let _ = unsafe { GetCursorPos(&mut at) };
    if (at.x - 200).abs() > 2 || (at.y - 200).abs() > 2 {
        println!("notch unseen: this session takes no mouse input");
        return;
    }
    let registro = Arc::new(Registro::default());
    let sink = registro.clone();
    let events = Arc::new(move |e: Event| super::blocca(&sink.events).push(e));
    let chiesto = Instant::now();
    let notch = super::start(registro.clone(), events).expect("the notch starts");
    let partito = chiesto.elapsed();
    if wait(20, |v| v.vetro != 0 && v.area.2 > v.area.0) {
        report.lines.push(format!(
            "notch info: start returned after {} ms, the glass was drawn after {} ms",
            partito.as_millis(),
            chiesto.elapsed().as_millis()
        ));
        // A virtual screen may not tick: the frames are then paced by hand
        if let Some(clock) = super::orologio_del_compositore() {
            let from = Instant::now();
            for _ in 0..20 {
                unsafe { clock(0, std::ptr::null(), 100) };
            }
            report.lines.push(format!(
                "notch info: 20 waits on the compositor clock took {} ms",
                from.elapsed().as_millis()
            ));
        }
        report.check(
            "G1",
            "the app does not wait for the glass to start",
            partito < Duration::from_millis(500),
        );
        drive(&notch, &registro, &mut report);
        dati::drive(&notch, &registro, &mut report);
    } else {
        report.check("G1", "the input and glass windows show", false);
    }
    let window = look().mouse;
    notch.quit();
    let gone = until(5, || {
        !unsafe { IsWindow(Some(HWND(window as *mut c_void))) }.as_bool()
    });
    report.check("G1", "quit closes the windows", gone);
    // Row B3, where the CI built the original beside ours; timings count only as the app is built
    if let Some(original) = std::env::var_os("BEEKEEPER_ORIGINAL_NOTCH")
        && !cfg!(debug_assertions)
    {
        beside_the_original(Path::new(&original), &mut report);
    }
    let text = report.lines.join("\n");
    println!("{text}");
    if let Some(repo) = std::env::var_os("GITHUB_WORKSPACE") {
        let dir = PathBuf::from(repo).join("native-result");
        let _ = std::fs::create_dir_all(&dir);
        let name = if cfg!(debug_assertions) {
            "notch.txt"
        } else {
            "notch-release.txt"
        };
        let _ = std::fs::write(dir.join(name), &text);
    }
    assert!(!report.failed, "\n{text}");
}

/// Row B3: ours and LiquidNotch 1.6.2, which the CI builds, measured one at a time on the same desktop: the processor
/// time of the idle glass with the live picture on, and from the pointer on the pill to the panel showing.
fn beside_the_original(original: &Path, report: &mut Report) {
    let events = Arc::new(|_: Event| {});
    // What this test process costs with no notch running, so a thread that never ended shows
    pause(2000);
    let alone = processor_over(unsafe { GetCurrentProcess() });
    // The first notch's thread may still be ending
    let end = Instant::now() + Duration::from_secs(5);
    let notch = loop {
        match super::start(Arc::new(Registro::default()), events.clone()) {
            Ok(notch) => break notch,
            Err(_) if Instant::now() < end => pause(100),
            Err(_) => return report.unseen("B3", "our notch did not start again"),
        }
    };
    settings(&notch, |c| c.capturable = true);
    wait(20, |v| v.vetro != 0 && v.area.2 > v.area.0);
    let at = pill();
    // Behind both, a black window that never changes: the live glass redraws whenever what is behind it does
    let behind = plain_window(0, WS_POPUP | WS_VISIBLE, at.0 - 500, 0, 1000, 300);
    point(away());
    pause(8000);
    // Both idle with only the clock on the pill: their figures cannot be fed, so ours are not either
    let (drawn, seen) = (look().speed.frames, look().frame);
    let ours_idle = processor_over(unsafe { GetCurrentProcess() });
    let frames = look().speed.frames.saturating_sub(drawn);
    // New pictures of the screen behind: something moved there
    let pictures = look().frame.unwrap_or(0).saturating_sub(seen.unwrap_or(0));
    let ours_open = open_after(at);
    let window = look().mouse;
    notch.quit();
    until(5, || {
        !unsafe { IsWindow(Some(HWND(window as *mut c_void))) }.as_bool()
    });

    // Its first start would show a welcome window: give it a configuration, in a folder of its own
    let folder = std::env::temp_dir().join(format!("beekeeper-original-{}", std::process::id()));
    let config = folder.join("LiquidNotch");
    let written = std::fs::create_dir_all(&config).and_then(|()| {
        std::fs::write(
            config.join("config.json"),
            r#"{"capturable":true,"aggiornamenti":false,"in_vista":[]}"#,
        )
    });
    let child = written.and_then(|()| {
        Command::new(original)
            .env("LOCALAPPDATA", &folder)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    });
    let Ok(mut child) = child else {
        if let Some(window) = behind {
            destroy(window);
        }
        return report.unseen("B3", "the original could not be started");
    };
    point(away());
    pause(8000);
    let theirs_idle = processor_over(HANDLE(child.as_raw_handle()));
    let theirs_open = open_after(at);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&folder);
    if let Some(window) = behind {
        destroy(window);
    }

    let (Some(ours_idle), Some(theirs_idle), Some(ours_open), Some(theirs_open)) =
        (ours_idle, theirs_idle, ours_open, theirs_open)
    else {
        return report.unseen(
            "B3",
            "a panel never showed here, or a time could not be read",
        );
    };
    let alone = alone.map_or_else(|| "?".into(), |ms| format!("{ms} ms"));
    report.check(
        "B3",
        &format!(
            "idle processor time in 10 s, ours {ours_idle} ms ({frames} frames, {pictures} new pictures behind, \
             {alone} with no notch), LiquidNotch {theirs_idle} ms"
        ),
        ours_idle <= theirs_idle,
    );
    report.check(
        "B3",
        &format!(
            "pointer on the pill to the panel, ours {ours_open} ms, LiquidNotch {theirs_open} ms"
        ),
        ours_open <= theirs_open + 20,
    );
}

/// The processor time that `process` takes in ten seconds, in ms.
fn processor_over(process: HANDLE) -> Option<u64> {
    let taken = || {
        let mut times = [FILETIME::default(); 4];
        let [made, ended, kernel, user] = &mut times;
        unsafe { GetProcessTimes(process, made, ended, kernel, user) }.ok()?;
        let ms =
            |t: FILETIME| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10_000;
        Some(ms(times[2]) + ms(times[3]))
    };
    let before = taken()?;
    std::thread::sleep(Duration::from_secs(10));
    Some(taken()? - before)
}

/// Nine times, the pointer goes onto the pill from away: how long until the panel shows 150 DIP down, the median in
/// ms.
fn open_after(at: (i32, i32)) -> Option<u128> {
    let y = 150 * unsafe { GetDpiForSystem() } as i32 / 96;
    let look_there = || grab(at.0 - 20, y, 40, 8);
    let differs = |a: &[u8], b: &[u8]| {
        let off: u64 = a
            .iter()
            .zip(b)
            .map(|(x, y)| u64::from(x.abs_diff(*y)))
            .sum();
        // Smoked glass over a black desktop is only a little lighter than it; nothing else moves there
        off / a.len().max(1) as u64 > 3
    };
    let mut times = Vec::new();
    for _ in 0..9 {
        point(away());
        pause(1500);
        let before = look_there()?;
        let from = Instant::now();
        point(at);
        while from.elapsed() < Duration::from_secs(3) {
            if differs(&before, &look_there()?) {
                times.push(from.elapsed().as_millis());
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            pump();
        }
    }
    point(away());
    pause(2000);
    times.sort_unstable();
    times.get(times.len() / 2).copied()
}

fn drive(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    windows_and_focus(report);
    hover(notch, registro, report);
    keep_open(notch, registro, report);
    shortcut(notch, registro, report);
    sliders(notch, registro, report);
    animations_off(notch, report);
    timer(notch, registro, report);
    drop_downs(notch, registro, report);
    bubbles(notch, registro, report);
    bubble_clicks(notch, registro, report);
    lists(notch, registro, report);
    sizes(notch, registro, report);
    agent_card(notch, registro, report);
    header(notch, report);
    size_preview(notch, report);
    frame_rates(notch, report);
    drag_in(notch, registro, report);
    over_full_screen(notch, report);
    step_aside(notch, report);
    match maximized() {
        Some(window) => {
            pause(1000);
            report.check(
                "G17",
                "a maximized window with its title bar does not hide it",
                !look().nascosto,
            );
            destroy(window);
        }
        None => report.unseen("G17", "no maximized window could be made here"),
    }
    over_a_dark_editor(notch, report);
    listening_glass(notch, report);
    live_glass(notch, report);
    menu(report);
    display_change(report);

    settings(notch, |c| c.live_glass = false);
    leave();
    report.check(
        "G186",
        "closed with nothing moving, it draws no frames",
        wait(8, |v| !v.frames),
    );

    // Over the desktop, for the pictures of the CI: closed and open, side by side
    settings(notch, |c| c.capturable = true);
    leave();
    pause(800);
    let (x, _) = pill();
    let closed = grab(x - 616, 0, 1232, 510);
    // Whether a screen copy without CAPTUREBLT, as the CI's CopyFromScreen makes, sees the glass
    let (l, t, r, b) = look().area;
    let (plain, layered) = (
        grab_as(l, t, r - l, b - t, SRCCOPY),
        grab(l, t, r - l, b - t),
    );
    if let (Some(plain), Some(layered)) = (plain, layered) {
        let off: u64 = plain
            .iter()
            .zip(&layered)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        let off = off / plain.len().max(1) as u64;
        report.lines.push(format!(
            "notch info: a screen copy without CAPTUREBLT differs by {off} a byte from one with it"
        ));
    }
    open(notch, panel::Page::Controls);
    let opened = wait(4, |v| v.aperto);
    pause(900);
    if let Some(dir) = crate::banco::pictures()
        && let (Some(closed), Some(open)) = (closed, grab(x - 616, 0, 1232, 510))
    {
        let (picture, size) = crate::banco::grid(&[closed, open], 1232, 510);
        crate::banco::save(&dir, "desktop", &picture, size);
    }
    report.check(
        "G114",
        "a request opens the panel at its page, over the desktop",
        opened,
    );
    leave();
    settings(notch, |_| {});
}

/// An editor that draws its own title bar, maximised over the whole screen (as with the taskbar hidden) and dark: the
/// notch stays, and a screenshot shows it.
fn over_a_dark_editor(notch: &super::Notch, report: &mut Report) {
    let style = WS_POPUP | WS_THICKFRAME | WS_MAXIMIZE | WS_VISIBLE;
    let Some(editor) = plain_window(0x001e_1e1e, style, 0, 0, 800, 600).and_then(in_front) else {
        return report.unseen("B10", "no window could be put in front here");
    };
    settings(notch, |c| c.capturable = true);
    leave();
    pause(1500);
    let v = look();
    let (l, t, r, b) = v.area;
    // Its clock and readings stand out of the dark
    let bright = grab(l, t, r - l, b - t).map_or(0, |p| {
        p.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3].iter().all(|&c| c > 150))
            .count()
    });
    report.check(
        "B10",
        &format!(
            "over a dark editor maximised over the whole screen the resting pill shows in a screenshot \
             ({bright} bright pixels, hidden {})",
            v.nascosto
        ),
        !v.nascosto && !v.aperto && bright > 40,
    );
    destroy(editor);
    settings(notch, |_| {});
    leave();
}

/// "Hey Beekeeper": the screen's sides turn to glass that shows what is behind them, live. It is there at once, takes
/// no clicks and no keyboard, is left out of captures, stays while the answer is said and then fades away.
fn listening_glass(notch: &super::Notch, report: &mut Report) {
    let find = || unsafe { FindWindowW(w!("BeekeeperRim"), PCWSTR::null()) }.ok();
    let shows = || find().filter(|&h| unsafe { IsWindowVisible(h) }.as_bool());
    let speaking = |state| {
        notch.voice(crate::view::Voice {
            state,
            ..Default::default()
        });
    };
    let (w, h) = screen();
    // What the glass sees against the middle of the left side, as red, green and blue
    let left = || {
        let behind = super::blocca(&notch.shared.data).backdrop.rim.clone()?;
        let [top, bottom, sides, _] = behind.spec.strips();
        let from = (top[2] * top[3] + bottom[2] * bottom[3]) as usize * 4;
        let at = from + ((h as u32 / 2 - sides[1]) * sides[2] + 10) as usize * 4;
        let p = behind.pixels.get(at..at + 3)?;
        Some([p[2], p[1], p[0]])
    };
    let block = |colour| {
        let window = plain_window(colour, WS_POPUP | WS_VISIBLE, 0, h / 4, 40, h / 2);
        if let Some(window) = window {
            raise(window);
        }
        window
    };
    settings(notch, |c| c.live_glass = true);
    let red = block(0x0000_00FF);
    let front = unsafe { GetForegroundWindow() };
    speaking(crate::view::VoiceState::Listening);
    let began = Instant::now();
    notch.rim(true);
    let shown = until(3, || shows().is_some());
    let took = began.elapsed().as_millis();
    let seen_red = until(3, || {
        left().is_some_and(|[r, g, b]| r > 200 && g < 60 && b < 60)
    });
    let mut area = RECT::default();
    let covers = shows().is_some_and(|glass| {
        unsafe { GetWindowRect(glass, &mut area) }.is_ok()
            && (area.left, area.top, area.right, area.bottom) == (0, 0, w, h)
    });
    let through =
        unsafe { WindowFromPoint(POINT { x: 2, y: h / 2 }) } != find().unwrap_or_default();
    let focus = unsafe { GetForegroundWindow() } == front;
    let hidden = find().is_some_and(|glass| excluded(glass.0 as isize));
    report.check(
        "B18",
        &format!(
            "the screen's sides turn to glass {took} ms after it is asked (covers {covers}, clicks pass {through}, \
             keyboard kept {focus}, left out of captures {hidden})"
        ),
        shown && took < 100 && covers && through && focus && hidden,
    );
    let first = look();
    pause(2000);
    let then = look();
    let secs = first
        .rim
        .1
        .zip(then.rim.1)
        .map_or(0.0, |(a, b)| (b - a).as_secs_f32());
    let drawn = then.rim.0.saturating_sub(first.rim.0);
    let frames = then.speed.frames.saturating_sub(first.speed.frames);
    let rate = drawn as f32 / secs.max(0.001);
    // A graphics card draws it at the screen's pace; the processor (the CI's) as fast as it can, with every frame
    let least = if then.software { 10.0 } else { 45.0 };
    report.check(
        "B18",
        &format!(
            "the glass is drawn {rate:.0} times a second while it listens, {drawn} times in {frames} frames \
             (by the processor: {})",
            then.software
        ),
        rate >= least && drawn * 10 >= frames * 9,
    );
    if let Some(red) = red {
        destroy(red);
    }
    let green = block(0x0000_FF00);
    let seen_green = until(3, || {
        left().is_some_and(|[r, g, b]| g > 200 && r < 60 && b < 60)
    });
    report.check(
        "B18",
        &format!("the glass there shows what is behind it, live (red {seen_red}, then green {seen_green})"),
        seen_red && seen_green,
    );
    // The answer is spoken: the glass stays while it is said, though the listening is over
    speaking(crate::view::VoiceState::Speaking);
    notch.rim(false);
    pause(1200);
    let held = shows().is_some();
    speaking(crate::view::VoiceState::Idle);
    let gone = until(3, || shows().is_none());
    pause(800);
    report.check(
        "B18",
        &format!(
            "it stays while the answer is spoken ({held}) and fades away once it is said ({gone})"
        ),
        held && gone,
    );
    if let Some(green) = green {
        destroy(green);
    }
    settings(notch, |_| {});
}

fn windows_and_focus(report: &mut Report) {
    let v = look();
    let all = |w: isize, bits: u32| style(w) & bits == bits;
    let tool = WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;
    report.check(
        "G1 G2",
        "an input window and a glass window: layered, click-through, topmost, tool, never active",
        all(v.vetro, tool | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) && all(v.mouse, tool),
    );
    // Only a layered window filled by UpdateLayeredWindow has no layered attributes to read
    let attributes = |w: isize| {
        let (mut key, mut alpha, mut flags) = Default::default();
        unsafe {
            GetLayeredWindowAttributes(
                HWND(w as *mut c_void),
                Some(&mut key),
                Some(&mut alpha),
                Some(&mut flags),
            )
        }
        .is_ok()
    };
    report.check(
        "G4",
        "the glass takes its pixels from UpdateLayeredWindow, not from a swap chain",
        !attributes(v.vetro)
            && attributes(v.mouse)
            && style(v.vetro) & WS_EX_NOREDIRECTIONBITMAP.0 == 0,
    );
    let (l, t, r, _) = v.area;
    let centred = ((l + r) / 2 - screen().0 / 2).abs() <= 2 && t == 0;
    report.check(
        "G3",
        "the pill is centred at the top edge of the screen",
        centred,
    );
    let front = unsafe { GetForegroundWindow() }.0 as isize;
    report.check(
        "G8",
        "it did not take the focus",
        front != v.mouse && front != v.vetro,
    );
    let mut glass = RECT::default();
    let vetro = HWND(v.vetro as *mut c_void);
    let _ = unsafe { GetWindowRect(vetro, &mut glass) };
    let scale = unsafe { GetDpiForWindow(vetro) } as f32 / 96.0;
    let (w, h) = (glass.right - glass.left, glass.bottom - glass.top);
    report.check(
        "G3",
        &format!("the canvas is 688x300 at the screen's scale ({w}x{h} at {scale})"),
        w == (688.0 * scale).ceil() as i32 && h == (300.0 * scale).ceil() as i32,
    );

    // Another window that wants to stay on top does not cover it
    let (x, y) = pill();
    match plain_window(0x0080_8080, WS_POPUP | WS_VISIBLE, x - 200, 0, 400, 60) {
        Some(over) => {
            raise(over);
            let ours = until(
                2,
                || unsafe { WindowFromPoint(POINT { x, y }) }.0 as isize == v.mouse,
            );
            report.check(
                "G7",
                "a window put on top of it soon finds it above again",
                ours,
            );
            destroy(over);
        }
        None => report.unseen("G7", "no window could be made here"),
    }
    let mouse = HWND(v.mouse as *mut c_void);
    unsafe { SendMessageW(mouse, WM_CLOSE, Some(WPARAM(0)), None) };
    pause(200);
    let there = unsafe { IsWindow(Some(mouse)) }.as_bool();
    report.check("G8", "Alt+F4 (WM_CLOSE) does not close it", there);
    report.check(
        "G58",
        "the glass is left out of screen captures",
        excluded(v.vetro),
    );
}

/// Hover, from the pointer's arrival: when it was seen, when the panel was told to open, when a frame of it was on
/// screen.
fn timing(report: &mut Report, when: &str, from: Instant, speed: super::Speed) {
    let after = |at: Option<Instant>| at.map(|at| at.saturating_duration_since(from).as_millis());
    let text = |at| after(at).map_or_else(|| "-".to_string(), |ms| ms.to_string());
    let (build, limit) = if cfg!(debug_assertions) {
        ("debug", 900)
    } else {
        ("release", 450)
    };
    let ok = after(speed.opened).is_some_and(|ms| ms >= 170)
        && after(speed.shown).is_some_and(|ms| ms <= limit);
    let mean = speed.drawing.as_secs_f64() * 1000.0 / f64::from(speed.frames.max(1));
    report.check(
        "G160",
        &format!(
            "{when}, the pointer on the pill is seen after {} ms, the panel is told to open after {} ms, its first frame \
             is on screen after {} ms (at most {limit}) and it has grown after {} ms; {} frames of {mean:.1} ms, \
             {} ms at most ({build})",
            text(speed.seen),
            text(speed.opened),
            text(speed.shown),
            text(speed.grown),
            speed.frames,
            speed.longest.as_millis(),
        ),
        ok,
    );
}

/// The input window of the open panel: the shape it is going to, square on top and rounded below.
fn input_shape(report: &mut Report) {
    let v = look();
    let (l, t, r, b) = v.area;
    let scale = unsafe { GetDpiForWindow(HWND(v.vetro as *mut c_void)) } as f32 / 96.0;
    let wide = (552.0 + 20.0) * scale;
    let near = |w: i32| (w as f32 - wide).abs() <= 2.0;
    let at_once = v
        .speed
        .first
        .is_some_and(|(w, grown)| grown < 0.5 && near(w) && near(r - l));
    report.check(
        "G6",
        &format!(
            "it takes the open shape at once ({:?}, then {} wide of {wide:.0})",
            v.speed.first,
            r - l
        ),
        at_once,
    );
    let ours = |x, y| unsafe { WindowFromPoint(POINT { x, y }) }.0 as isize == v.mouse;
    report.check(
        "G6",
        "its shape is square on top and rounded below",
        ours(l + 2, t + 2) && !ours(l + 2, b - 2) && ours((l + r) / 2, b - 2),
    );
}

fn hover(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    // The first opening also makes what it draws
    for when in ["the first time", "again"] {
        leave();
        pause(600);
        let from = Instant::now();
        point(pill());
        // Not the look from before this time, which has the last speed still
        wait(6, |v| {
            v.speed.seen.is_some_and(|at| at >= from) && v.speed.grown.is_some()
        });
        timing(report, when, from, look().speed);
        if when == "again" {
            input_shape(report);
        }
        report.check("G165", "leaving closes it", leave());
    }

    // Moving on by more than 7 DIP starts the count again
    pause(600);
    let (x, y) = pill();
    let mut closed = true;
    for i in 0..12 {
        point((x + if i % 2 == 0 { -12 } else { 12 }, y));
        pause(60);
        closed &= !look().aperto;
    }
    report.check(
        "G160",
        "it stays closed while the pointer moves on, and opens once it rests",
        closed && wait(3, |v| v.aperto),
    );
    leave();

    // Before the pointer has rested, a click opens it at once
    pause(600);
    super::blocca(&registro.actions).clear();
    point(pill());
    press();
    let ripple = wait(1, |v| v.ripple);
    release();
    let opened = wait(2, |v| v.aperto);
    let quiet = super::blocca(&registro.actions).is_empty();
    report.check(
        "G164 G47",
        "a click on the closed pill opens it at once, with a ripple, and does nothing else",
        opened && ripple && quiet,
    );
    leave();

    settings(notch, |c| c.open_on_click = true);
    leave();
    point(pill());
    pause(1200);
    let held = !look().aperto;
    report.check(
        "G162",
        "in open-by-click mode hovering does not open it",
        held,
    );
    click();
    report.check(
        "G162",
        "in open-by-click mode a click opens it",
        wait(3, |v| v.aperto),
    );
    leave();
    settings(notch, |_| {});
}

fn keep_open(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    settings(notch, |c| c.pinned = true);
    let stays = wait(3, |v| v.aperto) && {
        point(away());
        pause(1000);
        look().aperto
    };
    report.check(
        "G166",
        "kept open, it stays open with the pointer away",
        stays,
    );
    let pin = wait(2, |v| v.has(HitId::PinToggle));
    match zone(HitId::PinToggle).filter(|_| pin) {
        Some(at) => {
            point(at);
            super::blocca(&registro.events).clear();
            press();
            let unpinned = told(registro, |e| *e == Event::Pinned(false));
            release();
            report.check("G166", "its pin button unpins and tells the app", unpinned);
            report.check("G170", "a button acts as the mouse goes down", unpinned);
        }
        None => report.check("G166", "the open panel has its pin button", false),
    }
    settings(notch, |_| {});
    report.check("G165", "unpinned, it closes", leave());
}

/// The panel's shortcut is the app's, which calls `toggle`.
fn shortcut(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    notch.toggle(None);
    let opened = wait(3, |v| v.aperto);
    notch.toggle(None);
    let closed = wait(3, |v| !v.aperto);
    report.check(
        "G166",
        "the panel's shortcut opens it, and closes it",
        opened && closed,
    );
    settings(notch, |c| c.pinned = true);
    wait(3, |v| v.aperto);
    super::blocca(&registro.events).clear();
    notch.toggle(None);
    let unpinned = told(registro, |e| *e == Event::Pinned(false));
    report.check(
        "G166",
        "closing it by the shortcut also unpins it",
        unpinned && wait(3, |v| !v.aperto),
    );
    settings(notch, |_| {});
}

fn sliders(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    leave();
    pause(600);
    point(pill());
    wheel(true);
    if acted(registro, |a| matches!(a, Action::VolumeStep(s) if *s > 0.0)) {
        report.check("G171", "the wheel over the pill turns the volume up", true);
    } else {
        report.unseen(
            "G171",
            "the wheel did not reach a window without focus here",
        );
    }
    leave();
    // Once the volume bar has gone
    pause(2500);
    // The brightness slider shows only where it is switched on
    settings(notch, |c| c.brightness_slider = true);

    notch.panel(panel::Snapshot {
        controls: Some(panel::Controls {
            volume: panel::Level {
                level: 0.5,
                muted: false,
            },
            brightness: Some(0.5),
            ..Default::default()
        }),
        ..Default::default()
    });
    open(notch, panel::Page::Controls);
    let ready = wait(5, |v| {
        v.aperto && v.grown > 0.999 && v.has(HitId::CcVolSlider)
    });
    match zone(HitId::CcBrightSlider).filter(|_| ready) {
        Some(bright) => {
            point(bright);
            wheel(true);
            let stepped = acted(
                registro,
                |a| matches!(a, Action::Brightness(v) if (v - 0.54).abs() < 0.005),
            );
            report.check(
                "G171",
                "the wheel over the brightness slider turns it up by 4%",
                stepped,
            );
        }
        None => report.check(
            "G171",
            "the brightness slider shows where switched on",
            false,
        ),
    }
    match zone(HitId::CcVolSlider).filter(|_| ready) {
        Some(volume) => {
            super::blocca(&registro.actions).clear();
            point(volume);
            press();
            point((screen().0 - 40, volume.1));
            let full = acted(registro, |a| matches!(a, Action::Volume(v) if *v >= 0.999));
            let stretched = wait(2, |v| v.stretch > 3.0);
            pause(600);
            let held = look().aperto;
            release();
            let back = wait(3, |v| v.stretch.abs() < 0.5);
            report.check("G123", "the volume slider follows a drag to its end", full);
            report.check(
                "G124",
                "pulled past its end it stretches, and springs back",
                stretched && back,
            );
            report.check(
                "G165",
                "dragged it does not close, but let go outside it does",
                held && wait(4, |v| !v.aperto),
            );
        }
        None => report.check("G123", "the Controls page has its slider", false),
    }
    leave();

    // The mixer stays as it was after closing
    open(notch, panel::Page::Controls);
    let ready = wait(5, |v| {
        v.aperto && v.grown > 0.999 && v.has(HitId::CcMixerToggle)
    });
    if let Some(at) = zone(HitId::CcMixerToggle).filter(|_| ready) {
        point(at);
        click();
        let opened = wait(2, |v| v.mixer);
        leave();
        open(notch, panel::Page::Controls);
        let kept = wait(4, |v| v.aperto && v.mixer && v.grown > 0.999);
        report.check(
            "G167",
            "closed and reopened, the mixer is as it was",
            opened && kept,
        );
        if let Some(at) = zone(HitId::CcMixerToggle).filter(|_| kept) {
            point(at);
            click();
        }
        leave();
    }
    settings(notch, |_| {});
}

fn animations_off(notch: &super::Notch, report: &mut Report) {
    settings(notch, |c| c.animations = false);
    leave();
    open(notch, panel::Page::Controls);
    let at_once = wait(3, |v| v.aperto) && look().grown > 0.999;
    // On the tab that is already open, which changes nothing
    wait(3, |v| v.has(HitId::TabControl));
    point(zone(HitId::TabControl).unwrap_or_else(pill));
    press();
    pause(250);
    let calm = !look().ripple;
    release();
    report.check(
        "G155",
        "with animations off the panel is at its full size at once, and a press makes no ripple",
        at_once && calm,
    );
    leave();
    settings(notch, |_| {});
}

fn timer(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    open(notch, panel::Page::Timer);
    let on_timer = wait(4, |v| v.aperto && v.tab == ActiveTab::Timer);
    let field = wait(3, |v| v.has(HitId::TimerScrivi));
    match zone(HitId::TimerScrivi).filter(|_| on_timer && field) {
        Some(at) => {
            point(at);
            click();
            if wait(2, |v| v.scrive.is_some()) {
                let mouse_window = look().mouse;
                // The pointer away while typing: it stays for the typing, and a moment after
                point(away());
                type_and_enter("20");
                pause(500);
                report.check(
                    "G165",
                    "finished typing with the pointer away, it stays a moment more",
                    look().aperto,
                );
                report.check("G165", "then it closes", wait(3, |v| !v.aperto));
                let typed = acted(
                    registro,
                    |a| matches!(a, Action::TimerTyped(t) if t == "20"),
                );
                report.check("G8", "typing a time starts that timer", typed);
                let front = unsafe { GetForegroundWindow() }.0 as isize;
                report.check(
                    "G8",
                    "after typing the keyboard goes back",
                    front != mouse_window,
                );
            } else {
                report.unseen("G8", "the time field did not take the keyboard here");
            }
        }
        None => report.check("G9", "a page opens with its click targets", false),
    }
    leave();

    // The minute picker
    notch.panel(panel::Snapshot::default());
    pause(300);
    open(notch, panel::Page::Timer);
    let picker = wait(4, |v| {
        v.aperto && v.tab == ActiveTab::Timer && v.has(HitId::TimerStartPause)
    });
    match zone(HitId::TimerStartPause).filter(|_| picker) {
        Some(at) => {
            super::blocca(&registro.actions).clear();
            point(at);
            wheel(true);
            pause(300);
            click();
            let stepped = acted(
                registro,
                |a| matches!(a, Action::TimerStart { secs, .. } if *secs == 26 * 60),
            );
            report.check(
                "G171",
                "the wheel on the Timer page steps the minutes by one",
                stepped,
            );
        }
        None => report.check("G171", "the Timer page has its start button", false),
    }
    // Stops the timer that the button started on the glass
    notch.panel(panel::Snapshot::default());
    leave();

    // Paused, it keeps its time when the wheel turns over it (a bug of the original)
    notch.panel(panel::Snapshot {
        timer: panel::Timer {
            total_secs: 600,
            remaining_secs: 300,
            ..Default::default()
        },
        ..Default::default()
    });
    pause(300);
    open(notch, panel::Page::Timer);
    let paused = wait(4, |v| {
        v.aperto && v.tab == ActiveTab::Timer && v.has(HitId::TimerStartPause)
    });
    if let Some(at) = zone(HitId::TimerStartPause).filter(|_| paused) {
        point(at);
        wheel(true);
        pause(400);
        report.check(
            "G171",
            "a paused timer keeps its time when the wheel turns over it",
            look().timer == (600, 300),
        );
    }
    notch.panel(panel::Snapshot::default());
    leave();

    // Home again after closing from another page
    open(notch, panel::Page::Timer);
    wait(4, |v| v.aperto && v.tab == ActiveTab::Timer);
    // Opened by a request, it closes once the pointer has been on it and left
    point(pill());
    pause(400);
    leave();
    pause(800);
    point(pill());
    report.check(
        "G167",
        "reopened, it is back on Home",
        wait(4, |v| v.aperto && v.tab == ActiveTab::Casa),
    );
    leave();
}

fn drop_downs(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    pause(600);
    notch.alert(drop_down(7, "Screenshot taken", 2.0));
    let dropped = wait(3, |v| v.has(HitId::Avviso));
    match zone(HitId::Avviso).filter(|_| dropped) {
        Some(at) => {
            point(at);
            pause(3500);
            let kept = look();
            report.check(
                "G169",
                "a drop-down under the pointer stays past its time",
                kept.has(HitId::Avviso),
            );
            report.check(
                "G162",
                "resting on it does not open the panel",
                !kept.aperto,
            );
            click();
            let heard = told(registro, |e| *e == Event::Alert(7));
            report.check("G97", "a click on it tells the app", heard);
            pause(1600);
            report.check(
                "G163",
                "after that click, resting there does not open the panel",
                !look().aperto,
            );
            point((at.0 + 16, at.1));
            report.check(
                "G163",
                "moved from there, it opens as usual",
                wait(3, |v| v.aperto),
            );
        }
        None => report.check("G96", "an alert drops down", false),
    }
    leave();
    pause(600);

    notch.alert(drop_down(8, "USB drive", 2.0));
    let came = wait(3, |v| v.has(HitId::Avviso));
    let before = look().looks;
    let from = Instant::now();
    let went = wait(8, |v| !v.has(HitId::Avviso));
    let took = from.elapsed().as_millis();
    let v = look();
    report.check(
        "G156",
        &format!(
            "a drop-down leaves after its time (2 s, gone after {took} ms; {} looks, {:.1} s left, inside {})",
            v.looks - before,
            v.left,
            v.inside
        ),
        came && went && took >= 1200,
    );
    pause(600);

    notch.alert(drop_down(9, "Headphones", 6.0));
    let came = wait(3, |v| v.has(HitId::Avviso));
    match zone(HitId::Avviso).filter(|_| came) {
        Some(at) => {
            point(at);
            wheel(true);
            let passed = wait(2, |v| !v.has(HitId::Avviso));
            let back = wait(6, |v| v.has(HitId::Avviso));
            report.check(
                "G157",
                &format!(
                    "a volume bar passes in front of a drop-down, which then comes back (passed {passed}, back {back})"
                ),
                passed && back,
            );
        }
        None => report.check("G157", "an alert drops down", false),
    }
    leave();
    wait(12, |v| !v.has(HitId::Avviso));
    pause(600);

    // The whole drop-down up to the screen's top edge takes a click
    super::blocca(&registro.events).clear();
    notch.alert(drop_down(11, "Screenshot taken", 6.0));
    let came = wait(3, |v| v.has(HitId::Avviso));
    if let Some(at) = zone(HitId::Avviso).filter(|_| came) {
        pause(600);
        point((at.0, 1));
        click();
        report.check(
            "G97",
            "a click on it at the screen's top edge is its own",
            told(registro, |e| *e == Event::Alert(11)),
        );
    }
    leave();
    wait(8, |v| !v.has(HitId::Avviso));
    pause(900);

    // A click just after it went still counts
    super::blocca(&registro.events).clear();
    notch.alert(drop_down(12, "Screenshot taken", 1.5));
    let came = wait(3, |v| v.has(HitId::Avviso));
    if let Some(at) = zone(HitId::Avviso).filter(|_| came) {
        wait(8, |v| !v.has(HitId::Avviso));
        point(at);
        click();
        report.check(
            "G169",
            "a click just after it went still counts",
            told(registro, |e| *e == Event::Alert(12)),
        );
    }
    leave();
    pause(900);

    // Right after one leaves by itself, resting there does not open the panel
    let from = Instant::now();
    notch.alert(drop_down(13, "USB drive", 1.5));
    // From the moment its time runs out, as it may still be fading
    if wait(8, |v| v.finito.is_some_and(|at| at > from)) {
        point(pill());
        pause(500);
        report.check(
            "G162",
            "right after a drop-down goes, resting there does not open the panel",
            !look().aperto,
        );
    }
    leave();
}

fn bubbles(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    // Agents are off until he switches them on
    settings(notch, |c| {
        (c.pages.agents, c.bubbles.agents) = (true, true);
    });
    pause(600);
    notch.agents(vec![agent("w", view::AgentState::Working, None)]);
    let bubble = wait(6, |v| v.has(HitId::Bolla));
    report.check("G100", "a working agent has its bubble", bubble);

    // By a bubble the pointer rests longer before the panel opens
    pause(800);
    let from = Instant::now();
    point(look().side);
    wait(4, |v| {
        v.speed.seen.is_some_and(|at| at >= from) && v.speed.opened.is_some()
    });
    let took = look()
        .speed
        .opened
        .map(|at| at.saturating_duration_since(from).as_millis());
    report.check(
        "G161",
        &format!("on the side of the pill by a bubble it opens after {took:?} ms"),
        took.is_some_and(|ms| ms >= 600),
    );
    leave();
    pause(800);

    let bubble = wait(6, |v| v.has(HitId::Bolla));
    if let Some(at) = zone(HitId::Bolla).filter(|_| bubble) {
        super::blocca(&registro.events).clear();
        point(at);
        pause(700);
        report.check(
            "G162",
            "resting on a bubble does not open the panel",
            !look().aperto,
        );
        click();
        let opened = told(registro, |e| *e == Event::Agent("w".into()));
        report.check(
            "G113",
            "a click on a working agent's bubble opens it",
            opened,
        );
    }
    leave();
    pause(900);
    if let Some(at) = zone(HitId::Bolla) {
        super::blocca(&registro.events).clear();
        point((at.0, 1));
        pause(100);
        click();
        report.check(
            "G112",
            "a click at the screen's top edge above a bubble opens it",
            told(registro, |e| *e == Event::Agent("w".into())),
        );
    }
    notch.agents(Vec::new());
    settings(notch, |_| {});
    leave();
}

/// The bubble that shows now, clicked once it has settled.
fn click_bubble() -> bool {
    let there = wait(8, |v| !v.aperto && v.has(HitId::Bolla));
    pause(500);
    let Some(at) = zone(HitId::Bolla).filter(|_| there) else {
        return false;
    };
    point(at);
    pause(100);
    click();
    true
}

/// The other bubbles go to their things too: the timer's and the shelf's tab, the one notification, the list.
fn bubble_clicks(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    leave();
    pause(900);
    let closed = || {
        leave();
        wait(5, |v| !v.aperto);
        pause(600);
    };
    let note = |id: u64| view::Notification {
        id,
        app_id: format!("app{id}"),
        app: format!("App {id}"),
        title: "Message".into(),
        body: "Hello".into(),
        time: "14:05".into(),
        ..Default::default()
    };
    let mut wrong = Vec::new();

    notch.panel(panel::Snapshot {
        timer: panel::Timer {
            running: true,
            total_secs: 600,
            remaining_secs: 540,
            ..Default::default()
        },
        ..Default::default()
    });
    if !(click_bubble() && wait(4, |v| v.aperto && v.tab == ActiveTab::Timer)) {
        wrong.push("the timer's");
    }
    notch.panel(Default::default());
    closed();

    notch.shelf(vec![view::ShelfItem {
        id: 41,
        name: "file.txt".into(),
        path: PathBuf::from("C:\\beekeeper-test\\file.txt"),
        folder: false,
    }]);
    if !(click_bubble() && wait(4, |v| v.aperto && v.tab == ActiveTab::File)) {
        wrong.push("the shelf's");
    }
    notch.shelf(Vec::new());
    closed();

    super::blocca(&registro.events).clear();
    notch.notifications(vec![note(50)]);
    // Its banner first, then its bubble
    wait(4, |v| v.has(HitId::NotifPopupOpen));
    wait(12, |v| !v.has(HitId::NotifPopupOpen));
    if !(click_bubble()
        && told(registro, |e| {
            matches!(e, Event::Notification(50, view::ItemAction::Open))
        }))
    {
        wrong.push("one notification's");
    }
    notch.notifications(Vec::new());
    closed();

    notch.notifications(vec![note(52), note(51)]);
    wait(4, |v| v.has(HitId::NotifPopupOpen));
    wait(12, |v| !v.has(HitId::NotifPopupOpen));
    let mut then = String::new();
    if !(click_bubble() && wait(4, |v| v.aperto && v.notices)) {
        wrong.push("several notifications'");
        let v = look();
        then = format!(
            ", then open {}, list {}, bubble {}",
            v.aperto,
            v.notices,
            v.has(HitId::Bolla)
        );
    }
    notch.notifications(Vec::new());
    closed();

    // More than fit beside the pill: the last bubble says how many more, and opens the list
    settings(notch, |c| {
        (c.pages.agents, c.bubbles.agents) = (true, true);
    });
    notch.agents(
        ["a", "b", "c", "d", "e", "f"]
            .map(|id| agent(id, view::AgentState::Working, None))
            .into(),
    );
    let more = wait(8, |v| !v.aperto && v.has(HitId::BOLLE[1]));
    pause(900);
    let last = HitId::BOLLE.into_iter().rev().find_map(zone);
    if let Some(at) = last.filter(|_| more) {
        point(at);
        pause(100);
        click();
    }
    if !wait(4, |v| v.aperto && v.notices) {
        wrong.push("the +N one");
    }
    notch.agents(Vec::new());
    settings(notch, |_| {});
    closed();

    report.check(
        "G113",
        &format!(
            "the timer's, the shelf's, the notifications' and the +N bubbles go to them (wrong: {wrong:?}{then})"
        ),
        wrong.is_empty(),
    );
}

/// A window of another program for `step_aside`, which runs this test alone in a process of its own: ours don't count.
#[test]
fn a_window_to_step_aside_for() {
    let Ok(kind) = std::env::var("BEEKEEPER_NOTCH_WINDOW") else {
        return;
    };
    let maximized = if kind == "maximized" {
        WS_MAXIMIZE
    } else {
        WINDOW_STYLE(0)
    };
    let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE | maximized;
    if let Some(window) = plain_window(0x0060_4020, style, 200, 300, 600, 400) {
        // The one who asked for it ends this process
        pause(30_000);
        destroy(window);
    }
}

/// Other windows: stepping aside for a maximized one, or showing only on the desktop (LiquidNotch 1.7.0).
fn step_aside(notch: &super::Notch, report: &mut Report) {
    leave();
    // The CI's own windows (its console, a browser's welcome page) would make it step aside already
    let mut moved = Vec::new();
    if std::env::var_os("GITHUB_WORKSPACE").is_some() {
        for _ in 0..8 {
            let Some(other) = crate::schermi::ingombro(view::OtherWindows::StepAside) else {
                break;
            };
            let _ = unsafe { ShowWindow(other, SW_MINIMIZE) };
            moved.push(other);
            pause(400);
        }
    }
    let restore = || {
        for &h in &moved {
            let _ = unsafe { ShowWindow(h, SW_RESTORE) };
        }
    };
    let exe = std::env::current_exe().expect("this test's program");
    let other = |kind: &str| {
        Command::new(&exe)
            .args(["window::scrivania::a_window_to_step_aside_for", "--exact"])
            .env("BEEKEEPER_NOTCH_WINDOW", kind)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    };
    settings(notch, |c| c.other_windows = view::OtherWindows::StepAside);
    pause(800);
    if look().nascosto {
        report.unseen(
            "G205",
            "a window here is maximized or under the notch already",
        );
        settings(notch, |_| {});
        restore();
        return;
    }
    let Ok(mut window) = other("maximized") else {
        report.unseen("G205", "no other window could be started here");
        settings(notch, |_| {});
        restore();
        return;
    };
    report.check(
        "G205",
        "a maximized window makes it step aside",
        wait(10, |v| v.nascosto),
    );
    notch.alert(drop_down(20, "Headphones", 3.0));
    report.check(
        "G205",
        "an alert still drops down over the window",
        wait(4, |v| !v.nascosto && v.has(HitId::Avviso)),
    );
    wait(10, |v| v.nascosto);
    point((screen().0 / 2, 0));
    pause(300);
    click();
    pause(1200);
    report.check("G205", "a click there does not call it", look().nascosto);
    leave();
    pause(400);
    point((screen().0 / 2, 0));
    report.check(
        "G205",
        "the pointer held at the top centre calls it",
        wait(4, |v| !v.nascosto),
    );
    leave();
    let _ = window.kill();
    let _ = window.wait();
    report.check(
        "G205",
        "the window gone, it comes back",
        wait(8, |v| !v.nascosto),
    );

    settings(notch, |c| c.other_windows = view::OtherWindows::DesktopOnly);
    if let Ok(mut plain) = other("plain") {
        report.check(
            "G205",
            "with 'desktop only', any window makes it step aside",
            wait(10, |v| v.nascosto),
        );
        let _ = plain.kill();
        let _ = plain.wait();
    }
    settings(notch, |_| {});
    report.check(
        "G205",
        "always visible again, it shows",
        wait(8, |v| !v.nascosto),
    );
    restore();
}

/// The wheel in the lists, and a notification card that acts when let go.
fn lists(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    pause(600);
    notch.clipboard(
        (1..=8)
            .map(|id| view::Clip {
                id,
                text: format!("copied {id}"),
                ..Default::default()
            })
            .collect(),
    );
    notch.shelf(
        (1..=8)
            .map(|id| view::ShelfItem {
                id,
                name: format!("file {id}.txt"),
                path: PathBuf::from(format!("C:\\beekeeper-test\\file {id}.txt")),
                folder: false,
            })
            .collect(),
    );
    notch.notifications(
        (1..=8)
            .map(|id| view::Notification {
                id,
                app_id: format!("app{id}"),
                app: format!("App {id}"),
                title: "Message".into(),
                body: "Hello".into(),
                time: "14:05".into(),
                ..Default::default()
            })
            .collect(),
    );
    let mut tiles = true;
    for (page, tab, list) in [
        (view::Page::Clipboard, ActiveTab::Appunti, 2),
        (view::Page::Shelf, ActiveTab::File, 1),
    ] {
        notch.open(Some(page));
        tiles &= wait(4, |v| v.aperto && v.tab == tab);
        point(pill());
        wheel(false);
        tiles &= wait(2, |v| v.scroll[list] == 1.0);
        leave();
        pause(300);
    }
    notch.open(Some(view::Page::Notifications));
    let listed = wait(4, |v| v.aperto && v.has(HitId::NotifCard0));
    point(pill());
    wheel(false);
    let scrolled = wait(2, |v| v.scroll[0] == 48.0);
    report.check(
        "G171",
        "the wheel scrolls notifications by 48 DIP, the shelf and the clipboard by one tile",
        scrolled && tiles,
    );
    super::blocca(&registro.events).clear();
    notch.notifications(vec![view::Notification {
        id: 9,
        app_id: "app9".into(),
        app: "App 9".into(),
        title: "Message".into(),
        body: "Hello".into(),
        time: "14:06".into(),
        ..Default::default()
    }]);
    report.check(
        "A24",
        "one that arrives while the list shows is read at once, and the app hears of it",
        told(registro, |e| *e == Event::Opened(view::Page::Notifications)),
    );
    pause(900);
    if let Some(at) = zone(HitId::NotifCard0).filter(|_| listed) {
        point(at);
        pause(300);
        super::blocca(&registro.events).clear();
        press();
        pause(200);
        let held = !super::blocca(&registro.events)
            .iter()
            .any(|e| matches!(e, Event::Notification(..)));
        release();
        let acted = told(registro, |e| {
            matches!(e, Event::Notification(_, view::ItemAction::Open))
        });
        report.check(
            "G170",
            "a notification card acts when let go",
            held && acted,
        );
    } else {
        report.check("G170", "the notification list has its cards", false);
    }
    notch.notifications(Vec::new());
    notch.shelf(Vec::new());
    notch.clipboard(Vec::new());
    leave();
    // The list is put away once the panel has folded, a moment after it counts as closed.
    wait(4, |v| v.grown < 0.02);
    point(pill());
    let again = wait(4, |v| v.aperto);
    let list = look().notices;
    report.check(
        "A24",
        &format!(
            "collapsing closes the list: opened again, the panel shows its tabs (opened {again}, list {list})"
        ),
        again && !list,
    );
    leave();
}

fn sizes(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    settings(notch, |c| c.panel_size = 150);
    open(notch, panel::Page::Home);
    let shown = wait(4, |v| {
        v.aperto && v.grown > 0.999 && v.has(HitId::PinToggle)
    });
    match zone(HitId::PinToggle).filter(|_| shown) {
        Some(at) => {
            super::blocca(&registro.events).clear();
            point(at);
            click();
            let pinned = told(registro, |e| *e == Event::Pinned(true));
            report.check(
                "G10 G11 G16",
                "at 150% panel size, drawn anew, a click lands on its button",
                pinned,
            );
        }
        None => report.check("G10 G11", "the panel opens at 150% size", false),
    }
    settings(notch, |_| {});
    leave();
}

fn agent_card(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    let ask = view::Ask {
        kind: view::AskKind::Command,
        body: "npm test".into(),
        choices: vec![
            view::Choice {
                id: "1#allow".into(),
                label: "Allow".into(),
                reply: view::Reply::Allow,
            },
            view::Choice {
                id: "1#deny".into(),
                label: "Deny".into(),
                reply: view::Reply::Deny,
            },
        ],
    };
    notch.agents(vec![agent("a", view::AgentState::Working, None)]);
    pause(300);
    notch.agents(vec![agent(
        "a",
        view::AgentState::Waiting,
        Some(ask.clone()),
    )]);
    let card = wait(5, |v| v.has(HitId::RispSi));
    report.check(
        "G98 G99",
        "a waiting agent's card drops down with its buttons",
        card,
    );
    if let Some(at) = zone(HitId::RispSi) {
        // The buttons take a moment, so that a card that just came is not answered by accident
        pause(700);
        point(at);
        click();
        let answered = told(registro, |e| {
            *e == Event::AgentAnswer("a".into(), "1#allow".into())
        });
        report.check(
            "G98",
            "Allow on the card answers that agent's question",
            answered,
        );
    }
    notch.agents(Vec::new());
    leave();
    pause(600);

    // Once its card has gone by itself, an answerable agent's bubble brings it back
    settings(notch, |c| {
        (c.pages.agents, c.bubbles.agents) = (true, true);
    });
    notch.agents(vec![agent("q", view::AgentState::Working, None)]);
    pause(300);
    notch.agents(vec![agent("q", view::AgentState::Waiting, Some(ask))]);
    let came = wait(5, |v| v.has(HitId::RispSi));
    let went = came && wait(20, |v| !v.has(HitId::RispSi));
    let back = went && click_bubble() && wait(4, |v| v.has(HitId::RispSi));
    report.check(
        "G113",
        &format!("a waiting agent's bubble brings its card back (came {came}, left {went})"),
        back,
    );
    notch.agents(Vec::new());
    settings(notch, |_| {});
    leave();
    pause(600);

    // With a row waiting under the pill, resting on the pill takes the longer rest to open
    notch.agents(vec![agent("b", view::AgentState::Waiting, None)]);
    let scale = unsafe { GetDpiForWindow(HWND(look().vetro as *mut c_void)) } as f32 / 96.0;
    let out = wait(5, |v| (v.area.3 - v.area.1) as f32 > 70.0 * scale);
    let (l, t, r, _) = look().area;
    let from = Instant::now();
    point(((l + r) / 2, t + (25.0 * scale) as i32));
    wait(4, |v| {
        v.speed.seen.is_some_and(|at| at >= from) && v.speed.opened.is_some()
    });
    let took = look()
        .speed
        .opened
        .map(|at| at.saturating_duration_since(from).as_millis());
    report.check(
        "G161",
        &format!("with a row waiting under it, resting on the pill opens it after {took:?} ms"),
        out && took.is_some_and(|ms| ms >= 600),
    );
    notch.agents(Vec::new());
    leave();
    pause(600);
}

/// The clock and date open the notifications, as Windows does.
fn header(notch: &super::Notch, report: &mut Report) {
    open(notch, panel::Page::Home);
    let shown = wait(4, |v| {
        v.aperto && v.grown > 0.999 && v.has(HitId::NotifBellToggle)
    });
    // The date's zone comes before the bell's
    if let Some(at) = zone(HitId::NotifBellToggle).filter(|_| shown) {
        point(at);
        click();
        report.check(
            "G115",
            "a click on the clock and date opens the notifications",
            wait(3, |v| v.notices),
        );
    }
    leave();
}

fn size_preview(notch: &super::Notch, report: &mut Report) {
    pause(600);
    settings(notch, |c| c.panel_size = 120);
    let shown = wait(1, |v| v.aperto);
    let gone = wait(4, |v| !v.aperto);
    report.check(
        "G78",
        "a new panel size shows the panel for a moment",
        shown && gone,
    );
    settings(notch, |_| {});
    wait(4, |v| !v.aperto);
}

/// Frames counted over two seconds.
fn drawn_in_two_seconds() -> u32 {
    let before = look().speed.frames;
    pause(2000);
    look().speed.frames.saturating_sub(before)
}

fn frame_rates(notch: &super::Notch, report: &mut Report) {
    // Agents are off until he switches them on
    settings(notch, |c| {
        (c.live_glass, c.pages.agents, c.bubbles.agents) = (false, true, true);
    });
    leave();
    notch.agents(vec![agent("w", view::AgentState::Working, None)]);
    pause(3000);
    // Nothing left over from before: no drop-down or toast, and the panel folded away
    wait(20, |v| v.left <= 0.0 && !v.aperto && v.grown < 0.02);
    pause(500);
    let at = look();
    let bubble = drawn_in_two_seconds();
    notch.panel(panel::Snapshot {
        media: Some(panel::Media {
            title: "Midnight Harbour".into(),
            playing: true,
            ..Default::default()
        }),
        ..Default::default()
    });
    pause(1500);
    let moves = look().speed.moves;
    let music = drawn_in_two_seconds();
    report.check(
        "G187",
        &format!(
            "a working bubble alone is drawn {bubble} times in 2 s, music {music} times (skipping {}, drop-down {:.1} s)",
            at.skipping, at.left
        ),
        bubble > 0 && bubble <= 40 && music > bubble,
    );
    let moved = look().speed.moves.saturating_sub(moves);
    report.check(
        "G7",
        &format!("while it draws, its input window is moved only for a new shape ({moved} times)"),
        moved == 0,
    );
    notch.agents(Vec::new());

    // The same numbers again draw nothing
    let numbers = panel::Snapshot {
        controls: Some(panel::Controls::default()),
        ..Default::default()
    };
    notch.panel(numbers.clone());
    let still = wait(8, |v| !v.frames);
    let before = look().speed.frames;
    for _ in 0..3 {
        notch.panel(numbers.clone());
        pause(300);
    }
    let after = look().speed.frames;
    report.check(
        "G189",
        &format!("the same data again draws nothing ({before} frames before, {after} after)"),
        still && before == after,
    );
    settings(notch, |_| {});
}

/// Drags a file from a window of its own onto the notch.
fn drag_in(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    let file = std::env::temp_dir().join(format!("notch-drag-{}.txt", std::process::id()));
    if std::fs::write(&file, "notch").is_err() {
        return;
    }
    let path = file.to_string_lossy().into_owned();

    // Over it and away again: the tab from before comes back
    settings(notch, |c| c.pinned = true);
    open(notch, panel::Page::Media);
    let media = wait(4, |v| v.aperto && v.tab == ActiveTab::Media);
    let source = start_drag(path.clone());
    drag_over(pill());
    let opened = wait(3, |v| v.tab == ActiveTab::File);
    point(away());
    report.check(
        "G168",
        "dragged away again, the tab from before comes back",
        media && opened && wait(3, |v| v.tab == ActiveTab::Media),
    );
    tap(VK_ESCAPE);
    end_drag(source);
    settings(notch, |_| {});

    leave();
    let source = start_drag(path);
    drag_over(pill());
    let opened = wait(3, |v| v.aperto && v.tab == ActiveTab::File);
    report.check("G168", "a file dragged over it opens the Shelf", opened);
    super::blocca(&registro.events).clear();
    release();
    let dropped = told(
        registro,
        |e| matches!(e, Event::Dropped(files) if files.len() == 1),
    );
    let splash = wait(1, |v| v.ripple);
    point(away());
    pause(600);
    let held = look().aperto;
    report.check(
        "G168",
        "let go, the app hears of it, with a ripple, and it stays a while though the pointer leaves",
        dropped && splash && held && wait(4, |v| !v.aperto),
    );
    end_drag(source);

    // With the Shelf page off, a dragged file is not taken (the original took it)
    settings(notch, |c| c.pages.shelf = false);
    leave();
    super::blocca(&registro.events).clear();
    let source = start_drag(file.to_string_lossy().into_owned());
    drag_over(pill());
    pause(600);
    let ignored = look().tab != ActiveTab::File;
    release();
    pause(600);
    let taken = super::blocca(&registro.events)
        .iter()
        .any(|e| matches!(e, Event::Dropped(_)));
    report.check(
        "G168",
        "with the Shelf page off, a dragged file is not taken",
        ignored && !taken,
    );
    end_drag(source);
    settings(notch, |_| {});
    let _ = std::fs::remove_file(&file);
}

/// Presses on a window of its own that drags `path` from there, and keeps holding.
fn start_drag(path: String) -> JoinHandle<()> {
    let (x, y) = away();
    let source = std::thread::spawn(move || drag_from(path, x, y));
    pause(800);
    point((x, y));
    press();
    pause(300);
    source
}

fn drag_over((x, y): (i32, i32)) {
    let (ax, ay) = away();
    for i in 1..=8 {
        point((ax + (x - ax) * i / 8, ay + (y - ay) * i / 8));
    }
}

fn end_drag(source: JoinHandle<()>) {
    release();
    // A drag that did not end would take the mouse from what follows
    if !until(5, || source.is_finished()) {
        tap(VK_ESCAPE);
    }
    if until(5, || source.is_finished()) {
        let _ = source.join();
    }
}

/// A source of a drag: a small window that starts one when the button goes down on it.
fn drag_from(path: String, x: i32, y: i32) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = OleInitialize(None);
        let style = WS_POPUP | WS_VISIBLE;
        if let Some(source) = plain_window(0x00C0_C0C0, style, x - 40, y - 40, 80, 80) {
            raise(source);
            let end = Instant::now() + Duration::from_secs(5);
            let mut down = false;
            let mut msg = MSG::default();
            while !down && Instant::now() < end {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    down |= msg.message == WM_LBUTTONDOWN && msg.hwnd == source;
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            if down && let Some(data) = crate::ripiano::oggetto(&[path]) {
                let _ = SHDoDragDrop(Some(source), &data, None, DROPEFFECT_COPY);
            }
            destroy(source);
        }
        OleUninitialize();
    }
}

fn over_full_screen(notch: &super::Notch, report: &mut Report) {
    let Some(window) = full_screen() else {
        report.unseen("G17 G18", "no window could be brought to the front here");
        return;
    };
    report.check(
        "G17 G18",
        "a full screen window hides it",
        wait(4, |v| v.nascosto),
    );

    // Over a game: a push does not call it, and an alert shows with the clicks going through
    notch.game(true);
    pause(600);
    point((screen().0 / 2, 0));
    report.check(
        "G21",
        "over a game, a push at the top edge does not bring it",
        !wait(2, |v| !v.nascosto),
    );
    point(away());
    notch.alert(drop_down(10, "Headphones", 4.0));
    let slid = wait(4, |v| !v.nascosto && v.up > 0.1);
    let settled = wait(3, |v| !v.nascosto && v.up < 0.02);
    report.check("G18", "an alert slides it down from above", slid && settled);
    let mouse = HWND(look().mouse as *mut c_void);
    let clickable = move || unsafe { IsWindowVisible(mouse) }.as_bool();
    report.check(
        "G21",
        "an alert over a game shows, its clicks go to the game and no live picture is taken",
        !clickable() && !look().capture,
    );
    notch.game(false);
    report.check("G21", "over a video it can be clicked", until(2, clickable));
    report.check(
        "G18",
        "the alert gone, it slides back up and hides",
        wait(10, |v| v.nascosto),
    );

    let mut cursor = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetCursorInfo(&mut cursor) }.is_ok() && cursor.flags.0 & CURSOR_SHOWING.0 != 0 {
        point((screen().0 / 2, 0));
        report.check(
            "G19",
            "the pointer pushed against the top edge brings it over a full screen window",
            wait(4, |v| !v.nascosto),
        );
        point(away());
        report.check("G19", "left unused, it goes back", wait(8, |v| v.nascosto));
    } else {
        report.unseen("G19", "the pointer is not shown here");
    }
    notch.toggle(None);
    report.check(
        "G20",
        "the panel's shortcut opens it over a full screen window",
        wait(4, |v| !v.nascosto && v.aperto),
    );
    notch.toggle(None);
    report.check("G20", "and again sends it back", wait(8, |v| v.nascosto));
    // Called again; Esc, once it has the keys, sends it back at once
    notch.toggle(None);
    let came = wait(4, |v| !v.nascosto && v.aperto);
    let mouse = HWND(look().mouse as *mut c_void);
    let esc = WPARAM(usize::from(VK_ESCAPE.0));
    unsafe { SendMessageW(mouse, WM_KEYDOWN, Some(esc), Some(LPARAM(0))) };
    report.check(
        "G19",
        "Esc sends it back at once",
        came && wait(2, |v| v.nascosto),
    );
    destroy(window);
    report.check(
        "G17",
        "it comes back after the full screen window",
        wait(4, |v| !v.nascosto),
    );
    pause(500);
    report.check(
        "G22",
        "shown again, it is still left out of captures",
        excluded(look().vetro),
    );
}

/// The glass takes on the colour of the window behind it, unless live glass is off.
fn live_glass(notch: &super::Notch, report: &mut Report) {
    // Seen by the screen grab: left out of captures, it would not be
    settings(notch, |c| c.capturable = true);
    leave();
    pause(600);
    let (x, _) = pill();
    let behind = |colour: u32| {
        let window = plain_window(colour, WS_POPUP | WS_VISIBLE, x - 400, 0, 800, 200)?;
        pause(1500);
        let seen = pill_colour();
        destroy(window);
        pause(300);
        seen
    };
    let (red, green) = (behind(0x0000_00FF), behind(0x0000_FF00));
    let through =
        matches!((red, green), (Some(r), Some(g)) if r[0] > r[1] + 30 && g[1] > g[0] + 30);
    report.check(
        "G57 G59",
        &format!("the glass shows what is behind it, live (red behind: {red:?}, green: {green:?})"),
        through,
    );
    // Only a change behind it makes a new picture, and the glass takes it at once
    if let Some(window) = plain_window(0x0000_00FF, WS_POPUP | WS_VISIBLE, x - 400, 0, 800, 200) {
        pause(1500);
        let first = look().frame;
        pause(2000);
        let still = look().frame;
        let other = plain_window(0x00FF_0000, WS_POPUP | WS_VISIBLE, x - 400, 0, 800, 200);
        if let Some(other) = other {
            raise(other);
        }
        let changed = wait(3, |v| v.frame != still);
        report.check(
            "G60 G63",
            &format!("a still screen brings no new picture ({first:?}, {still:?}), a change does ({changed})"),
            first.is_some() && first == still && changed,
        );
        if let Some(other) = other {
            destroy(other);
        }
        destroy(window);
        pause(300);
    }
    settings(notch, |c| {
        c.capturable = true;
        c.live_glass = false;
    });
    let flat = behind(0x0000_00FF);
    report.check(
        "G40 G68",
        &format!("with live glass off it is flat whatever is behind ({flat:?})"),
        flat.is_some_and(|[r, g, b]| r.abs_diff(g) < 20 && b >= r),
    );
    settings(notch, |_| {});
}

fn menu(report: &mut Report) {
    leave();
    point(pill());
    send(&[
        mouse(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0),
        mouse(MOUSEEVENTF_RIGHTUP, 0, 0, 0),
    ]);
    let shown = || {
        unsafe { FindWindowW(w!("#32768"), PCWSTR::null()) }
            .is_ok_and(|menu| unsafe { IsWindowVisible(menu) }.as_bool())
    };
    let came = until(2, shown);
    let entries = menu_entries();
    tap(VK_ESCAPE);
    let gone = until(2, || !shown());
    if !gone {
        let mouse = HWND(look().mouse as *mut c_void);
        unsafe { SendMessageW(mouse, WM_CANCELMODE, None, None) };
    }
    report.check(
        "G24",
        "a right click opens its menu, and Esc closes it",
        came && gone,
    );
    report.check(
        "G23 G24",
        &format!("the menu has Settings, Keep open, Hide and Quit: {entries:?}"),
        ["Settings", "Keep open", "Hide", "Quit"]
            .iter()
            .all(|e| entries.iter().any(|x| x == e)),
    );
    leave();
}

/// The words of the open menu's entries.
fn menu_entries() -> Vec<String> {
    let Ok(window) = (unsafe { FindWindowW(w!("#32768"), PCWSTR::null()) }) else {
        return Vec::new();
    };
    let menu = HMENU(unsafe { SendMessageW(window, MN_GETHMENU, None, None) }.0 as *mut c_void);
    (0..unsafe { GetMenuItemCount(Some(menu)) }.max(0))
        .filter_map(|i| {
            let mut text = [0u16; 64];
            let n = unsafe { GetMenuStringW(menu, i as u32, Some(&mut text), MF_BYPOSITION) };
            (n > 0).then(|| String::from_utf16_lossy(&text[..n as usize]))
        })
        .collect()
}

fn display_change(report: &mut Report) {
    let mouse = HWND(look().mouse as *mut c_void);
    unsafe { SendMessageW(mouse, WM_DISPLAYCHANGE, Some(WPARAM(32)), Some(LPARAM(0))) };
    pause(500);
    leave();
    point(pill());
    let works = wait(3, |v| v.aperto) && excluded(look().vetro);
    report.check(
        "G14",
        "after a display change it still opens, and is still left out of captures",
        works,
    );
    leave();
}
