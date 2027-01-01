//! Focus mode (`hive/tools/focus`): a time that ends by itself, during which Beekeeper's notices that arrive by
//! themselves are held back and the windows of the programs that were named are kept minimized. Kept in memory only:
//! quitting ends it.

use std::collections::{HashMap, HashSet};

use crate::arrange::{State, Window};

const MINUTE: i64 = 60_000;
pub const DEFAULT_MS: i64 = 25 * MINUTE;
pub const MIN_MS: i64 = MINUTE;
pub const MAX_MS: i64 = 8 * 60 * MINUTE;
/// The last minute is told of when the focus is longer than this.
const WARN_ABOVE_MS: i64 = 2 * MINUTE;

/// What focus does of the windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keeping {
    None,
    Keeping,
    WindowsOff,
    CannotLook,
    Stopped,
}

impl Keeping {
    /// As the pages read it (`FocusKeeping`).
    pub fn name(self) -> &'static str {
        match self {
            Keeping::None => "none",
            Keeping::Keeping => "keeping",
            Keeping::WindowsOff => "windows-off",
            Keeping::CannotLook => "cannot-look",
            Keeping::Stopped => "stopped",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub started_at: i64,
    pub ends_at: i64,
    pub apps: Vec<String>,
    pub keeping: Keeping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Short,
    Long,
    NotOn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    User,
    Timer,
    /// The switch of Settings > Tools was turned off.
    Off,
    ReadOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ended {
    pub reason: Reason,
    pub ran_ms: i64,
    pub held: u32,
    /// A private session was on while it lasted: nothing is made of it for the PC to keep.
    pub private: bool,
}

/// What the PC is to be told of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    OneMinuteLeft,
    Ended(Ended),
}

/// A window, by its handle and process: a new window given the handle of a closed one is another one.
pub type Key = (u64, u32);

/// How often a window that did not go is asked again before it is left to the person.
const TRIES: u8 = 3;

struct Session {
    number: u64,
    started: i64,
    ends: i64,
    apps: Vec<String>,
    keeping: Keeping,
    warned: bool,
    held: u32,
    private: bool,
    /// Windows that focus minimized, or found minimized once it had begun.
    handled: HashSet<Key>,
    /// Windows that the person minimized before, or brought back: theirs.
    released: HashSet<Key>,
    /// How often a window did not go.
    failed: HashMap<Key, u8>,
    looked: bool,
}

#[derive(Default)]
pub struct Focus {
    session: Option<Session>,
    /// How many have begun.
    sessions: u64,
}

/// Minimizes them one at a time, looking before each that they may still be: a stop, read-only mode or the end of the
/// focus ends it between two. How many were.
pub fn keep(
    windows: &[Key],
    go: impl Fn() -> bool,
    mut minimize: impl FnMut(Key) -> bool,
) -> usize {
    windows
        .iter()
        .take_while(|_| go())
        .filter(|&&window| minimize(window))
        .count()
}

/// The names a list of focus goes by: "Slack.exe" and " slack " are slack. A window's program is compared as the system
/// names it, without ".exe", so that "slack .exe" and "slack.exe.exe" are other programs.
fn programs(listed: &[String]) -> HashSet<String> {
    listed
        .iter()
        .flat_map(|name| {
            let name = name.trim().to_lowercase();
            let stem = name.strip_suffix(".exe").map(str::to_string);
            std::iter::once(name).chain(stem)
        })
        .collect()
}

impl Focus {
    pub fn view(&self) -> Option<View> {
        self.session.as_ref().map(|session| View {
            started_at: session.started,
            ends_at: session.ends,
            apps: session.apps.clone(),
            keeping: session.keeping,
        })
    }

    /// Begins focus, or begins it again from now; the bool says which. `windows_on`: arranging windows is on.
    pub fn start(
        &mut self,
        now: i64,
        duration: Option<i64>,
        apps: Vec<String>,
        windows_on: bool,
    ) -> Result<(View, bool), Refusal> {
        let length = duration.unwrap_or(DEFAULT_MS);
        if length < MIN_MS {
            return Err(Refusal::Short);
        }
        if length > MAX_MS {
            return Err(Refusal::Long);
        }
        let before = self.session.take();
        let restarted = before.is_some();
        let keeping = match (apps.is_empty(), windows_on) {
            (true, _) => Keeping::None,
            (false, false) => Keeping::WindowsOff,
            (false, true) => Keeping::Keeping,
        };
        self.sessions += 1;
        self.session = Some(Session {
            number: self.sessions,
            started: now,
            ends: now + length,
            apps,
            keeping,
            warned: false,
            // What was held before is still held: it is one focus to the person.
            held: before.as_ref().map_or(0, |session| session.held),
            private: before.is_some_and(|session| session.private),
            handled: HashSet::new(),
            released: HashSet::new(),
            failed: HashMap::new(),
            looked: false,
        });
        Ok((self.view().ok_or(Refusal::NotOn)?, restarted))
    }

    pub fn extend(&mut self, now: i64, extra: i64) -> Result<View, Refusal> {
        let session = self.session.as_mut().ok_or(Refusal::NotOn)?;
        if extra < MIN_MS {
            return Err(Refusal::Short);
        }
        if session.ends.saturating_add(extra) - session.started > MAX_MS {
            return Err(Refusal::Long);
        }
        session.ends += extra;
        if session.ends - now > MINUTE {
            session.warned = false;
        }
        self.view().ok_or(Refusal::NotOn)
    }

    pub fn end(&mut self, now: i64, reason: Reason) -> Option<Ended> {
        let session = self.session.take()?;
        let planned = session.ends - session.started;
        Some(Ended {
            reason,
            ran_ms: (now - session.started).clamp(0, planned.max(0)),
            held: session.held,
            private: session.private,
        })
    }

    /// Looks at the time: `refused` is why focus may not go on now (the switch, read-only mode).
    pub fn tick(&mut self, now: i64, refused: Option<Reason>, private: bool) -> Option<Notice> {
        let session = self.session.as_mut()?;
        session.private |= private;
        if let Some(reason) = refused {
            return self.end(now, reason).map(Notice::Ended);
        }
        let left = session.ends - now;
        if left <= 0 {
            return self.end(now, Reason::Timer).map(Notice::Ended);
        }
        let long = session.ends - session.started > WARN_ABOVE_MS;
        if !session.warned && long && left <= MINUTE {
            session.warned = true;
            // A focus that was on while a private session was on says nothing to the PC.
            return (!session.private).then_some(Notice::OneMinuteLeft);
        }
        None
    }

    /// A stop ends the keeping of the windows; the focus goes on. Whether there was keeping to end.
    pub fn stop_keeping(&mut self) -> bool {
        match self.session.as_mut() {
            Some(session) if !matches!(session.keeping, Keeping::None | Keeping::Stopped) => {
                session.keeping = Keeping::Stopped;
                true
            }
            _ => false,
        }
    }

    /// A notice that arrives by itself: true when focus holds it back.
    pub fn hold(&mut self) -> bool {
        self.session
            .as_mut()
            .map(|session| session.held += 1)
            .is_some()
    }

    /// Arranging windows was switched, or the windows could be looked at or not.
    pub fn keeping(&mut self, windows_on: bool, looked: bool) {
        if let Some(session) = self.session.as_mut()
            && !matches!(session.keeping, Keeping::None | Keeping::Stopped)
        {
            session.keeping = match (windows_on, looked) {
                (false, _) => Keeping::WindowsOff,
                (true, false) => Keeping::CannotLook,
                (true, true) => Keeping::Keeping,
            };
        }
    }

    /// Which focus keeps windows now, if one does: a list of its windows holds only while this stays the same.
    pub fn keeping_of(&self) -> Option<u64> {
        self.session
            .as_ref()
            .filter(|session| session.keeping == Keeping::Keeping)
            .map(|session| session.number)
    }

    /// The windows of the named programs to minimize now. One that was minimized when focus began, or that the person
    /// brings back, is left alone, also after it has been out of sight (hidden, or on another desktop).
    pub fn to_minimize(&mut self, windows: &[Window]) -> Vec<Key> {
        let Some(session) = self.session.as_mut() else {
            return Vec::new();
        };
        if session.keeping != Keeping::Keeping {
            return Vec::new();
        }
        let names = programs(&session.apps);
        let mut minimize = Vec::new();
        for window in windows {
            let key = (window.id, window.pid);
            if !names.contains(&window.app.to_lowercase()) || session.released.contains(&key) {
                continue;
            }
            let shown = window.state != State::Minimized;
            if session.handled.contains(&key) {
                if shown {
                    session.handled.remove(&key);
                    session.released.insert(key);
                }
            } else if shown {
                session.handled.insert(key);
                minimize.push(key);
            } else if session.looked {
                session.handled.insert(key);
            } else {
                session.released.insert(key);
            }
        }
        session.looked = true;
        minimize
    }

    /// A window of `to_minimize` that did not go (hung, or refused): it is not taken for one brought back, and is tried
    /// again at the next looks, a few times.
    pub fn not_minimized(&mut self, window: Key) {
        if let Some(session) = self.session.as_mut()
            && session.handled.remove(&window)
        {
            let tries = session.failed.entry(window).or_default();
            *tries += 1;
            if *tries >= TRIES {
                session.released.insert(window);
            }
        }
    }
}

/// "2 notices were held back.", when any was.
pub fn held_words(held: u32) -> Option<String> {
    match held {
        0 => None,
        1 => Some("1 notice was held back.".to_string()),
        held => Some(format!("{held} notices were held back.")),
    }
}

/// The notice of a focus that ended by itself: none when the person ended it (a card says so) or when a private session
/// was on while it lasted.
pub fn ended_words(ended: &Ended) -> Option<(&'static str, String)> {
    if ended.private {
        return None;
    }
    let held = held_words(ended.held).map_or_else(String::new, |words| format!(" {words}"));
    let why = match ended.reason {
        Reason::User => return None,
        Reason::Timer => {
            let length = left_words(ended.ran_ms);
            return Some(("Focus is over", format!("You focused for {length}.{held}")));
        }
        Reason::Off => "Focus mode was turned off in Settings.",
        Reason::ReadOnly => "Read-only mode was turned on.",
    };
    Some(("Focus ended", format!("{why}{held}")))
}

/// "25 minutes", "1 hour 30 minutes", "less than a minute": the minutes are counted up.
pub fn left_words(ms: i64) -> String {
    let total = if ms <= 0 {
        0
    } else {
        ms.div_euclid(MINUTE) + i64::from(ms.rem_euclid(MINUTE) != 0)
    };
    let plural = |count: i64, one: &str| {
        let s = if count == 1 { "" } else { "s" };
        format!("{count} {one}{s}")
    };
    match (total / 60, total % 60) {
        (0, 0) => "less than a minute".to_string(),
        (0, minutes) => plural(minutes, "minute"),
        (hours, 0) => plural(hours, "hour"),
        (hours, minutes) => format!("{} {}", plural(hours, "hour"), plural(minutes, "minute")),
    }
}
