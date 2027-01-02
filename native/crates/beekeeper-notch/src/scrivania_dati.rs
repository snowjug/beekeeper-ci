//! The panel's data and actions on the real glass: what a click, the wheel or typing there asks the app for, and which
//! page then shows, for the rows of "## tools:" in `native/NOTCH-PARITY.md`. A child of `scrivania`, which lends it the
//! mouse, the keyboard and the report; what it feeds the glass is made up.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use beekeeper_core::panel::cards::{self, History, Weather, WeatherNow};
use beekeeper_core::panel::{self, Action, Pick, Snapshot, limits};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_WHEEL, VIRTUAL_KEY, VK_BACK,
    VK_CONTROL, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SendMessageW, WM_CANCELMODE};

use super::super::{Notch, blocca};
use super::*;
use crate::animation::{Satellite, TransientHudKind};

/// What else the window shows, at its last look.
#[derive(Clone, Default)]
struct Piu {
    /// Goes up at every look.
    looks: u64,
    /// The bar or toast that shows, and how long it lasts.
    hud: Option<(TransientHudKind, f32)>,
    toast: String,
    /// The size that the glass is going to, in DIP.
    size: (f32, f32),
    /// Screen pixels in a DIP of the drawing.
    dip: f32,
    bubbles: Vec<Satellite>,
    /// The light of a waiting agent is on.
    glow: bool,
    /// The typed line was not understood.
    no: bool,
    /// The agent pinned in the AI pick, and those that the pick shows.
    pinned: String,
    rings: Vec<String>,
    /// The program of the System page's card.
    top: Option<String>,
}

static PIU: Mutex<Option<Piu>> = Mutex::new(None);

/// Called by `scrivania` after each of its looks.
pub(super) fn guarda(ui: &UiState) {
    let m = &ui.motion;
    let wide = ui.renderer.pixel(1000.0, 0.0).0 - ui.renderer.pixel(0.0, 0.0).0;
    let seen = {
        let d = blocca(&ui.data);
        Piu {
            looks: piu().looks + 1,
            hud: (m.hud_remaining > 0.0).then_some((m.hud_kind, m.hud_total)),
            toast: d.action_toast.clone(),
            size: (m.w.target, m.h.target),
            dip: wide as f32 / 1000.0,
            bubbles: m.bolle.iter().map(|b| b.cosa.clone()).collect(),
            glow: m.luce_attesa() > 0.05,
            no: m.scrive.as_ref().is_some_and(|s| s.no),
            pinned: d.config.agente.clone(),
            rings: crate::voci::agenti(&d).iter().map(|a| a.chiave()).collect(),
            top: d.primo_processo.as_ref().map(|p| p.nome.to_string()),
        }
    };
    *blocca(&PIU) = Some(seen);
}

fn piu() -> Piu {
    blocca(&PIU).clone().unwrap_or_default()
}

/// Waits for a whole look that started after now.
fn fresh() -> bool {
    let n = piu().looks;
    until(5, || piu().looks >= n + 2)
}

/// Where `id` is once it has stopped moving: the same at two looks.
fn settled(id: HitId) -> Option<(i32, i32)> {
    let end = Instant::now() + Duration::from_secs(5);
    fresh();
    while Instant::now() < end {
        let (before, n) = (zone(id), piu().looks);
        until(2, || piu().looks > n);
        if before.is_some() && zone(id) == before {
            return before;
        }
    }
    None
}

/// Where each of `ids` is, once the first has stopped moving.
fn spots<const N: usize>(ids: [HitId; N]) -> Option<[(i32, i32); N]> {
    settled(ids[0])?;
    let mut all = [(0, 0); N];
    for (spot, id) in all.iter_mut().zip(ids) {
        *spot = zone(id)?;
    }
    Some(all)
}

/// A click on `id`, once it is still.
fn hit(id: HitId) -> bool {
    match settled(id) {
        Some(at) => {
            point(at);
            click();
            true
        }
        None => false,
    }
}

fn clear(registro: &Registro) {
    blocca(&registro.actions).clear();
    blocca(&registro.events).clear();
}

fn asked(registro: &Registro, wanted: impl Fn(&Action) -> bool) -> bool {
    until(4, || blocca(&registro.actions).iter().any(&wanted))
}

fn nothing_asked(registro: &Registro) -> bool {
    blocca(&registro.actions).is_empty()
}

/// A click on `id` asks the app for `wanted`.
fn click_asks(registro: &Registro, id: HitId, wanted: impl Fn(&Action) -> bool) -> bool {
    clear(registro);
    hit(id) && asked(registro, wanted)
}

/// The panel opened at `page`, grown.
fn show(notch: &Notch, page: panel::Page, tab: ActiveTab) -> bool {
    leave();
    open(notch, page);
    wait(6, |v| v.aperto && v.tab == tab && v.grown > 0.99) && fresh()
}

/// `dx`, `dy` DIP away from `at`.
fn off(at: (i32, i32), dx: f32, dy: f32) -> (i32, i32) {
    let k = piu().dip;
    (
        at.0 + (dx * k).round() as i32,
        at.1 + (dy * k).round() as i32,
    )
}

/// How far `to` is from `from` across, in DIP.
fn across(from: (i32, i32), to: (i32, i32)) -> f32 {
    (to.0 - from.0) as f32 / piu().dip
}

/// How far `to` is below `from`, in DIP.
fn below(from: (i32, i32), to: (i32, i32)) -> f32 {
    (to.1 - from.1) as f32 / piu().dip
}

fn near(a: i32, b: i32) -> bool {
    (a - b).abs() <= 3
}

fn turn(notches: i32) {
    send(&[mouse(MOUSEEVENTF_WHEEL, 0, 0, (notches * 120) as u32)]);
    pause(80);
}

fn type_text(text: &str) {
    for unit in text.encode_utf16() {
        send(&[
            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ]);
        pause(30);
    }
}

fn ctrl_backspace() {
    let down = KEYBD_EVENT_FLAGS(0);
    send(&[
        key(VK_CONTROL, 0, down),
        key(VK_BACK, 0, down),
        key(VK_BACK, 0, KEYEVENTF_KEYUP),
        key(VK_CONTROL, 0, KEYEVENTF_KEYUP),
    ]);
    pause(80);
}

/// A click on a text field takes the keyboard.
fn take_keyboard(id: HitId) -> bool {
    hit(id) && wait(3, |v| v.scrive.is_some()) && {
        // Had Windows not given it, the field would have gone at once
        fresh();
        look().scrive.is_some()
    }
}

// ── Made-up data ─────────────────────────────────────────────────────────────

const SKY: WeatherNow = WeatherNow {
    temp_c: 6.0,
    low_c: 1.0,
    high_c: 9.0,
    code: 0,
    is_day: false,
    stale: false,
};

fn now() -> i64 {
    crate::t3::adesso()
}

fn sensors() -> panel::Sensors {
    let gb = 1_u64 << 30;
    panel::Sensors {
        cpu_load: 0.23,
        cpu_temp_c: Some(56.0),
        ram_used: 14 * gb,
        ram_total: 32 * gb,
        gpu: Some(panel::Gpu {
            name: "RTX 5070".into(),
            temp_c: 52.0,
            load: 0.37,
            watts: 118.0,
            vram_used: 5 * gb,
            vram_total: 12 * gb,
        }),
        net_down: 6_000_000,
        ..Default::default()
    }
}

/// The cards as the app builds them.
fn cards_of(picks: &[Pick], sensors: &panel::Sensors, weather: Weather) -> Vec<panel::Card> {
    let history = History::default();
    cards::cards(picks, sensors, &history, weather, Default::default(), false)
}

fn forecast() -> panel::Forecast {
    panel::Forecast {
        city: "Rome".into(),
        temp: 6,
        low: 1,
        high: 9,
        hours: (0..8)
            .map(|i| panel::Hour {
                hour: (22 + 2 * i) % 24,
                code: 1,
                day: false,
                temp: 5,
            })
            .collect(),
        days: (0..5)
            .map(|i| panel::Day {
                weekday: i,
                code: 3,
                low: 2,
                high: 9,
            })
            .collect(),
        ..Default::default()
    }
}

fn claude() -> limits::Agent {
    let window = |minutes, used| limits::Window {
        minutes,
        used,
        resets: Some(now() + 9_000),
    };
    limits::Agent {
        name: "Claude".into(),
        group: String::new(),
        windows: vec![window(300, 44.0), window(10_080, 57.0)],
        provider: "claudeAgent".into(),
        read: now(),
    }
}

fn usage(name: &str, used: f32, active: bool) -> view::Usage {
    let window = |minutes, used_percent| view::Window {
        minutes,
        used_percent,
        resets: Some(now() + 9_000),
    };
    view::Usage {
        name: name.into(),
        group: String::new(),
        windows: vec![window(300, used), window(10_080, 20.0)],
        active,
    }
}

fn level(level: f32) -> panel::Level {
    panel::Level {
        level,
        muted: false,
    }
}

fn device(id: &str, current: bool) -> panel::Device {
    panel::Device {
        id: id.into(),
        name: id.into(),
        current,
    }
}

fn controls() -> panel::Controls {
    panel::Controls {
        volume: level(0.5),
        mic: Some(panel::Mic {
            name: "Microphone".into(),
            sound: level(0.5),
            peak: 0.0,
        }),
        outputs: vec![
            device("Speakers", true),
            device("Headphones", false),
            device("TV", false),
        ],
        night_light: Some(false),
        ..Default::default()
    }
}

fn with_controls(controls: panel::Controls) -> Snapshot {
    Snapshot {
        controls: Some(controls),
        ..Default::default()
    }
}

fn song(playing: bool) -> panel::Media {
    panel::Media {
        playing,
        title: "Midnight Harbour".into(),
        artist: "The Example Band".into(),
        app: "Spotify".into(),
        position_secs: 60.0,
        duration_secs: 200.0,
        can_seek: true,
        ..Default::default()
    }
}

fn with_media(media: Option<panel::Media>) -> Snapshot {
    Snapshot {
        media,
        controls: Some(controls()),
        ..Default::default()
    }
}

fn program(name: &str, cpu: f32, mb: u64, window: bool) -> panel::Program {
    panel::Program {
        name: name.into(),
        cpu,
        memory: mb << 20,
        window,
        ..Default::default()
    }
}

fn with_programs(programs: Vec<panel::Program>) -> Snapshot {
    Snapshot {
        system: Some(panel::System {
            sensors: sensors(),
            programs,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn with_timer(running: bool, remaining_secs: u32, total_secs: u32) -> Snapshot {
    Snapshot {
        timer: panel::Timer {
            running,
            remaining_secs,
            total_secs,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// The timer as given: a running one first, so that a length set on the glass is forgotten.
fn set_timer(notch: &Notch, running: bool, remaining: u32, total: u32) {
    notch.panel(with_timer(true, remaining, total));
    if !running {
        notch.panel(with_timer(false, remaining, total));
    }
    fresh();
}

fn starts(secs: u32) -> impl Fn(&Action) -> bool {
    move |a: &Action| matches!(a, Action::TimerStart { secs: s, .. } if *s == secs)
}

// ── The checks ───────────────────────────────────────────────────────────────

pub(super) fn drive(notch: &Notch, registro: &Registro, report: &mut Report) {
    // Report only until these have passed once on the Windows CI: a wrong expectation here must not fail every build.
    let failed = report.failed;
    // From a known state: the checks before leave their own.
    notch.agents(Vec::new());
    notch.notifications(Vec::new());
    notch.shelf(Vec::new());
    notch.clipboard(Vec::new());
    settings(notch, |_| {});
    notch.panel(with_controls(controls()));
    let wheel = wheel_works(registro);
    if !wheel {
        report.unseen("T49 T56 T65 T111", "the wheel did not reach the glass here");
    }
    home(notch, registro, report);
    controls_page(notch, registro, report);
    brightness(notch, registro, report, wheel);
    quiet(notch, registro, report);
    mixer(notch, registro, report, wheel);
    if wheel {
        volume_wheel(notch, registro, report);
    }
    media(notch, registro, report);
    weather(notch, registro, report);
    programs(notch, registro, report);
    timer(notch, registro, report, wheel);
    typing(notch, registro, report);
    bubbles(notch, registro, report);
    huds(notch, report);
    alert_pages(notch, report);
    agents(notch, registro, report);
    settings(notch, |_| {});
    notch.usage(Vec::new());
    notch.panel(Snapshot::default());
    leave();
    report.failed = failed;
}

fn wheel_works(registro: &Registro) -> bool {
    leave();
    pause(2500);
    clear(registro);
    point(pill());
    turn(1);
    let works = asked(registro, |a| matches!(a, Action::VolumeStep(_)));
    leave();
    works
}

fn home(notch: &Notch, registro: &Registro, report: &mut Report) {
    settings(notch, |c| c.pages.agents = false);
    notch.usage(vec![usage("Claude", 44.0, true)]);
    let picks = [Pick::Ram, Pick::Weather, Pick::Date];
    let mut cards = cards_of(&picks, &sensors(), Weather::Known(&SKY));
    if let Some(ai) = limits::card(&[&claude()], true, now()) {
        cards.insert(1, ai);
    }
    notch.panel(Snapshot {
        cards: cards.clone(),
        forecast: Some(forecast()),
        ..Default::default()
    });
    let shown = show(notch, panel::Page::Home, ActiveTab::Casa);
    let Some([ram, ai, sky]) = spots([HitId::Casa0, HitId::Casa1, HitId::Casa2]).filter(|_| shown)
    else {
        report.check("T24", "Home has a card for each pick", false);
        return;
    };
    let step = across(ram, ai);
    report.check(
        "T24",
        &format!("four picks make four cards of one width, 10 DIP apart ({step:.1} DIP a step)"),
        (step - 130.5).abs() < 3.0 && near(ai.0 - ram.0, sky.0 - ai.0),
    );
    clear(registro);
    point((2 * sky.0 - ai.0, sky.1));
    click();
    pause(600);
    report.check(
        "T37",
        "a click on the date card does nothing",
        look().tab == ActiveTab::Casa && nothing_asked(registro),
    );
    let system = hit(HitId::Casa0)
        && wait(3, |v| v.tab == ActiveTab::Monitor)
        && fresh()
        && look().has(HitId::ProcApri);
    report.check("T37", "a click on a stats card opens System", system);
    let agents = hit(HitId::TabCasa)
        && wait(3, |v| v.tab == ActiveTab::Casa)
        && hit(HitId::Casa1)
        && wait(3, |v| v.tab == ActiveTab::Agenti && v.has(HitId::Ag0));
    report.check("T37", "a click on the AI card opens Agents", agents);
    let weather = hit(HitId::TabCasa)
        && wait(3, |v| v.tab == ActiveTab::Casa)
        && hit(HitId::Casa2)
        && wait(3, |v| v.tab == ActiveTab::Monitor)
        && fresh()
        && look().has(HitId::Citta)
        && look().has(HitId::ProcEsci);
    report.check(
        "T37 T100",
        "a click on the weather card opens the forecast",
        weather,
    );
    let back = hit(HitId::TabCasa)
        && wait(3, |v| v.tab == ActiveTab::Casa)
        && hit(HitId::Casa0)
        && wait(3, |v| v.tab == ActiveTab::Monitor)
        && fresh()
        && look().has(HitId::ProcApri)
        && !look().has(HitId::ProcEsci);
    report.check(
        "T37",
        "after the forecast, a stats card opens System, not the forecast again",
        back,
    );

    // A battery, and the graphics card's two picks in one card
    let mut laptop = sensors();
    laptop.battery = Some((55, false));
    let picks = [Pick::Battery, Pick::Ram, Pick::GpuTemp, Pick::GpuLoad];
    let cards_b = cards_of(&picks, &laptop, Weather::Unknown);
    notch.panel(Snapshot {
        cards: cards_b,
        ..Default::default()
    });
    let shown = show(notch, panel::Page::Home, ActiveTab::Casa);
    match spots([HitId::Casa1, HitId::Casa2]).filter(|_| shown) {
        Some([ram, gpu]) => {
            let step = across(ram, gpu);
            report.check(
                "T25",
                &format!("the GPU's temperature and load make one card ({step:.1} DIP a step)"),
                (step - 174.0).abs() < 3.0 && !look().has(HitId::Casa3),
            );
            clear(registro);
            point((2 * ram.0 - gpu.0, ram.1));
            click();
            pause(600);
            report.check(
                "T37",
                "a click on the battery card does nothing",
                look().tab == ActiveTab::Casa
                    && !look().has(HitId::Casa0)
                    && nothing_asked(registro),
            );
        }
        None => report.check("T25", "Home shows the cards of a laptop", false),
    }

    // The song strip under the cards; the cards get shorter for it
    notch.panel(Snapshot {
        cards: cards.clone(),
        media: Some(song(false)),
        controls: Some(controls()),
        ..Default::default()
    });
    let shown = show(notch, panel::Page::Home, ActiveTab::Casa);
    let strip = [
        HitId::Casa0,
        HitId::CasaBrano,
        HitId::MediaPrev,
        HitId::MediaPlayPause,
        HitId::MediaNext,
    ];
    match spots(strip).filter(|_| shown) {
        Some([short, ..]) => {
            let up = below(short, ram);
            report.check(
                "T24 T39",
                &format!("with a song the cards are 106 DIP tall, not 166 (middle {up:.1} higher)"),
                (up - 30.0).abs() < 2.5,
            );
            let previous = click_asks(registro, HitId::MediaPrev, |a| *a == Action::Previous);
            let next = click_asks(registro, HitId::MediaNext, |a| *a == Action::Next);
            let play = click_asks(registro, HitId::MediaPlayPause, |a| *a == Action::PlayPause);
            report.check(
                "T39 T81",
                "the song strip's buttons ask for previous, next and play",
                previous && next && play,
            );
            let media = hit(HitId::CasaBrano) && wait(3, |v| v.tab == ActiveTab::Media);
            report.check("T39", "a click on the strip's song opens Media", media);
        }
        None => report.check("T39", "a song puts its strip under the cards", false),
    }

    // The weather card without a city, and offline
    let picks = [Pick::Weather, Pick::Ram];
    notch.panel(Snapshot {
        cards: cards_of(&picks, &sensors(), Weather::Unknown),
        ..Default::default()
    });
    let shown = show(notch, panel::Page::Home, ActiveTab::Casa) && settled(HitId::Casa1).is_some();
    report.check(
        "T32",
        "offline, the weather card is no button",
        shown && !look().has(HitId::Casa0) && !look().has(HitId::Citta),
    );
    notch.panel(Snapshot {
        cards: cards_of(&picks, &sensors(), Weather::NoCity),
        no_city: true,
        ..Default::default()
    });
    if show(notch, panel::Page::Home, ActiveTab::Casa) && take_keyboard(HitId::Citta) {
        clear(registro);
        type_text("Pune");
        tap(VK_RETURN);
        let saved = asked(registro, |a| *a == Action::SetCity("Pune".into()));
        report.check(
            "T32 T105",
            "\"Choose a city\" takes a typed city and asks the app to save it",
            saved && look().tab == ActiveTab::Monitor,
        );
    } else {
        report.unseen("T32 T105", "the city field did not take the keyboard here");
    }

    // Nothing picked
    notch.panel(Snapshot::default());
    let shown = show(notch, panel::Page::Home, ActiveTab::Casa);
    let settings_asked =
        shown && click_asks(registro, HitId::ImpTutte, |a| *a == Action::OpenSettings);
    report.check(
        "T38",
        "with no picks the star tile asks for the notch's settings, and the panel closes",
        settings_asked && wait(3, |v| !v.aperto),
    );

    // A card only opens a page that is on; the AI limits' tab always is, while there are limits to show
    settings(notch, |c| c.pages.system = false);
    notch.panel(Snapshot {
        cards,
        ..Default::default()
    });
    let shown =
        show(notch, panel::Page::Home, ActiveTab::Casa) && settled(HitId::TabCasa).is_some();
    report.check(
        "T37",
        "with System off, the stats and weather cards are no buttons",
        shown
            && look().has(HitId::Casa1)
            && [HitId::Casa0, HitId::Casa2].iter().all(|c| !look().has(*c)),
    );
    settings(notch, |_| {});
    notch.usage(Vec::new());

    // Closed and opened again by the pointer, the panel starts from Home, whatever page it was on
    notch.panel(with_controls(controls()));
    let elsewhere = show(notch, panel::Page::Controls, ActiveTab::ControlCenter);
    notch.close();
    leave();
    pause(2500);
    point(pill());
    report.check(
        "T24",
        "closed and opened again, the panel starts from Home",
        elsewhere && wait(5, |v| v.aperto && v.tab == ActiveTab::Casa),
    );
    notch.close();
    leave();
}

fn controls_page(notch: &Notch, registro: &Registro, report: &mut Report) {
    notch.panel(with_controls(controls()));
    let shown = show(notch, panel::Page::Controls, ActiveTab::ControlCenter);
    let targets = [
        HitId::CcVolSlider,
        HitId::CcMicSlider,
        HitId::CcDeviceCycle,
        HitId::CcMicToggle,
        HitId::ActNightLight,
        HitId::Silenzio,
        HitId::Sveglio,
        HitId::ActSnip,
        HitId::ActTaskMgr,
    ];
    let Some([volume, mic, out, t_mic, night, quiet, awake, snip, programs]) =
        spots(targets).filter(|_| shown)
    else {
        report.check("T41", "Controls has its sliders and tiles", false);
        return;
    };
    let column = near(volume.0, mic.0) && near(volume.0, out.0) && volume.0 < t_mic.0;
    let rows = (below(volume, mic) - 59.0).abs() < 3.0 && (below(mic, out) - 59.0).abs() < 3.0;
    let grid = near(t_mic.1, volume.1)
        && near(night.1, volume.1)
        && near(quiet.1, mic.1)
        && near(awake.1, mic.1)
        && near(snip.1, out.1)
        && near(programs.1, out.1)
        && near(t_mic.0, quiet.0)
        && near(t_mic.0, snip.0)
        && near(night.0, awake.0)
        && near(night.0, programs.0)
        && t_mic.0 < night.0;
    report.check(
        "T41",
        "volume, microphone and output 59 DIP apart on the left, the six tiles in two columns on the right",
        column && rows && grid,
    );

    let toggled = click_asks(registro, HitId::CcMicToggle, |a| *a == Action::ToggleMic);
    report.check(
        "T42 T59",
        "the Mic tile asks to toggle the microphone",
        toggled,
    );
    let on = click_asks(registro, HitId::ActNightLight, |a| {
        *a == Action::NightLight(true)
    });
    let off_again = click_asks(registro, HitId::ActNightLight, |a| {
        *a == Action::NightLight(false)
    });
    report.check(
        "T42 T60",
        "the Night light tile asks it on, then off",
        on && off_again,
    );
    let asked_quiet = click_asks(registro, HitId::Silenzio, |a| {
        *a == Action::DoNotDisturb(true)
    });
    report.check(
        "T42 T61",
        "the Quiet tile asks for Do not disturb",
        asked_quiet,
    );
    let stay = click_asks(registro, HitId::Sveglio, |a| *a == Action::StayAwake(true));
    report.check("T42 T62", "the Stay awake tile asks to stay awake", stay);

    // The output tile goes round the devices
    let first = click_asks(registro, HitId::CcDeviceCycle, |a| {
        *a == Action::Output("Headphones".into())
    });
    let second = click_asks(registro, HitId::CcDeviceCycle, |a| {
        *a == Action::Output("TV".into())
    });
    let round = click_asks(registro, HitId::CcDeviceCycle, |a| {
        *a == Action::Output("Speakers".into())
    });
    report.check(
        "T51",
        "each click on the output tile asks for the next device, and round again",
        first && second && round,
    );

    // The volume slider
    notch.panel(with_controls(controls()));
    let mute = click_asks(registro, HitId::CcVolMute, |a| *a == Action::ToggleMute);
    report.check("T44", "the left of the volume slider asks to mute", mute);
    notch.panel(with_controls(controls()));
    let middle = click_asks(
        registro,
        HitId::CcVolSlider,
        |a| matches!(a, Action::Volume(v) if (v - 0.5).abs() < 0.03),
    );
    report.check(
        "T44",
        "a click on the slider's middle sets it to 50",
        middle,
    );
    match settled(HitId::CcVolSlider) {
        Some(at) => {
            clear(registro);
            point(at);
            press();
            // Past the window's right edge: the drag holds the mouse
            point((screen().0 - 40, at.1));
            let full = asked(registro, |a| matches!(a, Action::Volume(v) if *v >= 0.999));
            let stretched = wait(3, |v| v.stretch > 3.0);
            clear(registro);
            point((40, at.1));
            let empty = asked(registro, |a| matches!(a, Action::Volume(v) if *v <= 0.001));
            report.check(
                "T44 T47",
                "dragged past its ends it sets 100 and 0 while held, outside the window too",
                full && empty,
            );
            let mouse_window = HWND(look().mouse as *mut std::ffi::c_void);
            unsafe { SendMessageW(mouse_window, WM_CANCELMODE, None, None) };
            // Back over the panel, the button still held
            clear(registro);
            point(off(at, -40.0, 0.0));
            let back = wait(3, |v| v.stretch.abs() < 0.5);
            pause(500);
            let let_go = nothing_asked(registro);
            release();
            report.check(
                "T46 T47",
                "past its end it stretches; when the mouse capture is lost it springs back and stops following",
                stretched && back && let_go,
            );
        }
        None => report.check("T47", "Controls has its volume slider", false),
    }

    // The microphone's level, with no mute at its left
    notch.panel(with_controls(controls()));
    let shown = show(notch, panel::Page::Controls, ActiveTab::ControlCenter);
    let half = shown
        && click_asks(
            registro,
            HitId::CcMicSlider,
            |a| matches!(a, Action::MicVolume(v) if (v - 0.5).abs() < 0.03),
        );
    let mut left_end = false;
    if let Some(at) = settled(HitId::CcMicSlider) {
        clear(registro);
        point(off(at, -100.0, 0.0));
        click();
        left_end = asked(
            registro,
            |a| matches!(a, Action::MicVolume(v) if *v <= 0.001),
        ) && !blocca(&registro.actions).contains(&Action::ToggleMic);
    }
    report.check(
        "T48",
        "the second slider sets the microphone's level, and its left end mutes nothing",
        half && left_end,
    );

    // The snip tile closes the panel; the app's word about it is said in the pill
    let snipped = click_asks(registro, HitId::ActSnip, |a| *a == Action::Screenshot);
    let closed = wait(3, |v| !v.aperto);
    report.check(
        "T63",
        "the Snip tile asks for a screenshot, and the panel closes",
        snipped && closed,
    );
    let mut said = with_controls(controls());
    said.notice = Some(panel::Notice {
        id: 9_002,
        text: "Screen capture".into(),
    });
    notch.panel(said);
    let toast = until(4, || {
        let p = piu();
        p.hud.is_some_and(|h| h.0 == TransientHudKind::Toast) && p.toast == "Screen capture"
    });
    report.check("T63 T68", "closed, the pill says \"Screen capture\"", toast);

    // Programs, and Task Manager from there
    let shown = show(notch, panel::Page::Controls, ActiveTab::ControlCenter);
    let list = shown
        && hit(HitId::ActTaskMgr)
        && wait(3, |v| v.tab == ActiveTab::Monitor)
        && fresh()
        && look().has(HitId::ProcCpu);
    report.check("T64", "the Programs tile opens the list of programs", list);
    let manager = list && click_asks(registro, HitId::ActTaskMgr, |a| *a == Action::TaskManager);
    report.check(
        "T64 T93",
        "the list's top right button asks for Task Manager",
        manager,
    );
}

fn brightness(notch: &Notch, registro: &Registro, report: &mut Report, wheel: bool) {
    settings(notch, |c| c.brightness_slider = true);
    let mut lit = controls();
    lit.brightness = Some(0.5);
    notch.panel(with_controls(lit));
    let shown = show(notch, panel::Page::Controls, ActiveTab::ControlCenter);
    match settled(HitId::CcBrightSlider).filter(|_| shown) {
        Some(at) => {
            let set = click_asks(
                registro,
                HitId::CcBrightSlider,
                |a| matches!(a, Action::Brightness(v) if (v - 0.5).abs() < 0.03),
            );
            let mut stepped = !wheel;
            if wheel {
                clear(registro);
                point(at);
                turn(-1);
                stepped = asked(
                    registro,
                    |a| matches!(a, Action::Brightness(v) if (v - 0.46).abs() < 0.02),
                );
            }
            report.check(
                "T49",
                "chosen, the brightness slider takes the microphone's place: a click sets it, the wheel steps it by 4%",
                set && stepped,
            );
            // Not read: nothing is written
            notch.panel(with_controls(controls()));
            fresh();
            clear(registro);
            point(at);
            click();
            if wheel {
                turn(1);
            }
            pause(700);
            report.check(
                "T50",
                "a level that was not read is not written, by click or wheel",
                nothing_asked(registro),
            );
        }
        None => report.check("T49", "Controls has its brightness slider", false),
    }
    settings(notch, |_| {});
}

fn alert(id: u64, kind: view::AlertKind) -> view::Alert {
    view::Alert {
        id,
        title: "Check".into(),
        seconds: 2.0,
        kind,
        ..Default::default()
    }
}

fn notification(id: u64) -> view::Notification {
    view::Notification {
        id,
        app_id: "beekeeper.check".into(),
        app: "Chat".into(),
        title: "Hello".into(),
        ..Default::default()
    }
}

/// Quiet mutes banners, the waiting light and alerts, but not those of the microphone.
fn quiet(notch: &Notch, registro: &Registro, report: &mut Report) {
    leave();
    let mut calm = controls();
    calm.do_not_disturb = false;
    notch.panel(with_controls(calm.clone()));
    notch.agents(vec![agent("q", view::AgentState::Waiting, None)]);
    let lit = until(5, || piu().glow);
    notch.agents(Vec::new());
    calm.do_not_disturb = true;
    notch.panel(with_controls(calm));
    notch.agents(vec![agent("q", view::AgentState::Waiting, None)]);
    // Long enough for the light to have come up
    pause(1500);
    let dark = until(8, || !piu().glow);
    notch.agents(Vec::new());
    // Once the rows that came before are gone
    wait(15, |v| {
        !v.has(HitId::Avviso) && !v.has(HitId::Attesa0) && !v.has(HitId::NotifPopupOpen)
    });
    notch.alert(alert(9_101, view::AlertKind::Other));
    notch.notifications(Vec::new());
    notch.notifications(vec![notification(9_901)]);
    pause(1500);
    let muted = !look().has(HitId::Avviso) && !look().has(HitId::NotifPopupOpen);
    notch.alert(alert(9_102, view::AlertKind::MicOff));
    let mic = wait(5, |v| v.has(HitId::Avviso));
    report.check(
        "T61",
        "under Quiet no banner, no alert and no waiting light, but the microphone's alert still drops",
        lit && dark && muted && mic,
    );
    wait(8, |v| !v.has(HitId::Avviso));
    leave();
    notch.open(Some(view::Page::Notifications));
    let listed = wait(5, |v| v.aperto && v.grown > 0.99);
    let lifted = listed
        && click_asks(registro, HitId::Silenzio, |a| {
            *a == Action::DoNotDisturb(false)
        });
    report.check(
        "T61",
        "the notifications list has the Quiet button too, which turns it off",
        lifted,
    );
    notch.notifications(Vec::new());
    leave();
}

fn mixer(notch: &Notch, registro: &Registro, report: &mut Report, wheel: bool) {
    let mut sound = controls();
    sound.outputs = (1..=5).map(|i| device(&format!("d{i}"), i == 1)).collect();
    sound.apps = (1..=5)
        .map(|i| panel::AppSound {
            pid: 100 + i,
            name: format!("App{i}"),
            sound: level(0.5),
            active: true,
        })
        .collect();
    notch.panel(with_controls(sound.clone()));
    let shown = show(notch, panel::Page::Controls, ActiveTab::ControlCenter);
    let opened = shown
        && hit(HitId::CcMixerToggle)
        && wait(3, |v| v.has(HitId::CcDevice0) && v.has(HitId::CcAppVol2))
        && fresh()
        && !look().has(HitId::ActSnip);
    report.check(
        "T53",
        "the button on the output tile swaps Controls for the mixer",
        opened,
    );
    if !opened {
        leave();
        return;
    }
    let second = click_asks(registro, HitId::CcDevice1, |a| {
        *a == Action::Output("d2".into())
    });
    report.check(
        "T54",
        "a click on a device of the mixer asks for it",
        second,
    );
    if wheel && let Some(at) = settled(HitId::CcDevice0) {
        point(at);
        turn(-1);
        let further = click_asks(registro, HitId::CcDevice2, |a| {
            *a == Action::Output("d4".into())
        });
        if let Some(at) = settled(HitId::CcDevice0) {
            point(at);
            turn(-5);
        }
        let last = click_asks(registro, HitId::CcDevice2, |a| {
            *a == Action::Output("d5".into())
        });
        report.check(
            "T54",
            "the wheel over the devices reaches all five of them",
            further && last,
        );
    }
    let mute = click_asks(registro, HitId::CcAppMute0, |a| {
        *a == Action::ToggleApp(101)
    });
    let half = click_asks(
        registro,
        HitId::CcAppVol1,
        |a| matches!(a, Action::AppVolume(102, v) if (v - 0.5).abs() < 0.03),
    );
    let mut full = false;
    if let Some(at) = settled(HitId::CcAppVol1) {
        clear(registro);
        point(at);
        press();
        point((screen().0 - 40, at.1));
        full = asked(
            registro,
            |a| matches!(a, Action::AppVolume(102, v) if *v >= 0.999),
        );
        release();
    }
    report.check(
        "T56",
        "an app's icon asks to mute it, and its bar sets its volume",
        mute && half && full,
    );
    notch.panel(with_controls(sound.clone()));
    let shown = show(notch, panel::Page::Controls, ActiveTab::ControlCenter);
    if wheel
        && shown
        && let Some(at) = settled(HitId::CcAppVol0)
    {
        point(at);
        turn(-1);
        let moved = click_asks(registro, HitId::CcAppMute0, |a| {
            *a == Action::ToggleApp(102)
        });
        report.check("T56", "the wheel over the apps reaches the others", moved);
    }
    let slider = click_asks(
        registro,
        HitId::CcMicSlider,
        |a| matches!(a, Action::MicVolume(v) if (v - 0.5).abs() < 0.03),
    );
    let muted = click_asks(registro, HitId::CcMicToggle, |a| *a == Action::ToggleMic);
    report.check(
        "T55",
        "the mixer's microphone slider sets its level, and its left mutes it",
        slider && muted,
    );
    leave();
    let stays = show(notch, panel::Page::Controls, ActiveTab::ControlCenter)
        && settled(HitId::CcDevice0).is_some();
    let closed = stays
        && hit(HitId::CcMixerToggle)
        && wait(3, |v| v.has(HitId::ActSnip) && !v.has(HitId::CcDevice0));
    report.check(
        "T53",
        "the mixer stays after the panel closes, until its X",
        closed,
    );
    notch.panel(with_controls(sound));
    let name = hit(HitId::CcMixerToggle)
        && click_asks(registro, HitId::CcApp0, |a| {
            *a == Action::ShowProgram("App1".into())
        });
    report.check(
        "T57",
        "an app's name in the mixer asks for its window, and the panel closes",
        name && wait(3, |v| !v.aperto),
    );
    if show(notch, panel::Page::Controls, ActiveTab::ControlCenter) {
        hit(HitId::CcMixerToggle);
    }
    leave();
}

fn volume_wheel(notch: &Notch, registro: &Registro, report: &mut Report) {
    notch.panel(with_controls(controls()));
    leave();
    pause(2500);
    clear(registro);
    point(pill());
    turn(1);
    let up = asked(
        registro,
        |a| matches!(a, Action::VolumeStep(s) if (s - 0.04).abs() < 0.001),
    );
    let bar = until(3, || {
        piu().hud.is_some_and(|h| h.0 == TransientHudKind::Volume)
    });
    clear(registro);
    turn(-1);
    let down = asked(
        registro,
        |a| matches!(a, Action::VolumeStep(s) if (s + 0.04).abs() < 0.001),
    );
    clear(registro);
    // A touchpad's quarter of a notch
    send(&[mouse(MOUSEEVENTF_WHEEL, 0, 0, 30)]);
    let quarter = asked(
        registro,
        |a| matches!(a, Action::VolumeStep(s) if (s - 0.01).abs() < 0.001),
    );
    report.check(
        "T65",
        "the wheel over the closed pill steps the volume by 4%, a touchpad's quarter by 1%, and shows its bar",
        up && down && quarter && bar,
    );
    let mut pages = true;
    for (page, tab, over) in [
        (panel::Page::Home, ActiveTab::Casa, HitId::TabCasa),
        (
            panel::Page::Controls,
            ActiveTab::ControlCenter,
            HitId::CcVolSlider,
        ),
        (panel::Page::Media, ActiveTab::Media, HitId::MediaPlayPause),
    ] {
        let shown = show(notch, page, tab);
        match settled(over).filter(|_| shown) {
            Some(at) => {
                clear(registro);
                point(at);
                turn(1);
                pages &= asked(registro, |a| matches!(a, Action::VolumeStep(_)));
            }
            None => pages = false,
        }
    }
    report.check(
        "T65",
        "on Home, Controls and Media the wheel steps the volume too",
        pages,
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
    leave();
    notch.open(Some(view::Page::Shelf));
    if wait(5, |v| v.aperto && v.tab == ActiveTab::File) && settled(HitId::TabFile).is_some() {
        clear(registro);
        point(pill());
        turn(-1);
        pause(800);
        report.check(
            "T65",
            "on the Shelf the wheel scrolls, not the volume",
            nothing_asked(registro),
        );
    }
    notch.shelf(Vec::new());
    // The pill again, and the wheel before the pointer has rested on it
    leave();
    pause(2500);
    point(pill());
    turn(1);
    pause(1200);
    report.check(
        "T65",
        "the wheel on the pill holds the hover-open off until the pointer moves",
        !look().aperto,
    );
    leave();
}

fn media(notch: &Notch, registro: &Registro, report: &mut Report) {
    notch.panel(with_media(Some(song(false))));
    let shown = show(notch, panel::Page::Media, ActiveTab::Media);
    let previous = shown && click_asks(registro, HitId::MediaPrev, |a| *a == Action::Previous);
    let next = click_asks(registro, HitId::MediaNext, |a| *a == Action::Next);
    let play = click_asks(registro, HitId::MediaPlayPause, |a| *a == Action::PlayPause);
    notch.panel(with_media(Some(song(false))));
    report.check(
        "T81",
        "previous, play and next ask for just that",
        previous && next && play,
    );
    match settled(HitId::MediaScrubber) {
        Some(at) => {
            clear(registro);
            point(at);
            press();
            let three_quarters = off(at, 107.0, 0.0);
            point(three_quarters);
            pause(600);
            let quiet = nothing_asked(registro);
            release();
            let sought = asked(
                registro,
                |a| matches!(a, Action::Seek(v) if (v - 0.75).abs() < 0.03),
            );
            report.check(
                "T79",
                "dragging the seek bar only previews; letting go seeks there",
                quiet && sought,
            );
        }
        None => report.check("T79", "Media has its seek bar", false),
    }
    let mute = click_asks(registro, HitId::VolMuteBtn, |a| *a == Action::ToggleMute);
    notch.panel(with_media(Some(song(false))));
    let half = click_asks(
        registro,
        HitId::VolSlider,
        |a| matches!(a, Action::Volume(v) if (v - 0.5).abs() < 0.03),
    );
    let mut full = false;
    if let Some(at) = settled(HitId::VolSlider) {
        clear(registro);
        point(at);
        press();
        point((screen().0 - 40, at.1));
        full = asked(registro, |a| matches!(a, Action::Volume(v) if *v >= 0.999))
            && wait(3, |v| v.stretch > 3.0);
        release();
    }
    report.check(
        "T46 T82",
        "the Media volume mutes, sets the volume and stretches past its end",
        mute && half && full,
    );
    notch.panel(with_media(Some(song(false))));
    let output = show(notch, panel::Page::Media, ActiveTab::Media)
        && click_asks(registro, HitId::CcDeviceCycle, |a| {
            *a == Action::Output("Headphones".into())
        });
    report.check(
        "T82",
        "the output's name there asks for the next device",
        output,
    );
    let title = click_asks(registro, HitId::MediaApri, |a| *a == Action::OpenPlayer);
    // All the way shut: reopened while it still shrinks, the cover would be clicked on a moving panel
    let closed = wait(3, |v| !v.aperto && v.grown < 0.02);
    let shown = show(notch, panel::Page::Media, ActiveTab::Media);
    let mut cover = false;
    if let Some(at) = settled(HitId::MediaApri).filter(|_| shown) {
        clear(registro);
        point(off(at, -189.0, 0.0));
        click();
        cover = asked(registro, |a| *a == Action::OpenPlayer);
    }
    let ok = title && closed && cover;
    let why = if ok {
        String::new()
    } else {
        format!(" (title {title}, closed {closed}, reopened {shown}, cover {cover})")
    };
    report.check(
        "T78",
        &format!(
            "a click on the title or the cover asks for the player, and the panel closes{why}"
        ),
        ok,
    );
    let mut locked = song(false);
    locked.can_seek = false;
    notch.panel(with_media(Some(locked)));
    let shown =
        show(notch, panel::Page::Media, ActiveTab::Media) && settled(HitId::TabMedia).is_some();
    report.check(
        "T79",
        "a session that cannot seek has no seek target",
        shown && !look().has(HitId::MediaScrubber) && look().has(HitId::MediaApri),
    );
    notch.panel(with_media(None));
    fresh();
    fresh();
    report.check(
        "T77",
        "with nothing playing there is no player to open and nothing to seek",
        shown && !look().has(HitId::MediaApri) && !look().has(HitId::MediaScrubber),
    );

    // The closed pill: the size it takes for a song, its lyric, a pause, and "My picks"
    // The page was opened by request and the pointer never went in, so only a close shuts it
    notch.close();
    leave();
    pause(2500);
    let takes = |media: Option<panel::Media>, w: Option<f32>, h: f32| {
        notch.panel(with_media(media));
        until(6, || {
            let size = piu().size;
            w.is_none_or(|w| (size.0 - w).abs() < 1.0) && (size.1 - h).abs() < 1.0
        })
    };
    let playing = takes(Some(song(true)), Some(392.0), 44.0);
    let mut sung = song(true);
    sung.lyrics = Some(Arc::from(vec![(1.0, "City lights are fading".to_string())]));
    let lyric = takes(Some(sung), Some(476.0), 44.0);
    let mut gap = song(true);
    gap.lyrics = Some(Arc::from(vec![
        (1.0, "Before".to_string()),
        (50.0, String::new()),
    ]));
    let hidden = takes(Some(gap), Some(392.0), 44.0);
    report.check(
        "T85",
        "the music pill widens by 84 DIP while a lyric shows, and not in a gap",
        lyric && hidden,
    );
    let paused = takes(Some(song(false)), None, 36.0);
    settings(notch, |c| c.music_in_pill = false);
    let picks = takes(Some(song(true)), None, 36.0);
    report.check(
        "T16",
        "a song takes the music pill; paused, or with \"My picks\", the pill keeps the picks",
        playing && paused && picks,
    );
    settings(notch, |_| {});
    notch.panel(with_media(None));
}

fn weather(notch: &Notch, registro: &Registro, report: &mut Report) {
    let mut protected = program("System", 0.5, 100, false);
    protected.protected = true;
    let programs = vec![
        protected,
        program("editor", 0.31, 900, true),
        program("browser", 0.064, 300, true),
    ];
    let picks = [Pick::Weather];
    let mut known = with_programs(programs.clone());
    known.cards = cards_of(&picks, &sensors(), Weather::Known(&SKY));
    known.forecast = Some(forecast());
    notch.panel(known);
    let shown = show(notch, panel::Page::System, ActiveTab::Monitor);
    let top = shown && until(4, || piu().top.as_deref() == Some("editor"));
    let list = top && hit(HitId::ProcApri) && wait(3, |v| v.has(HitId::ProcCpu));
    report.check(
        "T90",
        "the card names the busiest unprotected program, and a click opens Programs",
        list,
    );
    let back = hit(HitId::ProcEsci) && wait(3, |v| v.has(HitId::ProcApri));
    report.check("T93", "Programs has its way back to System", back);
    let open_forecast =
        hit(HitId::MeteoApri) && wait(3, |v| v.has(HitId::Citta) && v.has(HitId::ProcEsci));
    let returned = open_forecast && hit(HitId::ProcEsci) && wait(3, |v| v.has(HitId::MeteoApri));
    report.check(
        "T91 T100",
        "the small weather card opens the forecast, which has its way back and \"Change city\"",
        returned,
    );
    if hit(HitId::MeteoApri) && take_keyboard(HitId::Citta) {
        clear(registro);
        type_text("Paris");
        tap(VK_ESCAPE);
        let cancelled = wait(3, |v| v.scrive.is_none()) && nothing_asked(registro);
        let typed = take_keyboard(HitId::Citta) && {
            type_text("Pune");
            tap(VK_RETURN);
            asked(registro, |a| *a == Action::SetCity("Pune".into()))
        };
        report.check(
            "T100 T105",
            "\"Change city\" takes a typed city: Esc cancels, Enter asks to save it",
            cancelled && typed,
        );
    } else {
        report.unseen("T105", "the city field did not take the keyboard here");
    }
    let mut none = with_programs(programs.clone());
    none.cards = cards_of(&picks, &sensors(), Weather::NoCity);
    none.no_city = true;
    notch.panel(none);
    let shown = show(notch, panel::Page::System, ActiveTab::Monitor);
    let asks_city = shown
        && settled(HitId::Citta).is_some()
        && !look().has(HitId::MeteoApri)
        && hit(HitId::Citta)
        && wait(3, |v| v.has(HitId::ProcEsci));
    report.check(
        "T91",
        "with no city, System's weather card says \"Choose a city\" and opens it",
        asks_city,
    );
    tap(VK_ESCAPE);
    let mut offline = with_programs(programs);
    offline.cards = cards_of(&picks, &sensors(), Weather::Unknown);
    notch.panel(offline);
    let shown =
        show(notch, panel::Page::System, ActiveTab::Monitor) && settled(HitId::ProcApri).is_some();
    report.check(
        "T91",
        "offline, System's weather card says \"No weather\" and is no button",
        shown && !look().has(HitId::Citta) && !look().has(HitId::MeteoApri),
    );
    leave();
}

fn programs(notch: &Notch, registro: &Registro, report: &mut Report) {
    let mut stuck = program("beta", 0.20, 200, false);
    stuck.closing = panel::Closing::Stuck;
    let mut closing = program("gamma", 0.10, 50, true);
    closing.closing = panel::Closing::Asked;
    let mut dwm = program("dwm", 0.05, 60, false);
    dwm.protected = true;
    let mut own = program("beekeeper", 0.001, 5_000, true);
    (own.protected, own.own) = (true, true);
    let list = vec![
        program("alpha", 0.30, 100, true),
        stuck,
        closing,
        dwm,
        program("delta", 0.01, 3_000, true),
        own,
    ];
    notch.panel(with_programs(list));
    let open = show(notch, panel::Page::System, ActiveTab::Monitor)
        && hit(HitId::ProcApri)
        && wait(3, |v| v.has(HitId::ProcCpu));
    if !open || spots([HitId::ProcNome0, HitId::ProcVia0, HitId::ProcVia1]).is_none() {
        report.check("T94", "System opens its list of programs", false);
        return;
    }
    let v = look();
    report.check(
        "T94 T96 T97 T98",
        "four rows: a name to click where there is a window, no button while closing or for Windows",
        v.has(HitId::ProcNome0)
            && !v.has(HitId::ProcNome1)
            && v.has(HitId::ProcNome2)
            && !v.has(HitId::ProcNome3)
            && !v.has(HitId::ProcVia2)
            && !v.has(HitId::ProcVia3),
    );
    let close = click_asks(registro, HitId::ProcVia0, |a| {
        *a == Action::CloseProgram("alpha".into())
    });
    let force = click_asks(registro, HitId::ProcVia1, |a| {
        *a == Action::ForceCloseProgram("beta".into())
    });
    report.check(
        "T97",
        "Close asks to close; one that stayed open shows Force, which asks to end it",
        close && force,
    );
    // By memory: beekeeper, delta, beta, alpha
    let by_memory = hit(HitId::ProcRam)
        && wait(3, |v| v.has(HitId::ProcNome1) && !v.has(HitId::ProcVia0))
        && click_asks(registro, HitId::ProcNome1, |a| {
            *a == Action::ShowProgram("delta".into())
        });
    report.check(
        "T93 T96 T98",
        "the RAM switch sorts by memory, Beekeeper has no button, and a name asks for its window",
        by_memory && wait(3, |v| !v.aperto),
    );
    let reset = show(notch, panel::Page::System, ActiveTab::Monitor)
        && settled(HitId::ProcApri).is_some()
        && !look().has(HitId::ProcCpu);
    report.check(
        "T93",
        "closed and opened again, System shows, not Programs",
        reset,
    );
    // Back to the processor's order for what comes after
    if hit(HitId::ProcApri) && hit(HitId::ProcCpu) {
        let name = click_asks(registro, HitId::ProcNome0, |a| {
            *a == Action::ShowProgram("alpha".into())
        });
        report.check(
            "T96",
            "a row's name asks for its window, and the panel closes",
            name && wait(3, |v| !v.aperto),
        );
    }
    leave();
}

fn timer(notch: &Notch, registro: &Registro, report: &mut Report, wheel: bool) {
    set_timer(notch, false, 1500, 1500);
    if !show(notch, panel::Page::Timer, ActiveTab::Timer) {
        report.check("T109", "the Timer page opens", false);
        return;
    }
    let start = click_asks(registro, HitId::TimerStartPause, starts(1500));
    set_timer(notch, true, 1490, 1500);
    let pause_it = click_asks(registro, HitId::TimerStartPause, |a| {
        *a == Action::TimerPause
    });
    set_timer(notch, false, 1490, 1500);
    let resume = click_asks(registro, HitId::TimerStartPause, starts(1490));
    let reset = click_asks(registro, HitId::TimerReset, |a| *a == Action::TimerReset);
    report.check(
        "T109",
        "play starts, pause pauses, play goes on with what is left, reset resets",
        start && pause_it && resume && reset,
    );
    let mut presets = true;
    for (id, secs) in [
        (HitId::TimerPreset5, 300),
        (HitId::TimerPreset15, 900),
        (HitId::TimerPreset25, 1500),
    ] {
        set_timer(notch, false, 1500, 1500);
        clear(registro);
        presets &= hit(id) && {
            pause(300);
            nothing_asked(registro) && click_asks(registro, HitId::TimerStartPause, starts(secs))
        };
    }
    set_timer(notch, true, 1000, 1500);
    let added = click_asks(registro, HitId::TimerAddMin, |a| {
        *a == Action::TimerAddMinute
    });
    let kept = settled(HitId::TimerAddMin).is_some() && !look().has(HitId::TimerPreset5);
    set_timer(notch, false, 1500, 1500);
    clear(registro);
    let longer = hit(HitId::TimerAddMin) && {
        pause(300);
        nothing_asked(registro) && click_asks(registro, HitId::TimerStartPause, starts(1560))
    };
    report.check(
        "T109",
        "the presets choose 5, 15 and 25 minutes, which play starts, and wait while it counts; +1 min asks for a \
         minute, or makes a timer not started longer",
        presets && added && kept && longer,
    );

    // The drum
    set_timer(notch, false, 1500, 1500);
    let mut five = true;
    for _ in 0..6 {
        five &= hit(HitId::MinutiPiu);
    }
    let five = five && click_asks(registro, HitId::TimerStartPause, starts(35 * 60));
    set_timer(notch, false, 1500, 1500);
    let less =
        hit(HitId::MinutiMeno) && click_asks(registro, HitId::TimerStartPause, starts(24 * 60));
    set_timer(notch, true, 1000, 1500);
    let locked = settled(HitId::TimerStartPause).is_some()
        && !look().has(HitId::MinutiPiu)
        && !look().has(HitId::MinutiMeno);
    report.check(
        "T110",
        "the drum's halves step the minutes, by 5 past 30, and it is locked while running",
        five && less && locked,
    );

    if wheel {
        set_timer(notch, false, 1500, 1500);
        let mut step = false;
        if let Some(at) = settled(HitId::TimerPreset5) {
            clear(registro);
            point(at);
            turn(1);
            pause(300);
            step = nothing_asked(registro)
                && click_asks(registro, HitId::TimerStartPause, starts(26 * 60));
        }
        report.check(
            "T111",
            "the wheel anywhere on Timer turns the minutes, not the volume",
            step,
        );
        let mut ends = [false; 2];
        for (end, (notches, secs)) in ends.iter_mut().zip([(10, 180 * 60), (-10, 60)]) {
            set_timer(notch, false, 1500, 1500);
            if let Some(at) = settled(HitId::TimerPreset5) {
                point(at);
                for _ in 0..7 {
                    turn(notches);
                }
                *end = click_asks(registro, HitId::TimerStartPause, starts(secs));
            }
        }
        report.check(
            "T110",
            "the minutes go from 1 to 180",
            ends.iter().all(|e| *e),
        );
    }

    // The ring as a knob
    set_timer(notch, false, 1500, 1500);
    let Some(at) = settled(HitId::TimerAnello) else {
        report.check("T107", "a timer not started has its ring to turn", false);
        return;
    };
    // A point on the ring, in degrees clockwise from the top
    let ring = |degrees: f32| {
        let a = degrees.to_radians();
        off(at, 73.0 * a.sin(), -73.0 * a.cos())
    };
    let turned = |from: f32, to: f32, secs: u32| {
        set_timer(notch, false, 1500, 1500);
        clear(registro);
        point(ring(from));
        press();
        if to != from {
            point(ring(to));
        }
        release();
        pause(300);
        nothing_asked(registro) && click_asks(registro, HitId::TimerStartPause, starts(secs))
    };
    let quarter = turned(90.0, 90.0, 15 * 60);
    let half = turned(90.0, 180.0, 30 * 60);
    let most = turned(330.0, 30.0, 60 * 60);
    let least = turned(30.0, 330.0, 60);
    report.check(
        "T107",
        "the ring turns the minutes, which play then starts, and stops at 60 and 1",
        quarter && half && most && least,
    );
    // Ended at 0:00, it turns again
    set_timer(notch, false, 0, 1500);
    clear(registro);
    point(ring(90.0));
    press();
    release();
    pause(300);
    report.check(
        "T107",
        "a countdown that ended can be set again",
        nothing_asked(registro) && click_asks(registro, HitId::TimerStartPause, starts(15 * 60)),
    );
    set_timer(notch, false, 100, 1500);
    clear(registro);
    point(ring(90.0));
    press();
    point(ring(180.0));
    release();
    pause(600);
    report.check(
        "T107",
        "a paused countdown is not changed by the ring",
        nothing_asked(registro),
    );
}

fn typing(notch: &Notch, registro: &Registro, report: &mut Report) {
    set_timer(notch, false, 1500, 1500);
    // The window that should get the keyboard back
    let before = unsafe { GetForegroundWindow() };
    if !(show(notch, panel::Page::Timer, ActiveTab::Timer) && take_keyboard(HitId::TimerScrivi)) {
        report.unseen(
            "T112 T113 T114",
            "the time field did not take the keyboard here",
        );
        leave();
        return;
    }
    let mouse_window = look().mouse;
    let typed = |text: &str| {
        clear(registro);
        type_text(text);
        tap(VK_RETURN);
        asked(registro, |a| *a == Action::TimerTyped(text.into()))
    };
    let english = typed("10 minute chai");
    pause(300);
    let front = unsafe { GetForegroundWindow() }.0 as isize;
    if before.is_invalid() {
        report.unseen(
            "T112",
            "no window was in front to give the keyboard back to",
        );
    } else {
        report.check(
            "T112",
            "the field takes the keyboard on a click and gives it back after",
            front != mouse_window && look().scrive.is_none(),
        );
    }
    let hindi = take_keyboard(HitId::TimerScrivi) && typed("१० मिनट चाय");
    report.check(
        "T113 T114",
        "\"10 minute chai\" and \"१० मिनट चाय\" typed with Enter ask for those timers",
        english && hindi,
    );
    let refused = take_keyboard(HitId::TimerScrivi) && {
        clear(registro);
        type_text("pizza");
        tap(VK_RETURN);
        until(3, || piu().no)
            && look().scrive.as_deref() == Some("pizza")
            && nothing_asked(registro)
    };
    report.check(
        "T114",
        "a line with no time stays, shakes and asks for nothing",
        refused,
    );
    type_text(" 20 pizza");
    ctrl_backspace();
    let word = wait(3, |v| v.scrive.as_deref() == Some("pizza 20 "));
    tap(VK_ESCAPE);
    let escaped = wait(3, |v| v.scrive.is_none());
    report.check(
        "T114",
        "Ctrl+Backspace takes a word, and Esc cancels",
        word && escaped,
    );
    let long = take_keyboard(HitId::TimerScrivi) && {
        type_text(&"a".repeat(65));
        wait(3, |v| v.scrive.as_ref().is_some_and(|s| s.len() == 60))
    };
    report.check("T114", "the field takes 60 characters", long);
    let tab = hit(HitId::TabControl) && wait(3, |v| v.scrive.is_none());
    report.check("T114", "leaving the tab cancels the field", tab);
    let shown = show(notch, panel::Page::Timer, ActiveTab::Timer);
    let mut outside = false;
    let mut kept = false;
    // A window of ours elsewhere, which takes the focus when clicked
    let (x, y) = away();
    let other = plain_window(
        0x0030_3030,
        WS_POPUP | WS_VISIBLE,
        x - 100,
        y - 100,
        200,
        200,
    );
    if shown && take_keyboard(HitId::TimerScrivi) {
        point(away());
        pause(1500);
        let v = look();
        kept = v.aperto && v.scrive.is_some();
        click();
        outside = wait(3, |v| v.scrive.is_none());
    }
    report.check(
        "T112",
        "with the pointer away the panel stays open while typing",
        kept,
    );
    match other {
        Some(window) => {
            report.check("T114", "a click outside cancels the field", outside);
            destroy(window);
        }
        None => report.unseen("T114", "no window could be made to click on outside"),
    }
    // Enter right as the pointer leaves: the panel stays a moment
    if show(notch, panel::Page::Timer, ActiveTab::Timer) && take_keyboard(HitId::TimerScrivi) {
        type_text("5");
        point(away());
        tap(VK_RETURN);
        pause(400);
        if look().aperto {
            let closed = wait(4, |v| !v.aperto);
            report.check(
                "T112",
                "after typing with the pointer away it closes a moment later",
                closed,
            );
        } else {
            report.unseen(
                "T112",
                "the pointer left long enough before Enter that it closed at once",
            );
        }
    }
    leave();
}

fn bubbles(notch: &Notch, registro: &Registro, report: &mut Report) {
    leave();
    // The bubble's place beside the pill, once it is alone there (one fading out would shift it) and still
    let bubble = |kind: Satellite| {
        let found = until(6, || piu().bubbles == [kind.clone()]);
        found.then(|| settled(HitId::BOLLE[0])).flatten()
    };
    notch.panel(with_timer(true, 600, 900));
    match bubble(Satellite::Timer) {
        Some(at) => {
            point(at);
            pause(500);
            click();
            report.check(
                "T117",
                "a running timer has its bubble, and a click opens Timer",
                wait(4, |v| v.aperto && v.tab == ActiveTab::Timer),
            );
        }
        None => report.check("T117", "a running timer has its bubble", false),
    }
    leave();
    pause(600);
    let path = PathBuf::from("C:\\Users\\Alex\\Downloads\\setup.exe");
    notch.panel(Snapshot {
        downloads: vec![panel::Download {
            name: "setup.exe".into(),
            bytes: 420 << 20,
            speed: 3 << 20,
            path: path.clone(),
        }],
        ..Default::default()
    });
    match bubble(Satellite::Scarichi) {
        Some(at) => {
            point(at);
            pause(500);
            clear(registro);
            click();
            let shown = asked(registro, |a| *a == Action::ShowDownload(path.clone()));
            report.check(
                "T119 T121",
                "a download has its bubble, and a click asks to show its file",
                shown,
            );
        }
        None => report.check("T119", "a download has its bubble", false),
    }
    notch.panel(Snapshot::default());
    leave();
}

/// The bar or toast that shows, and how long it lasts.
fn dropped(kind: TransientHudKind, secs: f32) -> bool {
    until(5, || {
        piu()
            .hud
            .is_some_and(|(k, t)| k == kind && (t - secs).abs() < 0.01)
    })
}

fn gone() -> bool {
    until(12, || piu().hud.is_none())
}

fn huds(notch: &Notch, report: &mut Report) {
    leave();
    notch.panel(with_controls(controls()));
    pause(500);
    gone();
    let mut changed = controls();
    changed.volume.level = 0.62;
    notch.panel(with_controls(changed.clone()));
    let bar = dropped(TransientHudKind::Volume, 1.85);
    let size = until(3, || {
        let s = piu().size;
        (s.0 - 300.0).abs() < 1.0 && (s.1 - 42.0).abs() < 1.0
    });
    report.check(
        "T66",
        "a volume changed outside drops a 300x42 DIP bar for 1.85 s",
        bar && size && gone(),
    );
    let mut said = with_controls(changed);
    said.notice = Some(panel::Notice {
        id: 9_001,
        text: "Output: Headphones".into(),
    });
    notch.panel(said);
    let toast = dropped(TransientHudKind::Toast, 2.1) && piu().toast == "Output: Headphones";
    report.check(
        "T68",
        "the app's notice is said in the closed pill for 2.1 s",
        toast && gone(),
    );
    let done = |done: u64, label: &str| {
        let mut s = with_timer(false, 0, 1500);
        s.timer.done = done;
        s.timer.label = label.into();
        notch.panel(s);
    };
    done(101, "");
    let unnamed = dropped(TransientHudKind::TimerDone, 3.5);
    gone();
    done(102, "pizza");
    let named = dropped(TransientHudKind::TimerDone, 7.0);
    report.check(
        "T116",
        "a finished timer drops down for 3.5 s, 7 s with a name",
        unnamed && named,
    );
    gone();
    notch.panel(Snapshot::default());
}

/// A clicked alert says what the page that the app then opens should show.
fn alert_pages(notch: &Notch, report: &mut Report) {
    notch.panel(with_controls(controls()));
    for (id, kind, page, shows, rows, what) in [
        (
            9_201,
            view::AlertKind::AudioOutput,
            panel::Page::Controls,
            HitId::CcDevice0,
            "T54",
            "a clicked output alert opens the mixer",
        ),
        (
            9_202,
            view::AlertKind::Hot,
            panel::Page::System,
            HitId::ProcCpu,
            "T64",
            "a clicked temperature alert opens the list of programs",
        ),
    ] {
        leave();
        wait(12, |v| !v.has(HitId::Avviso));
        notch.alert(view::Alert {
            clickable: true,
            ..alert(id, kind)
        });
        let opened = hit(HitId::Avviso) && {
            // As the app does for this kind of alert
            notch.open(Some(view::Page::Data(page)));
            wait(5, |v| v.has(shows))
        };
        report.check(rows, what, opened);
        notch.close();
    }
    leave();
}

fn agents(notch: &Notch, registro: &Registro, report: &mut Report) {
    // Without the terminal agents' hooks, as by default
    settings(notch, |c| c.pages.agents = false);
    notch.usage(Vec::new());
    // Open, the tab keeps its place even with nothing to show: look from Home
    let shown =
        show(notch, panel::Page::Home, ActiveTab::Casa) && settled(HitId::TabCasa).is_some();
    let empty = shown && !look().has(HitId::TabAgenti);
    let three = [
        usage("Claude", 44.0, false),
        usage("Codex", 12.0, false),
        usage("Gemini", 4.0, false),
    ];
    notch.usage(three.to_vec());
    let row = hit(HitId::TabAgenti)
        && wait(3, |v| v.tab == ActiveTab::Agenti)
        && spots([HitId::Ag0, HitId::Ag1, HitId::Ag2])
            .is_some_and(|[a, b, c]| near(a.1, b.1) && near(b.1, c.1))
        && !look().has(HitId::Ag3);
    report.check(
        "T123",
        "the Agents tab shows only with limits, up to three cards across",
        empty && row,
    );
    let eight = (1..=8).map(|i| usage(&format!("Agent {i}"), 10.0, false));
    notch.usage(eight.collect());
    let two_rows = settled(HitId::Ag5).is_some()
        && spots([HitId::Ag0, HitId::Ag3]).is_some_and(|[a, d]| near(a.0, d.0) && d.1 > a.1 + 20);
    report.check(
        "T124",
        "more agents make two rows of three, six at most",
        two_rows,
    );
    notch.usage(three.to_vec());
    let pinned = click_asks(registro, HitId::Ag1, |a| {
        *a == Action::PinAgent("Codex".into())
    }) && until(4, || piu().pinned == "Codex" && piu().rings == ["Codex"]);
    let freed = click_asks(registro, HitId::Ag1, |a| {
        *a == Action::PinAgent("Codex".into())
    }) && until(4, || piu().pinned.is_empty());
    report.check(
        "T125",
        "a card's click pins its agent in the pill, and again goes back to automatic",
        pinned && freed,
    );
    // Automatic: up to three in use now, else the one whose session is used most
    let four = (1..=4).map(|i| usage(&format!("Agent {i}"), 10.0 * i as f32, true));
    notch.usage(four.clone().collect());
    let in_use = until(4, || piu().rings.len() == 3);
    notch.usage(
        four.map(|mut u| {
            u.active = false;
            u
        })
        .collect(),
    );
    let most = until(4, || piu().rings == ["Agent 4"]);
    report.check(
        "T14",
        "on automatic the pill shows up to three agents in use, else the most used",
        in_use && most,
    );
    leave();
}
