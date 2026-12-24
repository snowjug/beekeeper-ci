//! A scroll capture of the window that the picture was taken of (`src/main/studio/scroll/service.ts`): held to
//! Guardian's rules, brought to the front and scrolled, until Esc, "stop" or the user's mouse or keys end it.

use serde_json::Value;

use super::engine::{
    Area, MAX_HEIGHT, Point, ScrollEnd, ScrollPorts, ScrollRequest, scroll_and_stitch,
};
use super::stitch::Frame;
use super::target::{ScreenWindow, pick_target, top_at};
use crate::actions::Picture;
use crate::cover;
use crate::guardian::off_limits;

/// What the screen under the pointer shows.
#[derive(Debug, Clone, Default)]
pub struct Screen {
    /// The whole of it, in its pixels.
    pub monitor: Area,
    /// The part of it that is free of the taskbar.
    pub work: Area,
    /// Its windows, the topmost first.
    pub windows: Vec<ScreenWindow>,
    pub front: Option<u64>,
}

/// What a scroll capture needs of the system.
pub trait ScrollSystem {
    fn screen(&mut self) -> Result<Screen, String>;
    /// Brings the window to the front; false while it is not there yet.
    fn activate(&mut self, id: u64) -> bool;
    fn grab(&mut self, area: Area) -> Result<Frame, String>;
    fn cursor(&mut self) -> Option<Point>;
    fn move_cursor(&mut self, point: Point);
    /// A key or a mouse button is down, or was pressed since this was asked last; one held since the capture was asked
    /// for counts once it was let go.
    fn pressed(&mut self) -> bool;
    fn wheel(&mut self, notches: f64) -> bool;
    fn sleep(&mut self, ms: u64);
}

/// The window under a picture, as it was told then: its handle alone may be given to another window later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub id: u64,
    pub pid: u32,
    pub app: String,
    /// The part of the picture's screen that is free of the taskbar.
    pub work: Area,
}

/// The window that a picture of the screen taken now shows on top, which a scroll capture of that picture scrolls.
pub fn under(screen: &Screen) -> Option<Target> {
    let (window, _) = pick_target(&screen.windows, screen.work, screen.front)?;
    Some(Target {
        id: window.id,
        pid: window.pid,
        app: window.app.clone(),
        work: screen.work,
    })
}

/// What a picture of the screen shows, noted as it was taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The screen it is of, in its pixels.
    pub screen: Area,
    /// The window on top of it, which "Scroll capture" scrolls.
    pub target: Option<Target>,
}

/// Takes a picture of the screen under the pointer with `take` and notes what it shows, looked at as it is taken.
/// Nothing is noted where that cannot be told, as when the pointer goes to another screen meanwhile, except the screen
/// that `take` says it read.
pub fn picture_shown<E>(
    system: Option<&mut (dyn ScrollSystem + '_)>,
    take: impl FnOnce() -> Result<Picture, E>,
) -> Result<Picture, E> {
    let Some(system) = system else {
        return take();
    };
    let before = system.screen().ok();
    let mut picture = take()?;
    let after = system.screen().ok();
    let read = picture.shows.as_ref().map(|shows| shows.screen);
    let noted = before
        .filter(|before| {
            let screen = read.unwrap_or(before.monitor);
            before.monitor == screen
                && after.as_ref().is_some_and(|after| after.monitor == screen)
                && u32::try_from(screen.width) == Ok(picture.width)
                && u32::try_from(screen.height) == Ok(picture.height)
        })
        .map(|before| Shown {
            screen: before.monitor,
            // The same window on top before and after: after a switch while the picture was taken it may show either.
            target: under(&before)
                .filter(|target| after.as_ref().and_then(under).as_ref() == Some(target)),
        });
    picture.shows = noted.or_else(|| {
        read.map(|screen| Shown {
            screen,
            target: None,
        })
    });
    Ok(picture)
}

#[derive(Debug)]
pub enum Outcome {
    Picture {
        frame: Frame,
        end: ScrollEnd,
    },
    /// Nothing to scroll.
    Nothing,
    /// A program that is never touched.
    NotAllowed,
    /// It could not be done.
    Unavailable,
    /// Stopped before anything moved.
    Stopped,
}

/// How often the keys are looked at while waiting: a press is held longer than this.
const KEY_LOOK_MS: u64 = 20;
/// What the preview needs to leave the screen before the first picture.
const SETTLE_MS: u64 = 70;
/// A look at the windows can fail for a moment, while one closes or the keys move: it is tried this often.
const LOOKS: usize = 3;
const LOOK_AGAIN_MS: u64 = 50;
/// How long the keys that stopped a capture are waited for to be let go.
const RELEASE_MS: u64 = 3000;
/// How far a notch of the wheel scrolls in most browsers and editors, at 100 %.
const NOTCH_PX: f64 = 100.0;
/// The frame that Windows puts a program of the store in: a window that is only that cannot be told apart.
pub const UNKNOWN_HOST: &str = "applicationframehost";
/// The longest picture: its rows, and its pixels.
const MAX_PIXELS: usize = 100_000_000;

/// The system, looked at for a key press while it waits.
struct Watched<'a> {
    system: &'a mut dyn ScrollSystem,
    tapped: bool,
    target: &'a Target,
    /// The settings as they are now: Guardian's may change while it goes on.
    settings: &'a dyn Fn() -> Value,
    /// The window of the picture as it was last seen.
    window: Option<ScreenWindow>,
}

impl Watched<'_> {
    fn look(&mut self) -> bool {
        self.tapped = self.tapped || self.system.pressed();
        self.tapped
    }

    fn wait(&mut self, ms: u64) {
        let mut left = ms;
        while left > 0 {
            let slice = left.min(KEY_LOOK_MS);
            self.system.sleep(slice);
            left -= slice;
            self.look();
        }
    }

    /// The target on screen now, when it is still the one of the picture.
    fn found<'s>(&self, screen: &'s Screen) -> Option<&'s ScreenWindow> {
        screen.windows.iter().find(|window| {
            window.id == self.target.id
                && window.pid == self.target.pid
                && window.app == self.target.app
        })
    }

    /// Whether Guardian, as it is set now, keeps the window from being scrolled or taken.
    fn barred(&self, window: &ScreenWindow) -> bool {
        let settings = (self.settings)();
        window.app.is_empty()
            || window.app.eq_ignore_ascii_case(UNKNOWN_HOST)
            || off_limits(&settings, &window.app, &window.title, window.title_cut)
    }

    /// Whether the window of the picture, as it was last seen, is barred now.
    fn target_barred(&self) -> bool {
        self.window
            .as_ref()
            .is_none_or(|window| self.barred(window))
    }

    /// Sees the window of the picture as it is now, as its title may change (a page that loads as it scrolls); false when
    /// it cannot be found.
    fn look_again(&mut self) -> bool {
        for look in 1..=LOOKS {
            if let Ok(screen) = self.system.screen()
                && let Some(window) = self.found(&screen)
            {
                self.window = Some(window.clone());
                return true;
            }
            if look < LOOKS {
                self.wait(LOOK_AGAIN_MS);
            }
        }
        false
    }

    /// Whether the window of the picture, seen now, may be taken.
    fn takable(&mut self) -> bool {
        self.look_again() && !self.target_barred()
    }

    /// The wheel goes to the window under the pointer or, on a system set up so, to the one in front: both must be it.
    fn reaches_now(&mut self, point: Point) -> bool {
        let Ok(screen) = self.system.screen() else {
            return false;
        };
        if let Some(window) = self.found(&screen) {
            self.window = Some(window.clone());
        }
        let top = top_at(&screen.windows, point);
        top.is_some_and(|top| {
            self.found(&screen)
                .is_some_and(|target| target.id == top.id)
                && screen.front.is_none_or(|front| front == top.id)
                && !self.barred(top)
        })
    }
}

impl ScrollPorts for Watched<'_> {
    fn reaches(&mut self, point: Point) -> bool {
        if self.reaches_now(point) {
            return true;
        }
        // Once more: one failed look tells nothing.
        self.wait(LOOK_AGAIN_MS);
        self.reaches_now(point)
    }

    fn grab(&mut self, area: Area) -> Result<Option<Frame>, String> {
        for _ in 0..LOOKS {
            // Looked at right before the picture and right after it: a window that became one never to be taken meanwhile
            // gives nothing.
            if !self.takable() {
                return Ok(None);
            }
            // While sensitive programs are blacked out, where they are right before and right after the picture is
            // painted.
            let settings = (self.settings)();
            let before = cover::on(&settings)
                .then(|| self.system.screen())
                .transpose()?;
            let mut frame = self.system.grab(area)?;
            if !self.takable() {
                return Ok(None);
            }
            if let Some(before) = before {
                let mut covered = cover::boxes(&settings, &before, area);
                covered.extend(cover::boxes(&settings, &self.system.screen()?, area));
                cover::paint(&mut frame.data, frame.width, &covered);
            }
            // Guardian's settings changed while it was taken or the windows were looked at: it is taken again, under
            // those that hold now.
            if (self.settings)()["guardian"] != settings["guardian"] {
                continue;
            }
            return Ok(Some(frame));
        }
        Ok(None)
    }

    fn cursor(&mut self) -> Option<Point> {
        self.system.cursor()
    }

    fn move_cursor(&mut self, point: Point) {
        self.system.move_cursor(point);
    }

    fn pressed(&mut self) -> bool {
        self.look()
    }

    fn wheel(&mut self, notches: f64) -> bool {
        self.system.wheel(notches)
    }

    fn sleep(&mut self, ms: u64) {
        self.wait(ms);
    }
}

/// Scrolls `target` and only it. `settings` are those of now, asked again as it goes on; `scale` is the screen's scaling;
/// `hide` takes Beekeeper's windows off the screen.
pub fn capture(
    system: &mut dyn ScrollSystem,
    target: &Target,
    settings: &dyn Fn() -> Value,
    scale: f64,
    stopped: &dyn Fn() -> bool,
) -> Outcome {
    let mut watched = Watched {
        system,
        tapped: false,
        target,
        settings,
        window: None,
    };
    // The preview was hidden just now: a moment for it to leave the screen.
    watched.wait(SETTLE_MS);
    if stopped() || watched.tapped {
        return Outcome::Stopped;
    }
    let Ok(screen) = watched.system.screen() else {
        return Outcome::Unavailable;
    };
    // Only the window of the picture: another one that has its place (or its handle) now is not what was asked for.
    let Some(window) = watched.found(&screen).cloned() else {
        return Outcome::Nothing;
    };
    let Some((window, area)) =
        pick_target(std::slice::from_ref(&window), target.work, Some(window.id))
    else {
        return Outcome::Nothing;
    };
    watched.window = Some(window.clone());
    // It may be handed the keys a moment late: it is asked a few times before giving up.
    for look in 1.. {
        // Its title may have changed while it waited to be asked again.
        let found = watched.look_again();
        // A stop or a key may have come while the windows were looked at, or while it waited to ask again.
        if stopped() || watched.look() {
            return Outcome::Stopped;
        }
        if !found {
            return Outcome::Unavailable;
        }
        if watched.target_barred() {
            return Outcome::NotAllowed;
        }
        let active = watched.system.activate(window.id);
        if stopped() || watched.look() {
            return Outcome::Stopped;
        }
        if active {
            break;
        }
        if look == LOOKS {
            return Outcome::Unavailable;
        }
        watched.wait(LOOK_AGAIN_MS);
    }
    let height = usize::try_from(area.width).map_or(0, |width| MAX_PIXELS / width.max(1));
    let request = ScrollRequest {
        area,
        // In the scroll bar, near the bottom, where a hover light stays out of what is added.
        park: Point {
            x: area.x + area.width - 2,
            y: area.y + (f64::from(area.height) * 0.92).round() as i32,
        },
        notch: (NOTCH_PX * scale).round(),
        max_height: MAX_HEIGHT.min(height),
    };
    let Ok(result) = scroll_and_stitch(&mut watched, &request, stopped) else {
        return if watched.target_barred() {
            Outcome::NotAllowed
        } else {
            Outcome::Unavailable
        };
    };
    // Let what stopped it be let go: the rest of a combination still comes while it scrolls, and is taken as a stop.
    let mut waited = 0;
    while result.end == ScrollEnd::Mouse
        && !stopped()
        && waited < RELEASE_MS
        && watched.system.pressed()
    {
        watched.system.sleep(KEY_LOOK_MS);
        waited += KEY_LOOK_MS;
    }
    if result.scrolled == 0 {
        return match result.end {
            _ if stopped() => Outcome::Stopped,
            ScrollEnd::Mouse => Outcome::Stopped,
            _ if watched.target_barred() => Outcome::NotAllowed,
            // Only a page that came to its end has nothing to scroll: else it could not be done.
            ScrollEnd::End => Outcome::Nothing,
            _ => Outcome::Unavailable,
        };
    }
    Outcome::Picture {
        frame: result.frame,
        end: result.end,
    }
}
