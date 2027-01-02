//! Whether a program fills the screen and whether it is a game, on one thread: woken when the window in front changes
//! (`SetWinEventHook`), and once a second for a window that goes full screen where it is (F11, a video). The pointer's
//! moves are followed (again by a WinEvent hook) only while Start is open over a full screen or the notch is called
//! back; over a video, a thin window at the top centre says when the pointer pushes against it. While a game hides the
//! notch, its window that takes the mouse lets clicks pass to the game. The decisions are `games::FullScreen`'s.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99)

use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use beekeeper_core::notch::alerts::Alert;
use beekeeper_core::notch::games::{
    FullScreen, Heat, Order, Playtime, Rules, Scene, game_name, is_game,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};
use windows_sys::Win32::UI::Accessibility::{
    HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent, WINEVENTPROC,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_LBUTTON, VK_LWIN, VK_RBUTTON, VK_RWIN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, DefWindowProcW, DestroyWindow, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART,
    EnumThreadWindows, GWL_EXSTYLE, GWL_STYLE, GetClipCursor, GetCursorInfo, GetCursorPos,
    GetForegroundWindow, GetWindowLongPtrW, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    LWA_ALPHA, MB_ICONEXCLAMATION, OBJID_CURSOR, PostMessageW, SW_HIDE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, WINEVENT_OUTOFCONTEXT, WM_APP, WM_MOUSEMOVE, WS_CAPTION,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

use super::alerts::{hidden_window, image_path, pump, sleep, subkeys, text_value, until_nul, wide};
use crate::windows::{app_pid, class_name, owner_pid};

const WM_ASK: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// How often the screen in front is looked at, and the pointer while it matters and no event tells of it.
const SCAN: Duration = Duration::from_secs(1);
/// Where Windows' Game Bar lists the games it knows.
const GAME_STORE: &str = r"System\GameConfigStore\Children";

/// Where the Game Bar's games are listed and how long a game must last for its summary: Windows' own, or a test's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    /// The current user's key of the Game Bar's games.
    pub known_games: String,
    pub least_play: Duration,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            known_games: GAME_STORE.to_string(),
            least_play: Playtime::LEAST,
        }
    }
}

/// What the watcher tells, on its own thread.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    /// What to do with the glass.
    Order(Order),
    /// Whether a game fills the notch's screen now (the notch hides for it): no screen is then captured for the
    /// glass, and the top edge does not call it.
    Game(bool),
    /// The end of a game, or a temperature alarm, for the queue.
    Alert(Alert),
    /// The alarm sounded, as a full screen may hide the notch.
    Sound,
}

enum Ask {
    Rules(Rules),
    Glass(isize),
    Busy(bool),
    Call,
    Dismiss,
    Temperatures(Option<f32>, Option<f32>),
    TakeKeys,
    Stop,
}

/// The watching thread; dropping it ends it.
pub struct Watcher {
    asks: mpsc::Sender<Ask>,
    window: isize,
    wants_temperatures: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    pub fn start(rules: Rules, tell: impl Fn(Told) + Send + 'static) -> io::Result<Watcher> {
        Watcher::start_with(Setup::default(), rules, tell)
    }

    /// `start`, with another list of games or another length of a game.
    pub fn start_with(
        setup: Setup,
        rules: Rules,
        tell: impl Fn(Told) + Send + 'static,
    ) -> io::Result<Watcher> {
        let (asks, asked) = mpsc::channel();
        let (ready, window) = mpsc::channel();
        let wants_temperatures = Arc::new(AtomicBool::new(false));
        let wants = wants_temperatures.clone();
        let thread = std::thread::Builder::new()
            .name("notch-games".into())
            .spawn(move || run(asked, ready, setup, rules, wants, Box::new(tell)))?;
        let window = window
            .recv()
            .map_err(|_| io::Error::other("The games' thread ended."))??;
        Ok(Watcher {
            asks,
            window,
            wants_temperatures,
            thread: Some(thread),
        })
    }

    pub fn set_rules(&self, rules: Rules) {
        self.ask(Ask::Rules(rules));
    }

    /// The notch's window: it hides for what fills that window's screen, and takes the keys with it. The other window
    /// of its thread that takes the mouse ("BeekeeperNotch") lets clicks pass while a game hides it.
    pub fn set_glass(&self, window: isize) {
        self.ask(Ask::Glass(window));
    }

    /// The panel is open (`panel::Panel::showing`), or the voice listens or answers.
    pub fn busy(&self, busy: bool) {
        self.ask(Ask::Busy(busy));
    }

    /// The shortcut: brings it back over a full screen.
    pub fn call(&self) {
        self.ask(Ask::Call);
    }

    /// Esc, or closed on purpose.
    pub fn dismiss(&self) {
        self.ask(Ask::Dismiss);
    }

    /// As `panel::Sensors` has them, every second or two while `wants_temperatures`.
    pub fn temperatures(&self, gpu: Option<f32>, cpu: Option<f32>) {
        self.ask(Ask::Temperatures(gpu, cpu));
    }

    /// Whether an alarm is on or a game runs.
    pub fn wants_temperatures(&self) -> bool {
        self.wants_temperatures.load(Ordering::Relaxed)
    }

    /// For `Order::Bring { take_keys: true }`, once the glass shows. The keys go back by themselves before
    /// `Order::Hide { give_keys_back: true }` is told.
    pub fn take_keys(&self) {
        self.ask(Ask::TakeKeys);
    }

    fn ask(&self, ask: Ask) {
        if self.asks.send(ask).is_ok() {
            // SAFETY: our thread's window; a gone one is refused.
            unsafe { PostMessageW(self.window as HWND, WM_ASK, 0, 0) };
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.ask(Ask::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

enum Seen {
    Ask,
    Front,
    Pointer,
    Edge,
    Left,
}

thread_local! {
    static INBOX: RefCell<Vec<Seen>> = const { RefCell::new(Vec::new()) };
}

fn note(seen: Seen) {
    INBOX.with_borrow_mut(|inbox| inbox.push(seen));
}

unsafe extern "system" fn messages(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_ASK {
        note(Seen::Ask);
        return 0;
    }
    // SAFETY: passed on as it came.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// The thin window at the top centre.
unsafe extern "system" fn edge(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEMOVE => note(Seen::Edge),
        WM_MOUSELEAVE => note(Seen::Left),
        // SAFETY: passed on as it came.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

unsafe extern "system" fn front_changed(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    note(Seen::Front);
}

/// The moves of the pointer, which Windows tells as a change of the cursor's place.
unsafe extern "system" fn moved(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object == OBJID_CURSOR {
        note(Seen::Pointer);
    }
}

/// A WinEvent hook of `events`, whose callback runs on this thread: no code goes into other programs.
fn hook(first: u32, last: u32, callback: WINEVENTPROC) -> HWINEVENTHOOK {
    // SAFETY: an out-of-context hook of all processes.
    unsafe {
        SetWinEventHook(
            first,
            last,
            std::ptr::null_mut(),
            callback,
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    }
}

fn run(
    asked: mpsc::Receiver<Ask>,
    ready: mpsc::Sender<io::Result<isize>>,
    setup: Setup,
    rules: Rules,
    wants_temperatures: Arc<AtomicBool>,
    tell: Box<dyn Fn(Told) + Send>,
) {
    let window = match hidden_window("BeekeeperNotchGames", Some(messages), WS_EX_TOOLWINDOW) {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
    let sensor =
        hidden_window("BeekeeperNotchEdge", Some(edge), style).unwrap_or(std::ptr::null_mut());
    if !sensor.is_null() {
        // All but invisible, and still met by the pointer.
        // SAFETY: our window.
        unsafe { SetLayeredWindowAttributes(sensor, 0, 1, LWA_ALPHA) };
    }
    let mut games = Games {
        window,
        sensor,
        sensor_shown: false,
        hooks: [
            hook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                Some(front_changed),
            ),
            hook(
                EVENT_SYSTEM_MINIMIZESTART,
                EVENT_SYSTEM_MINIMIZEEND,
                Some(front_changed),
            ),
        ],
        pointer_hook: std::ptr::null_mut(),
        tell,
        wants_temperatures,
        rules,
        screen: FullScreen::new(rules),
        heat: Heat::default(),
        playing: None,
        glass: std::ptr::null_mut(),
        input: std::ptr::null_mut(),
        under: std::ptr::null_mut(),
        gaming: false,
        setup,
        kinds: HashMap::new(),
        next_scan: Instant::now(),
    };
    games.update_wants();
    let _ = ready.send(Ok(window as isize));
    games.run(&asked);
}

struct Games {
    window: HWND,
    sensor: HWND,
    sensor_shown: bool,
    hooks: [HWINEVENTHOOK; 2],
    /// Set only while the pointer's place matters.
    pointer_hook: HWINEVENTHOOK,
    tell: Box<dyn Fn(Told) + Send>,
    wants_temperatures: Arc<AtomicBool>,
    rules: Rules,
    screen: FullScreen,
    heat: Heat,
    playing: Option<Running>,
    glass: HWND,
    /// The glass's window that takes the mouse.
    input: HWND,
    /// The full-screen window last in front, while it still fills its screen.
    under: HWND,
    /// Whether a game hides the notch, as last told.
    gaming: bool,
    setup: Setup,
    /// Whether each process looked at is a game.
    kinds: HashMap<u32, bool>,
    next_scan: Instant,
}

struct Running {
    play: Playtime,
    pid: u32,
    path: String,
    /// Signaled when it ends; null where Windows does not let it be waited on.
    process: HANDLE,
}

impl Games {
    fn run(&mut self, asked: &mpsc::Receiver<Ask>) {
        loop {
            let handles: Vec<HANDLE> = self
                .playing
                .iter()
                .map(|running| running.process)
                .filter(|process| !process.is_null())
                .collect();
            let due = [
                self.screen.due(),
                self.scans().then_some(self.next_scan),
                self.screen.watches_pointer().then(|| Instant::now() + SCAN),
            ];
            if sleep(&handles, due.into_iter().flatten().min()).is_some() {
                self.game_ended();
            }
            pump();
            for seen in INBOX.take() {
                match seen {
                    Seen::Ask => {
                        while let Ok(ask) = asked.try_recv() {
                            if !self.asked(ask) {
                                return;
                            }
                        }
                    }
                    Seen::Front => self.scan(),
                    // Looked at below.
                    Seen::Pointer => {}
                    Seen::Edge => self.pushed(),
                    Seen::Left => self.screen.push(false, Instant::now()),
                }
            }
            let now = Instant::now();
            if self.scans() && now >= self.next_scan {
                self.scan();
            }
            if self.screen.watches_pointer() {
                let over = self.pointer_in_place(220, 70);
                let order = self.screen.pointer(over, now);
                self.order(order);
            }
            if self.screen.due().is_some_and(|due| now >= due) {
                if !self.pointer_in_place(180, 3) {
                    self.screen.push(false, now);
                }
                let order = self.screen.tick(now);
                self.order(order);
            }
            self.place_sensor();
            self.follow_pointer();
        }
    }

    /// Hears of the pointer's moves only while its place matters.
    fn follow_pointer(&mut self) {
        let follow = self.screen.watches_pointer();
        if follow && self.pointer_hook.is_null() {
            self.pointer_hook = hook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                Some(moved),
            );
        } else if !follow && !self.pointer_hook.is_null() {
            // SAFETY: set above on this thread.
            unsafe { UnhookWinEvent(self.pointer_hook) };
            self.pointer_hook = std::ptr::null_mut();
        }
    }

    fn asked(&mut self, ask: Ask) -> bool {
        let now = Instant::now();
        match ask {
            Ask::Rules(rules) => {
                self.rules = rules;
                let order = self.screen.set_rules(rules);
                self.order(order);
                self.set_gaming(self.gaming && rules.hide_in_fullscreen);
                self.update_wants();
                self.next_scan = now;
            }
            Ask::Glass(window) => {
                self.glass = window as HWND;
                self.input = input_window(self.glass);
                self.next_scan = now;
            }
            Ask::Busy(busy) => {
                let order = self.screen.busy(busy, now);
                self.order(order);
            }
            Ask::Call => {
                let captured = pointer_captured(self.notch_screen());
                let order = self.screen.call(captured, now);
                self.order(order);
            }
            Ask::Dismiss => {
                let order = self.screen.dismiss();
                self.order(order);
            }
            Ask::Temperatures(gpu, cpu) => self.temperatures(gpu, cpu),
            // With the window that takes the mouse, as LiquidNotch, so that the glass sees it has the keys.
            Ask::TakeKeys => take_keys(if self.input.is_null() {
                self.glass
            } else {
                self.input
            }),
            Ask::Stop => return false,
        }
        true
    }

    fn order(&self, order: Option<Order>) {
        let Some(order) = order else {
            return;
        };
        // While the glass still has them.
        if let Order::Hide {
            give_keys_back: true,
            ..
        } = order
        {
            give_keys_back(self.under);
        }
        // Over a game, the clicks on a drop-down go to the game.
        click_through(self.input, matches!(order, Order::Hide { game: true, .. }));
        (self.tell)(Told::Order(order));
    }

    fn set_gaming(&mut self, gaming: bool) {
        if gaming != self.gaming {
            self.gaming = gaming;
            (self.tell)(Told::Game(gaming));
        }
    }

    /// Whether the screen in front matters.
    fn scans(&self) -> bool {
        self.rules.hide_in_fullscreen || self.rules.playtime
    }

    fn scan(&mut self) {
        self.next_scan = Instant::now() + SCAN;
        // SAFETY: no arguments.
        let front = unsafe { GetForegroundWindow() };
        // Between two windows: what was seen holds.
        if front.is_null() {
            return;
        }
        let ours = owner_pid(front) == std::process::id();
        // Start and the like, opened over what fills the screen, are never taken for it.
        let over = !self.under.is_null() && front != self.under && passing(front);
        let full = !ours && !over && covers(front);
        let here = full && self.on_notch_screen(front);
        if here {
            self.under = front;
        } else if !self.under.is_null() && !still_fills(self.under) {
            self.under = std::ptr::null_mut();
        }
        let under = !self.under.is_null();
        // What fills the notch's screen is still seen while the front is on another one.
        let beside = under
            && !ours
            && monitor(front) != monitor(self.under)
            && self.on_notch_screen(self.under);
        // `app_pid` sees the game inside a UWP app's frame.
        let game = under && self.is_a_game(app_pid(self.under));
        if full && self.rules.playtime && self.playing.is_none() {
            let pid = app_pid(front);
            if self.is_a_game(pid) {
                self.start_playing(pid);
            }
        }
        let gone = self.playing.as_ref().is_some_and(|running| {
            running.process.is_null() && image_path(running.pid).as_ref() != Some(&running.path)
        });
        if gone {
            self.game_ended();
        }
        self.set_gaming(game && self.rules.hide_in_fullscreen);
        let order = self.screen.scene(Scene {
            full: here || beside,
            passing: over && !ours && !beside,
            ours: under && ours,
            game,
        });
        self.order(order);
    }

    fn on_notch_screen(&self, window: HWND) -> bool {
        self.glass.is_null() || monitor(window) == monitor(self.glass)
    }

    fn is_a_game(&mut self, pid: u32) -> bool {
        if let Some(&game) = self.kinds.get(&pid) {
            return game;
        }
        // One that cannot be looked at is most often a protected game.
        let known = &self.setup.known_games;
        let game = image_path(pid).is_none_or(|path| is_game(&path, &known_games(known)));
        if self.kinds.len() >= 64 {
            self.kinds.clear();
        }
        self.kinds.insert(pid, game);
        game
    }

    fn start_playing(&mut self, pid: u32) {
        let Some(path) = image_path(pid) else {
            return;
        };
        let name = game_name(&path, product_name(&path).as_deref());
        let access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: to wait for its end and read what any user may.
        let process = unsafe { OpenProcess(access, 0, pid) };
        self.playing = Some(Running {
            play: Playtime::new(name, Instant::now()).at_least(self.setup.least_play),
            pid,
            path,
            process,
        });
        self.update_wants();
    }

    fn game_ended(&mut self) {
        let Some(running) = self.playing.take() else {
            return;
        };
        if !running.process.is_null() {
            // SAFETY: opened in `start_playing`, closed once.
            unsafe { CloseHandle(running.process) };
        }
        self.kinds.remove(&running.pid);
        if let Some(mut alert) = running.play.end_with(Instant::now(), self.rules.fahrenheit)
            && self.rules.playtime
        {
            alert.seconds *= self.rules.length.factor();
            (self.tell)(Told::Alert(alert));
        }
        self.update_wants();
    }

    fn temperatures(&mut self, gpu: Option<f32>, cpu: Option<f32>) {
        if let Some(running) = &mut self.playing {
            running.play.sample(gpu, cpu);
        }
        for alert in self.heat.sample(&self.rules, gpu, cpu, Instant::now()) {
            // SAFETY: no arguments, then a window handle.
            if covers(unsafe { GetForegroundWindow() }) {
                // Over a full screen the notch may be away: at least it is heard.
                // SAFETY: a sound of the system.
                unsafe { MessageBeep(MB_ICONEXCLAMATION) };
                (self.tell)(Told::Sound);
            }
            (self.tell)(Told::Alert(alert));
        }
    }

    fn update_wants(&self) {
        let wants = self.rules.gpu_alarm > 0 || self.rules.cpu_alarm > 0 || self.playing.is_some();
        self.wants_temperatures.store(wants, Ordering::Relaxed);
    }

    /// The screen of the notch.
    fn notch_screen(&self) -> Option<OnScreen> {
        on_screen(if self.glass.is_null() {
            self.under
        } else {
            self.glass
        })
    }

    /// Whether the pointer is at the top centre of the notch's screen, `half` wide on each side and `height` tall.
    fn pointer_in_place(&self, half: i32, height: i32) -> bool {
        self.notch_screen()
            .is_some_and(|screen| pointer_in(screen.top_centre(half, height)))
    }

    fn pushed(&mut self) {
        // So that its leaving is told.
        track_leave(self.sensor);
        if held(VK_LBUTTON) || held(VK_RBUTTON) || !cursor_shown() {
            return;
        }
        let now = Instant::now();
        if held(VK_LWIN) || held(VK_RWIN) {
            let order = self.screen.windows_key(now);
            self.order(order);
        } else {
            self.screen.push(true, now);
        }
    }

    fn place_sensor(&mut self) {
        let show = !self.sensor.is_null() && self.screen.wants_push();
        if show == self.sensor_shown {
            return;
        }
        self.sensor_shown = show;
        if !show {
            // SAFETY: our window.
            unsafe { ShowWindow(self.sensor, SW_HIDE) };
            return;
        }
        let Some(screen) = self.notch_screen() else {
            return;
        };
        let at = screen.top_centre(180, 3);
        // SAFETY: our window.
        unsafe {
            SetWindowPos(
                self.sensor,
                HWND_TOPMOST,
                at.left,
                at.top,
                at.right - at.left,
                at.bottom - at.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        };
        if pointer_in(at) {
            // One that rests there is not seen leaving unless it is watched for.
            track_leave(self.sensor);
        } else {
            self.screen.push(false, Instant::now());
        }
    }
}

impl Drop for Games {
    fn drop(&mut self) {
        click_through(self.input, false);
        if let Some(running) = self.playing.take()
            && !running.process.is_null()
        {
            // SAFETY: opened in `start_playing`, closed once.
            unsafe { CloseHandle(running.process) };
        }
        // SAFETY: hooks and windows of this thread.
        unsafe {
            for hook in [self.hooks[0], self.hooks[1], self.pointer_hook] {
                if !hook.is_null() {
                    UnhookWinEvent(hook);
                }
            }
            if !self.sensor.is_null() {
                DestroyWindow(self.sensor);
            }
            DestroyWindow(self.window);
        }
    }
}

struct OnScreen {
    area: RECT,
    dpi: u32,
}

impl OnScreen {
    /// A place at the top centre, `half` wide on each side and `height` tall at 96 DPI.
    fn top_centre(&self, half: i32, height: i32) -> RECT {
        let scale = |length: i32| length * self.dpi as i32 / 96;
        let middle = (self.area.left + self.area.right) / 2;
        RECT {
            left: middle - scale(half),
            top: self.area.top,
            right: middle + scale(half),
            bottom: self.area.top + scale(height),
        }
    }
}

fn monitor(window: HWND) -> HMONITOR {
    // SAFETY: a window that may be gone or null: then the primary screen.
    unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY) }
}

fn monitor_info(monitor: HMONITOR) -> Option<MONITORINFO> {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: the struct with its size set.
    (unsafe { GetMonitorInfoW(monitor, &mut info) } != 0).then_some(info)
}

fn on_screen(window: HWND) -> Option<OnScreen> {
    let monitor = monitor(window);
    let info = monitor_info(monitor)?;
    let (mut dpi, mut other) = (96, 96);
    // SAFETY: places for the two values, which stay 96 when it fails.
    unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other) };
    Some(OnScreen {
        area: info.rcMonitor,
        dpi,
    })
}

/// Whether `window` fills its screen: not the desktop or the taskbar, nor a maximized window with its title bar on a
/// screen whose taskbar hides.
fn covers(window: HWND) -> bool {
    let shell = [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "XamlExplorerHostIslandWindow",
    ];
    if window.is_null() || shell.contains(&class_name(window).as_str()) {
        return false;
    }
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: a window that may be gone, which this answers, and a rectangle to write.
    if unsafe { GetWindowRect(window, &mut rect) } == 0 {
        return false;
    }
    let Some(info) = monitor_info(monitor(window)) else {
        return false;
    };
    let (all, work) = (info.rcMonitor, info.rcWork);
    let edges = |area: RECT| [area.left, area.top, area.right, area.bottom];
    // SAFETY: a window that may be gone, which these answer.
    if edges(work) == edges(all)
        && unsafe {
            IsZoomed(window) != 0
                && GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION
        }
    {
        return false;
    }
    rect.left <= all.left
        && rect.top <= all.top
        && rect.right >= all.right
        && rect.bottom >= all.bottom
}

/// The window behind, still there and full screen.
fn still_fills(window: HWND) -> bool {
    // SAFETY: a window that may be gone, which these answer.
    unsafe { IsWindowVisible(window) != 0 && IsIconic(window) == 0 && covers(window) }
}

/// Start, the taskbar and the like: they open over what is in use, which is gone back to.
fn passing(window: HWND) -> bool {
    // SAFETY: a window that may be gone, which this answers.
    window.is_null()
        || unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32 & WS_EX_TOOLWINDOW != 0
        || [
            "Windows.UI.Core.CoreWindow",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "XamlExplorerHostIslandWindow",
        ]
        .contains(&class_name(window).as_str())
}

fn pointer_in(area: RECT) -> bool {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: a place for the point.
    (unsafe { GetCursorPos(&mut at) } != 0)
        && (area.left..area.right).contains(&at.x)
        && (area.top..area.bottom).contains(&at.y)
}

fn held(key: u16) -> bool {
    // SAFETY: a key's number.
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn cursor() -> Option<CURSORINFO> {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut cursor: CURSORINFO = unsafe { std::mem::zeroed() };
    cursor.cbSize = size_of::<CURSORINFO>() as u32;
    // SAFETY: the struct with its size set.
    (unsafe { GetCursorInfo(&mut cursor) } != 0).then_some(cursor)
}

fn cursor_shown() -> bool {
    cursor().is_some_and(|cursor| cursor.flags & CURSOR_SHOWING != 0)
}

/// Whether a game holds the pointer: hidden, or shut in an area from which it does not reach the top centre.
fn pointer_captured(screen: Option<OnScreen>) -> bool {
    let hidden = cursor()
        .is_some_and(|cursor| cursor.flags & CURSOR_SHOWING == 0 || cursor.hCursor.is_null());
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut area: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: a rectangle to write.
    let clipped = unsafe { GetClipCursor(&mut area) } != 0;
    let shut = clipped
        && screen.is_some_and(|screen| {
            let all = screen.area;
            let middle = (all.left + all.right) / 2;
            area.top > all.top
                || area.left > middle - 100
                || area.right < middle + 100
                || area.bottom < all.top + 100
        });
    hidden || shut
}

fn track_leave(window: HWND) {
    let mut watch = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    // SAFETY: our own window.
    unsafe { TrackMouseEvent(&mut watch) };
}

/// Takes the keys, and so the pointer, from a game for the glass. Windows gives them only to whoever just had a key:
/// when it refuses, a key that no keyboard has is tapped.
fn take_keys(glass: HWND) {
    if glass.is_null() {
        return;
    }
    // SAFETY: our window.
    unsafe {
        SetForegroundWindow(glass);
        if GetForegroundWindow() != glass {
            let tap = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0xE8,
                        wScan: 0,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let taps = [tap(0), tap(KEYEVENTF_KEYUP)];
            SendInput(2, taps.as_ptr(), size_of::<INPUT>() as i32);
            SetForegroundWindow(glass);
        }
    }
}

/// Back to what filled the screen, unless another program has the keys by now.
fn give_keys_back(to: HWND) {
    // SAFETY: windows that may be gone, which these answer.
    unsafe {
        let ours = owner_pid(GetForegroundWindow()) == std::process::id();
        if ours && !to.is_null() && IsWindow(to) != 0 {
            SetForegroundWindow(to);
        }
    }
}

/// The games that Windows' Game Bar knows, as `store` lists them.
fn known_games(store: &str) -> Vec<String> {
    subkeys(store)
        .iter()
        .filter_map(|key| text_value(&format!(r"{store}\{key}"), "MatchedExeFullPath"))
        .collect()
}

/// The glass's window that takes the mouse, on the same thread as `glass`, which only draws; null when there is none.
fn input_window(glass: HWND) -> HWND {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> i32 {
        if class_name(window) != "BeekeeperNotch" {
            return 1;
        }
        // SAFETY: the place for the handle, which lives through the enumeration.
        unsafe { *(found as *mut HWND) = window };
        0
    }
    let mut found: HWND = std::ptr::null_mut();
    if !glass.is_null() {
        // SAFETY: a window that may be gone gives no thread; the callback writes into `found` only during this call.
        unsafe {
            let thread = GetWindowThreadProcessId(glass, std::ptr::null_mut());
            EnumThreadWindows(thread, Some(each), (&raw mut found) as LPARAM);
        }
    }
    found
}

/// Whether clicks pass through `window`, a layered one, to what is behind it.
fn click_through(window: HWND, on: bool) {
    if window.is_null() {
        return;
    }
    // SAFETY: a window that may be gone, which these answer; only this style changes.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        let through = WS_EX_TRANSPARENT as isize;
        let wanted = if on {
            style | through
        } else {
            style & !through
        };
        if wanted != style {
            SetWindowLongPtrW(window, GWL_EXSTYLE, wanted);
        }
    }
}

/// The product name in a program's version information.
fn product_name(path: &str) -> Option<String> {
    let path = wide(path);
    // SAFETY: a nul-terminated path.
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }
    // Words, as what is read of it is.
    let mut info = vec![0u16; size as usize / 2 + 1];
    // SAFETY: a buffer of at least the size asked for.
    if unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, info.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let value = |name: &str| {
        let name = wide(name);
        let (mut at, mut length) = (std::ptr::null_mut(), 0u32);
        // SAFETY: the block just read; the answer points into it.
        let found =
            unsafe { VerQueryValueW(info.as_ptr().cast(), name.as_ptr(), &mut at, &mut length) };
        (found != 0 && !at.is_null()).then_some((at as *const u16, length as usize))
    };
    let (translation, bytes) = value(r"\VarFileInfo\Translation")?;
    if bytes < 4 {
        return None;
    }
    // SAFETY: the language and code page, two words.
    let (language, page) = unsafe { (*translation, *translation.add(1)) };
    let (text, length) = value(&format!(
        r"\StringFileInfo\{language:04x}{page:04x}\ProductName"
    ))?;
    // SAFETY: `length` characters within the block.
    let name = until_nul(unsafe { std::slice::from_raw_parts(text, length) });
    Some(name.trim().to_string()).filter(|name| !name.is_empty())
}
