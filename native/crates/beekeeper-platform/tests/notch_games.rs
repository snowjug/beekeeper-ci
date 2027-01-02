//! Games mode's watcher (`beekeeper_platform::notch::games`) on real Windows: full-screen windows of other programs (copies
//! of this test program: a game of a Steam library, one that the Game Bar lists, a video, Start and a program with a
//! window), the mouse, the shortcut and the glass's two windows. Each behaviour seen writes a line `notch seen A<n>: …`
//! (native/NOTCH-PARITY.md). Only on a CI machine (`GITHUB_ACTIONS`): it takes the screen.
#![cfg(windows)]

mod notch_support;

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use beekeeper_core::notch::alerts::{Alert, Kind, Open};
use beekeeper_core::notch::games::{Order, Rules};
use beekeeper_platform::notch::alerts;
use beekeeper_platform::notch::games::{Setup, Told, Watcher};
use notch_support::{
    Heard, Key, SOON, appears, ci, click, foreground, pause, pid_of, point, reg, screen, seen, tap,
    temp, unseen, visible, windows_of,
};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, ClipCursor, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GWL_EXSTYLE, GetCursorInfo, GetWindowLongPtrW, GetWindowRect, LWA_ALPHA, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassW, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes,
    ShowWindow, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};

const ROLE: &str = "BK_NOTCH_STAND_IN";
const CLASS: &str = "BkNotchStandIn";

/// Not a test of its own: what the games test runs of a copy of this program, a window over the whole screen ("full"),
/// a small one as Start ("start") or a program's ("program"), until it is ended.
#[test]
fn stand_in() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let (width, height) = screen();
    let (ex, style, place) = match role.as_str() {
        "full" => (WS_EX_TOPMOST, WS_POPUP, (0, 0, width, height)),
        "start" => (
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            WS_POPUP,
            (0, height - 200, 300, 200),
        ),
        _ => (0, WS_OVERLAPPEDWINDOW, (100, 100, 400, 300)),
    };
    let window = make_window(CLASS, &role, ex, style | WS_VISIBLE, place);
    assert!(!window.is_null(), "the window of the {role} stand-in");
    pump_until(Instant::now() + Duration::from_secs(120), || false);
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A red window of this thread.
fn make_window(
    class: &str,
    title: &str,
    ex: u32,
    style: u32,
    (x, y, width, height): (i32, i32, i32, i32),
) -> HWND {
    let (class, title) = (wide(class), wide(title));
    // SAFETY: the handle of this program, then a plain struct for which all zeros is a value.
    let (instance, mut described) = unsafe {
        (
            GetModuleHandleW(std::ptr::null()),
            std::mem::zeroed::<WNDCLASSW>(),
        )
    };
    described.lpfnWndProc = Some(DefWindowProcW);
    described.hInstance = instance;
    described.lpszClassName = class.as_ptr();
    // SAFETY: a brush that the class keeps; the name lives through the call, and one registered before is fine.
    unsafe {
        described.hbrBackground = CreateSolidBrush(0x0000_00FF);
        RegisterClassW(&described);
    }
    // SAFETY: nul terminated strings; this thread destroys the window.
    unsafe {
        CreateWindowExW(
            ex,
            class.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            width,
            height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    }
}

/// Answers this thread's windows until `end` or `done`.
fn pump_until(end: Instant, done: impl Fn() -> bool) {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while Instant::now() < end && !done() {
        // SAFETY: this thread's own messages.
        unsafe {
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
        pause(5);
    }
}

/// A copy of this program in its own process, showing its window until dropped.
struct Stand {
    child: Child,
    window: HWND,
}

impl Stand {
    fn start(program: &Path, role: &str) -> Stand {
        let mut child = Command::new(program)
            .args(["--exact", "stand_in", "--nocapture", "--test-threads=1"])
            .env(ROLE, role)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the stand-in starts");
        let window = appears(SOON, || {
            windows_of(CLASS)
                .into_iter()
                .find(|&window| pid_of(window) == child.id() && visible(window))
        });
        let Some(window) = window else {
            let _ = child.kill();
            let _ = child.wait();
            panic!("no window of the {role} stand-in");
        };
        Stand { child, window }
    }

    /// A click on it brings it to the front.
    fn front(&self) -> bool {
        // SAFETY: a plain struct, for which all zeros is a value.
        let mut at: RECT = unsafe { std::mem::zeroed() };
        // SAFETY: a rectangle to write.
        unsafe { GetWindowRect(self.window, &mut at) };
        (0..3).any(|_| {
            point((at.left + at.right) / 2, (at.top + at.bottom) / 2);
            click();
            appears(Duration::from_secs(2), || in_front(self.window)).is_some()
        })
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn in_front(window: HWND) -> Option<()> {
    (foreground() == window).then_some(())
}

/// The glass's two windows, as the notch's: one that draws and one that takes the mouse, answered on their own thread.
struct Glass {
    vetro: isize,
    input: isize,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Glass {
    fn start() -> Glass {
        let (made, windows) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = thread::spawn(move || {
            let (width, height) = screen();
            let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let vetro = make_window(
                "BeekeeperNotchGlass",
                "Beekeeper",
                ex | WS_EX_TRANSPARENT,
                WS_POPUP,
                (width / 2 - 100, 0, 200, 40),
            );
            let corner = (width - 60, height - 60, 50, 50);
            let input = make_window("BeekeeperNotch", "Beekeeper", ex, WS_POPUP, corner);
            // SAFETY: our window: all but invisible, and still met by the pointer.
            unsafe {
                SetLayeredWindowAttributes(input, 0, 1, LWA_ALPHA);
                ShowWindow(input, SW_SHOWNOACTIVATE);
            }
            let _ = made.send((vetro as isize, input as isize));
            let end = Instant::now() + Duration::from_secs(600);
            pump_until(end, || stopped.load(Ordering::Relaxed));
            // SAFETY: windows of this thread.
            unsafe {
                DestroyWindow(vetro);
                DestroyWindow(input);
            }
        });
        let (vetro, input) = windows.recv().expect("the glass's windows");
        Glass {
            vetro,
            input,
            stop,
            thread: Some(thread),
        }
    }

    fn input(&self) -> HWND {
        self.input as HWND
    }

    /// Whether clicks pass through the window that takes the mouse.
    fn lets_clicks_pass(&self) -> bool {
        // SAFETY: our window.
        let style = unsafe { GetWindowLongPtrW(self.input(), GWL_EXSTYLE) };
        style & WS_EX_TRANSPARENT as isize != 0
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The pointer shut in the middle of the screen, as a game holds it, until dropped.
struct Captured;

impl Captured {
    fn new() -> Captured {
        let (width, height) = screen();
        let middle = RECT {
            left: width / 2 - 50,
            top: height / 2 - 50,
            right: width / 2 + 50,
            bottom: height / 2 + 50,
        };
        // SAFETY: a rectangle.
        unsafe { ClipCursor(&middle) };
        Captured
    }
}

impl Drop for Captured {
    fn drop(&mut self) {
        // SAFETY: null lets the pointer go anywhere.
        unsafe { ClipCursor(std::ptr::null()) };
    }
}

fn cursor_shown() -> bool {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut cursor: CURSORINFO = unsafe { std::mem::zeroed() };
    cursor.cbSize = size_of::<CURSORINFO>() as u32;
    // SAFETY: the struct with its size set.
    unsafe { GetCursorInfo(&mut cursor) != 0 && cursor.flags & CURSOR_SHOWING != 0 }
}

/// The pointer pushed against the top edge at the middle.
fn push_top() {
    let (width, _) = screen();
    point(width / 2 - 2, 0);
    point(width / 2, 0);
}

/// A click on the bare desktop, which gets the keys.
fn away() {
    let (width, height) = screen();
    point(width / 2, height * 3 / 5);
    click();
}

fn order(heard: &mut Heard<Told>, wanted: Order) -> bool {
    heard
        .wait(SOON, |told| (*told == Told::Order(wanted)).then_some(()))
        .is_some()
}

fn bring(told: &Told) -> Option<bool> {
    match told {
        Told::Order(Order::Bring { take_keys }) => Some(*take_keys),
        _ => None,
    }
}

fn gaming(heard: &mut Heard<Told>, wanted: bool) -> bool {
    heard
        .wait(SOON, |told| (*told == Told::Game(wanted)).then_some(()))
        .is_some()
}

fn alert(heard: &mut Heard<Told>, kind: Kind) -> Option<Alert> {
    heard.wait(SOON, |told| match told {
        Told::Alert(alert) if alert.kind == kind => Some(alert.clone()),
        _ => None,
    })
}

#[test]
fn games_mode_on_a_real_screen() {
    if !ci() {
        return;
    }
    let pid = std::process::id();
    let root = temp().join(format!("bk-notch-games-{pid}"));
    let me = std::env::current_exe().expect("this program");
    let copy = |to: &str| {
        let path = root.join(to);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(&me, &path).expect("a copy of this program");
        path
    };
    let steam = copy(r"steamapps\common\BK Test Game\bkgame.exe");
    let listed = copy(r"listed\bkracer.exe");
    let video = copy(r"video\bkplayer.exe");
    let start_menu = copy(r"start\bkstart.exe");
    let recorder = copy(r"program\bkrecorder.exe");
    let key = r"Software\BeekeeperNotchGames".to_string();
    let store = format!(r"{key}\{pid}");
    let _key = Key(key);
    let entry = format!(r"HKCU\{store}\1");
    let path = listed.to_str().expect("a path");
    reg(&[
        "add",
        &entry,
        "/v",
        "MatchedExeFullPath",
        "/t",
        "REG_SZ",
        "/d",
        path,
        "/f",
    ]);

    let glass = Glass::start();
    let (tell, told) = mpsc::channel();
    let setup = Setup {
        known_games: store,
        least_play: Duration::from_secs(1),
    };
    let watcher = Watcher::start_with(setup, Rules::default(), move |told| {
        let _ = tell.send(told);
    })
    .expect("games mode starts");
    let mut heard = Heard::new(told);
    watcher.set_glass(glass.vetro);
    away();

    // A game of a Steam library fills the screen.
    let game = Stand::start(&steam, "full");
    if !game.front() {
        unseen(
            "A96 A97 A98 A99 A102 A103 A104",
            "no window could be brought to the front here",
        );
        return;
    }
    assert!(gaming(&mut heard, true), "a game of Steam's library");
    let hide = Order::Hide {
        game: true,
        give_keys_back: false,
    };
    assert!(order(&mut heard, hide));
    seen(
        "A96",
        "a full screen window of another program sends the notch away",
    );
    seen("A97", "a program in a Steam library's folder is a game");
    assert!(glass.lets_clicks_pass());
    seen(
        "A98",
        "over a game, clicks pass the window that takes the mouse",
    );

    // The top edge does not call it over a game.
    heard.clear();
    push_top();
    assert_eq!(heard.wait(Duration::from_millis(1500), bring), None);
    away();
    assert!(game.front());

    // The shortcut calls it, taking a captured mouse; left unused, it gives the keys back.
    heard.clear();
    let captured = Captured::new();
    watcher.call();
    assert_eq!(heard.wait(SOON, bring), Some(true));
    assert!(!glass.lets_clicks_pass());
    watcher.take_keys();
    let input = glass.input();
    let took = appears(Duration::from_secs(1), || in_front(input));
    assert!(took.is_some(), "the glass takes the keys");
    drop(captured);
    let back = Order::Hide {
        game: true,
        give_keys_back: true,
    };
    assert!(order(&mut heard, back));
    let given = appears(SOON, || in_front(game.window));
    assert!(given.is_some(), "and gives them back");
    seen(
        "A99",
        "the shortcut calls it over a game and takes a captured mouse, given back after",
    );
    seen(
        "A103",
        "a called notch leaves after a moment unused and gives the keys back",
    );

    // The shortcut calls it again; a second press keeps it, and left unused it goes back.
    heard.clear();
    watcher.call();
    assert!(heard.wait(SOON, bring).is_some());
    watcher.call();
    let sent = heard.wait(SOON, |told| {
        matches!(told, Told::Order(Order::Hide { game: true, .. })).then_some(())
    });
    assert!(sent.is_some());

    // Start opens over the game; the pointer on the notch takes the keys, which go back after.
    assert!(game.front());
    heard.clear();
    let start = Stand::start(&start_menu, "start");
    assert!(start.front(), "Start's stand-in");
    assert!(order(&mut heard, Order::Show));
    assert!(!glass.lets_clicks_pass());
    let (width, _) = screen();
    point(width / 2, 10);
    assert!(order(&mut heard, Order::Bring { take_keys: true }));
    watcher.take_keys();
    let took = appears(Duration::from_secs(1), || in_front(input));
    assert!(took.is_some(), "the glass takes the keys");
    let (_, height) = screen();
    point(width / 2, height * 3 / 5);
    assert!(order(&mut heard, back));
    let given = appears(SOON, || in_front(game.window));
    assert!(given.is_some(), "and gives them back");
    seen(
        "A102",
        "with Start open over a game, the pointer on the notch takes the keys, then gives them back",
    );
    drop(start);

    // The game ends: its summary, with the temperatures of meanwhile.
    watcher.temperatures(Some(71.0), Some(82.0));
    pause(500);
    heard.clear();
    drop(game);
    let summary = alert(&mut heard, Kind::Playtime).expect("the game's summary");
    assert_eq!(summary.title, "BK Test Game");
    let temperatures = "GPU max 71° · CPU max 82°";
    assert!(summary.detail.ends_with(temperatures), "{}", summary.detail);
    assert_eq!(summary.open, Some(Open::System));
    assert!((summary.seconds - 12.0).abs() < 1e-3);
    seen(
        "A104",
        "the end of a game drops its Steam name, length and hottest GPU and CPU; it opens System",
    );

    // Three readings over the limit, a second apart.
    pause(1100);
    heard.clear();
    for _ in 0..3 {
        watcher.temperatures(Some(90.0), None);
        pause(1100);
    }
    let hot = alert(&mut heard, Kind::GpuHot).expect("the alarm");
    assert_eq!(
        (hot.title.as_str(), hot.detail.as_str()),
        ("GPU at 90°", "Above your limit of 85°")
    );
    assert_eq!(hot.open, Some(Open::System));
    seen(
        "A64",
        "three readings of 90° a second apart drop 'GPU at 90°', which opens System",
    );

    // One that the Game Bar lists is a game too.
    away();
    heard.clear();
    let racer = Stand::start(&listed, "full");
    assert!(racer.front());
    assert!(gaming(&mut heard, true), "one that the Game Bar lists");
    seen("A97", "a program that the Game Bar lists is a game");

    // Over a full screen the alarm is heard too.
    heard.clear();
    for _ in 0..3 {
        watcher.temperatures(None, Some(95.0));
        pause(1100);
    }
    let sounded = heard.wait(SOON, |told| (*told == Told::Sound).then_some(()));
    assert_eq!(sounded, Some(()), "the alarm sounds over a full screen");
    seen("A64", "over a full screen the alarm also sounds");
    heard.clear();
    drop(racer);
    away();
    assert!(gaming(&mut heard, false));

    // Any other program is a video.
    pause(300);
    heard.clear();
    let film = Stand::start(&video, "full");
    assert!(film.front());
    let hide = Order::Hide {
        game: false,
        give_keys_back: false,
    };
    assert!(order(&mut heard, hide));
    assert!(!glass.lets_clicks_pass());
    let game_told = heard.wait(Duration::from_secs(1), |told| {
        (*told == Told::Game(true)).then_some(())
    });
    assert_eq!(game_told, None);
    seen(
        "A97 A99",
        "any other program is a video, over which drop-downs take clicks",
    );
    if cursor_shown() {
        pause(300);
        heard.clear();
        push_top();
        assert_eq!(
            heard.wait(SOON, bring),
            Some(false),
            "the top edge over a video"
        );
        let (width, height) = screen();
        point(width / 2, height * 3 / 5);
        assert!(order(&mut heard, hide));
        seen(
            "A101",
            "over a video, pushing at the top centre calls it; left alone it goes",
        );
    } else {
        unseen("A101", "the pointer is not shown here");
    }
    drop(film);

    // A click on the microphone's drop-down brings its program forward.
    let program = Stand::start(&recorder, "program");
    away();
    pause(300);
    // As the click on the glass, the last key or click gives Beekeeper the right to it.
    tap(0xE8);
    let key = recorder.to_string_lossy().replace('\\', "#");
    alerts::open(&Open::Program { key, camera: false });
    if appears(Duration::from_secs(3), || in_front(program.window)).is_some() {
        seen(
            "A58",
            "a click brings the program that uses the microphone forward",
        );
    } else {
        unseen("A58", "Windows kept the program behind");
    }
    drop(program);
    let _ = std::fs::remove_dir_all(root);
}
