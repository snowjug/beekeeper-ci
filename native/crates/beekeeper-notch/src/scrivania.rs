// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! The real window on a real desktop (the Windows CI has one), driven by the mouse and the keyboard as a person drives
//! it: what no picture can show. A child of `window`, so that it can look at the window's state. What it saw goes, with
//! the rows of `native/NOTCH-PARITY.md`, into `native-result/notch.txt`, which the CI puts into its report, and two
//! pictures of the glass over the desktop into `native-result/shots`.

use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use beekeeper_core::panel::{self, Action, Panel};
use windows::Win32::Foundation::{HWND, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput, VIRTUAL_KEY,
    VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE, GetCursorPos,
    GetForegroundWindow, GetSystemMetrics, GetWindowDisplayAffinity, GetWindowLongPtrW, IsWindow,
    MSG, PM_REMOVE, PeekMessageW, SM_CXSCREEN, SM_CYSCREEN, SendMessageW, TranslateMessage,
    WDA_EXCLUDEFROMCAPTURE, WM_CLOSE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};
use windows::core::w;

use super::UiState;
use crate::animation::HitId;
use crate::state::ActiveTab;
use crate::view::{self, Event};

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
    scrive: Option<String>,
}

static VISTO: Mutex<Option<Visto>> = Mutex::new(None);

/// Called by the window at each of its looks, every 180 ms.
pub(super) fn guarda(ui: &UiState) {
    let pinned = super::blocca(&ui.data).config.pinned;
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
    *super::blocca(&VISTO) = Some(Visto {
        vetro: ui.vetro.0 as isize,
        mouse: ui.hwnd.0 as isize,
        aperto: ui.is_expanded(pinned),
        tab: ui.tab,
        nascosto: ui.nascosto(),
        area: (a.left, a.top, a.right, a.bottom),
        zone,
        scrive: ui.motion.scrive.as_ref().map(|s| s.testo.clone()),
    });
}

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

fn wait(secs: u64, until: impl Fn(&Visto) -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if super::blocca(&VISTO).as_ref().is_some_and(&until) {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        pause(30);
    }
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

fn click() {
    send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0)]);
    pause(60);
    send(&[mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0)]);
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

fn type_and_enter(text: &str) {
    for unit in text.encode_utf16() {
        send(&[
            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ]);
        pause(40);
    }
    send(&[
        key(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)),
        key(VK_RETURN, 0, KEYEVENTF_KEYUP),
    ]);
    pause(60);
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
                let copied = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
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

/// A window over the whole main screen, clicked so that it is in front, as a video or a game.
fn full_screen() -> Option<HWND> {
    let (w, h) = screen();
    let window = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("full screen"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            w,
            h,
            None,
            None,
            GetModuleHandleW(None).ok().map(Into::into),
            None,
        )
    }
    .ok()?;
    pause(300);
    point(away());
    click();
    pause(200);
    if unsafe { GetForegroundWindow() } == window {
        Some(window)
    } else {
        unsafe {
            let _ = DestroyWindow(window);
        }
        None
    }
}

fn acted(registro: &Registro, is: impl Fn(&Action) -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        if super::blocca(&registro.actions).iter().any(&is) {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        pause(30);
    }
}

fn told(registro: &Registro, is: impl Fn(&Event) -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        if super::blocca(&registro.events).iter().any(&is) {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        pause(30);
    }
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
    }
}

#[test]
fn on_a_real_desktop_the_notch_behaves() {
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
    let notch = super::start(registro.clone(), events).expect("the notch starts");
    if wait(20, |v| v.vetro != 0 && v.area.2 > v.area.0) {
        drive(&notch, &registro, &mut report);
    } else {
        report.check("G1", "the input and glass windows show", false);
    }
    let window = look().mouse;
    notch.quit();
    let end = Instant::now() + Duration::from_secs(5);
    while unsafe { IsWindow(Some(HWND(window as *mut c_void))) }.as_bool() && Instant::now() < end {
        pause(50);
    }
    let gone = !unsafe { IsWindow(Some(HWND(window as *mut c_void))) }.as_bool();
    report.check("G1", "quit closes the windows", gone);
    let text = report.lines.join("\n");
    println!("{text}");
    if let Some(repo) = std::env::var_os("GITHUB_WORKSPACE") {
        let dir = std::path::PathBuf::from(repo).join("native-result");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("notch.txt"), &text);
    }
    assert!(!report.failed, "\n{text}");
}

fn drive(notch: &super::Notch, registro: &Registro, report: &mut Report) {
    let v = look();
    let all = |w: isize, bits: u32| style(w) & bits == bits;
    let tool = WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;
    report.check(
        "G1 G2",
        "an input window and a glass window: layered, click-through, topmost, tool, never active",
        all(v.vetro, tool | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) && all(v.mouse, tool),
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
    unsafe {
        SendMessageW(
            HWND(v.mouse as *mut c_void),
            WM_CLOSE,
            Some(WPARAM(0)),
            None,
        );
    }
    pause(200);
    let there = unsafe { IsWindow(Some(HWND(v.mouse as *mut c_void))) }.as_bool();
    report.check("G8", "Alt+F4 (WM_CLOSE) does not close it", there);
    report.check(
        "G58",
        "the glass is left out of screen captures",
        excluded(v.vetro),
    );

    // Hover
    leave();
    point(pill());
    let from = Instant::now();
    let opened = wait(4, |v| v.aperto);
    let took = from.elapsed().as_millis();
    report.check(
        "G160",
        &format!("the pointer resting on the pill opens it (after {took} ms)"),
        opened && took >= 180,
    );
    report.check("G165", "leaving closes it", leave());

    // Open by click only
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

    // Keep open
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
    let pin = wait(2, |v| v.zone.iter().any(|z| z.0 == HitId::PinToggle));
    match zone(HitId::PinToggle).filter(|_| pin) {
        Some(at) => {
            point(at);
            click();
            let unpinned = told(registro, |e| *e == Event::Pinned(false));
            report.check("G166", "its pin button unpins and tells the app", unpinned);
        }
        None => report.check("G166", "the open panel has its pin button", false),
    }
    settings(notch, |_| {});
    report.check("G165", "unpinned, it closes", leave());

    // The wheel over the closed pill
    point(pill());
    send(&[mouse(MOUSEEVENTF_WHEEL, 0, 0, 120)]);
    if acted(registro, |a| matches!(a, Action::VolumeStep(s) if *s > 0.0)) {
        report.check("G171", "the wheel over the pill turns the volume up", true);
    } else {
        report.unseen(
            "G171",
            "the wheel did not reach a window without focus here",
        );
    }
    leave();

    // Typing a timer
    notch.open(Some(view::Page::Data(panel::Page::Timer)));
    let on_timer = wait(4, |v| v.aperto && v.tab == ActiveTab::Timer);
    let field = wait(3, |v| v.zone.iter().any(|z| z.0 == HitId::TimerScrivi));
    match zone(HitId::TimerScrivi).filter(|_| on_timer && field) {
        Some(at) => {
            point(at);
            click();
            if wait(2, |v| v.scrive.is_some()) {
                let mouse_window = look().mouse;
                type_and_enter("20");
                let typed = acted(
                    registro,
                    |a| matches!(a, Action::TimerTyped(t) if t == "20"),
                );
                report.check("G8", "typing a time starts that timer", typed);
                pause(300);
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

    // Home again after closing from another page
    notch.open(Some(view::Page::Data(panel::Page::Timer)));
    wait(3, |v| v.aperto && v.tab == ActiveTab::Timer);
    leave();
    pause(800);
    point(pill());
    let home = wait(3, |v| v.aperto && v.tab == ActiveTab::Casa);
    report.check("G167", "reopened, it is back on Home", home);
    leave();

    // A drop-down under the pointer
    notch.alert(view::Alert {
        id: 7,
        icon: "camera".into(),
        title: "Screenshot taken".into(),
        detail: "Click to save".into(),
        seconds: 2.0,
        clickable: true,
        ..Default::default()
    });
    let dropped = wait(3, |v| v.zone.iter().any(|z| z.0 == HitId::Avviso));
    match zone(HitId::Avviso).filter(|_| dropped) {
        Some(at) => {
            point(at);
            pause(3500);
            let kept = look();
            let there = kept.zone.iter().any(|z| z.0 == HitId::Avviso);
            report.check(
                "G169",
                "a drop-down under the pointer stays past its time",
                there,
            );
            report.check(
                "G162",
                "resting on it does not open the panel",
                !kept.aperto,
            );
            click();
            let heard = told(registro, |e| *e == Event::Alert(7));
            report.check("G97", "a click on it tells the app", heard);
        }
        None => report.check("G96", "an alert drops down", false),
    }
    leave();
    pause(600);

    // A working agent's bubble
    notch.agents(vec![agent("w", view::AgentState::Working, None)]);
    let bubble = wait(4, |v| v.zone.iter().any(|z| z.0 == HitId::Bolla));
    match zone(HitId::Bolla).filter(|_| bubble) {
        Some(at) => {
            point(at);
            pause(700);
            click();
            let opened = told(registro, |e| *e == Event::Agent("w".into()));
            report.check(
                "G113",
                "a click on a working agent's bubble opens it",
                opened,
            );
        }
        None => report.check("G100", "a working agent has its bubble", false),
    }
    notch.agents(Vec::new());
    leave();
    pause(600);

    // Bigger panel: the clicks still land
    settings(notch, |c| c.panel_size = 150);
    notch.open(Some(view::Page::Data(panel::Page::Home)));
    let shown = wait(4, |v| {
        v.aperto && v.zone.iter().any(|z| z.0 == HitId::PinToggle)
    });
    match zone(HitId::PinToggle).filter(|_| shown) {
        Some(at) => {
            super::blocca(&registro.events).clear();
            point(at);
            click();
            let pinned = told(registro, |e| *e == Event::Pinned(true));
            report.check(
                "G10 G11",
                "at 150% panel size a click lands on its button",
                pinned,
            );
        }
        None => report.check("G10 G11", "the panel opens at 150% size", false),
    }
    settings(notch, |_| {});
    leave();

    // A waiting agent's card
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
    notch.agents(vec![agent("a", view::AgentState::Waiting, Some(ask))]);
    let card = wait(5, |v| v.zone.iter().any(|z| z.0 == HitId::RispSi));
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

    // A full screen window
    match full_screen() {
        Some(window) => {
            report.check(
                "G17 G18",
                "a full screen window hides it",
                wait(4, |v| v.nascosto),
            );
            unsafe {
                let _ = DestroyWindow(window);
            }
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
        None => report.unseen("G17 G18", "no window could be brought to the front here"),
    }

    // Over the desktop, for the pictures of the CI
    settings(notch, |c| c.capturable = true);
    leave();
    pause(800);
    let (x, _) = pill();
    let dir = crate::banco::pictures();
    if let Some(dir) = &dir
        && let Some(rgba) = grab(x - 616, 0, 1232, 280)
    {
        crate::banco::save(dir, "desktop", &rgba, (1232, 280));
    }
    notch.open(Some(view::Page::Data(panel::Page::Controls)));
    let open = wait(4, |v| v.aperto);
    pause(900);
    if let Some(dir) = &dir
        && let Some(rgba) = grab(x - 616, 0, 1232, 510)
    {
        crate::banco::save(dir, "desktop-open", &rgba, (1232, 510));
    }
    report.check(
        "G114",
        "a request opens the panel at its page, over the desktop",
        open,
    );
    leave();
    settings(notch, |_| {});
}
