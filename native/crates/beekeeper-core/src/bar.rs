//! Where the assistant's window goes, and whether it is up: the port of `src/main/windows/placement.ts` and of the
//! show and hide of `src/main/windows/assistantController.ts`. Sizes come from `src/shared/windows.ts` (generated).

use std::collections::BTreeMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sizes {
    pub width: f64,
    pub padding: f64,
    pub max_height: f64,
    pub bottom_margin: f64,
}

#[derive(Deserialize)]
struct Appearance {
    accents: BTreeMap<String, String>,
    assistant: Sizes,
}

static APPEARANCE: LazyLock<Appearance> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../generated/appearance.json"))
        .expect("generated/appearance.json is written by gen/generate.mjs")
});

pub fn sizes() -> &'static Sizes {
    &APPEARANCE.assistant
}

/// The base colour of the accent of the settings: a preset, or the user's own six digits; anything else is the honey.
pub fn accent_hex(choice: &str, custom: &str) -> String {
    let is_hex = |text: &str| {
        text.len() == 7
            && text.starts_with('#')
            && text[1..]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    if choice == "custom" && is_hex(custom) {
        return custom.to_string();
    }
    APPEARANCE
        .accents
        .get(choice)
        .or_else(|| APPEARANCE.accents.get("honey"))
        .cloned()
        .unwrap_or_default()
}

/// The theme that is painted: the chosen one, or the system's.
pub fn theme(choice: &str, system_dark: bool) -> &'static str {
    match choice {
        "light" => "light",
        "dark" => "dark",
        _ if system_dark => "dark",
        _ => "light",
    }
}

/// A look read along with the number that it was painted under: read again when the number changed meanwhile, so that
/// an old look never goes out under a newer number.
pub fn numbered<T>(number: &AtomicU64, mut read: impl FnMut() -> T) -> (u64, T) {
    loop {
        let at = number.load(Ordering::SeqCst);
        let look = read();
        if number.load(Ordering::SeqCst) == at {
            return (at, look);
        }
    }
}

/// A rectangle in the pixels of the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The window of the bar on a screen: centred on the work area, its card resting just above the taskbar. The window is
/// taller than the card and see-through, so that cards can grow upwards without the window moving.
pub fn assistant_bounds(screen: Rect, work: Rect, scale: f64) -> Rect {
    let sizes = sizes();
    let px = |points: f64| (points * scale).round();
    let width = px(sizes.width + sizes.padding * 2.0).min(work.width);
    let available = work.height - px(sizes.bottom_margin);
    let height = px(240.0).max(px(sizes.max_height + sizes.padding * 2.0).min(available));
    let x = (work.x + (work.width - width) / 2.0).round();
    let bottom = work.y + work.height - px(sizes.bottom_margin) + px(sizes.padding);
    let bottom = bottom.min(screen.y + screen.height);
    Rect {
        x,
        y: (bottom - height).round(),
        width,
        height,
    }
}

/// The screen that holds the point, else the closest one (the pointer can sit between screens): `pickDisplay`.
pub fn pick_screen(screens: &[Rect], x: f64, y: f64) -> Option<usize> {
    let contains = |r: &Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
    if let Some(at) = screens.iter().position(contains) {
        return Some(at);
    }
    let distance = |r: &Rect| {
        let dx = (r.x - x).max(0.0).max(x - (r.x + r.width));
        let dy = (r.y - y).max(0.0).max(y - (r.y + r.height));
        dx.hypot(dy)
    };
    screens
        .iter()
        .enumerate()
        .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
        .map(|(at, _)| at)
}

/// How long after it is shown a loss of focus is not taken for the user leaving.
pub const BLUR_GRACE_MS: u64 = 350;
/// How long the page has to play its leaving before the window is hidden anyway.
pub const HIDE_FALLBACK_MS: u64 = 700;
/// How long after its last reply a hidden page is still given to start saying it.
pub const REPLY_SETTLE_MS: u64 = 1500;
/// The longest that a reply keeps a hidden page, which may still hold the microphone, from being loaded anew.
pub const RENEW_AT_MOST_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideReason {
    Blur,
    Hotkey,
    Escape,
    Api,
}

impl HideReason {
    pub fn name(self) -> &'static str {
        match self {
            HideReason::Blur => "blur",
            HideReason::Hotkey => "hotkey",
            HideReason::Escape => "escape",
            HideReason::Api => "api",
        }
    }
}

/// Whether the page may say a reply in a voice of its own, of which only its word tells: the system's, chosen or in
/// place of a voice that the app can't make, as it picks one (`resolveEngines`). `app_speaks`: the app makes the audio
/// of a reply, in the natural voice or a cloud voice that is set up.
pub fn own_voice(voice: &Value, app_speaks: bool) -> bool {
    voice["ttsEnabled"] != false && (voice["ttsEngine"] == "system" || !app_speaks)
}

/// A request or a synthesis being worked on for the page, as `Bar::request_started` or `synthesis_started` gives it to
/// `Bar::request_ended`.
#[derive(Debug, Clone, Copy)]
pub struct Work {
    page: u64,
    turn: u64,
    /// The replies made before it began: a voice begun before the latest one was made is not that one's.
    replies: u64,
    /// A synthesis, which may be a reply's voice.
    voice: bool,
    /// A voice that was waited for after the bar went: it counts as begun before.
    awaited: bool,
}

/// What may yet be said, while the bar is hidden, of a reply that had not begun to be said when it went.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Unseen {
    #[default]
    Nothing,
    /// Its voice is not made: one synthesis may make it, or the page's own voice say it.
    Due,
    /// Its voice was made: the page may say it.
    Voiced,
}

/// Whether the bar is up. Hiding is in two steps: the page is told, plays its leaving and says that it is done.
#[derive(Debug, Default)]
pub struct Bar {
    visible: bool,
    pinned: bool,
    shown_at: u64,
    /// Counts shows and hides, so that the fallback of an earlier hide does nothing after them.
    turn: u64,
    /// The page of the bar was given the microphone since it was loaded.
    recorded: bool,
    /// While such a page is hidden: since when, and since when no reply keeps it.
    hidden_since: Option<u64>,
    idle_since: Option<u64>,
    /// Whether a reply was on its way when it was hidden: only such a one may be said unseen.
    expects_reply: bool,
    /// Hidden by a stop.
    stopped: bool,
    /// The page that is loaded now, counted from the first: work of an earlier one counts for nothing.
    page: u64,
    /// The work under way for the page, and how much of it began before the last hide (`hid_at`, of `turn`).
    in_flight: u32,
    owed: u32,
    hid_at: u64,
    /// The replies made so far.
    replies: u64,
    /// A reply was made for the page and not yet said to its end, its voice was made, and whether the page says one.
    reply_unsaid: bool,
    voiced: bool,
    speaking: bool,
    /// How many of its own doings hold it up while they take the keys.
    held: u32,
    unseen: Unseen,
    /// The page may say a reply in a voice of its own (Windows', say), of which only its word tells.
    own_voice: bool,
}

impl Bar {
    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn show(&mut self, now: u64) {
        self.visible = true;
        self.pinned = false;
        self.shown_at = now;
        self.turn += 1;
        self.hidden_since = None;
        self.idle_since = None;
        self.stopped = false;
    }

    /// Some when it was up: the page is then told, and the window hidden once it says so, or when the fallback passes and
    /// `still_hides` takes the number given here. `reply_on_its_way` is asked now, before the page is told: what it says
    /// of speaking afterwards keeps it only when a reply was coming, or one made for it is not said yet.
    pub fn hide(&mut self, reply_on_its_way: bool) -> Option<u64> {
        if !self.visible {
            return None;
        }
        self.visible = false;
        self.pinned = false;
        self.expects_reply = reply_on_its_way || self.reply_unsaid;
        self.turn += 1;
        self.hid_at = self.turn;
        self.owed = self.in_flight;
        // A reply that is being said goes on; one that is not yet may be said once.
        self.unseen = match (!self.speaking && self.reply_unsaid, self.voiced) {
            (false, _) => Unseen::Nothing,
            (true, false) => Unseen::Due,
            (true, true) => Unseen::Voiced,
        };
        Some(self.turn)
    }

    /// Whether nothing was shown or hidden since that hide.
    pub fn still_hides(&self, hide: u64) -> bool {
        !self.visible && self.turn == hide
    }

    /// Whether a loss of focus hides it: not while it is pinned or held, nor right after it was shown.
    pub fn blur_hides(&self, now: u64) -> bool {
        self.visible
            && !self.pinned
            && self.held == 0
            && now.saturating_sub(self.shown_at) >= BLUR_GRACE_MS
    }

    /// Something that it did takes the keys (arranged windows, a question of the system): losing them does not hide it
    /// until each hold is released.
    pub fn hold(&mut self) {
        self.held += 1;
    }

    pub fn release(&mut self) {
        self.held = self.held.saturating_sub(1);
    }

    pub fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }

    /// The window did not come up after all.
    pub fn not_shown(&mut self) {
        self.visible = false;
        self.turn += 1;
    }

    /// A request of the page began.
    pub fn request_started(&mut self) -> Work {
        self.in_flight += 1;
        Work {
            page: self.page,
            turn: self.turn,
            replies: self.replies,
            voice: false,
            awaited: false,
        }
    }

    /// A synthesis of the page began. While the bar is hidden, the first one for a reply whose voice is due is that
    /// voice, waited for as what began before.
    pub fn synthesis_started(&mut self) -> Work {
        let mut work = self.request_started();
        work.voice = true;
        if !self.visible && self.unseen == Unseen::Due {
            self.unseen = Unseen::Nothing;
            work.awaited = true;
            self.owed += 1;
        }
        work
    }

    /// It ended; `made` when it made something for the page to say, an answer with words or the audio of a voice: one
    /// that was rejected, silent or failed makes nothing.
    pub fn request_ended(&mut self, work: Work, made: bool) {
        if work.page != self.page {
            return;
        }
        self.in_flight = self.in_flight.saturating_sub(1);
        let owed = work.awaited || work.turn < self.hid_at;
        if owed {
            self.owed = self.owed.saturating_sub(1);
        }
        let reply = made && !work.voice;
        if reply {
            self.replies += 1;
            self.reply_unsaid = true;
            self.voiced = false;
        }
        let voice = made && work.voice && self.reply_unsaid && work.replies == self.replies;
        self.voiced |= voice;
        // Only what was under way when the bar went gives a hidden page something to say.
        if !self.visible && owed && !self.speaking {
            if reply {
                self.unseen = Unseen::Due;
            } else if voice {
                self.unseen = Unseen::Voiced;
            }
        }
        self.speaking &= self.reply_unsaid || self.under_way();
    }

    /// Work under way that may end with something to say: while the bar is hidden, only what began before it went, so
    /// that what a hidden page asks for keeps nothing.
    fn under_way(&self) -> bool {
        match self.visible {
            true => self.in_flight > 0,
            false => self.owed > 0,
        }
    }

    /// Whether the page says a reply now (`assistant:setSpeaking`). Its word counts while the bar is shown, while work is
    /// under way or for a reply not yet said to its end; while it is hidden, only to say once a reply whose voice was
    /// made, or one that the page's own voice says. So no page keeps a hidden bar's microphone by saying that it speaks.
    pub fn set_speaking(&mut self, speaking: bool) {
        if self.speaking && !speaking {
            self.reply_unsaid = false;
            self.voiced = false;
            self.unseen = Unseen::Nothing;
        }
        let may = match self.visible {
            true => self.reply_unsaid || self.in_flight > 0,
            false => {
                self.unseen == Unseen::Voiced || (self.own_voice && self.unseen == Unseen::Due)
            }
        };
        if speaking && !self.speaking && may {
            self.unseen = Unseen::Nothing;
        }
        self.speaking = speaking && (self.speaking || may);
    }

    /// Whether the page may say a reply in a voice of its own, as the settings have it now.
    pub fn set_own_voice(&mut self, own_voice: bool) {
        self.own_voice = own_voice;
    }

    pub fn speaking(&self) -> bool {
        self.speaking
    }

    /// Whether a reply is on its way or being said.
    pub fn busy(&self) -> bool {
        self.speaking || self.under_way()
    }

    /// The page is loaded anew: nothing is under way or was made for it yet.
    pub fn new_page(&mut self) {
        self.page += 1;
        self.in_flight = 0;
        self.owed = 0;
        self.reply_unsaid = false;
        self.voiced = false;
        self.speaking = false;
        self.unseen = Unseen::Nothing;
    }

    /// The page was given the microphone (GU-01).
    pub fn gave_microphone(&mut self) {
        self.recorded = true;
    }

    /// It was hidden by a stop of the user (Esc, the hotkey): no reply is said after it.
    pub fn stop(&mut self) {
        self.stopped = true;
    }

    /// Asked while the window is hidden: whether its page is loaded anew now (`Some(true)`), asked again a moment later
    /// (`Some(false)`), or not at all. A page that recorded is loaded anew, so that no stream it keeps goes on unseen:
    /// at once after a stop, else once no reply that was on its way when it went is being made or said (`busy`), and at
    /// the latest after `RENEW_AT_MOST_MS`.
    pub fn renewal(&mut self, now: u64, busy: bool) -> Option<bool> {
        if self.visible || !self.recorded {
            return None;
        }
        let hidden = *self.hidden_since.get_or_insert(now);
        let busy = busy && self.expects_reply;
        self.idle_since = (!busy).then(|| self.idle_since.unwrap_or(now));
        let settled = self.stopped
            || self
                .idle_since
                .is_some_and(|since| now.saturating_sub(since) >= REPLY_SETTLE_MS);
        if !settled && now.saturating_sub(hidden) < RENEW_AT_MOST_MS {
            return Some(false);
        }
        self.recorded = false;
        self.hidden_since = None;
        self.idle_since = None;
        Some(true)
    }
}
