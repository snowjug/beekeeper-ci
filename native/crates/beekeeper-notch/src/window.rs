// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! The notch window, on a thread of its own: the glass, which is drawn, and over it an almost invisible window that
//! takes the mouse. Frames run only while something moves. The app talks to it through [`Notch`]; what is done on the
//! glass goes back through `beekeeper_core::panel::Panel` and the events.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Sender, SyncSender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::panel::{Action, CityProblem, Page as Data, Panel, Snapshot};
use windows::Win32::Foundation::{
    COLORREF, FILETIME, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, BeginPaint, CreateRoundRectRgn, EndPaint, GetMonitorInfoW, GetStockObject, HBRUSH,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW, MonitorFromRect, MonitorFromWindow,
    PAINTSTRUCT, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Ole::{OleUninitialize, RevokeDragDrop};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetProcessTimes, SetThreadPriority,
    THREAD_PRIORITY_ABOVE_NORMAL,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, ReleaseCapture,
    SendInput, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY,
    VK_BACK, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GWL_STYLE, GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessagePos,
    GetMessageW, GetWindowLongW, GetWindowRect, HWND_TOPMOST, IDC_ARROW, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, KillTimer, LWA_ALPHA, LoadCursorW, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
    SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_CAPTURECHANGED, WM_CHAR,
    WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NULL, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSW, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME, WS_VISIBLE,
};
use windows::core::{HSTRING, PCWSTR, s, w};

use crate::animation::{self, HitId, MotionState, Satellite, Scrive, TransientHudKind};
use crate::backdrop::{BackdropCommand, set_capture_exclusion, spawn_backdrop_worker};
use crate::eventi::{Dove, Tipo};
use crate::lingua::tr;
use crate::renderer::Renderer;
use crate::rim::{self, Rim};
use crate::state::{ActiveTab, AppConfig, AppData, SharedData};
use crate::view::{self, Event, ItemAction, VoiceState};
use crate::{casa, monitors, pile, processi, ripiano, schermi, t3, theme, voice};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_POWERBROADCAST: u32 = 0x0218;
/// The screen refreshed, while frames run.
const WM_FOTOGRAMMA: u32 = WM_APP + 2;
/// Something changed and has to be drawn.
const WM_SVEGLIA: u32 = WM_APP + 3;
/// The settings changed.
const WM_APPLICA: u32 = WM_APP + 4;
/// Open the panel: wparam is 1 + the page's place in `PAGINE`, or 0 for the first.
const WM_APRI: u32 = WM_APP + 5;
const WM_CHIUDI: u32 = WM_APP + 6;
const WM_ESCI: u32 = WM_APP + 7;
/// The timer's text field: 0 takes the keyboard, 1 gives it back.
const WM_SCRIVI: u32 = WM_APP + 8;
/// The panel's shortcut, with `WM_APRI`'s wparam.
const WM_ALTERNA: u32 = WM_APP + 9;
/// Hides it (wparam 1) or shows it again.
const WM_NASCONDI: u32 = WM_APP + 10;
/// Asked by the app's Windows test what the glass does: frames presented (bits 48-63), wakes for a change (32-47) and
/// what moves it (`MotionState::perche`, 0-31).
const WM_CONTA: u32 = WM_APP + 11;

const TIMER_TICK: usize = 2;
/// Only while the pointer pushes the top edge: a click is shorter than a tick and would not be seen.
const TIMER_BORDO: usize = 3;
/// Frames in a row that failed, about five seconds: the app hears that the glass is broken.
const ROTTO: u32 = 300;

#[cfg(test)]
#[path = "scrivania.rs"]
mod scrivania;

static PAGINE: [view::Page; 10] = [
    view::Page::Data(Data::Home),
    view::Page::Data(Data::Controls),
    view::Page::Data(Data::Media),
    view::Page::Data(Data::System),
    view::Page::Data(Data::Timer),
    view::Page::Shelf,
    view::Page::Clipboard,
    view::Page::Agents,
    view::Page::Notifications,
    // The AI limits, in the Agents tab
    view::Page::Data(Data::Agents),
];

/// Per quanto il mouse deve stare fermo sulla pillola prima che si apra. LiquidNotch aspetta 220: un po' meno, so it
/// opens sooner (NOTCH-PARITY G160, B3).
const HOVER_DWELL_MS: u128 = 190;
/// E se accanto c'è qualcosa da cliccare, a cui magari stava andando.
const DWELL_VICINO_MS: u128 = 650;
/// Fermo vuol dire entro questa distanza.
const FERMO: f32 = 7.0;
/// Di quanto sale la finestra per sparire sopra il bordo.
const SALITA: f32 = 64.0;
const LEAVE_GRACE_MS: u128 = 190;

const MENU_IMPOSTAZIONI: usize = 1;
const MENU_FISSA: usize = 2;
const MENU_NASCONDI: usize = 3;
const MENU_ESCI: usize = 4;
const MENU_RIAVVIA: usize = 5;
const MENU_AGGIORNA: usize = 6;

/// Buttons that throw things away: they act when let go on them, so that a slip can be taken back (the original acts
/// as soon as they are pressed, with no way back).
const BUTTANO: [HitId; 4] = [
    HitId::NotifClearAll,
    HitId::PilaVia,
    HitId::RitSvuota,
    HitId::RipSvuota,
];

/// The input window of the process's notch, 0 while there is none.
static COMANDI: AtomicIsize = AtomicIsize::new(0);
/// Its glass window, 0 while there is none.
static VETRO: AtomicIsize = AtomicIsize::new(0);
/// A notch is on: there is one at a time.
static ACCESA: AtomicBool = AtomicBool::new(false);
/// A `WM_SVEGLIA` is queued already.
static SVEGLIATA: AtomicBool = AtomicBool::new(false);
/// A `WM_FOTOGRAMMA` is queued already.
static IN_CODA: AtomicBool = AtomicBool::new(false);

/// Wakes the window to draw what changed, also from the drawing's workers.
pub(crate) fn sveglia() {
    if !SVEGLIATA.swap(true, Ordering::AcqRel) && !manda(WM_SVEGLIA, 0) {
        SVEGLIATA.store(false, Ordering::Release);
    }
}

/// Posts to the window; false when there is none.
fn manda(msg: u32, wparam: usize) -> bool {
    let h = COMANDI.load(Ordering::Acquire);
    h != 0
        && unsafe { PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(wparam), LPARAM(0)) }.is_ok()
}

fn blocca<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The notch, from any thread. Every call returns at once.
#[derive(Clone)]
pub struct Notch {
    shared: Arc<Shared>,
}

struct Shared {
    data: SharedData,
    panel: Arc<dyn Panel>,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    /// Notifications already looked at here.
    seen: Mutex<HashSet<u64>>,
    /// A length set on the timer that the app has not started yet.
    durata: Mutex<Option<u32>>,
    /// The last snapshot drawn: the same again needs no new frame. Forgotten at a click or a wheel, which change what
    /// shows on their own.
    ultimo: Mutex<Option<Snapshot>>,
    /// What fills the screen is a game.
    gioco: AtomicBool,
    /// He hid it ("Hide", or `Notch::hide`).
    hidden: AtomicBool,
    /// It is awake: the screen's sides turn to glass.
    rim: AtomicBool,
    /// Its first picture is on the screen.
    drawn: AtomicBool,
}

/// Shows the notch. The process has one at a time. Returns as soon as its windows are there, as the app waits for it
/// while it starts: the glass is drawn a moment later (its shader compiles on its thread), and [`Event::Broken`] says
/// that it cannot be.
pub fn start(
    panel: Arc<dyn Panel>,
    events: Arc<dyn Fn(Event) + Send + Sync>,
) -> std::io::Result<Notch> {
    if ACCESA.swap(true, Ordering::AcqRel) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "the notch is on already",
        ));
    }
    let mut data = AppData::default();
    crate::feed::config(&mut data, view::Config::default());
    (data.clock_hhmm, data.date_short) = monitors::read_clock();
    let shared = Arc::new(Shared {
        data: Arc::new(Mutex::new(data)),
        panel,
        events,
        seen: Default::default(),
        durata: Default::default(),
        ultimo: Default::default(),
        gioco: Default::default(),
        hidden: Default::default(),
        rim: Default::default(),
        drawn: Default::default(),
    });
    let (pronta, esito) = mpsc::sync_channel(1);
    let filo = shared.clone();
    let avvio = thread::Builder::new().name("notch".into()).spawn(move || {
        let _spento = Spento;
        corri(filo, pronta);
    });
    if let Err(e) = avvio {
        ACCESA.store(false, Ordering::Release);
        return Err(e);
    }
    esito
        .recv()
        .map_err(|_| std::io::Error::other("the notch stopped while starting"))??;
    Ok(Notch { shared })
}

/// The notch's thread ended, however it did: another may start.
struct Spento;

impl Drop for Spento {
    fn drop(&mut self) {
        COMANDI.store(0, Ordering::Release);
        VETRO.store(0, Ordering::Release);
        ACCESA.store(false, Ordering::Release);
    }
}

impl Notch {
    /// The voice, as the bar has it now.
    pub fn voice(&self, voice: view::Voice) {
        self.metti(|d| crate::feed::voice(d, voice));
    }

    /// How loud the microphone or the speech is, 0..=1; about 25 times a second.
    pub fn level(&self, level: f32) {
        self.metti(|d| crate::feed::level(d, level));
    }

    /// Whether what fills the screen is a game, as the app knows. Over a game the glass lets the clicks through, does
    /// not come at a push on the top edge and takes no live picture; over anything else full screen it can be used.
    pub fn game(&self, game: bool) {
        self.shared.gioco.store(game, Ordering::Relaxed);
        sveglia();
    }

    /// What the panel's pages show.
    pub fn panel(&self, snapshot: Snapshot) {
        {
            let mut ultimo = blocca(&self.shared.ultimo);
            if ultimo.as_ref() == Some(&snapshot) {
                return;
            }
            *ultimo = Some(snapshot.clone());
        }
        let timer = &snapshot.timer;
        // Not counting, nor paused part way (a countdown that ended is neither): a length chosen here stays shown.
        let fermo = !timer.running
            && (timer.remaining_secs == 0 || timer.remaining_secs >= timer.total_secs);
        self.metti(|d| {
            let label = d.timer.etichetta.clone();
            crate::feed::panel(d, snapshot);
            // A length set on the timer stays until the app runs it, without the last one's name
            let mut durata = blocca(&self.shared.durata);
            match *durata {
                Some(s) if fermo => {
                    (
                        d.timer.total_secs,
                        d.timer.remaining_secs,
                        d.timer.etichetta,
                    ) = (s, s, label)
                }
                _ => *durata = None,
            }
        });
    }

    /// The settings.
    pub fn config(&self, config: view::Config) {
        self.metti(|d| crate::feed::config(d, config));
        manda(WM_APPLICA, 0);
    }

    /// A drop-down under the pill.
    pub fn alert(&self, alert: view::Alert) {
        self.metti(|d| crate::feed::alert(d, alert));
    }

    /// The notifications, newest first.
    pub fn notifications(&self, mut items: Vec<view::Notification>) {
        {
            let mut seen = blocca(&self.shared.seen);
            seen.retain(|id| items.iter().any(|n| n.id == *id));
            items
                .iter_mut()
                .for_each(|n| n.read |= seen.contains(&n.id));
        }
        self.metti(|d| crate::feed::notifications(d, items));
    }

    /// The files on the shelf.
    pub fn shelf(&self, items: Vec<view::ShelfItem>) {
        self.metti(|d| crate::feed::shelf(d, items));
    }

    /// The clipboard history.
    pub fn clipboard(&self, items: Vec<view::Clip>) {
        self.metti(|d| crate::feed::clipboard(d, items));
    }

    /// The AI agents.
    pub fn agents(&self, agents: Vec<view::Agent>) {
        self.metti(|d| crate::feed::agents(d, agents));
    }

    /// How much of their limits is used (the Agents page and the pill's ring).
    pub fn usage(&self, agents: Vec<view::Usage>) {
        self.metti(|d| crate::feed::usage(d, agents));
    }

    /// Who uses the microphone and the camera.
    pub fn in_use(&self, in_use: view::InUse) {
        self.metti(|d| crate::feed::in_use(d, in_use));
    }

    /// A newer version of the app, when there is one: the panel's gear gets a dot.
    pub fn update(&self, version: Option<String>) {
        self.metti(|d| crate::feed::update(d, version));
    }

    /// Opens the panel at `page`, or at its first.
    pub fn open(&self, page: Option<view::Page>) {
        let n = page
            .and_then(|p| PAGINE.iter().position(|x| *x == p))
            .map_or(0, |i| i + 1);
        manda(WM_APRI, n);
    }

    /// Closes the panel, also when it was kept open.
    pub fn close(&self) {
        manda(WM_CHIUDI, 0);
    }

    /// The panel's shortcut: closes it when it shows `page` already (or anything, for None), else opens it there.
    pub fn toggle(&self, page: Option<view::Page>) {
        let n = page
            .and_then(|p| PAGINE.iter().position(|x| *x == p))
            .map_or(0, |i| i + 1);
        manda(WM_ALTERNA, n);
    }

    /// Off the screen until `show`, the panel's shortcut or `open`.
    pub fn hide(&self) {
        manda(WM_NASCONDI, 1);
    }

    pub fn show(&self) {
        manda(WM_NASCONDI, 0);
    }

    /// Whether he hid it, for a "Show" or "Hide" entry.
    pub fn hidden(&self) -> bool {
        self.shared.hidden.load(Ordering::Relaxed)
    }

    /// Whether its first picture is on the screen, which the app waits for before it loads what would hold it back.
    pub fn drawn(&self) -> bool {
        self.shared.drawn.load(Ordering::Acquire)
    }

    /// "Hey Beekeeper": the screen's sides turn to glass, which stays until what was said is answered.
    pub fn rim(&self, on: bool) {
        self.shared.rim.store(on, Ordering::Relaxed);
        sveglia();
    }

    /// The glass's window (its monitor is the notch's), 0 once it is gone.
    pub fn window(&self) -> isize {
        VETRO.load(Ordering::Acquire)
    }

    /// Takes the window off the screen and ends its thread.
    pub fn quit(&self) {
        manda(WM_ESCI, 0);
    }

    fn metti(&self, f: impl FnOnce(&mut AppData)) {
        f(&mut blocca(&self.shared.data));
        sveglia();
    }
}

/// What goes back to the app.
enum Uscita {
    Azione(Action),
    Evento(Event),
    Pagina(Option<Data>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    Notifica,
    Anello,
    CcVolume,
    MediaVolume,
    Brightness,
    MicVolume,
    AppVolume(usize, u32),
    Scrubber,
}

/// Una notifica premuta: da dove, e quanto corre il mouse.
struct Tirata {
    id: u64,
    da: f32,
    mossa: bool,
    ultimo: f32,
    quando: Instant,
    al_secondo: f32,
}

impl Tirata {
    /// Follows the pointer, smoothing how fast it goes.
    fn segui(&mut self, x: f32) {
        let dt = self.quando.elapsed().as_secs_f32();
        if dt > 0.012 {
            self.al_secondo += ((x - self.ultimo) / dt - self.al_secondo) * 0.5;
            (self.ultimo, self.quando) = (x, Instant::now());
        }
    }

    /// The flick it is let go with: none once held still for 90 ms.
    fn lancio(&self) -> f32 {
        if self.quando.elapsed().as_millis() > 90 {
            0.0
        } else {
            self.al_secondo
        }
    }
}

/// Out over something full screen, called by the voice or the top edge; it goes back when no one uses it.
#[derive(Clone, Copy, Default)]
struct Chiamato {
    /// Ticks since anyone used it.
    fermo: u8,
    /// Closed on purpose: no waiting.
    basta: bool,
}

enum Tasto {
    Esc,
    Invio,
    Cancella { parola: bool },
    Lettera(char),
}

struct UiState {
    /// Takes the mouse.
    hwnd: HWND,
    /// Shows the picture; clicks go through it.
    vetro: HWND,
    win_x: i32,
    win_y: i32,
    renderer: Renderer,
    motion: MotionState,
    data: SharedData,
    shared: Arc<Shared>,
    uscite: Vec<Uscita>,
    metronomo: Metronomo,
    /// The live glass's thread, while the setting is on.
    sfondo: Option<Sender<BackdropCommand>>,
    sfondo_attivo: bool,
    in_vigore: AppConfig,
    tab: ActiveTab,
    notif_panel_open: bool,
    mixer_open: bool,
    /// The size changed: the panel stays open a moment to show it.
    anteprima: Option<Instant>,
    /// Ticks with the pointer on another screen.
    altrove: u8,
    /// Minutes chosen so far on the timer's ring.
    minuti_prima: Option<u32>,
    /// The city typed last, which comes back in the field when it could not be saved.
    citta_scritta: String,
    /// The alert that was clicked, and when: the page that the app then opens shows what it is about.
    alla_pagina: Option<(Tipo, Instant)>,
    last_mouse_dip: (f32, f32),
    last_present: Instant,
    cursor_inside: bool,
    hover_dwell_since: Option<Instant>,
    /// Where the pointer stopped, since the dwell counts.
    fermo: (f32, f32),
    /// Where the pointer was when the wheel turned over the closed pill: it opens only once the pointer moves on, as
    /// the volume bar resizes the window, which sends a move of its own.
    girato: Option<(f32, f32)>,
    /// After a click on a bubble or an alert the panel stays closed until the pointer leaves.
    dalla_bolla: Option<(POINT, Instant)>,
    leave_grace_since: Option<Instant>,
    /// After files are let go on it, it stays open at least until then.
    tenuto_fino: Option<Instant>,
    expanded_hover: bool,
    /// Hidden from the menu, until `open` or the voice.
    user_hidden: bool,
    /// Something full screen is in front: only alerts come down.
    in_gioco: bool,
    /// Not a game: stepped aside for a window, as the settings ask.
    via: bool,
    /// There is a window to step aside for, and for how many looks it has seemed otherwise.
    ingombro: (bool, u8),
    chiamato: Option<Chiamato>,
    /// Ticks pushing against the top edge; `u8::MAX`: just sent away, it has to leave first.
    spinge: u8,
    fullscreen_hidden: bool,
    visibile: bool,
    /// The input window is shown with the glass (not over a game).
    clic: bool,
    anim_timer_on: bool,
    /// Refreshes skipped between two frames.
    lento: u8,
    saltati: u8,
    area: RECT,
    hovered_hit: Option<HitId>,
    drag_mode: DragMode,
    tirata: Option<Tirata>,
    /// A shelf file pressed: moved, it is dragged out; let go, it is a click.
    presa: Option<(HitId, f32, f32)>,
    /// A pressed button of `BUTTANO`: it acts when let go on it.
    armato: Option<HitId>,
    /// The tab to restore if a drag leaves without dropping.
    tab_prima: Option<ActiveTab>,
    vol_override: Option<f32>,
    bright_override: Option<f32>,
    mic_override: Option<f32>,
    app_vol_override: Option<(u32, f32)>,
    scrub_override: Option<f32>,
    last_affinity_reset_seq: u64,
    affinity_reset_attempts: u8,
    /// The voice has the glass.
    voce: bool,
    menu_aperto: bool,
    /// The last page told to `Panel::showing`.
    pagina: Option<Data>,
    /// The list or page of the app's own that shows (`Event::Opened`).
    vista: Option<view::Page>,
    /// The panel shows (`Event::Shown`).
    mostrato: bool,
    /// A touchpad scrolls in fractions of a notch: what is not a whole tile yet.
    resto: f32,
    /// The full screen window on our monitor that hides it, kept while the focus is on another screen.
    coperto: Option<HWND>,
    /// The glass round the screen's sides, while it can be shown.
    bordo: Option<Rim>,
    /// It is on, and stays on while what was said is answered.
    bordo_tiene: bool,
    /// What the backdrop worker was last asked to look at for it.
    bordo_chiesto: Option<rim::Spec>,
    /// Frames presented and wakes for a change, for `WM_CONTA`.
    presentati: u16,
    svegliate: u16,
    #[cfg(test)]
    speed: Speed,
}

/// How fast it answered, for the desktop test.
#[cfg(test)]
#[derive(Clone, Copy, Default)]
struct Speed {
    /// When the pointer was seen to come over it, when resting there opened the panel, when a frame of it was first on
    /// screen, and when it had grown.
    seen: Option<Instant>,
    opened: Option<Instant>,
    shown: Option<Instant>,
    grown: Option<Instant>,
    /// Frames drawn, and the time that drawing them took.
    frames: u32,
    drawing: Duration,
    longest: Duration,
    /// Times the input window was moved.
    moves: u32,
    /// Its width, and how far the panel had grown, when it first moved after opening.
    first: Option<(i32, f32)>,
}

#[cfg(test)]
impl Speed {
    fn drew(&mut self, took: Duration, expand: f32) {
        self.frames += 1;
        self.drawing += took;
        self.longest = self.longest.max(took);
        if self.opened.is_some() {
            let now = Instant::now();
            self.shown.get_or_insert(now);
            if expand >= 0.99 {
                self.grown.get_or_insert(now);
            }
        }
    }
}

thread_local! {
    static UI: RefCell<Option<UiState>> = const { RefCell::new(None) };
    /// Who had the keyboard before the timer's field took it.
    static PRIMA: Cell<isize> = const { Cell::new(0) };
}

fn con_ui<R>(f: impl FnOnce(&mut UiState) -> R) -> Option<R> {
    UI.with(|c| c.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

/// Hands the app what happened, with the window's state free: it may call back at once.
fn consegna() {
    let Some((shared, uscite)) = con_ui(|ui| (ui.shared.clone(), std::mem::take(&mut ui.uscite)))
    else {
        return;
    };
    for u in uscite {
        match u {
            Uscita::Azione(a) => shared.panel.act(a),
            Uscita::Evento(e) => (shared.events)(e),
            Uscita::Pagina(p) => shared.panel.showing(p),
        }
    }
}

/// The window's thread, until `quit`.
fn corri(shared: Arc<Shared>, pronta: SyncSender<std::io::Result<()>>) {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let (hwnd, vetro) = match finestre() {
        Ok(finestre) => finestre,
        Err(errore) => {
            let _ = pronta.send(Err(errore.into()));
            return;
        }
    };
    // Reachable at once: what is posted now waits for the loop below
    SVEGLIATA.store(false, Ordering::Release);
    IN_CODA.store(false, Ordering::Release);
    COMANDI.store(hwnd.0 as isize, Ordering::Release);
    VETRO.store(vetro.0 as isize, Ordering::Release);
    let _ = pronta.send(Ok(()));
    let eventi = shared.events.clone();
    if let Err(errore) = crea(shared, hwnd, vetro) {
        eprintln!("The notch could not be drawn: {errore}");
        beekeeper_core::panel::log::why("glass", &format!("it could not be drawn: {errore}"));
        eventi(Event::Broken);
        return;
    }
    consegna();
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // What the window holds goes with its thread
        UI.with(|c| c.borrow_mut().take());
        OleUninitialize();
    }
}

fn crea(shared: Arc<Shared>, hwnd: HWND, vetro: HWND) -> windows::core::Result<()> {
    let began = Instant::now();
    // Before Direct3D: a driver may set up COM on this thread its own way, and then OLE refuses drag and drop
    ripiano::registra(hwnd, |t| {
        let prende = con_ui(|ui| ui.trascina(t)).unwrap_or(false);
        consegna();
        prende
    });
    let config = blocca(&shared.data).config.clone();
    let (dove, dpi) = schermi::prendi(&scelta_schermo(&config.schermo));
    aggiorna_periodo();
    let graphics = Instant::now();
    let mut renderer = Renderer::new(dpi, config.scala_pillola, config.scala)?;
    let graphics = graphics.elapsed();
    let (pw, ph) = renderer.phys_size();
    let (win_x, win_y) = (in_mezzo(dove, pw), dove.top);
    unsafe {
        let _ = SetWindowPos(
            vetro,
            Some(HWND_TOPMOST),
            win_x,
            win_y,
            pw,
            ph,
            SWP_NOACTIVATE,
        );
    }
    renderer.collega(vetro)?;
    // Out of the picture that the live glass takes of what is behind it
    set_capture_exclusion(vetro, !config.capturable);
    let mut ui = UiState {
        hwnd,
        vetro,
        win_x,
        win_y,
        renderer,
        motion: MotionState::new(),
        data: shared.data.clone(),
        shared,
        uscite: Vec::new(),
        metronomo: Metronomo::avvia(hwnd),
        sfondo: None,
        sfondo_attivo: false,
        in_vigore: config,
        tab: ActiveTab::default(),
        notif_panel_open: false,
        mixer_open: false,
        anteprima: None,
        altrove: 0,
        minuti_prima: None,
        citta_scritta: String::new(),
        alla_pagina: None,
        last_mouse_dip: (0.0, 0.0),
        last_present: Instant::now(),
        cursor_inside: false,
        hover_dwell_since: None,
        fermo: (0.0, 0.0),
        girato: None,
        dalla_bolla: None,
        leave_grace_since: None,
        tenuto_fino: None,
        expanded_hover: false,
        user_hidden: false,
        in_gioco: false,
        via: false,
        ingombro: (false, 0),
        chiamato: None,
        spinge: 0,
        fullscreen_hidden: false,
        visibile: true,
        clic: true,
        anim_timer_on: false,
        lento: 0,
        saltati: 0,
        area: RECT::default(),
        hovered_hit: None,
        drag_mode: DragMode::None,
        tirata: None,
        presa: None,
        armato: None,
        tab_prima: None,
        vol_override: None,
        bright_override: None,
        mic_override: None,
        app_vol_override: None,
        scrub_override: None,
        last_affinity_reset_seq: 0,
        affinity_reset_attempts: 0,
        voce: false,
        menu_aperto: false,
        pagina: None,
        vista: None,
        mostrato: false,
        resto: 0.0,
        coperto: None,
        bordo: None,
        bordo_tiene: false,
        bordo_chiesto: None,
        presentati: 0,
        svegliate: 0,
        #[cfg(test)]
        speed: Speed::default(),
    };
    risparmia_a_batteria();
    ui.applica();
    ui.tick_and_present();
    ui.shared.drawn.store(true, Ordering::Release);
    // Where a start was slow, this says in which part
    beekeeper_core::panel::log::why(
        "glass start",
        &format!(
            "drawn {} ms after its windows, {} ms of them for the graphics, {} ms after Beekeeper started",
            began.elapsed().as_millis(),
            graphics.as_millis(),
            da_quando_parte().map_or_else(|| "?".into(), |d| d.as_millis().to_string()),
        ),
    );
    // Made now, so that it is there at once when asked
    ui.bordo = ui.nuovo_bordo();
    UI.with(|c| *c.borrow_mut() = Some(ui));
    unsafe { SetTimer(Some(hwnd), TIMER_TICK, 180, None) };
    Ok(())
}

/// How long ago this process started.
fn da_quando_parte() -> Option<Duration> {
    let mut times = [FILETIME::default(); 4];
    let [made, ended, kernel, user] = &mut times;
    // SAFETY: four places for the times of this process.
    unsafe { GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user) }.ok()?;
    // SAFETY: no pointers.
    let now = unsafe { GetSystemTimeAsFileTime() };
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Some(Duration::from_nanos(
        ticks(now).saturating_sub(ticks(times[0])) * 100,
    ))
}

/// The input window, almost transparent so that it still takes the mouse, and the glass that shows the picture.
fn finestre() -> windows::core::Result<(HWND, HWND)> {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        let classe = w!("BeekeeperNotch");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: classe,
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        });
        let stile = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            stile,
            classe,
            w!("Beekeeper"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hinst),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA)?;
        let classe = w!("BeekeeperNotchGlass");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc_vetro),
            hInstance: hinst,
            lpszClassName: classe,
            ..Default::default()
        });
        let stile = stile | WS_EX_TRANSPARENT;
        let vetro = CreateWindowExW(
            stile,
            classe,
            w!("Beekeeper"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hinst),
            None,
        )?;
        Ok((hwnd, vetro))
    }
}

unsafe extern "system" fn proc_vetro(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let r = messaggio(hwnd, msg, wparam, lparam);
        consegna();
        r
    }))
    .unwrap_or_else(|panic| {
        // It may not cross into Windows: the notch goes on, and notch.log says that something failed
        beekeeper_core::panel::log::why("window", &what_failed(&*panic));
        LRESULT(0)
    })
}

/// A panic's message up to its first colon, after which it may hold what was on the screen.
fn what_failed(panic: &(dyn std::any::Any + Send)) -> String {
    let said = panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("a panic");
    said.split(':').next().unwrap_or(said).to_string()
}

fn messaggio(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => unsafe {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            con_ui(UiState::tick_and_present);
            let _ = EndPaint(hwnd, &ps);
        },
        WM_MOUSEMOVE => muovi(hwnd),
        WM_MOUSELEAVE => {
            con_ui(UiState::uscito);
        }
        WM_LBUTTONDOWN => {
            // Capture with the state free: it sends messages back
            if con_ui(UiState::premi) == Some(true) {
                unsafe { SetCapture(hwnd) };
            }
        }
        WM_LBUTTONUP => {
            if con_ui(UiState::rilascia) == Some(true) {
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
        }
        // Sent too when this window takes the capture it already holds, which is no loss
        WM_CAPTURECHANGED if lparam.0 != hwnd.0 as isize => {
            con_ui(UiState::interrompi);
        }
        WM_MOUSEWHEEL => {
            let tacche = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as f32 / 120.0;
            if tacche != 0.0 {
                con_ui(|ui| ui.rotella(tacche));
            }
        }
        WM_RBUTTONUP => menu(hwnd),
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            con_ui(UiState::riposiziona);
        }
        WM_POWERBROADCAST => {
            risparmia_a_batteria();
            return LRESULT(1);
        }
        WM_FOTOGRAMMA => {
            con_ui(|ui| {
                if ui.anim_timer_on {
                    ui.battito();
                }
            });
            // Let go only once the frame is drawn: let go before, a frame that took longer than a refresh found the
            // next one already queued, and queued messages go before the mouse and the timers, which then waited for
            // the animation to end.
            IN_CODA.store(false, Ordering::Release);
        }
        WM_SVEGLIA => {
            SVEGLIATA.store(false, Ordering::Release);
            con_ui(|ui| {
                ui.svegliate = ui.svegliate.wrapping_add(1);
                ui.cambiato();
            });
        }
        WM_CONTA => {
            let fa = con_ui(|ui| {
                let moto = ui.motion.perche(&blocca(&ui.data));
                (u64::from(ui.presentati) << 48)
                    | (u64::from(ui.svegliate) << 32)
                    | u64::from(moto)
            });
            return LRESULT(fa.unwrap_or(0) as isize);
        }
        WM_APPLICA => {
            con_ui(UiState::applica);
        }
        WM_APRI => {
            let pagina = wparam.0.checked_sub(1).and_then(|i| PAGINE.get(i)).copied();
            con_ui(|ui| ui.apri(pagina));
        }
        WM_CHIUDI => {
            con_ui(UiState::chiudi);
        }
        WM_ALTERNA => {
            let pagina = wparam.0.checked_sub(1).and_then(|i| PAGINE.get(i)).copied();
            con_ui(|ui| ui.alterna(pagina));
        }
        WM_NASCONDI => {
            con_ui(|ui| {
                ui.user_hidden = wparam.0 == 1;
                ui.aggiorna_visibilita();
                ui.ensure_anim_timer();
            });
        }
        WM_TIMER if wparam.0 == TIMER_TICK => {
            con_ui(UiState::occhiata);
        }
        WM_TIMER if wparam.0 == TIMER_BORDO => {
            con_ui(|ui| {
                if (1..u8::MAX).contains(&ui.spinge) && schermi::preme() {
                    ui.spinge = u8::MAX;
                }
                if !(1..u8::MAX).contains(&ui.spinge) {
                    let _ = unsafe { KillTimer(Some(ui.hwnd), TIMER_BORDO) };
                }
            });
        }
        WM_SCRIVI => scrivi(hwnd, wparam.0 == 0),
        WM_KILLFOCUS => {
            con_ui(UiState::perso_il_fuoco);
        }
        WM_KEYDOWN => {
            let tasto = match VIRTUAL_KEY(wparam.0 as u16) {
                VK_ESCAPE => Some(Tasto::Esc),
                VK_RETURN => Some(Tasto::Invio),
                VK_BACK => Some(Tasto::Cancella {
                    parola: unsafe { GetKeyState(VK_CONTROL.0.into()) } < 0,
                }),
                _ => None,
            };
            if let Some(t) = tasto {
                con_ui(|ui| {
                    if ui.motion.scrive.is_none() && matches!(t, Tasto::Esc) {
                        ui.basta();
                    } else {
                        ui.tasto(t);
                    }
                });
            }
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wparam.0 as u32).filter(|c| !c.is_control()) {
                con_ui(|ui| ui.tasto(Tasto::Lettera(c)));
            }
        }
        WM_ESCI => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        // Alt+F4 while it has the keyboard must not close it
        WM_CLOSE => {}
        WM_DESTROY => {
            con_ui(UiState::spegni);
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

/// The mouse moved over the input window.
fn muovi(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut tme);
    }
    // A shelf file pressed and moved goes out; the state stays free, the drag can last
    if let Some(voci) = con_ui(UiState::da_portare_fuori).flatten() {
        unsafe {
            let _ = ReleaseCapture();
        }
        trascina_fuori(hwnd, voci);
        return;
    }
    con_ui(UiState::mosso);
}

/// Drags shelf files to another program; what it takes leaves the shelf.
fn trascina_fuori(hwnd: HWND, voci: Vec<ripiano::Voce>) {
    if voci.is_empty() {
        return;
    }
    if ripiano::porta_fuori(hwnd, &voci) {
        con_ui(|ui| {
            voci.iter()
                .for_each(|v| ui.evento(Event::Shelf(v.id, ItemAction::Remove)))
        });
        return;
    }
    // Explorer answers "nothing" when it moves, and moves in its own time: look later whether the files went
    let Some(events) = con_ui(|ui| ui.shared.events.clone()) else {
        return;
    };
    thread::spawn(move || {
        let mut resta = voci;
        for ms in [150, 1200, 5000, 20000] {
            thread::sleep(Duration::from_millis(ms));
            resta.retain(|v| {
                let via = sparito(Path::new(&v.percorso));
                if via {
                    events(Event::Shelf(v.id, ItemAction::Remove));
                }
                !via
            });
        }
    });
}

/// Gone, not just on a drive that was unplugged.
fn sparito(p: &Path) -> bool {
    !p.exists() && p.ancestors().last().is_some_and(Path::exists)
}

/// The timer's field is the only thing that takes the keyboard, and it is handed back after.
fn scrivi(hwnd: HWND, prendi: bool) {
    unsafe {
        let davanti = GetForegroundWindow();
        if prendi {
            if davanti != hwnd {
                PRIMA.set(davanti.0 as isize);
                let _ = SetForegroundWindow(hwnd);
            }
            let _ = SetFocus(Some(hwnd));
            if GetForegroundWindow() != hwnd {
                con_ui(UiState::smetti_di_scrivere);
            }
        } else {
            let prima = PRIMA.take();
            if davanti == hwnd && prima != 0 {
                let _ = SetForegroundWindow(HWND(prima as *mut _));
            }
        }
    }
}

/// The right-click menu. Windows closes it on a click elsewhere only for the window in front: the notch is that for
/// the menu's time, then the window that was gets the keyboard back.
fn menu(hwnd: HWND) {
    let Some((fissato, nuova)) = con_ui(|ui| {
        ui.menu_aperto = true;
        let d = blocca(&ui.data);
        (
            d.config.pinned,
            d.novita.uscita.as_ref().map(|u| u.versione.clone()),
        )
    }) else {
        return;
    };
    let scelta = mostra_menu(hwnd, fissato, nuova.as_deref());
    con_ui(|ui| {
        ui.menu_aperto = false;
        match scelta as usize {
            MENU_IMPOSTAZIONI => {
                ui.expanded_hover = false;
                ui.evento(Event::Settings);
            }
            MENU_FISSA => ui.fissa(),
            MENU_NASCONDI => {
                ui.user_hidden = true;
                ui.aggiorna_visibilita();
            }
            MENU_AGGIORNA => ui.evento(Event::Update),
            MENU_RIAVVIA => ui.evento(Event::Restart),
            MENU_ESCI => ui.evento(Event::Quit),
            _ => {}
        }
        ui.ensure_anim_timer();
    });
}

fn mostra_menu(hwnd: HWND, fissato: bool, nuova: Option<&str>) -> i32 {
    unsafe {
        let Ok(m) = CreatePopupMenu() else {
            return 0;
        };
        if let Some(v) = nuova {
            let voce = HSTRING::from(format!("Update to {v}…"));
            let _ = AppendMenuW(m, MF_STRING, MENU_AGGIORNA, &voce);
        }
        let _ = AppendMenuW(m, MF_STRING, MENU_IMPOSTAZIONI, w!("Settings"));
        let spunta = if fissato {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(m, spunta, MENU_FISSA, w!("Keep open"));
        let _ = AppendMenuW(m, MF_STRING, MENU_NASCONDI, w!("Hide"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(m, MF_STRING, MENU_RIAVVIA, w!("Restart Beekeeper"));
        let _ = AppendMenuW(m, MF_STRING, MENU_ESCI, w!("Quit"));
        let prima = GetForegroundWindow();
        let _ = SetForegroundWindow(hwnd);
        let p = cursore();
        let scelta = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(m);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        if GetForegroundWindow() == hwnd && !prima.is_invalid() {
            let _ = SetForegroundWindow(prima);
        }
        scelta
    }
}

/// A `WM_FOTOGRAMMA` at every refresh of the screen while frames run, never more than one queued.
struct Metronomo {
    stato: Arc<(Mutex<Battiti>, Condvar)>,
}

#[derive(Default)]
struct Battiti {
    corre: bool,
    fine: bool,
}

impl Metronomo {
    fn avvia(hwnd: HWND) -> Self {
        let stato = Arc::new((Mutex::new(Battiti::default()), Condvar::new()));
        let (s, h) = (stato.clone(), hwnd.0 as isize);
        thread::spawn(move || {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
            }
            let orologio = orologio_del_compositore();
            let mut subito = 0u32;
            loop {
                {
                    let mut g = blocca(&s.0);
                    while !g.corre && !g.fine {
                        g = s.1.wait(g).unwrap_or_else(PoisonError::into_inner);
                    }
                    if g.fine {
                        return;
                    }
                }
                let from = Instant::now();
                let ok = match orologio {
                    Some(attendi) => unsafe { attendi(0, std::ptr::null(), 100) == 0 },
                    None => unsafe { DwmFlush() }.is_ok(),
                };
                // A clock that answers at once every time (a virtual screen) would spin a core and keep a frame
                // always queued ahead of the mouse and the timers: then pace by hand
                subito = if from.elapsed() < Duration::from_millis(1) {
                    subito.saturating_add(1)
                } else {
                    0
                };
                if !ok || subito > 8 {
                    thread::sleep(Duration::from_millis(4));
                }
                if !IN_CODA.swap(true, Ordering::AcqRel) {
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(h as *mut _)),
                            WM_FOTOGRAMMA,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            }
        });
        Metronomo { stato }
    }

    fn corri(&self, corre: bool) {
        blocca(&self.stato.0).corre = corre;
        self.stato.1.notify_one();
    }
}

impl Drop for Metronomo {
    fn drop(&mut self) {
        blocca(&self.stato.0).fine = true;
        self.stato.1.notify_one();
    }
}

type Attendi = unsafe extern "system" fn(u32, *const HANDLE, u32) -> u32;

/// `DCompositionWaitForCompositorClock` is only on Windows 11: looked up by hand, or Windows 10 would not start.
fn orologio_del_compositore() -> Option<Attendi> {
    unsafe {
        // From System32 only: a DLL beside the app is not ours to run
        let dcomp = LoadLibraryExW(w!("dcomp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let f = GetProcAddress(dcomp, s!("DCompositionWaitForCompositorClock"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            Attendi,
        >(f))
    }
}

impl UiState {
    fn evento(&mut self, e: Event) {
        self.uscite.push(Uscita::Evento(e));
    }

    /// Sends an action, showing it at once; the next snapshot has the truth.
    fn agisci(&mut self, a: Action) {
        *blocca(&self.shared.ultimo) = None;
        rifletti(&mut blocca(&self.data), &a);
        self.uscite.push(Uscita::Azione(a));
    }

    // ── Voice ────────────────────────────────────────────────────────────────

    /// The voice comes and goes. Coming, it takes the glass: the panel closes and a hidden glass comes out.
    fn segui_voce(&mut self) {
        let attiva = voice::attiva(&blocca(&self.data));
        if attiva == self.voce {
            return;
        }
        self.voce = attiva;
        if attiva {
            (self.expanded_hover, self.notif_panel_open, self.anteprima) = (false, false, None);
            (self.hover_dwell_since, self.leave_grace_since) = (None, None);
            self.smetti_di_scrivere();
            if self.fullscreen_hidden || self.in_gioco {
                self.vieni();
            }
        }
        self.ensure_anim_timer();
    }

    /// The voice's own buttons.
    fn premi_voce(&mut self, id: HitId, x: f32, y: f32) {
        let evento = {
            let g = blocca(&self.data);
            let v = &g.voce;
            if let Some(i) = HitId::RISPOSTA.iter().position(|h| *h == id) {
                v.answer
                    .as_ref()
                    .and_then(|a| a.buttons.get(i))
                    .map(|b| Event::Button(b.id.clone()))
            } else {
                match id {
                    HitId::NotaTasto => v
                        .notice
                        .as_ref()
                        .and_then(|n| n.button.as_ref())
                        .map(|b| Event::Button(b.id.clone())),
                    HitId::Chiudi => Some(Event::Cancel),
                    HitId::Microfono => Some(Event::Listen),
                    _ => None,
                }
            }
        };
        if let Some(e) = evento {
            self.motion.trigger_press(id, x, y);
            self.evento(e);
            self.ensure_anim_timer();
            self.tick_and_present();
        }
    }

    // ── Visibility and frames ────────────────────────────────────────────────

    /// Out of sight: hidden from the menu, or behind something full screen. The voice shows anyway.
    fn nascosto(&self) -> bool {
        self.fullscreen_hidden || self.user_hidden && !self.voce && self.motion.voce_t.pos < 0.01
    }

    /// Shows or hides the windows as the state asks.
    fn aggiorna_visibilita(&mut self) {
        if self.shared.hidden.swap(self.user_hidden, Ordering::Relaxed) != self.user_hidden {
            self.evento(Event::Hidden(self.user_hidden));
        }
        let visibile = !self.nascosto();
        // An alert over a game shows, but the clicks stay the game's; rising out of a window's way they are the window's
        // at once
        let clic = !(self.in_gioco
            && if self.via {
                self.motion.hud_remaining <= 0.0
            } else {
                self.gioco()
            });
        if visibile == self.visibile {
            if visibile && clic != self.clic {
                self.clic = clic;
                let come = if clic { SW_SHOWNOACTIVATE } else { SW_HIDE };
                unsafe {
                    let _ = ShowWindow(self.hwnd, come);
                }
            }
            self.sync_backdrop();
            return;
        }
        self.visibile = visibile;
        self.clic = clic;
        let escludi = !blocca(&self.data).config.capturable;
        if visibile {
            self.sync_backdrop();
            // Drawn before it shows, or the last picture flashes
            self.motion.reset_clock();
            self.tick_and_present();
            mostra(self.hwnd, self.vetro, true, escludi, clic);
            self.manda_sfondo(BackdropCommand::Refresh);
            self.ensure_anim_timer();
        } else {
            self.smetti_di_scrivere();
            self.interrompi();
            mostra(self.hwnd, self.vetro, false, escludi, false);
            self.sync_backdrop();
            self.stop_anim_timer_if_idle(false);
            self.mostra_pagina(false);
        }
    }

    /// Starts a frame per screen refresh; nothing runs while all is still.
    fn ensure_anim_timer(&mut self) {
        if !self.anim_timer_on {
            self.motion.reset_clock();
            self.anim_timer_on = true;
            self.saltati = 0;
            self.metronomo.corri(true);
        }
    }

    fn stop_anim_timer_if_idle(&mut self, should_run: bool) {
        if !should_run && self.anim_timer_on {
            self.metronomo.corri(false);
            self.anim_timer_on = false;
        }
    }

    /// A refresh of the screen; some are skipped while little moves.
    fn battito(&mut self) {
        if self.saltati < self.lento {
            self.saltati += 1;
            return;
        }
        self.saltati = 0;
        self.tick_and_present();
    }

    /// Something changed: the app pushed data, or a worker has a new picture.
    fn cambiato(&mut self) {
        self.segui_voce();
        self.aggiorna_visibilita();
        self.aggiorna_bordo();
        if !self.nascosto() || self.bordo.as_ref().is_some_and(Rim::busy) {
            self.ensure_anim_timer();
            // Drawn at the next refresh, not after the skipped ones
            self.saltati = self.lento;
        }
    }

    fn nuovo_bordo(&self) -> Option<Rim> {
        let (device, context) = self.renderer.gpu.dispositivo();
        Rim::new(device, context)
            .inspect_err(|e| {
                beekeeper_core::panel::log::why(
                    "screen glass",
                    &format!("it cannot be shown: {e}"),
                );
            })
            .ok()
    }

    /// The glass round the notch's screen, from "Hey Beekeeper" or the shortcut until the answer is said, but not over a
    /// game; its first frame is drawn at once.
    fn aggiorna_bordo(&mut self) {
        let (state, heard, behind) = {
            let d = blocca(&self.data);
            (d.voce.state, d.livello, d.backdrop.rim.clone())
        };
        let lit = self.shared.rim.load(Ordering::Relaxed);
        self.bordo_tiene = lit
            || self.bordo_tiene
                && matches!(
                    state,
                    VoiceState::Listening | VoiceState::Thinking | VoiceState::Speaking
                );
        let sopra_un_gioco = self.in_gioco || self.chiamato.is_some() && self.gioco();
        let dove = (self.bordo_tiene && !sopra_un_gioco)
            .then(schermi::del_notch)
            .flatten();
        let Some((schermo, dpi)) = dove else {
            if let Some(b) = &mut self.bordo {
                // Nothing to place: it fades where it is
                let _ = b.set(false, RECT::default(), 0, self.vetro);
            }
            self.guarda_bordo(None);
            return;
        };
        if self.bordo.is_none() {
            self.bordo = self.nuovo_bordo();
        }
        self.guarda_bordo(Some(rim::Spec::new(schermo, dpi)));
        let vetro = self.vetro;
        if let Some(e) = self
            .bordo
            .as_mut()
            .and_then(|b| b.set(true, schermo, dpi, vetro).err())
        {
            beekeeper_core::panel::log::why("screen glass", &format!("it stopped: {e}"));
            self.bordo = None;
        }
        self.disegna_bordo(state, heard, behind.as_ref());
    }

    /// The next frame of the screen's glass, when one is due: his voice moves it while it listens, a speaking rhythm
    /// while it answers, as the reply's own loudness is not known here.
    fn disegna_bordo(&mut self, state: VoiceState, heard: f32, behind: Option<&Arc<rim::Behind>>) {
        let level = if state == VoiceState::Speaking {
            0.3 + 0.4 * (self.motion.phase * 2.3).sin().abs()
        } else {
            heard
        };
        if let Some(e) = self
            .bordo
            .as_mut()
            .and_then(|b| b.draw(level, behind).err())
        {
            beekeeper_core::panel::log::why("screen glass", &format!("it stopped: {e}"));
            self.bordo = None;
        }
    }

    /// Asks the backdrop worker for the screen's sides, while the glass there is on.
    fn guarda_bordo(&mut self, spec: Option<rim::Spec>) {
        if spec != self.bordo_chiesto {
            self.bordo_chiesto = spec;
            self.manda_sfondo(BackdropCommand::Rim(spec));
        }
    }

    fn tick_and_present(&mut self) {
        let now = Instant::now();
        self.scorda_bolla();
        // The timer's field lives on its tab, the city's on the forecast page.
        if let Some(s) = &self.motion.scrive
            && (self.tab
                != if s.citta {
                    ActiveTab::Monitor
                } else {
                    ActiveTab::Timer
                }
                || s.citta && !(self.motion.dentro && self.motion.previsioni)
                || self.notif_panel_open
                || self.voce
                || self.in_gioco
                || self.nascosto())
        {
            self.smetti_di_scrivere();
        }
        if self.dalla_bolla.is_some() {
            // Down on the rows: from here on as usual
            if self.motion.piano > 0.0 && self.motion.avviso_cliccabile() {
                self.dalla_bolla = None;
            }
            self.hover_dwell_since = None;
        }
        if let Some(dwell) = self.hover_dwell_since {
            if !self.puo_aprire() {
                self.hover_dwell_since = None;
            } else if now.duration_since(dwell).as_millis() >= self.quanto_fermo() {
                self.hover_dwell_since = None;
                self.expanded_hover = true;
                #[cfg(test)]
                self.speed.opened.get_or_insert(now);
            }
        }
        if self.drag_mode != DragMode::None {
            self.leave_grace_since = None;
        } else if !self.menu_aperto
            && self.motion.scrive.is_none()
            && self
                .leave_grace_since
                .is_some_and(|g| now.saturating_duration_since(g).as_millis() >= LEAVE_GRACE_MS)
        {
            (
                self.leave_grace_since,
                self.expanded_hover,
                self.hovered_hit,
            ) = (None, false, None);
        }

        let snapshot = blocca(&self.data).clone();
        let expanded = self.is_expanded(snapshot.config.pinned);
        if !expanded && !self.expanded_hover && self.motion.expand_t.pos < 0.02 {
            // Next time it starts from the first tab
            self.notif_panel_open = false;
            if snapshot.config.schede.casa {
                self.tab = ActiveTab::Casa;
            }
            if !snapshot.config.mostra(self.tab) {
                self.tab = ActiveTab::ControlCenter;
            }
        }
        if expanded && self.notif_panel_open && snapshot.notifications.unread_count > 0 {
            self.segna_lette();
            // Read as they arrive with the list in view: the app marks them so too
            self.evento(Event::Opened(view::Page::Notifications));
        }
        let posto = self.hovered_hit.and_then(|h| {
            HitId::NOTIFICA
                .iter()
                .chain(&HitId::NOTIFICA_VIA)
                .position(|x| *x == h)
        });
        self.motion.sopra =
            posto.and_then(|p| self.renderer.visible_notif_ids[p % animation::SLOT]);

        let dragging_vol = matches!(self.drag_mode, DragMode::CcVolume | DragMode::MediaVolume);
        self.motion.sync_targets(
            expanded,
            self.tab,
            self.notif_panel_open,
            self.mixer_open,
            dragging_vol,
            self.drag_mode == DragMode::Brightness,
            self.drag_mode == DragMode::MicVolume,
            &snapshot,
            self.scrub_override,
            self.vol_override,
            self.bright_override,
            self.mic_override,
        );
        self.motion
            .step(self.hovered_hit, self.cursor_inside, &snapshot);

        if !self.nascosto() {
            let su = (self.motion.su.pos.max(0.0) * SALITA * self.renderer.scale) as i32;
            #[cfg(test)]
            let drawing = Instant::now();
            self.renderer.render_and_present(
                self.win_x,
                self.win_y - su,
                self.tab,
                self.notif_panel_open,
                self.mixer_open,
                self.app_vol_override,
                &self.motion,
                &snapshot,
            );
            #[cfg(test)]
            self.speed.drew(drawing.elapsed(), self.motion.expand_t.pos);
            self.presentati = self.presentati.wrapping_add(1);
            if self.renderer.guasti == ROTTO {
                beekeeper_core::panel::log::why("glass", "it stopped drawing, so the bar is used");
                self.evento(Event::Broken);
            }
            self.last_present = now;
            self.aggiorna_area();
        }
        self.mostra_pagina(expanded);

        self.disegna_bordo(
            snapshot.voce.state,
            snapshot.livello,
            snapshot.backdrop.rim.as_ref(),
        );
        let glassed = self.bordo.as_ref().is_some_and(Rim::busy);

        let pending = self.hover_dwell_since.is_some()
            || self.leave_grace_since.is_some()
            || self.drag_mode != DragMode::None;
        let state = snapshot.voce.state;
        let keep_running = glassed
            || !self.nascosto()
                && (pending
                    || state != VoiceState::Idle
                    // A frame that failed is tried again, until it is clear that the glass is broken
                    || (1..ROTTO).contains(&self.renderer.guasti)
                    || self.motion.is_animating(&snapshot));
        let svelto = matches!(
            state,
            VoiceState::Listening | VoiceState::Thinking | VoiceState::Speaking
        );
        self.lento = if pending || self.cursor_inside || svelto || glassed {
            0
        } else {
            self.motion
                .da_saltare(&snapshot)
                .max((self.in_gioco && !self.via) as u8)
        };
        if crate::RISPARMIA.load(Ordering::Relaxed) {
            self.lento = self.lento.max(animation::passo_risparmio());
        }
        self.stop_anim_timer_if_idle(keep_running);
    }

    /// Tells the app which data shows, so that only that is sampled.
    fn mostra_pagina(&mut self, expanded: bool) {
        let hud = self.motion.hud_remaining > 0.0
            && matches!(
                self.motion.hud_kind,
                TransientHudKind::Volume | TransientHudKind::Brightness
            );
        let pagina = if self.nascosto() || self.voce {
            None
        } else if expanded {
            match self.tab {
                _ if self.notif_panel_open => None,
                ActiveTab::Casa => Some(Data::Home),
                ActiveTab::ControlCenter => Some(Data::Controls),
                ActiveTab::Media => Some(Data::Media),
                ActiveTab::Monitor => Some(Data::System),
                ActiveTab::Timer => Some(Data::Timer),
                ActiveTab::Agenti => Some(Data::Agents),
                ActiveTab::File | ActiveTab::Appunti => None,
            }
        } else if hud {
            Some(Data::Controls)
        } else {
            None
        };
        if pagina != self.pagina {
            self.pagina = pagina;
            self.uscite.push(Uscita::Pagina(pagina));
            if !matches!(pagina, Some(Data::Controls | Data::Media)) {
                // Not sampled any more: stale meters would keep the frames running
                let mut d = blocca(&self.data);
                (d.audio.peak, d.audio.bands, d.mic.peak) = (0.0, [0.0; 5], 0.0);
            }
        }
        let aperto = expanded && !self.voce && !self.nascosto();
        if aperto != self.mostrato {
            self.mostrato = aperto;
            self.evento(Event::Shown(aperto));
        }
        let vista = match self.tab {
            _ if self.nascosto() || self.voce || !expanded => None,
            _ if self.notif_panel_open => Some(view::Page::Notifications),
            ActiveTab::File => Some(view::Page::Shelf),
            ActiveTab::Appunti => Some(view::Page::Clipboard),
            ActiveTab::Agenti => Some(view::Page::Agents),
            _ => None,
        };
        if vista != self.vista {
            self.vista = vista;
            if let Some(page) = vista {
                self.evento(Event::Opened(page));
            }
        }
    }

    /// Moves the mouse window onto the shapes the glass is going to.
    fn aggiorna_area(&mut self) {
        let s = self.renderer.scale;
        let (sinistra, destra, fondo) = self.renderer.area_pixel();
        let q = RECT {
            left: self.win_x + sinistra,
            top: self.win_y,
            right: self.win_x + destra,
            bottom: self.win_y + fondo,
        };
        if q != self.area {
            self.area = q;
            #[cfg(test)]
            {
                self.speed.moves += 1;
                if self.speed.opened.is_some() {
                    let first = (q.right - q.left, self.motion.expand_t.pos);
                    self.speed.first.get_or_insert(first);
                }
            }
            let (w, h) = (q.right - q.left, q.bottom - q.top);
            // Not above our own menu
            let come = if self.menu_aperto {
                SWP_NOACTIVATE | SWP_NOZORDER
            } else {
                SWP_NOACTIVATE
            };
            unsafe {
                let raggio = h.min((60.0 * s) as i32);
                let _ = SetWindowRgn(
                    self.hwnd,
                    Some(CreateRoundRectRgn(0, -raggio, w + 1, h + 1, raggio, raggio)),
                    false,
                );
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), q.left, q.top, w, h, come);
            }
        }
    }

    // ── Panel ────────────────────────────────────────────────────────────────

    /// The voice has the glass while it shows, and something full screen keeps the panel closed.
    fn is_expanded(&self, pinned: bool) -> bool {
        !self.in_gioco
            && !self.voce
            && (pinned && self.chiamato.is_none()
                || self.motion.trascina
                || self.motion.scrive.is_some()
                || self.expanded_hover
                || self.anteprima.is_some()
                || self.drag_mode != DragMode::None)
    }

    /// Opens the panel at `pagina`, or at the first (also when that one is switched off).
    fn apri(&mut self, pagina: Option<view::Page>) {
        let config = blocca(&self.data).config.clone();
        let (scheda, notifiche) = match pagina {
            // The agents are the top rows of the notifications list
            Some(view::Page::Notifications | view::Page::Agents) => (None, true),
            Some(view::Page::Data(Data::Home)) => (Some(ActiveTab::Casa), false),
            Some(view::Page::Data(Data::Controls)) => (Some(ActiveTab::ControlCenter), false),
            Some(view::Page::Data(Data::Media)) => (Some(ActiveTab::Media), false),
            Some(view::Page::Data(Data::System)) => (Some(ActiveTab::Monitor), false),
            Some(view::Page::Data(Data::Timer)) => (Some(ActiveTab::Timer), false),
            Some(view::Page::Data(Data::Agents)) => (Some(ActiveTab::Agenti), false),
            Some(view::Page::Shelf) => (Some(ActiveTab::File), false),
            Some(view::Page::Clipboard) => (Some(ActiveTab::Appunti), false),
            None => (None, false),
        };
        let prima = if config.schede.casa {
            ActiveTab::Casa
        } else {
            ActiveTab::ControlCenter
        };
        self.tab = scheda.filter(|t| config.mostra(*t)).unwrap_or(prima);
        self.notif_panel_open = false;
        self.user_hidden = false;
        if self.fullscreen_hidden || self.in_gioco {
            self.vieni();
            // Over something full screen an agent that asks comes first: its card, as the original's.
            if pagina == Some(view::Page::Agents) {
                let d = blocca(&self.data).clone();
                if t3::in_attesa(&d).any(|l| t3::chiede(&d, l).is_some()) {
                    self.motion.mostra_attese(&d, None);
                    self.aggiorna_visibilita();
                    self.ensure_anim_timer();
                    self.tick_and_present();
                    return;
                }
            }
        }
        if notifiche {
            self.apri_notifiche();
        }
        // As LiquidNotch: a clicked output alert shows the mixer, a temperature one the programs
        if let Some((tipo, quando)) = self.alla_pagina.take()
            && quando.elapsed() < Duration::from_secs(5)
        {
            match (tipo, self.tab) {
                (Tipo::Audio, ActiveTab::ControlCenter) => self.mixer_open = true,
                (Tipo::Allarme, ActiveTab::Monitor) => {
                    (self.motion.dentro, self.motion.previsioni) = (true, false);
                }
                _ => {}
            }
        }
        (
            self.expanded_hover,
            self.hover_dwell_since,
            self.leave_grace_since,
        ) = (true, None, None);
        self.aggiorna_visibilita();
        self.ensure_anim_timer();
        self.tick_and_present();
    }

    fn alterna(&mut self, pagina: Option<view::Page>) {
        let pinned = blocca(&self.data).config.pinned;
        let fissato = pinned && self.chiamato.is_none();
        let elenco = matches!(pagina, Some(view::Page::Notifications | view::Page::Agents));
        let aperto = self.is_expanded(fissato) && !self.nascosto() && !self.in_gioco;
        if !aperto || elenco && !self.notif_panel_open {
            return self.apri(pagina);
        }
        if elenco && fissato {
            self.notif_panel_open = false;
            self.ensure_anim_timer();
        } else {
            self.chiudi();
        }
    }

    fn chiudi(&mut self) {
        if std::mem::take(&mut blocca(&self.data).config.pinned) {
            self.evento(Event::Pinned(false));
        }
        (self.expanded_hover, self.notif_panel_open, self.anteprima) = (false, false, None);
        (self.hover_dwell_since, self.leave_grace_since) = (None, None);
        self.smetti_di_scrivere();
        if let Some(c) = &mut self.chiamato {
            c.basta = true;
        }
        self.ensure_anim_timer();
    }

    /// "Keep open", switched from the menu or the pin, as the app hears to save it.
    fn fissa(&mut self) {
        let fisso = {
            let mut g = blocca(&self.data);
            g.config.pinned = !g.config.pinned;
            g.action_toast = tr(if g.config.pinned {
                "Notch fissato"
            } else {
                "Chiusura automatica attiva"
            })
            .to_string();
            g.toast_seq = g.toast_seq.wrapping_add(1);
            g.config.pinned
        };
        self.evento(Event::Pinned(fisso));
        self.ensure_anim_timer();
        self.tick_and_present();
    }

    fn apri_notifiche(&mut self) {
        self.notif_panel_open = true;
        self.motion.notif_scroll.snap(0.0);
        self.segna_lette();
    }

    fn segna_lette(&mut self) {
        let mut g = blocca(&self.data);
        let mut seen = blocca(&self.shared.seen);
        for n in &mut g.notifications.items {
            n.read = true;
            seen.insert(n.id);
        }
        g.notifications.unread_count = 0;
    }

    /// Clicking a notification opens its stack, or goes to who sent it.
    fn premi_notifica(&mut self, id: u64) {
        match self.motion.pile.pila(id) {
            Some(app) => (self.motion.pile.aperta, self.motion.pile.in_cima) = (Some(app), true),
            None => self.apri_notifica(id),
        }
    }

    fn apri_notifica(&mut self, id: u64) {
        if t3::e_riga(id) {
            // An agent's row goes to the agent
            let thread = t3::da_riga(&blocca(&self.data), id);
            if let Some(t) = thread {
                self.vai_da(&t);
            }
        } else {
            self.evento(Event::Notification(id, ItemAction::Open));
        }
    }

    /// On a closed stack it removes all of it.
    fn togli_notifica(&mut self, id: u64) {
        let via = self
            .motion
            .pile
            .pila(id)
            .map_or(vec![id], |a| self.motion.pile.di_app(&a));
        for i in via.into_iter().filter(|i| !t3::e_riga(*i)) {
            self.evento(Event::Notification(i, ItemAction::Remove));
        }
    }

    fn vai_da(&mut self, thread: &str) {
        t3::vista(&mut blocca(&self.data), thread);
        self.evento(Event::Agent(thread.to_string()));
    }

    /// A button of the open card of a waiting agent was pressed: the yes, the no or one of the ready answers.
    fn rispondi(&mut self, tasto: HitId) {
        let Some((thread, _)) = self.motion.a_chi_rispondere() else {
            return;
        };
        let scelta = self
            .motion
            .attese
            .first()
            .and_then(|a| a.scheda.as_ref())
            .and_then(|(r, _)| match tasto {
                HitId::RispSi => r.id_si.clone(),
                HitId::RispNo => r.id_no.clone(),
                _ => {
                    let i = HitId::SCELTA.iter().position(|h| *h == tasto)?;
                    r.id_scelte.get(i).cloned()
                }
            });
        let Some(scelta) = scelta else {
            return;
        };
        self.evento(Event::AgentAnswer(thread.to_string(), scelta));
        // Not twice while the app takes it
        if let Some(a) = self.motion.attese.first_mut() {
            a.pronta = -5.0;
        }
    }

    /// A bubble goes straight to its thing when it is one, otherwise to a list.
    fn clic_bolla(&mut self, quale: usize) {
        let Some(cosa) = self.motion.bolle.get(quale).map(|b| b.cosa.clone()) else {
            return;
        };
        let d = blocca(&self.data).clone();
        let nuove: Vec<u64> = t3::da_leggere(&d).map(|n| n.id).collect();
        self.premuto();
        match cosa {
            // Answerable here: its card opens; otherwise the app goes to it
            Satellite::T3(t) => {
                if t3::in_attesa(&d).any(|l| {
                    l.thread == t && t3::chiede(&d, l).is_some_and(|r| r.ascolta.is_some())
                }) {
                    return self.motion.mostra_attese(&d, Some(&t));
                }
                return self.vai_da(&t);
            }
            Satellite::Notifiche if nuove.len() > 1 => {
                // All from one app: its stack opens already
                let mut app: Vec<&str> = t3::da_leggere(&d).map(|n| n.app_id.as_str()).collect();
                app.dedup();
                self.motion.pile.aperta = (app.len() == 1).then(|| app[0].to_string());
                self.apri_notifiche();
            }
            Satellite::Notifiche if nuove.len() == 1 => return self.apri_notifica(nuove[0]),
            Satellite::Timer | Satellite::File => {
                self.notif_panel_open = false;
                self.tab = if cosa == Satellite::Timer {
                    ActiveTab::Timer
                } else {
                    ActiveTab::File
                };
            }
            Satellite::Scarichi => {
                let p = d.scarichi.first().map(|s| PathBuf::from(&s.percorso));
                if let Some(p) = p.filter(|p| !p.as_os_str().is_empty()) {
                    return self.agisci(Action::ShowDownload(p));
                }
                self.apri_notifiche();
            }
            _ => self.apri_notifiche(),
        }
        self.dalla_bolla = None;
        self.expanded_hover = true;
    }

    // ── Hover ────────────────────────────────────────────────────────────────

    /// The pointer is on the pill and opens the panel if it stops there.
    fn puo_aprire(&self) -> bool {
        self.cursor_inside
            && !self.expanded_hover
            && !self.voce
            && !self.in_vigore.apri_con_clic
            && self.dalla_bolla.is_none()
            && !self.hovered_hit.is_some_and(|h| HitId::BOLLE.contains(&h))
            && !self.motion.avviso_cliccabile()
            && self.motion.appena_finito().is_none()
    }

    /// Longer when it may be on its way to a bubble or a row.
    fn quanto_fermo(&self) -> u128 {
        let (x, bordo) = (
            self.last_mouse_dip.0 - theme::CANVAS_W * 0.5,
            self.motion.w.target * 0.5 - 56.0,
        );
        let [sinistra, destra] = self.motion.ingombro_bolle(1.0);
        let vicino = (destra > 0.0 && x > bordo)
            || (sinistra > 0.0 && -x > bordo)
            || self.motion.piano > 0.0;
        if vicino {
            DWELL_VICINO_MS
        } else {
            HOVER_DWELL_MS
        }
    }

    /// The click went where it had to: the panel stays closed while the pointer rests there.
    fn premuto(&mut self) {
        self.dalla_bolla = Some((cursore(), Instant::now()));
        self.hover_dwell_since = None;
    }

    /// A pressed bubble goes and the window shifts under the pointer, which Windows reports as leaving and coming
    /// back: still there means nothing changed.
    fn scorda_bolla(&mut self) {
        if let Some((p, da)) = self.dalla_bolla
            && da.elapsed().as_millis() > 1200
        {
            let ora = cursore();
            self.dalla_bolla = self
                .dalla_bolla
                .filter(|_| (p.x - ora.x).abs() + (p.y - ora.y).abs() < 6);
        }
    }

    // ── Mouse ────────────────────────────────────────────────────────────────

    /// The pointer in the drawing's coordinates.
    fn mouse_dip(&self) -> (f32, f32) {
        let p = unsafe { GetMessagePos() };
        let (x, y) = (
            (p & 0xFFFF) as u16 as i16 as i32,
            (p >> 16) as u16 as i16 as i32,
        );
        self.renderer.punto(x - self.win_x, y - self.win_y)
    }

    /// The zone under the point. While the voice has the glass, only its own count.
    fn colpito(&self, x: f32, y: f32) -> Option<HitId> {
        self.renderer
            .hit_zones
            .iter()
            .rev()
            .find(|z| (!self.voce || della_voce(z.id)) && z.contains(x, y))
            .map(|z| z.id)
    }

    fn mosso(&mut self) {
        let (mx, my) = self.mouse_dip();
        self.last_mouse_dip = (mx, my);
        // An alert that came down over something full screen: touched, it is used as usual
        if self.in_gioco && !self.fullscreen_hidden {
            self.vieni();
        }
        // The mouse window has the right shape: a move means inside
        self.motion.set_cursor(mx, my, true);
        if self.drag_mode != DragMode::None {
            self.trascina_barra(mx, false);
            self.ensure_anim_timer();
            return;
        }
        self.leave_grace_since = None;
        if !self.cursor_inside {
            self.cursor_inside = true;
            self.scorda_bolla();
            #[cfg(test)]
            {
                self.speed = Speed {
                    seen: Some(Instant::now()),
                    ..Speed::default()
                };
            }
        }
        self.hovered_hit = self.colpito(mx, my);
        // It opens once the pointer stops; not on bubbles and alerts, which are there to be clicked
        let tenuto = self
            .girato
            .is_some_and(|(x, y)| (mx - x).hypot(my - y) <= FERMO);
        if !tenuto {
            self.girato = None;
        }
        if !self.puo_aprire() || tenuto {
            self.hover_dwell_since = None;
        } else if self.hover_dwell_since.is_none()
            || (mx - self.fermo.0).hypot(my - self.fermo.1) > FERMO
        {
            (self.hover_dwell_since, self.fermo) = (Some(Instant::now()), (mx, my));
        }
        self.ensure_anim_timer();
    }

    fn uscito(&mut self) {
        self.cursor_inside = false;
        self.girato = None;
        self.scorda_bolla();
        self.hover_dwell_since = None;
        if self.drag_mode == DragMode::None {
            self.motion.set_cursor(0.0, 0.0, false);
            self.hovered_hit = None;
            if self.expanded_hover && self.leave_grace_since.is_none() {
                let now = Instant::now();
                self.leave_grace_since = Some(self.tenuto_fino.map_or(now, |t| t.max(now)));
            }
            self.ensure_anim_timer();
        }
    }

    fn ridisegna(&mut self) -> bool {
        self.ensure_anim_timer();
        self.tick_and_present();
        false
    }

    /// The left button went down; true to capture the mouse.
    fn premi(&mut self) -> bool {
        *blocca(&self.shared.ultimo) = None;
        let (mx, my) = self.mouse_dip();
        self.last_mouse_dip = (mx, my);
        (self.leave_grace_since, self.hover_dwell_since) = (None, None);
        let hit = self.colpito(mx, my);
        if self.voce {
            if let Some(id) = hit {
                self.premi_voce(id, mx, my);
            }
            return false;
        }
        // The drop-down went back just as it was clicked: the click was for it
        let hit = match self
            .motion
            .appena_finito()
            .filter(|_| hit.is_none() && !self.expanded_hover)
        {
            Some(TransientHudKind::Notification) => Some(HitId::NotifPopupOpen),
            Some(TransientHudKind::Evento)
                if self
                    .motion
                    .evento
                    .as_ref()
                    .is_some_and(|e| e.tipo != Tipo::T3Aspetta && e.dove() != Dove::Niente) =>
            {
                Some(HitId::Avviso)
            }
            _ => hit,
        };
        if let Some(id @ (HitId::NotifPopupOpen | HitId::NotifPopupDismiss)) = hit {
            self.motion.trigger_press(id, mx, my);
            let n = self.motion.popup_notif.as_ref().map(|n| n.id);
            self.motion.dismiss_hud();
            self.premuto();
            match n {
                Some(n) if id == HitId::NotifPopupOpen => self.apri_notifica(n),
                Some(n) => self.evento(Event::Notification(n, ItemAction::Remove)),
                None => {}
            }
            return self.ridisegna();
        }
        if hit == Some(HitId::Avviso) {
            self.motion.trigger_press(HitId::Avviso, mx, my);
            self.motion.dismiss_hud();
            self.premuto();
            if let Some(Dove::Chiama(id)) = self.motion.evento.as_ref().map(|e| e.dove()) {
                self.alla_pagina = self
                    .motion
                    .evento
                    .as_ref()
                    .map(|e| (e.tipo, Instant::now()));
                self.evento(Event::Alert(id));
            }
            return self.ridisegna();
        }
        if let Some(tasto) =
            hit.filter(|h| matches!(h, HitId::RispSi | HitId::RispNo) || HitId::SCELTA.contains(h))
        {
            self.motion.trigger_press(tasto, mx, my);
            self.rispondi(tasto);
            return self.ridisegna();
        }
        // Reading it all is like pressing the row
        let hit = if hit == Some(HitId::RispVai) {
            Some(HitId::Attesa0)
        } else {
            hit
        };
        if let Some(i) = HitId::ATTESA.iter().position(|h| Some(*h) == hit) {
            self.motion.trigger_press(HitId::ATTESA[i], mx, my);
            let thread = self.motion.attese.get(i).map(|a| a.lavoro.thread.clone());
            if let Some(t) = thread {
                self.vai_da(&t);
            }
            self.motion.dismiss_hud();
            self.premuto();
            return self.ridisegna();
        }
        if hit == Some(HitId::AttesaAltri) {
            self.motion.dismiss_hud();
            self.apri_notifiche();
            self.expanded_hover = true;
            return self.ridisegna();
        }
        if let Some(i) = HitId::BOLLE.iter().position(|h| Some(*h) == hit) {
            self.motion.trigger_press(HitId::BOLLE[i], mx, my);
            self.clic_bolla(i);
            return self.ridisegna();
        }
        let pinned = blocca(&self.data).config.pinned;
        if !self.is_expanded(pinned) && self.motion.expand_t.pos < 0.45 {
            self.expanded_hover = true;
            self.motion.w.impulse(75.0);
            self.motion.trigger_press(HitId::TabControl, mx, my);
            return self.ridisegna();
        }
        let Some(id) = hit else {
            return false;
        };
        self.motion.trigger_press(id, mx, my);
        // A click on the field being typed into keeps it.
        let campo = self.motion.scrive.as_ref().map(|s| {
            if s.citta {
                HitId::Citta
            } else {
                HitId::TimerScrivi
            }
        });
        if Some(id) != campo {
            self.smetti_di_scrivere();
        }
        let cattura = self.premi_pannello(id, mx, my);
        self.ridisegna();
        cattura
    }

    /// A button of the panel; true to capture the mouse.
    fn premi_pannello(&mut self, id: HitId, x: f32, y: f32) -> bool {
        if BUTTANO.contains(&id) {
            self.armato = Some(id);
            return true;
        }
        let scheda = match id {
            HitId::TabCasa => Some(ActiveTab::Casa),
            HitId::TabControl => Some(ActiveTab::ControlCenter),
            HitId::TabMedia | HitId::CasaBrano => Some(ActiveTab::Media),
            HitId::TabMonitor => Some(ActiveTab::Monitor),
            HitId::TabTimer => Some(ActiveTab::Timer),
            HitId::TabFile => Some(ActiveTab::File),
            HitId::TabAppunti => Some(ActiveTab::Appunti),
            HitId::TabAgenti => Some(ActiveTab::Agenti),
            _ => None,
        };
        if let Some(t) = scheda {
            self.notif_panel_open = false;
            self.tab = t;
            return false;
        }
        match id {
            _ if casa::casella(id).is_some() => {
                let porta = casa::casella(id).and_then(|i| {
                    let g = blocca(&self.data);
                    Some((casa::porta(&g, i)?, casa::e_meteo(&g, i)))
                });
                if let Some((t, meteo)) = porta {
                    self.tab = t;
                    // A stats card opens System itself, not the forecast or the programs left open there.
                    self.motion.dentro = meteo;
                    if meteo {
                        self.motion.previsioni = true;
                    }
                }
            }
            _ if id == HitId::RipTutti || HitId::RIPIANO.contains(&id) => {
                self.presa = Some((id, x, y));
                return true;
            }
            _ if HitId::RIPIANO_VIA.contains(&id) => {
                let v = HitId::RIPIANO_VIA
                    .iter()
                    .position(|h| *h == id)
                    .and_then(|s| self.renderer.ripiano_in_vista[s]);
                if let Some(v) = v {
                    self.evento(Event::Shelf(v, ItemAction::Remove));
                }
            }
            _ if HitId::RITAGLIO.contains(&id) => {
                let v = HitId::RITAGLIO
                    .iter()
                    .position(|h| *h == id)
                    .and_then(|s| self.renderer.ritagli_in_vista[s]);
                if let Some(v) = v {
                    self.evento(Event::Clipboard(v, ItemAction::Open));
                    self.motion.copiato = Some((v, 0.0));
                }
            }
            _ if HitId::RITAGLIO_VIA.contains(&id) => {
                let v = HitId::RITAGLIO_VIA
                    .iter()
                    .position(|h| *h == id)
                    .and_then(|s| self.renderer.ritagli_in_vista[s]);
                if let Some(v) = v {
                    self.evento(Event::Clipboard(v, ItemAction::Remove));
                }
            }
            HitId::Ingranaggio => {
                self.expanded_hover = false;
                self.evento(Event::Settings);
            }
            // The empty Home says "Settings, Pill": the app opens the notch's page there
            HitId::ImpTutte => {
                self.expanded_hover = false;
                self.agisci(Action::OpenSettings);
            }
            HitId::Citta => self.chiedi_citta(),
            HitId::Silenzio => {
                let si = !blocca(&self.data).silenzio;
                self.agisci(Action::DoNotDisturb(si));
            }
            HitId::Sveglio => {
                let si = !blocca(&self.data).sveglio;
                self.agisci(Action::StayAwake(si));
            }
            HitId::ProcApri | HitId::MeteoApri => {
                self.tab = ActiveTab::Monitor;
                (self.motion.dentro, self.motion.previsioni) = (true, id == HitId::MeteoApri);
            }
            HitId::ProcEsci => self.motion.dentro = false,
            HitId::ProcCpu | HitId::ProcRam => {
                processi::PER_RAM.store(id == HitId::ProcRam, Ordering::Relaxed);
                let mut d = blocca(&self.data);
                d.processi = processi::in_cima(&d.processi_tutti);
            }
            _ if HitId::PROC_VIA.contains(&id) => {
                let p = HitId::PROC_VIA
                    .iter()
                    .position(|h| *h == id)
                    .and_then(|s| self.renderer.processi_in_vista[s].clone());
                if let Some((nome, fase)) = p {
                    // It did not close when asked: this click ends it, once confirmed.
                    self.agisci(if fase == processi::Fase::Forza {
                        Action::ForceCloseProgram(nome.to_string())
                    } else {
                        Action::CloseProgram(nome.to_string())
                    });
                }
            }
            // A program's name, or an app's in the mixer: its window comes forward
            _ if HitId::PROC_NOME.contains(&id) || HitId::APP.contains(&id) => {
                let nome = match HitId::PROC_NOME.iter().position(|h| *h == id) {
                    Some(s) => self.renderer.processi_in_vista[s]
                        .as_ref()
                        .map(|p| p.0.to_string()),
                    None => {
                        let i = HitId::APP.iter().position(|h| *h == id).unwrap_or(0);
                        let d = blocca(&self.data);
                        let v = &d.audio.sessions;
                        let da = self.motion.mixer_da[1].min(v.len().saturating_sub(3));
                        v.get(da + i).map(|s| s.name.clone())
                    }
                };
                if let Some(nome) = nome {
                    self.agisci(Action::ShowProgram(nome));
                    self.expanded_hover = false;
                }
            }
            HitId::MediaApri => {
                self.agisci(Action::OpenPlayer);
                self.expanded_hover = false;
            }
            HitId::MinutiPiu => self.gira_durata(1),
            HitId::MinutiMeno => self.gira_durata(-1),
            HitId::NotifBellToggle if self.notif_panel_open => self.notif_panel_open = false,
            HitId::NotifBellToggle => self.apri_notifiche(),
            HitId::PinToggle => self.fissa(),
            HitId::PilaChiudi => self.motion.pile.aperta = None,
            HitId::NotifWinCenter => {
                self.expanded_hover = false;
                centro_notifiche();
            }
            _ if HitId::NOTIFICA.contains(&id) => {
                // Moved, it is pulled away; let go in place, it is a click
                let n = HitId::NOTIFICA
                    .iter()
                    .position(|h| *h == id)
                    .and_then(|s| self.renderer.visible_notif_ids[s]);
                if let Some(n) = n {
                    self.tirata = Some(Tirata {
                        id: n,
                        da: x,
                        mossa: false,
                        ultimo: x,
                        quando: Instant::now(),
                        al_secondo: 0.0,
                    });
                    self.drag_mode = DragMode::Notifica;
                    return true;
                }
            }
            _ if HitId::NOTIFICA_VIA.contains(&id) => {
                let n = HitId::NOTIFICA_VIA
                    .iter()
                    .position(|h| *h == id)
                    .and_then(|s| self.renderer.visible_notif_ids[s]);
                if let Some(n) = n {
                    self.togli_notifica(n);
                }
            }
            // The star: that agent stays in the pill, as the original keeps it, and the app saves it
            _ if HitId::AGENTE.contains(&id) => {
                let i = HitId::AGENTE.iter().position(|h| *h == id);
                let key = {
                    let mut d = blocca(&self.data);
                    let key = i.and_then(|i| d.agenti.get(i)).map(|a| a.chiave());
                    if let Some(key) = &key {
                        crate::voci::tieni_agente(&mut d.config, key.clone());
                    }
                    key
                };
                if let Some(key) = key {
                    self.agisci(Action::PinAgent(key));
                }
            }
            HitId::CcVolMute | HitId::VolMuteBtn => self.agisci(Action::ToggleMute),
            HitId::CcVolSlider => return self.inizia(DragMode::CcVolume, x),
            HitId::CcMixerToggle => {
                self.mixer_open = !self.mixer_open;
                self.motion.mixer_da = [0, 0];
            }
            HitId::CcBrightSlider => return self.inizia(DragMode::Brightness, x),
            HitId::CcDeviceCycle => {
                let prossima = {
                    let g = blocca(&self.data);
                    let v = &g.audio.devices;
                    let i = v.iter().position(|d| d.is_default).map_or(0, |i| i + 1);
                    v.get(i).or(v.first()).map(|d| d.id.clone())
                };
                if let Some(d) = prossima {
                    self.agisci(Action::Output(d));
                }
            }
            HitId::CcDevice0 | HitId::CcDevice1 | HitId::CcDevice2 => {
                let i = match id {
                    HitId::CcDevice0 => 0,
                    HitId::CcDevice1 => 1,
                    _ => 2,
                };
                let scelta = {
                    let d = blocca(&self.data);
                    let v = &d.audio.devices;
                    let da = self.motion.mixer_da[0].min(v.len().saturating_sub(3));
                    v.get(da + i).map(|d| d.id.clone())
                };
                if let Some(d) = scelta {
                    self.agisci(Action::Output(d));
                }
            }
            HitId::CcMicToggle => self.agisci(Action::ToggleMic),
            HitId::CcMicSlider => return self.inizia(DragMode::MicVolume, x),
            HitId::CcAppMute0 | HitId::CcAppMute1 | HitId::CcAppMute2 => {
                let slot = match id {
                    HitId::CcAppMute0 => 0,
                    HitId::CcAppMute1 => 1,
                    _ => 2,
                };
                if let Some((pid, _)) = self.renderer.cc_app_slider_rects[slot] {
                    self.agisci(Action::ToggleApp(pid));
                }
            }
            HitId::CcAppVol0 | HitId::CcAppVol1 | HitId::CcAppVol2 => {
                let slot = match id {
                    HitId::CcAppVol0 => 0,
                    HitId::CcAppVol1 => 1,
                    _ => 2,
                };
                if let Some((pid, _)) = self.renderer.cc_app_slider_rects[slot] {
                    return self.inizia(DragMode::AppVolume(slot, pid), x);
                }
            }
            HitId::MediaPrev => self.agisci(Action::Previous),
            HitId::MediaPlayPause => self.agisci(Action::PlayPause),
            HitId::MediaNext => self.agisci(Action::Next),
            HitId::MediaScrubber => return self.inizia(DragMode::Scrubber, x),
            HitId::VolSlider => return self.inizia(DragMode::MediaVolume, x),
            HitId::TimerStartPause => {
                let t = blocca(&self.data).timer.clone();
                if t.running {
                    self.agisci(Action::TimerPause);
                } else {
                    // Paused, it goes on with what is left
                    let secs = if t.remaining_secs > 0 {
                        t.remaining_secs
                    } else {
                        t.total_secs
                    };
                    *blocca(&self.shared.durata) = None;
                    self.agisci(Action::TimerStart {
                        secs,
                        label: t.etichetta,
                    });
                }
            }
            HitId::TimerReset => {
                *blocca(&self.shared.durata) = None;
                self.agisci(Action::TimerReset);
            }
            // The presets and the ring choose a length, which play starts, as LiquidNotch; a countdown is kept.
            HitId::TimerPreset5 => self.scegli_durata(300),
            HitId::TimerPreset15 => self.scegli_durata(900),
            HitId::TimerPreset25 => self.scegli_durata(1500),
            HitId::TimerAnello => {
                if blocca(&self.data).timer.in_corso() {
                    return false;
                }
                self.minuti_prima = None;
                return self.inizia(DragMode::Anello, x);
            }
            HitId::TimerScrivi => {
                self.motion.scrive.get_or_insert_with(Default::default);
                unsafe {
                    let _ = PostMessageW(Some(self.hwnd), WM_SCRIVI, WPARAM(0), LPARAM(0));
                }
            }
            HitId::TimerAddMin => {
                let t = blocca(&self.data).timer.clone();
                if !t.running && t.remaining_secs >= t.total_secs {
                    self.imposta_durata(t.total_secs + 60);
                } else {
                    self.agisci(Action::TimerAddMinute);
                }
            }
            HitId::ActSnip => {
                self.expanded_hover = false;
                self.agisci(Action::Screenshot);
            }
            HitId::ActTesto => self.copia_testo(),
            HitId::ActNightLight => {
                let si = blocca(&self.data).notturna != Some(true);
                self.agisci(Action::NightLight(si));
            }
            // From Controls to the list of programs, and from there to Task Manager
            HitId::ActTaskMgr if self.tab == ActiveTab::ControlCenter => {
                self.tab = ActiveTab::Monitor;
                (self.motion.dentro, self.motion.previsioni) = (true, false);
            }
            HitId::ActTaskMgr => self.agisci(Action::TaskManager),
            _ => {}
        }
        false
    }

    /// The panel gets out of the way first, then the app lets a region of the screen be marked.
    fn copia_testo(&mut self) {
        let pinned = blocca(&self.data).config.pinned;
        let attesa = if self.is_expanded(pinned) { 320 } else { 0 };
        self.expanded_hover = false;
        let events = self.shared.events.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(attesa));
            events(Event::CopyText);
        });
    }

    /// One of the `BUTTANO` buttons, let go on.
    fn butta(&mut self, id: HitId) {
        match id {
            HitId::RipSvuota => self.evento(Event::Shelf(0, ItemAction::Clear)),
            HitId::RitSvuota => self.evento(Event::Clipboard(0, ItemAction::Clear)),
            HitId::NotifClearAll => {
                self.motion.notif_scroll.set_target(0.0);
                self.evento(Event::Notification(0, ItemAction::Clear));
            }
            HitId::PilaVia => {
                let via = self
                    .motion
                    .pile
                    .aperta
                    .as_ref()
                    .map(|a| self.motion.pile.di_app(a))
                    .unwrap_or_default();
                for i in via {
                    self.evento(Event::Notification(i, ItemAction::Remove));
                }
            }
            _ => {}
        }
    }

    /// The left button went up; true to release the capture.
    fn rilascia(&mut self) -> bool {
        let mut lascia = false;
        if let Some(id) = self.armato.take() {
            lascia = true;
            let (mx, my) = self.mouse_dip();
            if self.colpito(mx, my) == Some(id) {
                self.butta(id);
            }
            self.ridisegna();
        }
        if let Some((id, _, _)) = self.presa.take() {
            lascia = true;
            if id != HitId::RipTutti
                && let Some(v) = self.presi(id).pop()
            {
                self.evento(Event::Shelf(v.id, ItemAction::Open));
            }
        }
        if self.drag_mode != DragMode::None {
            let (mx, my) = self.mouse_dip();
            self.last_mouse_dip = (mx, my);
            self.trascina_barra(mx, true);
            self.fine_trascinamento();
            lascia = true;
            self.ridisegna();
        }
        lascia
    }

    fn fine_trascinamento(&mut self) {
        self.drag_mode = DragMode::None;
        (self.vol_override, self.bright_override, self.mic_override) = (None, None, None);
        (self.app_vol_override, self.scrub_override) = (None, None);
    }

    /// A drag cut off half way: everything goes back.
    fn interrompi(&mut self) {
        self.presa = None;
        self.armato = None;
        if let Some(t) = self.tirata.take() {
            self.motion.pile.lascia(t.id, None);
        }
        for t in &mut self.motion.tiro {
            t.set_target(0.0);
        }
        self.fine_trascinamento();
        self.ensure_anim_timer();
    }

    // ── Drags and scroll ─────────────────────────────────────────────────────

    fn inizia(&mut self, modo: DragMode, x: f32) -> bool {
        self.drag_mode = modo;
        self.trascina_barra(x, false);
        true
    }

    fn trascina_barra(&mut self, x_dip: f32, commit: bool) {
        let quota =
            |r: D2D_RECT_F| ((x_dip - r.left) / (r.right - r.left).max(1.0)).clamp(0.0, 1.0);
        match self.drag_mode {
            DragMode::CcVolume | DragMode::MediaVolume => {
                let (r, margine) = match self.drag_mode {
                    DragMode::CcVolume => (self.renderer.cc_vol_slider_rect, 24.0),
                    _ => (self.renderer.vol_slider_rect, 0.0),
                };
                if let Some(r) = r {
                    self.tendi(0, x_dip, r, margine, commit);
                    self.vol_override = (!commit).then(|| quota(r));
                    self.agisci(Action::Volume(quota(r)));
                }
            }
            DragMode::Brightness => {
                // Only a level that was read is changed.
                let known = blocca(&self.data).brightness.available;
                if let Some(r) = self.renderer.cc_bright_slider_rect.filter(|_| known) {
                    self.tendi(1, x_dip, r, 24.0, commit);
                    self.bright_override = (!commit).then(|| quota(r));
                    self.agisci(Action::Brightness(quota(r)));
                }
            }
            DragMode::MicVolume => {
                if let Some(r) = self.renderer.cc_mic_slider_rect {
                    self.tendi(2, x_dip, r, 24.0, commit);
                    self.mic_override = (!commit).then(|| quota(r));
                    self.agisci(Action::MicVolume(quota(r)));
                }
            }
            DragMode::AppVolume(slot, pid) => {
                if let Some((_, r)) = self.renderer.cc_app_slider_rects[slot] {
                    self.app_vol_override = (!commit).then(|| (pid, quota(r)));
                    self.agisci(Action::AppVolume(pid, quota(r)));
                }
            }
            DragMode::Scrubber => {
                if let Some(r) = self.renderer.scrubber_rect {
                    // It seeks once let go
                    self.scrub_override = (!commit).then(|| quota(r));
                    if commit {
                        self.agisci(Action::Seek(quota(r)));
                    }
                }
            }
            DragMode::Notifica => self.tira(x_dip, commit),
            DragMode::Anello => {
                let Some((cx, cy)) = self.renderer.anello.filter(|_| !commit) else {
                    return;
                };
                let (x, y) = self.last_mouse_dip;
                let m = animation::giro(self.minuti_prima, (x - cx).atan2(cy - y));
                if self.minuti_prima != Some(m) {
                    self.minuti_prima = Some(m);
                    self.scegli_durata(m * 60);
                }
            }
            DragMode::None => {}
        }
    }

    /// A notification pulled sideways: swiped away, or clicked if it did not move.
    fn tira(&mut self, x: f32, commit: bool) {
        let Some(t) = &mut self.tirata else {
            return;
        };
        let dx = x - t.da;
        t.mossa |= dx.abs() > 6.0;
        if !commit {
            t.segui(x);
            if t.mossa {
                self.motion.pile.tira(t.id, dx);
            }
            return;
        }
        let Some(t) = self.tirata.take() else {
            return;
        };
        let v = t.lancio();
        if !t.mossa {
            self.premi_notifica(t.id);
        } else if !t3::e_riga(t.id) && pile::si_toglie(dx, v) {
            self.motion.pile.lascia(t.id, Some(dx));
            self.togli_notifica(t.id);
        } else {
            self.motion.pile.lascia(t.id, None);
        }
    }

    /// A bar pulled past its end gives a little. `margine`: how far it reaches beyond on the side pulled.
    fn tendi(&mut self, quale: usize, x: f32, r: D2D_RECT_F, margine: f32, commit: bool) {
        let oltre = (x - r.right - margine).max(0.0) - (r.left - margine - x).max(0.0);
        let t = &mut self.motion.tiro[quale];
        if commit {
            t.regola(0.42, 0.5);
            t.set_target(0.0);
        } else {
            t.regola(0.16, 1.0);
            t.set_target(oltre.signum() * pile::tende(oltre.abs(), 9.0));
        }
    }

    /// The whole notches of the wheel turned so far. A precision touchpad sends fractions of one, which add up: each
    /// taken as a whole step would spin the timer, and tiles stopped between their places cannot be clicked.
    fn scatti(&mut self, tacche: f32) -> f32 {
        if self.resto.signum() != tacche.signum() {
            self.resto = 0.0;
        }
        let totale = self.resto + tacche;
        self.resto = totale.fract();
        totale.trunc()
    }

    fn rotella(&mut self, tacche: f32) {
        if self.voce {
            return;
        }
        *blocca(&self.shared.ultimo) = None;
        // Where the wheel turned: the last move seen can be older, as when the pointer has just arrived
        self.last_mouse_dip = self.mouse_dip();
        let (mx, my) = self.last_mouse_dip;
        let pinned = blocca(&self.data).config.pinned;
        let aperto = self.is_expanded(pinned);
        if aperto && self.notif_panel_open {
            let max = self.motion.pile.scorrimento_massimo();
            let s = (self.motion.notif_scroll.target - tacche * 48.0).clamp(0.0, max);
            self.motion.notif_scroll.set_target(s);
        } else if aperto && matches!(self.tab, ActiveTab::File | ActiveTab::Appunti) {
            let file = self.tab == ActiveTab::File;
            let (n, posti) = {
                let d = blocca(&self.data);
                if file {
                    (d.ripiano.len(), animation::POSTI)
                } else {
                    (d.appunti.len(), animation::RITAGLI)
                }
            };
            // A touchpad scrolls in fractions of a notch: only whole tiles, or they stop between the places that take
            // clicks (a bug of the original).
            let passi = self.scatti(tacche);
            let rotolo = if file {
                &mut self.motion.rip_scroll
            } else {
                &mut self.motion.rit_scroll
            };
            rotolo.set_target((rotolo.target - passi).clamp(0.0, n.saturating_sub(posti) as f32));
        } else if aperto && self.tab == ActiveTab::Timer {
            let passi = self.scatti(tacche);
            self.gira_durata(passi as i32);
        } else if aperto
            && self.tab == ActiveTab::ControlCenter
            && !self.mixer_open
            && self
                .renderer
                .cc_bright_card_rect
                .is_some_and(|r| mx >= r.left && mx <= r.right && my >= r.top && my <= r.bottom)
        {
            // Only from a level that was read: a step from a made-up one would jump the screen there.
            let (known, level) = {
                let d = blocca(&self.data);
                (d.brightness.available, d.brightness.level)
            };
            if known {
                self.agisci(Action::Brightness((level + tacche * 0.04).clamp(0.0, 1.0)));
            }
        } else {
            // Anywhere else, Home, System and Agents too, as the original
            let lista = aperto && self.mixer_open && self.tab == ActiveTab::ControlCenter;
            if !(lista && self.scorri_mixer(mx, tacche)) {
                self.gira_volume(tacche * 0.04);
            }
        }
        self.ridisegna();
    }

    /// The wheel over the mixer moves its column of devices or apps when they don't all show; false when they do.
    fn scorri_mixer(&mut self, x: f32, tacche: f32) -> bool {
        let app = x >= self.renderer.mixer_app_x;
        let n = {
            let d = blocca(&self.data);
            if app {
                d.audio.sessions.len()
            } else {
                d.audio.devices.len()
            }
        };
        if n <= 3 {
            return false;
        }
        // A touchpad scrolls in fractions of a notch: whole rows only.
        let totale = self.resto + tacche;
        self.resto = totale.fract();
        let da = &mut self.motion.mixer_da[usize::from(app)];
        *da = (*da)
            .min(n - 3)
            .saturating_add_signed(-(totale.trunc() as isize))
            .min(n - 3);
        true
    }

    /// The wheel over the closed pill changes the volume; the app samples it while the volume bar shows.
    fn gira_volume(&mut self, passo: f32) {
        if !self.expanded_hover {
            self.hover_dwell_since = None;
            self.girato = Some(self.last_mouse_dip);
            self.motion.trigger_hud(TransientHudKind::Volume, 1.85);
        }
        self.agisci(Action::VolumeStep(passo));
    }

    /// A step of the minute picker; not while it counts or waits paused.
    fn gira_durata(&mut self, passi: i32) {
        let t = blocca(&self.data).timer.clone();
        if t.in_corso() || passi == 0 {
            return;
        }
        let i = (animation::posto_durata(t.total_secs) as i32 + passi)
            .clamp(0, animation::DURATE as i32 - 1);
        self.scegli_durata(animation::minuti(i as usize) * 60);
    }

    /// A new length from the presets, the ring or the drum, without the last one's name, as LiquidNotch; a countdown
    /// that runs or waits paused is kept.
    fn scegli_durata(&mut self, secs: u32) {
        if blocca(&self.data).timer.in_corso() {
            return;
        }
        blocca(&self.data).timer.etichetta.clear();
        self.imposta_durata(secs);
    }

    /// The length the next start takes; the app hears of it then.
    fn imposta_durata(&mut self, secs: u32) {
        let mut d = blocca(&self.data);
        (d.timer.total_secs, d.timer.remaining_secs) = (secs, secs);
        *blocca(&self.shared.durata) = Some(secs);
    }

    // ── Shelf drag and drop ──────────────────────────────────────────────────

    /// The files of the pressed place, once the pointer moves away with them.
    fn da_portare_fuori(&mut self) -> Option<Vec<ripiano::Voce>> {
        let (id, px, py) = self.presa?;
        let (x, y) = self.mouse_dip();
        if (x - px).hypot(y - py) < 5.0 {
            return None;
        }
        self.presa = None;
        (self.cursor_inside, self.hovered_hit) = (false, None);
        self.motion.set_cursor(0.0, 0.0, false);
        // The panel gets out of the way while the files find their place
        self.leave_grace_since = Some(Instant::now());
        self.ensure_anim_timer();
        Some(self.presi(id))
    }

    fn presi(&self, id: HitId) -> Vec<ripiano::Voce> {
        let voci = blocca(&self.data).ripiano.clone();
        if id == HitId::RipTutti {
            return voci;
        }
        let cercato = HitId::RIPIANO
            .iter()
            .position(|h| *h == id)
            .and_then(|s| self.renderer.ripiano_in_vista[s]);
        voci.into_iter().filter(|v| Some(v.id) == cercato).collect()
    }

    /// Files of another program over the glass (screen pixels). Says whether they are taken: only while the shelf
    /// page is on and the voice does not have the glass.
    fn trascina(&mut self, t: ripiano::Trascina) -> bool {
        match t {
            ripiano::Trascina::Entra(x, y) => {
                if !blocca(&self.data).config.mostra(ActiveTab::File) || self.voce {
                    return false;
                }
                if self.tab != ActiveTab::File {
                    self.tab_prima = Some(self.tab);
                }
                (self.tab, self.notif_panel_open, self.expanded_hover) =
                    (ActiveTab::File, false, true);
                self.motion.trascina = true;
                self.punta(x, y);
                (self.leave_grace_since, self.hover_dwell_since) = (None, None);
            }
            ripiano::Trascina::Muove(x, y) => self.punta(x, y),
            ripiano::Trascina::Esce => {
                self.motion.trascina = false;
                self.motion.set_cursor(0.0, 0.0, false);
                if let Some(t) = self.tab_prima.take() {
                    self.tab = t;
                }
                self.leave_grace_since = Some(Instant::now());
            }
            ripiano::Trascina::Lascia(x, y, file) => self.lasciati(x, y, Event::Dropped(file)),
            ripiano::Trascina::Dati(x, y, dati) => {
                let dati = dati
                    .into_iter()
                    .map(|(name, data)| view::Bytes { name, data })
                    .collect();
                self.lasciati(x, y, Event::DroppedBytes(dati));
            }
        }
        self.ensure_anim_timer();
        true
    }

    /// What was let go on the glass: a splash where it landed, and the app hears of it.
    fn lasciati(&mut self, x: i32, y: i32, evento: Event) {
        self.motion.trascina = false;
        self.tab_prima = None;
        let (mx, my) = self.renderer.punto(x - self.win_x, y - self.win_y);
        self.motion.onda_da(mx, my, 1.0);
        // Time to see them arrive, even if the pointer goes at once; it stays open if the pointer stays
        self.tenuto_fino = Some(Instant::now() + Duration::from_millis(1500));
        self.leave_grace_since = self.tenuto_fino;
        self.evento(evento);
    }

    fn punta(&mut self, x: i32, y: i32) {
        let (mx, my) = self.renderer.punto(x - self.win_x, y - self.win_y);
        self.motion.set_cursor(mx, my, true);
    }

    // ── Typing into the timer and the city ───────────────────────────────────

    /// The forecast's city is typed in place, as LiquidNotch's "Weather city"; with the System tab off, in Settings.
    fn chiedi_citta(&mut self) {
        if !blocca(&self.data).config.mostra(ActiveTab::Monitor) {
            self.expanded_hover = false;
            self.evento(Event::Settings);
            return;
        }
        self.tab = ActiveTab::Monitor;
        (self.motion.dentro, self.motion.previsioni) = (true, true);
        // After a city that could not be saved, it is there to be corrected, as LiquidNotch's window keeps it
        let prima = if matches!(
            blocca(&self.data).citta_problema,
            Some(CityProblem::NotFound | CityProblem::Offline)
        ) {
            self.citta_scritta.clone()
        } else {
            String::new()
        };
        self.motion.scrive.get_or_insert_with(|| Scrive {
            testo: prima,
            citta: true,
            ..Default::default()
        });
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_SCRIVI, WPARAM(0), LPARAM(0));
        }
    }

    fn smetti_di_scrivere(&mut self) {
        if self.motion.scrive.take().is_none() {
            return;
        }
        if !self.cursor_inside && self.expanded_hover {
            self.leave_grace_since = Some(Instant::now() + Duration::from_millis(900));
        }
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_SCRIVI, WPARAM(1), LPARAM(0));
        }
        self.ensure_anim_timer();
    }

    /// A click elsewhere: what was being typed is dropped.
    fn perso_il_fuoco(&mut self) {
        if self.motion.scrive.take().is_some() {
            if !self.cursor_inside && self.expanded_hover {
                self.leave_grace_since = Some(Instant::now());
            }
            self.ensure_anim_timer();
        }
    }

    fn tasto(&mut self, t: Tasto) {
        let Some(s) = &mut self.motion.scrive else {
            return;
        };
        match t {
            Tasto::Esc => self.smetti_di_scrivere(),
            Tasto::Invio => {
                let testo = s.testo.trim().to_string();
                if testo.is_empty() {
                    self.smetti_di_scrivere();
                } else if s.citta {
                    self.smetti_di_scrivere();
                    self.citta_scritta.clone_from(&testo);
                    // The app looks it up, saves it, or drops down why not
                    self.agisci(Action::SetCity(testo));
                } else if beekeeper_core::panel::timer::typed_here(&testo).is_some() {
                    self.smetti_di_scrivere();
                    *blocca(&self.shared.durata) = None;
                    self.agisci(Action::TimerTyped(testo));
                } else {
                    // Not understood: the field shakes
                    (s.no, self.motion.scossa) = (true, 0.0);
                }
            }
            Tasto::Cancella { parola } => {
                s.no = false;
                if parola {
                    let resta = s.testo.trim_end().rfind(' ').map_or(0, |i| i + 1);
                    s.testo.truncate(resta);
                } else {
                    s.testo.pop();
                }
            }
            Tasto::Lettera(c) => {
                s.no = false;
                if s.testo.chars().count() < 60 {
                    s.testo.push(c);
                }
            }
        }
        self.ensure_anim_timer();
    }

    // ── Screens, full screen apps and settings ───────────────────────────────

    /// A look every 180 ms, moving or not: the clock, the screen under the pointer, full screen apps.
    fn occhiata(&mut self) {
        #[cfg(test)]
        scrivania::guarda(self);
        self.segui_voce();
        let (ora, giorno) = monitors::read_clock();
        let (config, mut ridisegna) = {
            let mut g = blocca(&self.data);
            let nuova = g.clock_hhmm != ora || g.date_short != giorno;
            if nuova {
                (g.clock_hhmm, g.date_short) = (ora, giorno);
            }
            (g.config.clone(), nuova)
        };
        if self
            .anteprima
            .is_some_and(|a| a.elapsed().as_secs_f32() > 1.6)
        {
            self.anteprima = None;
            ridisegna = true;
        }
        // "2 min" in an open list goes on
        ridisegna |= self.is_expanded(config.pinned)
            && self.last_present.elapsed() >= Duration::from_secs(1);
        // Follows the pointer to another screen, not while it only passes by or is in use
        let segue = matches!(config.schermo.as_str(), schermi::MOUSE | "pointer");
        let fuori = segue
            && !self.voce
            && self.motion.expand_t.pos < 0.02
            && !self.is_expanded(config.pinned)
            && schermi::mouse_altrove();
        let (altrove, sposta) = segui(self.altrove, fuori, fuori && schermi::lo_cerca());
        self.altrove = altrove;
        if sposta {
            self.riposiziona();
        }
        ridisegna |= self.schermo_intero(config.hide_in_fullscreen, config.finestre);
        // Windows sometimes leaves the excluded window black in captures (after a game): the backdrop asks for a reset
        let (disponibile, reset) = {
            let g = blocca(&self.data);
            (g.backdrop.available, g.backdrop.affinity_reset_seq)
        };
        if disponibile {
            self.affinity_reset_attempts = 0;
        }
        if reset != self.last_affinity_reset_seq && !self.nascosto() {
            self.last_affinity_reset_seq = reset;
            if !config.capturable && self.affinity_reset_attempts < 4 {
                self.affinity_reset_attempts += 1;
                reset_capture_affinity(self.vetro, true, self.affinity_reset_attempts >= 2);
                self.manda_sfondo(BackdropCommand::Refresh);
                ridisegna = true;
            }
        }
        self.aggiorna_visibilita();
        if self.nascosto() {
            return;
        }
        let muove = self.motion.is_animating(&blocca(&self.data));
        if ridisegna || muove {
            self.ensure_anim_timer();
        }
        // Above other topmost windows, but not above our own menu
        if !self.menu_aperto {
            for h in [self.vetro, self.hwnd] {
                unsafe {
                    let _ = SetWindowPos(
                        h,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    /// Out of the way of something full screen, and of windows if the settings ask, unless the voice or a push at the
    /// top edge calls it. True when that state changed.
    fn schermo_intero(&mut self, nascondi: bool, finestre: view::OtherWindows) -> bool {
        let qui = sul_nostro_schermo(self.vetro);
        let intero = is_foreground_fullscreen(self.hwnd) && qui;
        let mut davanti = nascondi && intero;
        if davanti {
            self.coperto = Some(unsafe { GetForegroundWindow() });
        } else if nascondi && !qui && self.coperto.is_some_and(|w| copre_ancora(w, self.vetro)) {
            // The focus went to another screen; the video is still full screen here (the original came back over it).
            davanti = true;
        } else {
            self.coperto = None;
        }
        // Something full screen is not a window to step aside for: the rule above is for it
        let quando = if intero || davanti {
            view::OtherWindows::Visible
        } else {
            finestre
        };
        let via = self.guarda_finestre(quando) && !davanti;
        if self.voce && (davanti || via) && self.chiamato.is_none() {
            self.chiamato = Some(Chiamato::default());
        }
        if self.chiamato.is_some() {
            if !davanti && !via && unsafe { GetForegroundWindow() } != self.hwnd {
                self.chiamato = None;
            } else if self.finito_di_usare() {
                self.torna_su();
            }
        }
        // For a window there is no hurry: whoever is using it finishes first
        let libero = self.in_gioco || !self.cursor_inside && !self.is_expanded(false);
        let fs = self.chiamato.is_none() && (davanti || via && libero);
        let era_via = std::mem::replace(&mut self.via, via);
        self.motion.via = via;
        // A push at the top edge calls it from behind a window; from behind something full screen if the settings
        // allow it, and never over a game
        let chiamabile = fs
            && self.in_gioco
            && !self.user_hidden
            && (via || !self.gioco() && blocca(&self.data).config.chiama_dal_bordo);
        let prima = self.spinge;
        self.spinge = match prima {
            _ if !chiamabile || !schermi::lo_chiama() => 0,
            n if n == u8::MAX || schermi::preme() => u8::MAX,
            n => n + 1,
        };
        if prima == 0 && self.spinge == 1 {
            unsafe { SetTimer(Some(self.hwnd), TIMER_BORDO, 25, None) };
        }
        if fs != self.in_gioco || fs && via != era_via {
            self.fs_cambiato(fs, via, era_via);
            return true;
        }
        if (3..u8::MAX).contains(&self.spinge) {
            self.vieni();
        } else if self.in_gioco && self.fullscreen_hidden && !self.user_hidden {
            // Behind it: only an alert brings it down
            self.motion.passa(0.18);
            let novita = self.motion.novita(&blocca(&self.data));
            if novita {
                self.motion.reset_clock();
                self.tick_and_present();
                if self.motion.hud_remaining > 0.0 {
                    self.fullscreen_hidden = false;
                }
            }
        } else if self.in_gioco && !self.user_hidden && self.motion.rientrata() {
            self.fullscreen_hidden = true;
        }
        false
    }

    /// Goes out of the way, comes back, or goes from behind one thing to another.
    fn fs_cambiato(&mut self, fs: bool, via: bool, era_via: bool) {
        if fs && via {
            // Seen rising; the window goes once it is up
            self.in_gioco = true;
            self.motion.da_parte();
        } else if !fs && era_via {
            (self.in_gioco, self.fullscreen_hidden) = (false, false);
            self.motion.scendi();
            self.motion.reset_clock();
            if !self.user_hidden {
                // Drawn before it shows, or the last picture of before flashes
                self.tick_and_present();
            }
        } else {
            (self.in_gioco, self.fullscreen_hidden) = (fs, fs);
            self.motion.cambia_gioco(fs);
        }
        if fs {
            (self.hover_dwell_since, self.leave_grace_since) = (None, None);
            (self.cursor_inside, self.expanded_hover, self.hovered_hit) = (false, false, None);
        }
        self.ensure_anim_timer();
    }

    /// Is there a window to step aside for? Two looks alike: while one opens or maximizes the answer comes and goes.
    fn guarda_finestre(&mut self, quando: view::OtherWindows) -> bool {
        let (era, conta) = self.ingombro;
        self.ingombro = match schermi::ingombro(quando).is_some() {
            ora if ora == era => (era, 0),
            ora if conta >= 1 => (ora, 0),
            _ => (era, conta + 1),
        };
        self.ingombro.0
    }

    /// Out of hiding to be used, even over something full screen; it goes back when no one uses it.
    fn vieni(&mut self) {
        self.chiamato = Some(Chiamato::default());
        (self.in_gioco, self.fullscreen_hidden, self.spinge) = (false, false, 0);
        self.motion.scendi();
        self.motion.reset_clock();
        self.ensure_anim_timer();
    }

    /// Closed on purpose while out over something full screen: it goes back at once.
    fn basta(&mut self) {
        if let Some(c) = &mut self.chiamato {
            c.basta = true;
            self.expanded_hover = false;
            self.ensure_anim_timer();
        }
    }

    /// Counts the ticks in which nobody uses the called notch.
    fn finito_di_usare(&mut self) -> bool {
        // Also while it listens on after an answer, when the panel has shrunk back
        let usato = self.cursor_inside
            || self.voce
            || blocca(&self.data).voce.state != VoiceState::Idle
            || self.is_expanded(false)
            || self.motion.hud_remaining > 0.0;
        let Some(c) = &mut self.chiamato else {
            return false;
        };
        c.fermo = if usato { 0 } else { c.fermo.saturating_add(1) };
        c.basta || c.fermo >= 4
    }

    fn torna_su(&mut self) {
        self.chiamato = None;
        (self.in_gioco, self.spinge) = (true, u8::MAX);
        (self.hover_dwell_since, self.leave_grace_since) = (None, None);
        (self.cursor_inside, self.expanded_hover, self.hovered_hit) = (false, false, None);
        self.motion.set_cursor(0.0, 0.0, false);
        self.motion.risali();
        self.ensure_anim_timer();
    }

    /// The screen, its scale or the sizes changed: back to its place.
    fn riposiziona(&mut self) {
        let config = blocca(&self.data).config.clone();
        let (dove, dpi) = schermi::prendi(&scelta_schermo(&config.schermo));
        self.renderer
            .misura(dpi, config.scala_pillola, config.scala);
        let (w, h) = self.renderer.phys_size();
        (self.win_x, self.win_y) = (in_mezzo(dove, w), dove.top);
        self.area = RECT::default();
        unsafe {
            let _ = SetWindowPos(
                self.vetro,
                Some(HWND_TOPMOST),
                self.win_x,
                self.win_y,
                w,
                h,
                SWP_NOACTIVATE,
            );
        }
        aggiorna_periodo();
        self.manda_regione();
        if !self.nascosto() {
            reset_capture_affinity(self.vetro, !config.capturable, false);
            self.manda_sfondo(BackdropCommand::Refresh);
        }
        self.ridisegna();
    }

    /// Puts the settings in force, redoing only what changed (`feed::config` set the clock switch).
    fn applica(&mut self) {
        risparmia_a_batteria();
        let config = blocca(&self.data).config.clone();
        animation::animazioni(config.animazioni);
        let prima = std::mem::replace(&mut self.in_vigore, config.clone());
        let (ora, giorno) = monitors::read_clock();
        {
            let mut g = blocca(&self.data);
            (g.clock_hhmm, g.date_short) = (ora, giorno);
        }
        self.imposta_sfondo(config.vetro_vivo);
        if prima.schermo != config.schermo
            || (prima.scala, prima.scala_pillola) != (config.scala, config.scala_pillola)
        {
            self.riposiziona();
            // The closed panel can't be seen: it opens a moment to show its new size
            if prima.scala != config.scala {
                self.anteprima = Some(Instant::now());
            }
        }
        if prima.capturable != config.capturable && !self.nascosto() {
            reset_capture_affinity(self.vetro, !config.capturable, false);
            self.manda_sfondo(BackdropCommand::Refresh);
        }
        self.ensure_anim_timer();
    }

    // ── Live glass ───────────────────────────────────────────────────────────

    /// Its thread runs only while the setting is on.
    fn imposta_sfondo(&mut self, vivo: bool) {
        if vivo && self.sfondo.is_none() {
            let (tx, rx) = mpsc::channel();
            spawn_backdrop_worker(self.data.clone(), rx);
            self.sfondo = Some(tx);
            self.sfondo_attivo = false;
            // The new thread has not been asked for the screen's sides yet
            self.bordo_chiesto = None;
            self.manda_regione();
            self.sync_backdrop();
        } else if !vivo && self.sfondo.is_some() {
            // Inactive first, and the screen's sides let go, so that it stops capturing and ends once the channel closes
            self.manda_sfondo(BackdropCommand::Active(false));
            self.guarda_bordo(None);
            self.sfondo = None;
        }
    }

    fn manda_sfondo(&self, c: BackdropCommand) {
        if let Some(tx) = &self.sfondo {
            let _ = tx.send(c);
        }
    }

    fn manda_regione(&self) {
        let (w, h) = self.renderer.phys_size();
        self.manda_sfondo(BackdropCommand::Region {
            x: self.win_x,
            y: self.win_y,
            w: w.max(1) as u32,
            h: h.max(1) as u32,
        });
    }

    /// No capture while hidden, over something full screen that only an alert came over, or called over a game: the
    /// glass turns dark and costs no frames there. Behind a mere window it stays live.
    fn sync_backdrop(&mut self) {
        let attivo = !self.nascosto()
            && (self.via || !self.in_gioco && !(self.chiamato.is_some() && self.gioco()));
        if self.sfondo.is_some() && attivo != self.sfondo_attivo {
            self.sfondo_attivo = attivo;
            self.manda_sfondo(BackdropCommand::Active(attivo));
        }
    }

    /// What fills the screen is a game (`Notch::game`).
    fn gioco(&self) -> bool {
        self.shared.gioco.load(Ordering::Relaxed)
    }

    /// The window is closing: its helpers stop.
    fn spegni(&mut self) {
        COMANDI.store(0, Ordering::Release);
        self.stop_anim_timer_if_idle(false);
        self.imposta_sfondo(false);
        if self.pagina.take().is_some() {
            self.uscite.push(Uscita::Pagina(None));
        }
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
            let _ = DestroyWindow(self.vetro);
        }
    }
}

/// The drawing shows an action before the app has carried it out.
fn rifletti(d: &mut AppData, a: &Action) {
    match a {
        Action::Volume(v) => d.audio.volume = *v,
        Action::VolumeStep(passo) => {
            d.audio.volume = (d.audio.volume + passo).clamp(0.0, 1.0);
            d.audio.muted &= *passo <= 0.0;
        }
        Action::ToggleMute => d.audio.muted = !d.audio.muted,
        Action::Brightness(v) => {
            if (d.brightness.level - v).abs() > 0.002 {
                d.brightness.hud_seq += 1;
            }
            d.brightness.level = *v;
        }
        Action::MicVolume(v) => d.mic.volume = *v,
        Action::ToggleMic => d.mic.muted = !d.mic.muted,
        Action::AppVolume(pid, v) => d
            .audio
            .sessions
            .iter_mut()
            .filter(|s| s.pid == *pid)
            .for_each(|s| s.volume = *v),
        Action::ToggleApp(pid) => d
            .audio
            .sessions
            .iter_mut()
            .filter(|s| s.pid == *pid)
            .for_each(|s| s.muted = !s.muted),
        Action::Output(id) => d
            .audio
            .devices
            .iter_mut()
            .for_each(|x| x.is_default = x.id == *id),
        Action::NightLight(si) => d.notturna = Some(*si),
        Action::DoNotDisturb(si) => d.silenzio = *si,
        Action::StayAwake(si) => d.sveglio = *si,
        Action::PlayPause => d.media.playing = !d.media.playing,
        Action::Seek(v) => d.media.position_secs = v * d.media.duration_secs,
        Action::TimerStart { secs, label } => {
            // Resuming with what is left keeps the timer's length
            if *secs != d.timer.remaining_secs || *secs >= d.timer.total_secs {
                (d.timer.total_secs, d.timer.remaining_secs) = (*secs, *secs);
            }
            d.timer.running = true;
            d.timer.etichetta.clone_from(label);
        }
        Action::TimerPause => d.timer.running = false,
        Action::TimerReset => {
            (d.timer.running, d.timer.remaining_secs) = (false, d.timer.total_secs)
        }
        _ => {}
    }
}

fn della_voce(id: HitId) -> bool {
    HitId::RISPOSTA.contains(&id)
        || matches!(id, HitId::NotaTasto | HitId::Chiudi | HitId::Microfono)
}

fn cursore() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

/// Following the pointer to another screen: after it has been there for three looks, or at once when it pushes at
/// where the notch would be. Takes and gives back the looks counted so far, and says whether to move.
fn segui(giri: u8, fuori: bool, cerca: bool) -> (u8, bool) {
    let giri = match (fuori, cerca) {
        (false, _) => 0,
        (true, true) => 3,
        (true, false) => giri + 1,
    };
    if giri >= 3 { (0, true) } else { (giri, false) }
}

/// Fewer frames, to save power, as the settings say: by default on battery, as the original.
fn risparmia_a_batteria() {
    let mut s = SYSTEM_POWER_STATUS::default();
    let batteria = unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.ACLineStatus == 0;
    let risparmia = risparmio(crate::PRESTAZIONI.load(Ordering::Relaxed), batteria);
    crate::RISPARMIA.store(risparmia, Ordering::Relaxed);
}

fn risparmio(prestazioni: u8, batteria: bool) -> bool {
    match prestazioni {
        p if p == view::Performance::Smooth as u8 => false,
        p if p == view::Performance::Saver as u8 => true,
        _ => batteria,
    }
}

/// Windows' notification centre: Win+N.
fn centro_notifiche() {
    let tasto = |vk: VIRTUAL_KEY, su: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if su {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        },
    };
    let n = VIRTUAL_KEY(b'N'.into());
    let tasti = [
        tasto(VK_LWIN, false),
        tasto(n, false),
        tasto(n, true),
        tasto(VK_LWIN, true),
    ];
    unsafe {
        SendInput(&tasti, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Shows or hides both windows. The capture exclusion comes off before hiding and goes back after showing: else
/// Windows 11 leaves a black square in captures for a window that was hidden and shown again.
fn mostra(hwnd: HWND, vetro: HWND, visibile: bool, escludi: bool, clic: bool) {
    unsafe {
        if visibile {
            let _ = ShowWindow(vetro, SW_SHOWNOACTIVATE);
            if clic {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            set_capture_exclusion(vetro, false);
            if escludi {
                set_capture_exclusion(vetro, true);
            }
        } else {
            set_capture_exclusion(vetro, false);
            let _ = ShowWindow(vetro, SW_HIDE);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// Sets the capture exclusion again on a shown window; `ricicla` also hides and shows it, for when Windows keeps
/// masking it black.
fn reset_capture_affinity(vetro: HWND, escludi: bool, ricicla: bool) {
    set_capture_exclusion(vetro, false);
    if ricicla {
        unsafe {
            let _ = ShowWindow(vetro, SW_HIDE);
            let _ = DwmFlush();
            let _ = ShowWindow(vetro, SW_SHOWNOACTIVATE);
        }
    }
    if escludi {
        set_capture_exclusion(vetro, true);
    }
}

/// Periodo di aggiornamento del monitor, per avanzare le molle a passi regolari.
fn aggiorna_periodo() {
    animation::imposta_periodo(1.0 / schermi::hertz().clamp(30, 500) as f32);
}

fn in_mezzo(schermo: RECT, larga: i32) -> i32 {
    (schermo.left + schermo.right - larga) / 2
}

/// The screen that the setting names, as `schermi` knows it: "" the main one, "pointer" the mouse's, else a monitor
/// by its id, name or device ("\\.\DISPLAY1").
fn scelta_schermo(nome: &str) -> String {
    match nome {
        "" | schermi::MOUSE => nome.into(),
        "pointer" => schermi::MOUSE.into(),
        _ => schermi::tutti()
            .into_iter()
            .find(|s| s.id == nome || s.nome == nome || dispositivo(s.area) == nome)
            .map_or_else(|| nome.into(), |s| s.id),
    }
}

fn dispositivo(area: RECT) -> String {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    unsafe {
        let h = MonitorFromRect(&area, MONITOR_DEFAULTTOPRIMARY);
        if !GetMonitorInfoW(h, &mut i as *mut _ as *mut MONITORINFO).as_bool() {
            return String::new();
        }
    }
    let n = i
        .szDevice
        .iter()
        .position(|c| *c == 0)
        .unwrap_or(i.szDevice.len());
    String::from_utf16_lossy(&i.szDevice[..n])
}

/// What is used is on the notch's screen? A full screen video on another one is no bother.
fn sul_nostro_schermo(vetro: HWND) -> bool {
    unsafe {
        MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY)
            == MonitorFromWindow(vetro, MONITOR_DEFAULTTOPRIMARY)
    }
}

fn is_foreground_fullscreen(self_hwnd: HWND) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    fg != self_hwnd && copre_lo_schermo(fg)
}

/// Whether a window that covered the notch's screen still does.
fn copre_ancora(w: HWND, vetro: HWND) -> bool {
    let qui = unsafe {
        IsWindow(Some(w)).as_bool()
            && IsWindowVisible(w).as_bool()
            && !IsIconic(w).as_bool()
            && MonitorFromWindow(w, MONITOR_DEFAULTTOPRIMARY)
                == MonitorFromWindow(vetro, MONITOR_DEFAULTTOPRIMARY)
    };
    qui && copre_lo_schermo(w)
}

fn classe(h: HWND) -> String {
    let mut c = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut c) };
    String::from_utf16_lossy(&c[..n.max(0) as usize])
}

fn copre_lo_schermo(fg: HWND) -> bool {
    if fg.is_invalid()
        || matches!(
            classe(fg).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow"
        )
    {
        return false;
    }
    unsafe {
        let mut wr = RECT::default();
        if GetWindowRect(fg, &mut wr).is_err() {
            return false;
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY), &mut mi).as_bool() {
            return false;
        }
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        full_screen(wr, mi.rcMonitor, IsZoomed(fg).as_bool(), style)
    }
}

/// A maximised window keeps its frame to be restored and resized, also one that draws its own title bar, and with the
/// taskbar hidden it covers the whole screen; a full screen game or video drops the frame.
fn full_screen(window: RECT, screen: RECT, zoomed: bool, style: u32) -> bool {
    let framed = style & WS_CAPTION.0 == WS_CAPTION.0 || style & WS_THICKFRAME.0 != 0;
    !(zoomed && framed)
        && window.left <= screen.left
        && window.top <= screen.top
        && window.right >= screen.right
        && window.bottom >= screen.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_told_without_what_follows_its_colon() {
        let message: Box<dyn std::any::Any + Send> =
            Box::new(String::from("no card for: secret.txt"));
        assert_eq!(what_failed(&*message), "no card for");
        let message: Box<dyn std::any::Any + Send> = Box::new("index out of bounds");
        assert_eq!(what_failed(&*message), "index out of bounds");
    }

    #[test]
    fn solo_la_luminosita_cambiata_dal_notch_mostra_la_barra() {
        let level = |brightness: f32| Snapshot {
            controls: Some(beekeeper_core::panel::Controls {
                brightness: Some(brightness),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut d = AppData::default();
        crate::feed::panel(&mut d, level(0.5));
        let prima = d.brightness.hud_seq;
        // Changed elsewhere, as by the laptop's keys: no bar of ours
        crate::feed::panel(&mut d, level(0.8));
        assert_eq!((d.brightness.level, d.brightness.hud_seq), (0.8, prima));
        rifletti(&mut d, &Action::Brightness(0.6));
        assert_eq!((d.brightness.level, d.brightness.hud_seq), (0.6, prima + 1));
        println!("notch seen T67: the brightness bar only for changes made from the notch");
    }

    #[test]
    fn it_follows_the_pointer_after_three_looks_or_at_once_at_the_top() {
        let mut giri = 0;
        let moves: Vec<bool> = [true, true, false, true, true, true]
            .into_iter()
            .map(|there| {
                let (seen, go) = segui(giri, there, false);
                giri = seen;
                go
            })
            .collect();
        assert_eq!(moves, [false, false, false, false, false, true]);
        assert_eq!(segui(0, true, true), (0, true));
    }

    #[test]
    fn a_maximised_editor_is_not_full_screen() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        // A maximised window's frame reaches past the screen's edges
        let over = RECT {
            left: -8,
            top: -8,
            right: 1928,
            bottom: 1088,
        };
        // The taskbar hidden, and an editor that draws its own title bar
        assert!(!full_screen(over, screen, true, WS_THICKFRAME.0));
        assert!(!full_screen(
            over,
            screen,
            true,
            WS_CAPTION.0 | WS_THICKFRAME.0
        ));
        // A game, or a video full screen
        assert!(full_screen(screen, screen, false, WS_POPUP.0));
        assert!(full_screen(screen, screen, true, WS_POPUP.0));
        assert!(!full_screen(
            RECT {
                bottom: 1032,
                ..screen
            },
            screen,
            false,
            WS_POPUP.0
        ));
    }

    #[test]
    fn a_flick_is_forgotten_when_held_still() {
        let mut t = Tirata {
            id: 1,
            da: 0.0,
            mossa: true,
            ultimo: 0.0,
            quando: Instant::now() - Duration::from_millis(100),
            al_secondo: 0.0,
        };
        // 100 DIP in about 0.1 s, smoothed by half
        t.segui(100.0);
        assert!(t.lancio() > 300.0 && t.lancio() <= 500.0, "{}", t.lancio());
        t.quando -= Duration::from_millis(100);
        assert_eq!(t.lancio(), 0.0);
    }

    #[test]
    fn saver_saves_smooth_never_auto_on_battery() {
        let auto = view::Performance::Auto as u8;
        let saver = view::Performance::Saver as u8;
        let smooth = view::Performance::Smooth as u8;
        assert_eq!(
            [saver, smooth, auto].map(|p| (risparmio(p, false), risparmio(p, true))),
            [(true, true), (false, false), (false, true)]
        );
    }
}
