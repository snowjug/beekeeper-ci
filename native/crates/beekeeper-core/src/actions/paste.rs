//! Pasting what was copied, or what is selected, into a window of an app that the user names (TO-18,
//! `commands/tools/pasteInto.ts`, `hive/tools/clipboard/transfer.ts`). A question with what would go where is always
//! asked first; the window is found by its program's name, never by its title; and the keys go only while that window is
//! in front and the clipboard holds what was agreed to.

use std::fmt;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::clipboard::{Unread, book, current_copy, item_copy};
use super::writing::thousands;
use super::{Done, Outcome, Pending, Run};
use crate::apps::{match_aliases, query_variants};
use crate::clipboard::rules::{self, PasteRefusal, TextRefusal};
use crate::clipboard::{AppWindow, Pressed, Shortcut};
use crate::guardian;

/// Some programs take their focus back a moment after their window comes to the front, and keys sent at once are lost.
const SETTLE: Duration = Duration::from_millis(100);
/// How long a program has to answer Ctrl+C, and how often the clipboard is looked at meanwhile.
const COPY_WAIT_MS: u64 = 1500;
const COPY_POLL_MS: u64 = 50;
const PREVIEW_CHARS: usize = 300;

/// Where the words that go came from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Source {
    Current,
    /// An item of the history by its number.
    Item(u64),
    /// Selected in a window of this program.
    Selected(String),
}

/// What waits for the yes: the words and the window that the question named.
#[derive(Clone, PartialEq, Eq)]
pub struct Pasting {
    source: Source,
    original: String,
    /// The clipboard's number when the words were read from it.
    sequence: Option<u32>,
    window: AppWindow,
    private: bool,
    session: u64,
}

impl fmt::Debug for Pasting {
    // What was copied is never printed.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Pasting")
            .field("chars", &self.original.len())
            .finish_non_exhaustive()
    }
}

/// Why nothing is pasted.
enum Why {
    Off,
    Copy(Unread),
    Hidden,
    NoSource,
    SourceTerminal,
    SourceLeftAlone(String),
    NothingSelected(String),
    NoWindows,
    NotOpen(String),
    Minimized(String),
    SameWindow,
    Blocked(PasteRefusal, String),
    Denied(&'static str),
    WindowChanged,
    Elevated(String),
    NotActivated(String),
    Moved,
    KeysHeld,
    Refused,
    WriteFailed,
    ReadOnly,
    Stopped,
    /// `put`: the item was already put on the clipboard.
    SessionEnded {
        put: bool,
    },
}

/// The private session that a request was made in.
#[derive(Clone, Copy)]
struct Asked {
    private: bool,
    session: u64,
}

fn over(asked: Asked, run: &Run) -> bool {
    let clipboard = book(run);
    clipboard.private_sessions() != asked.session || (asked.private && !clipboard.is_private())
}

fn stop_or_read_only(run: &Run) -> Result<(), Why> {
    if run.ticket.ended() {
        Err(Why::Stopped)
    } else if (run.read_only)() {
        Err(Why::ReadOnly)
    } else {
        Ok(())
    }
}

fn stop_or_over(asked: Asked, run: &Run) -> Result<(), Why> {
    if run.ticket.ended() {
        Err(Why::Stopped)
    } else if over(asked, run) {
        Err(Why::SessionEnded { put: false })
    } else {
        Ok(())
    }
}

/// Whether a program's file is the one that a name is of (`sameProgram`): no less than the same name.
fn same_program(name: &str, file: &str) -> bool {
    let name = guardian::program(name);
    name.chars().any(char::is_alphanumeric) && name == guardian::program(file)
}

/// The name as it was said, and the programs of the app that it names exactly ("word" is winword).
fn programs_named(name: &str) -> Vec<String> {
    let known = match_aliases(&query_variants(name), false)
        .into_iter()
        .filter(|(_, exact)| *exact)
        .flat_map(|(alias, _)| alias.processes.iter().cloned());
    std::iter::once(name.to_string()).chain(known).collect()
}

/// The topmost window of the app, other than the one the words were copied from.
fn find(run: &Run, name: &str, except: Option<u64>) -> Result<AppWindow, Why> {
    let windows = run.platform.app_windows().ok_or(Why::NoWindows)?;
    let programs = programs_named(name);
    let of_app: Vec<&AppWindow> = windows
        .iter()
        .filter(|window| {
            programs
                .iter()
                .any(|program| same_program(program, &window.app))
        })
        .collect();
    let shown: Vec<&AppWindow> = of_app
        .iter()
        .copied()
        .filter(|window| !window.minimized)
        .collect();
    if let Some(window) = shown.iter().find(|window| Some(window.id) != except) {
        return Ok((*window).clone());
    }
    let name = name.to_string();
    Err(if !shown.is_empty() {
        Why::SameWindow
    } else if of_app.is_empty() {
        Why::NotOpen(name)
    } else {
        Why::Minimized(name)
    })
}

/// The same window of the same program with the same title: not a tab switched since, nor a handle given anew.
fn same(a: &AppWindow, b: &AppWindow) -> bool {
    a.id == b.id
        && a.pid == b.pid
        && a.app == b.app
        && a.title == b.title
        && a.title_cut == b.title_cut
}

/// Why nothing is pasted into the window, or what the question warns of.
fn hold(window: &AppWindow, text: &str, settings: &Value) -> Result<Vec<&'static str>, Why> {
    rules::check_paste_target(window, text).map_err(|why| Why::Blocked(why, window.app.clone()))?;
    let mut warnings = rules::guardian_says(settings, window).map_err(Why::Denied)?;
    if rules::is_browser(&window.app) {
        warnings.push(
            "If the cursor is in the address bar of the browser, the text goes to its search suggestions.",
        );
    }
    Ok(warnings)
}

fn may_copy_from(window: &AppWindow, settings: &Value) -> Result<(), Why> {
    rules::check_copy_from(window).map_err(|terminal| {
        if terminal {
            Why::SourceTerminal
        } else {
            Why::SourceLeftAlone(window.app.clone())
        }
    })?;
    rules::guardian_says(settings, window)
        .map(|_| ())
        .map_err(Why::Denied)
}

/// What is selected in the window, copied there with Ctrl+C: only the copy that its program makes then, and only when it
/// may be read.
fn press_copy(window: &AppWindow, asked: Asked, run: &Run) -> Result<(String, u32), Why> {
    let app = window.app.clone();
    // Keeping the bar up may have taken a moment.
    stop_or_read_only(run)?;
    if run.platform.activate_window(window).is_err() {
        return Err(if run.ticket.ended() {
            Why::Stopped
        } else {
            Why::NotActivated(app)
        });
    }
    thread::sleep(SETTLE);
    let settings = book(run).settings().clone();
    let before = run.platform.clipboard_sequence();
    // What a program copies after a private session is never recorded, however late.
    if asked.private {
        book(run).owes(window.pid, &window.app, before, run.context.now);
    }
    let go = || {
        stop_or_read_only(run).is_ok()
            && !over(asked, run)
            && book(run).settings()["tools"]["transfer"] == true
            && run.platform.front_app_window().is_some_and(|front| {
                same(&front, window) && may_copy_from(&front, &settings).is_ok()
            })
    };
    match run.platform.press_keys(Shortcut::Copy, &go) {
        Pressed::Done => {}
        Pressed::KeysHeld => return Err(Why::KeysHeld),
        Pressed::Refused => return Err(Why::Refused),
        Pressed::Interrupted => {
            stop_or_read_only(run)?;
            stop_or_over(asked, run)?;
            return Err(Why::Moved);
        }
    }
    // The program answers the keys in its own time.
    let mut waited = 0;
    while run.platform.clipboard_sequence() == before {
        stop_or_over(asked, run)?;
        if waited >= COPY_WAIT_MS {
            return Err(Why::NothingSelected(app));
        }
        thread::sleep(Duration::from_millis(COPY_POLL_MS));
        waited += COPY_POLL_MS;
    }
    thread::sleep(SETTLE);
    stop_or_over(asked, run)?;
    let (text, sequence) = current_copy(run.platform).map_err(Why::Copy)?;
    let its_own = run.platform.clipboard_source().owner.is_some_and(|owner| {
        owner.pid == window.pid
            || owner
                .name
                .is_some_and(|name| same_program(&name, &window.app))
    });
    if !its_own {
        return Err(Why::Moved);
    }
    Ok((text, sequence))
}

/// The selected text of the app named after "from", or of the window noted as the bar opened.
fn selection(from: Option<&str>, asked: Asked, run: &Run) -> Result<(String, u32, AppWindow), Why> {
    let window = match from {
        Some(name) => find(run, name, None)?,
        None => run
            .platform
            .noted_app_window()
            .filter(|window| !window.own)
            .ok_or(Why::NoSource)?,
    };
    may_copy_from(&window, book(run).settings())?;
    if run.platform.blocks_keys(&window) {
        return Err(Why::Elevated(window.app.clone()));
    }
    stop_or_read_only(run)?;
    let mut copied = Err(Why::NotActivated(window.app.clone()));
    run.platform
        .hold_bar(&mut || copied = press_copy(&window, asked, run));
    let (text, sequence) = copied?;
    Ok((text, sequence, window))
}

/// What goes, read once and checked, and the window it goes to; with the warnings of the question.
fn prepare(name: &str, source: &Value, run: &Run) -> Result<(Pasting, Vec<&'static str>), Why> {
    let asked = {
        let clipboard = book(run);
        Asked {
            private: clipboard.is_private(),
            session: clipboard.private_sessions(),
        }
    };
    let (original, sequence, from_window, source) = match source["kind"].as_str() {
        Some("selection") => {
            let (text, sequence, window) = selection(source["from"].as_str(), asked, run)?;
            let from = window.app.clone();
            (
                text,
                Some(sequence),
                Some(window.id),
                Source::Selected(from),
            )
        }
        Some("item") => {
            let number = source["number"].as_u64().unwrap_or_default();
            let text = item_copy(number, run).map_err(Why::Copy)?;
            (text, None, None, Source::Item(number))
        }
        _ => {
            let (text, sequence) = current_copy(run.platform).map_err(Why::Copy)?;
            (text, Some(sequence), None, Source::Current)
        }
    };
    rules::check_copy_text(&original).map_err(|why| {
        Why::Copy(match why {
            TextRefusal::Blank => Unread::Blank,
            TextRefusal::Secret => Unread::Secret,
        })
    })?;
    // Ctrl+V pastes the characters as they are: ones that are not seen would not be in the question.
    if rules::has_unseen(&original) {
        return Err(Why::Hidden);
    }
    let window = find(run, name, from_window)?;
    let warnings = hold(&window, &original, book(run).settings())?;
    stop_or_over(asked, run)?;
    let private = asked.private || book(run).is_private();
    let job = Pasting {
        source,
        original,
        sequence,
        window,
        private,
        session: asked.session,
    };
    Ok((job, warnings))
}

fn characters(text: &str) -> String {
    let count = rules::units(text);
    let s = if count == 1 { "" } else { "s" };
    format!("{} character{s}", thousands(count))
}

fn app_words(app: &str) -> String {
    if app.is_empty() {
        "That program".to_string()
    } else {
        rules::single_line(app, 40)
    }
}

/// On one line, with the line breaks shown: they are part of what is pasted.
fn preview(text: &str) -> String {
    let shown = text
        .replace("\r\n", "\n")
        .replace(['\n', '\r', '\u{2028}', '\u{2029}'], " \u{23ce} ");
    let flat = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= PREVIEW_CHARS {
        return flat;
    }
    let cut: String = flat.chars().take(PREVIEW_CHARS - 1).collect();
    format!("{cut}\u{2026}")
}

/// The question, which shows what would go where.
fn question(job: Pasting, warnings: &[&str], run: &Run) -> Outcome {
    let app = app_words(&job.window.app);
    let lines = job
        .original
        .replace("\r\n", "\n")
        .matches(['\n', '\r', '\u{2028}', '\u{2029}'])
        .count()
        + 1;
    let mut amount = characters(&job.original);
    if lines > 1 {
        amount = format!("{amount} on {} lines", thousands(lines));
    }
    let (selected, kept) = match &job.source {
        Source::Current => (String::new(), "Your clipboard is not changed.".to_string()),
        Source::Item(number) => (
            String::new(),
            format!("Item {number} is put on your clipboard and left there."),
        ),
        Source::Selected(from) => (
            format!(" selected in {}", app_words(from)),
            "Your clipboard now holds them.".to_string(),
        ),
    };
    let title = rules::single_line(&job.window.title, 80);
    let shown = preview(&job.original);
    let mut detail = vec![
        format!("\u{201c}{title}\u{201d} gets {amount}{selected}: \u{201c}{shown}\u{201d}."),
        kept,
    ];
    detail.extend(warnings.iter().map(ToString::to_string));
    let mut outcome = run.ask_first(
        Pending::Paste(Box::new(job)),
        "content-transfer",
        &format!("Paste into {app}?"),
        Some(&detail.join(" ")),
        "Paste",
        format!("Please confirm on the screen before I paste into {app}."),
    );
    if let Some(card) = outcome.cards.first_mut() {
        card["danger"] = json!(false);
        card["sensitive"] = json!(true);
        card["summary"] = json!(format!("Asked before pasting what you copied into {app}"));
    }
    outcome.keeps_here = true;
    outcome
}

fn words(why: &Why) -> (String, Option<String>) {
    const YOURSELF: &str = "Paste it yourself with Ctrl+V if you mean to.";
    const NOTHING: &str = "Nothing was pasted.";
    let (title, detail) = match why {
        Why::Off => (
            "Pasting into other apps is off".to_string(),
            "Turn it on in Settings > Tools.",
        ),
        Why::Copy(unread) => {
            let (title, detail) = unread.words();
            return (title.to_string(), detail.map(str::to_string));
        }
        Why::Hidden => (
            "That text has characters that cannot be seen".to_string(),
            YOURSELF,
        ),
        Why::NoSource => ("Which window?".to_string(), "Name the app to copy from."),
        Why::SourceTerminal => (
            "I do not copy from a terminal".to_string(),
            "Ctrl+C there stops what is running.",
        ),
        Why::SourceLeftAlone(app) => (
            format!("I do not copy from {}", app_words(app)),
            "Copy it yourself if you mean to.",
        ),
        Why::NothingSelected(app) => (
            format!("Nothing was copied from {}", app_words(app)),
            "Select the text there first.",
        ),
        Why::NoWindows => (
            "I cannot see your windows".to_string(),
            "Ask again in a moment.",
        ),
        Why::NotOpen(app) => (
            format!("I see no open window of {}", app_words(app)),
            "Open it, click where the text should go, and ask again.",
        ),
        Why::Minimized(app) => (
            format!("{} is minimized", app_words(app)),
            "Bring it up, click where the text should go, and ask again.",
        ),
        Why::SameWindow => (
            "That is the window the text is selected in".to_string(),
            "Name another app.",
        ),
        Why::Blocked(refusal, app) => {
            let app = app_words(app);
            match refusal {
                PasteRefusal::Own => (
                    "That is a window of Beekeeper".to_string(),
                    "Nothing is pasted into it.",
                ),
                PasteRefusal::Unknown => {
                    ("I cannot tell what that window is".to_string(), YOURSELF)
                }
                PasteRefusal::Terminal => (
                    "I do not paste into a terminal".to_string(),
                    "A line break would run a command there.",
                ),
                PasteRefusal::Remote => (
                    "I do not paste into a remote desktop or a virtual machine".to_string(),
                    "It is another computer, which I cannot look into.",
                ),
                PasteRefusal::Launcher => (
                    "I do not paste into File Explorer, Start or search".to_string(),
                    "What is typed there can start programs.",
                ),
                PasteRefusal::Protected => {
                    (format!("{app} is left alone"), "Guardian never touches it.")
                }
                PasteRefusal::Multiline => (
                    format!("I do not paste several lines into {app}"),
                    "It has a terminal inside, where a line break would run a command.",
                ),
            }
        }
        Why::Denied(message) => ("Guardian does not allow this".to_string(), *message),
        Why::WindowChanged => (
            "The window changed since you were asked".to_string(),
            NOTHING,
        ),
        Why::Elevated(app) => (
            format!("{} runs as administrator", app_words(app)),
            "Windows drops the keys that Beekeeper would send to it.",
        ),
        Why::NotActivated(app) => (
            format!("I could not bring {} to the front", app_words(app)),
            NOTHING,
        ),
        Why::Moved => ("Another window or copy came up first".to_string(), NOTHING),
        Why::KeysHeld => (
            "Keys were held down".to_string(),
            "Let go of Ctrl, Shift, Alt and the Windows key, and ask again.",
        ),
        Why::Refused => ("Windows did not take the keys".to_string(), NOTHING),
        Why::WriteFailed => (
            "I could not put it on the clipboard".to_string(),
            "Ask again.",
        ),
        Why::ReadOnly => ("Read-only mode is on".to_string(), NOTHING),
        Why::Stopped => return ("Stopped".to_string(), None),
        Why::SessionEnded { put } => (
            "The private session ended".to_string(),
            if *put {
                "Nothing was pasted. The item may be on your clipboard."
            } else {
                "What was asked in it was dropped."
            },
        ),
    };
    (title, Some(detail.to_string()))
}

fn refusal_card(why: &Why, run: &Run) -> Value {
    let (title, detail) = words(why);
    let tone = if matches!(why, Why::Off | Why::Stopped) {
        "neutral"
    } else {
        "warning"
    };
    run.status(tone, "info", &title, detail.as_deref())
}

fn refused(why: &Why, run: &Run) -> Outcome {
    let title = words(why).0;
    let speech = if title.ends_with('?') {
        title
    } else {
        format!("{title}.")
    };
    Outcome {
        cards: vec![refusal_card(why, run)],
        speech: Some(speech),
        keeps_here: true,
        ..Outcome::default()
    }
}

pub(super) fn paste_into(slots: &Value, run: &Run) -> Outcome {
    if run.tools["transfer"] != true {
        return refused(&Why::Off, run);
    }
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let name = slots["app"].as_str().unwrap_or_default();
    match prepare(name, &slots["source"], run) {
        Err(Why::Stopped) => Outcome::default(),
        Err(Why::ReadOnly) => run.read_only_answer(),
        Err(why) => refused(&why, run),
        Ok(_) if run.ticket.ended() => Outcome::default(),
        Ok((job, warnings)) => question(job, &warnings, run),
    }
}

/// Everything is looked at again right before it is done: the window, what is on the clipboard and what may be.
fn paste(job: &Pasting, run: &Run) -> Result<(), Why> {
    let settings = book(run).settings().clone();
    if settings["tools"]["transfer"] != true {
        return Err(Why::Off);
    }
    let asked = Asked {
        private: job.private,
        session: job.session,
    };
    let session_over = || job.private && over(asked, run);
    if session_over() {
        return Err(Why::SessionEnded { put: false });
    }
    let windows = run.platform.app_windows().ok_or(Why::NoWindows)?;
    let current = windows
        .into_iter()
        .find(|window| window.id == job.window.id)
        .filter(|window| same(window, &job.window))
        .ok_or(Why::WindowChanged)?;
    hold(&current, &job.original, &settings)?;
    if let Source::Item(number) = job.source {
        if item_copy(number, run).map_err(Why::Copy)? != job.original {
            return Err(Why::Copy(Unread::NoItem));
        }
    } else if run.platform.clipboard_sequence() != job.sequence {
        return Err(Why::Copy(Unread::Changed));
    }
    if run.platform.blocks_keys(&current) {
        return Err(Why::Elevated(current.app));
    }
    stop_or_read_only(run)?;
    if run.platform.activate_window(&current).is_err() {
        return Err(if run.ticket.ended() {
            Why::Stopped
        } else {
            Why::NotActivated(current.app)
        });
    }
    thread::sleep(SETTLE);
    // Why nothing more is done; what is in front is read again each time.
    let halted = |put: bool| -> Result<(), Why> {
        stop_or_read_only(run)?;
        if session_over() {
            return Err(Why::SessionEnded { put });
        }
        let settings = book(run).settings().clone();
        if settings["tools"]["transfer"] != true {
            return Err(Why::Off);
        }
        let front = run
            .platform
            .front_app_window()
            .filter(|front| same(front, &job.window))
            .ok_or(Why::Moved)?;
        hold(&front, &job.original, &settings).map(|_| ())
    };
    let mut sequence = job.sequence;
    let mut put = false;
    if let Source::Item(number) = job.source {
        // The clipboard is not written for a paste that is not to be made, nor with an item deleted meanwhile.
        if item_copy(number, run).map_err(Why::Copy)? != job.original {
            return Err(Why::Copy(Unread::NoItem));
        }
        halted(false)?;
        if !run.platform.copy_text(&job.original) {
            stop_or_read_only(run)?;
            return Err(Why::WriteFailed);
        }
        put = true;
        // Another program may have copied since: the keys go only for a clipboard that holds these words.
        let (written, at) = current_copy(run.platform).map_err(|_| Why::Moved)?;
        if written.replace("\r\n", "\n") != job.original.replace("\r\n", "\n") {
            return Err(Why::Moved);
        }
        sequence = Some(at);
    }
    let go = || run.platform.clipboard_sequence() == sequence && halted(put).is_ok();
    match run.platform.press_keys(Shortcut::Paste, &go) {
        Pressed::Done => Ok(()),
        Pressed::KeysHeld => Err(Why::KeysHeld),
        Pressed::Refused => Err(Why::Refused),
        Pressed::Interrupted => Err(match halted(put) {
            Err(why @ (Why::Stopped | Why::ReadOnly | Why::SessionEnded { .. })) => why,
            _ => Why::Moved,
        }),
    }
}

fn pasted(job: &Pasting, run: &Run) -> Value {
    let app = app_words(&job.window.app);
    let amount = characters(&job.original);
    let pressed = match &job.source {
        Source::Selected(from) => {
            let from = app_words(from);
            format!("I copied {amount} selected in {from} and pressed Ctrl+V in {app}.")
        }
        _ => format!("I pressed Ctrl+V in {app} with {amount}."),
    };
    let left = match &job.source {
        Source::Current => String::new(),
        Source::Item(number) => format!(" Item {number} is now on your clipboard."),
        Source::Selected(_) => " Your clipboard now holds them.".to_string(),
    };
    let detail = format!("{pressed} If nothing appeared, no text box had the cursor.{left}");
    run.status("success", "check", &format!("Sent to {app}"), Some(&detail))
}

/// The yes to the question.
pub(super) fn paste_asked(job: &Pasting, run: &Run) -> Done {
    if let Some(refused) = run.refused_yes() {
        return refused;
    }
    match paste(job, run) {
        Ok(()) => Done::Executed(Some(pasted(job, run))),
        Err(Why::Stopped) => Done::Stopped,
        Err(Why::ReadOnly) => run.refused_yes().unwrap_or(Done::Stopped),
        Err(why) => Done::Executed(Some(refusal_card(&why, run))),
    }
}
