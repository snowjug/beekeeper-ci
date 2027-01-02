//! The operating system as the commands need it (`SystemApi` of the app). `beekeeper-platform` is the real one; the
//! tests give their own.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::actions::Ticket;
use crate::apps::{InstalledApp, Started, builtin_started};
use crate::arrange::{Arranged, Desktop, Move};
use crate::clipboard::{AppWindow, CopySource, KeptCopies, Pressed, Shortcut};
use crate::document::{DocumentBytes, ReadLimits, ReadRefusal};
use crate::file_search::Files;
use crate::llm::{self, Provider};
use crate::notch::agents::Bubble;
use crate::notch::clipboard::{Clips, Content};
use crate::notch::notifications::Center;
use crate::notch::shelf::Shelf;
use crate::panel::{AppSound, Device, Download, Media, Mic, Page, Pick, Program, Sensors};
use crate::processes::RunningProcess;
use crate::recorder::Recorder;
use crate::scroll::engine::Area;
use crate::scroll::service::{Screen, Shown};
use crate::smart::Post;
use crate::workflow_page::Question;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Unsupported,
    Failed,
    NotFound,
    Timeout,
    InvalidArgument,
    /// Read-only mode was switched on before the change was made.
    ReadOnly,
}

/// Why something could not be done, in words that are shown to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemError {
    pub kind: ErrorKind,
    pub message: String,
}

impl SystemError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// What a `Platform` without a part of the notch panel answers.
fn not_here<T>() -> Result<T, SystemError> {
    Err(SystemError::new(
        ErrorKind::Unsupported,
        "Not available here.",
    ))
}

/// Who a file is, whatever its name, as the system numbers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileId {
    pub volume: u64,
    pub index: u64,
    /// The names that the same bytes have.
    pub links: u64,
}

/// Why a file was not put at its new place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveError {
    /// Something is at the new place, which is never replaced.
    Exists,
    /// Nothing is at the old place, or a folder on the way is gone.
    NotFound,
    /// A program has the file open.
    Busy,
    /// The system refused it (also how a rename of the letters of a name alone may be answered).
    Denied,
    Failed,
}

/// The kind of drive that a path is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drive {
    /// A disk of this PC that stays in it: the only kind that is sure to keep a Recycle Bin.
    Fixed,
    /// Another drive of this PC (a memory stick, a card, a disc).
    Local,
    /// A share, or a drive that stands for one.
    Remote,
    Unknown,
}

/// The default playback device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    pub percent: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub has_battery: bool,
    pub percent: Option<u8>,
    pub charging: bool,
    pub on_ac: bool,
    pub minutes_remaining: Option<u32>,
}

/// The figures of "system info" (`SystemInfoData`).
#[derive(Debug, Clone, PartialEq)]
pub struct SystemInfo {
    /// e.g. "Windows 11 Enterprise (build 26100)".
    pub os: String,
    pub cpu_name: String,
    pub cores: usize,
    /// 0 to 100, to one decimal.
    pub cpu_percent: f64,
    pub memory_total: u64,
    pub memory_used: u64,
    /// The system drive: "C:" on Windows, "/" elsewhere.
    pub drive: String,
    pub disk_total: u64,
    pub disk_free: u64,
    pub uptime_seconds: u64,
}

/// Why a JSON request failed (`HttpFailure`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchError {
    Network,
    Timeout,
    Status(u16),
    Json,
}

/// The browsers that a request may name ("open youtube in brave").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Brave,
    Chrome,
    Edge,
    Firefox,
}

impl Browser {
    /// The browser of a request's "browser" slot; None for "mine" (the Rust app keeps no memory of it yet).
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "brave" => Some(Self::Brave),
            "chrome" => Some(Self::Chrome),
            "edge" => Some(Self::Edge),
            "firefox" => Some(Self::Firefox),
            _ => None,
        }
    }

    /// The name of it in a request's "browser" slot and a card's "openIn".
    pub fn id(self) -> &'static str {
        match self {
            Self::Brave => "brave",
            Self::Chrome => "chrome",
            Self::Edge => "edge",
            Self::Firefox => "firefox",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Brave => "Brave",
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Firefox => "Firefox",
        }
    }
}

pub trait Platform {
    /// Opens an http(s) address in the default browser; false when it could not.
    fn open_url(&self, url: &str) -> bool;
    /// The program that `open_url` starts for this address, as the system says ("msedge"); None when it cannot be told.
    fn default_browser(&self, _url: &str) -> Option<String> {
        None
    }
    /// The models to ask, best first (`llm::providers`), with the keys that the system keeps and the app's own model
    /// server while it runs; without either, only a server on this PC that asks for no key.
    fn providers(&self, settings: &Value) -> Vec<Provider> {
        llm::providers(settings, |_, _| None, None)
    }
    /// The models that answer in words (`llm::word_providers`), also those that cannot call tools; `providers` unless
    /// the system knows better.
    fn word_providers(&self, settings: &Value) -> Vec<Provider> {
        self.providers(settings)
    }
    /// The bytes of a document that a search found, for a summary: only of a file that `user_files` may read, that is no
    /// secret one, on this PC, with one name and in sight; at most `limits` of it, read only while `go_on` says so.
    fn read_document(
        &self,
        _path: &str,
        _limits: ReadLimits,
        _go_on: &dyn Fn() -> bool,
    ) -> Result<DocumentBytes, ReadRefusal> {
        Err(ReadRefusal::Unreadable)
    }
    /// Why the model that was chosen on this PC can't be asked yet ("45% downloaded."); None when it can, or none was
    /// chosen.
    fn model_pending(&self, _settings: &Value) -> Option<String> {
        None
    }
    /// Writes down what a model or a saved workflow did, or asked to do, in Guardian's audit log before it is done
    /// (`audit::step_records`); false when that could not be written, and the step is then not done.
    fn record_model_step(&self, _step: &Value) -> bool {
        true
    }
    /// Posts the request and gives each line of a successful (2xx) answer to `line` as it comes, until it says false or
    /// the request is stopped; the HTTP status. Nothing is sent for a stopped request.
    fn post_lines(
        &self,
        _post: &Post,
        _line: &mut dyn FnMut(&str) -> bool,
    ) -> Result<u16, FetchError> {
        Err(FetchError::Network)
    }
    /// Opens a draft in the mail app: `link` is a `mailto:` of an address alone; false when it could not.
    fn open_mail(&self, _link: &str) -> bool {
        false
    }
    /// A new e-mail about a screenshot, with nothing in it; false when it could not.
    fn open_mail_draft(&self) -> bool {
        false
    }
    /// Puts the picture at `path`, one of the screenshot folders, on the clipboard as a file; false when it could not.
    fn copy_file(&self, _path: &str) -> bool {
        false
    }
    /// Windows' "How do you want to open this file?" for a picture of the screenshot folders; false when it could not.
    fn open_with(&self, _path: &str) -> bool {
        false
    }
    /// Whether that browser is installed.
    fn has_browser(&self, _browser: Browser) -> bool {
        false
    }
    /// Starts that browser with no window, if it is not running, so that its first page comes at once.
    fn warm_browser(&self, _browser: Browser) {}
    /// Opens an http(s) address in the named browser; false when it is not on this PC or did not start.
    fn open_in(&self, _browser: Browser, _url: &str) -> bool {
        false
    }
    /// GETs a JSON document over https; the timeout covers the whole exchange.
    fn get_json(&self, _url: &str, _timeout_ms: u64) -> Result<serde_json::Value, FetchError> {
        Err(FetchError::Network)
    }
    fn volume(&self) -> Result<Volume, SystemError>;
    fn set_volume(&self, percent: u8) -> Result<Volume, SystemError>;
    /// Raising the level also unmutes, as the volume keys do.
    fn adjust_volume(&self, delta: i16) -> Result<Volume, SystemError>;
    fn set_muted(&self, muted: bool) -> Result<Volume, SystemError>;
    /// None when this display has no software brightness.
    fn brightness(&self) -> Result<Option<u8>, SystemError>;
    fn set_brightness(&self, percent: u8) -> Result<u8, SystemError>;
    fn battery(&self) -> Result<Battery, SystemError>;
    /// Takes a moment: the processor's load is measured over it.
    fn system_info(&self) -> Result<SystemInfo, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "System information can't be read here yet.",
        ))
    }
    fn lock(&self) -> Result<(), SystemError>;
    /// Sets dark (`Some(true)`) or light colours, or toggles (`None`); true when they are dark now.
    fn set_dark_mode(&self, _dark: Option<bool>) -> Result<bool, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "The theme can't be changed here yet.",
        ))
    }
    /// The programs that have windows (`windows.ps1`).
    fn open_windows(&self) -> Result<Vec<RunningProcess>, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Apps can't be closed here yet.",
        ))
    }
    /// Asks their windows to close, as the close button does; the pids of those that still have one after a moment.
    fn close_windows(&self, _programs: &[RunningProcess]) -> Result<Vec<u32>, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Apps can't be closed here yet.",
        ))
    }
    /// Ends a program at once; one that is gone is done.
    fn end_process(&self, _program: &RunningProcess) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Apps can't be closed here yet.",
        ))
    }
    /// The apps that can be opened: the Start menu's and the packaged ones on Windows, application bundles on macOS,
    /// desktop entries on Linux.
    fn installed_apps(&self) -> Result<Vec<InstalledApp>, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Apps can't be listed here yet.",
        ))
    }
    /// Why apps may be missing from the last `installed_apps`, when some could not be listed.
    fn apps_unlisted(&self) -> Option<SystemError> {
        None
    }
    /// Saves a picture of Capture Studio as `save_picture` does, but into the folder set for screenshots when it can.
    fn save_capture(&self, stem: &str, png: &[u8]) -> Result<String, SystemError> {
        self.save_picture(stem, png)
    }
    /// Writes a file that the user chose in the system's own "Save as" dialog, over one that is there.
    fn save_picture_at(&self, _path: &str, _png: &[u8]) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "A file can't be written here.",
        ))
    }
    /// Makes the picture the desktop's background ("Set as wallpaper"); `stamp` ("20261224-153000") names the file that
    /// is kept of it. The background changes only if `allowed` still says so right before.
    fn set_wallpaper(
        &self,
        _png: &[u8],
        _stamp: &str,
        _allowed: &dyn Fn() -> bool,
    ) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "The wallpaper can't be set here.",
        ))
    }
    /// Deletes everything in the Recycle Bin (the Trash) for good, unless `go_on` says no right before: what may take a
    /// while comes first, and read-only mode may be switched on meanwhile.
    fn empty_bin(&self, _go_on: &dyn Fn() -> bool) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "The bin can't be emptied here.",
        ))
    }
    /// Shuts down, restarts or puts the PC to sleep at once.
    fn power(&self, _action: PowerAction) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "That can't be done here.",
        ))
    }
    /// Opens the system's settings at a page.
    fn open_settings_page(&self, _page: SettingsPage) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Open your system settings.",
        ))
    }
    /// Plays, pauses, stops or skips what plays.
    fn control_media(&self, _action: MediaAction) -> Result<MediaOutcome, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Media controls aren't here yet.",
        ))
    }
    /// Notes the window that has the keys, before the bar takes them: "this window" is it.
    fn note_front(&self) {}
    /// The program of the noted window, while the note is fresh: a model is told what the user was looking at.
    fn front_app(&self) -> Option<String> {
        None
    }
    /// The windows that can be arranged, the monitors and the window noted as the bar opened.
    fn desktop(&self) -> Result<Desktop, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Windows can't be arranged here yet.",
        ))
    }
    /// Does the moves, noting where each window was so that it can be put back.
    fn arrange_windows(&self, _moves: &[Move]) -> Result<Arranged, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Windows can't be arranged here yet.",
        ))
    }
    /// `arrange_windows`, where one "put my windows back" puts back all that was moved with the same `group`.
    fn arrange_together(&self, moves: &[Move], _group: u64) -> Result<Arranged, SystemError> {
        self.arrange_windows(moves)
    }
    /// What an app of `installed_apps` starts, by which a workspace finds its windows; none when that cannot be told.
    fn app_started(&self, app: &InstalledApp) -> Option<Started> {
        builtin_started(app)
    }
    /// Waits, while a program that was opened makes its window.
    fn pause(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
    /// Puts back what the last arrangement moved: how many, none when there is nothing to put back.
    fn undo_arrange(&self) -> Result<usize, SystemError> {
        Ok(0)
    }
    /// Minimizes this window (by handle and process) without taking the keyboard from anyone, and notes nothing to put
    /// back; false when it was left or did not go.
    fn keep_minimized(&self, _window: (u64, u32)) -> bool {
        false
    }
    /// The Electron app's saved workflows and their voice commands, as their files say: `workflows.json` and
    /// `workflow-phrases.json`.
    fn saved_workflows(&self) -> Option<(String, String)> {
        None
    }
    /// Asks in a window of the system, which no page can press, whether to run these steps; false without one.
    fn ask_to_run(&self, _question: &str, _steps: &str) -> bool {
        false
    }
    /// A saved workflow's run (`workflow_page::run_record`), for the history that the Electron app keeps.
    fn record_workflow_run(&self, _run: &Value) {}
    /// The recording of a workflow by voice or typing, where the app keeps one.
    fn recorder(&self) -> Option<&Mutex<Recorder>> {
        None
    }
    /// Asks in a window of the system, which no page can press, whether to keep a workflow; false without one.
    fn ask_to_keep(&self, _question: &Question) -> bool {
        false
    }
    /// Keeps a new workflow in the Electron app's file (`workflow_page::keep`): its id, and whether it was there
    /// already.
    fn keep_workflow(&self, _workflow: &Value) -> Result<(String, bool), &'static str> {
        Err("failed")
    }
    /// The user's folders that a file search looks in, and the places that it never looks into.
    fn user_files(&self) -> Files {
        Files::default()
    }
    /// Whether the files tools may be used as the settings are now: asked again before a file is handed on.
    fn may_use_files(&self) -> bool {
        true
    }
    /// Opens a file that a search found, as a double-click does; false when it could not.
    fn open_found(&self, _path: &Path) -> bool {
        false
    }
    /// Shows a file or a folder that a search found in its folder; false when it could not.
    fn reveal_found(&self, _path: &Path) -> bool {
        false
    }
    /// Whether Settings > Tools has `switch` ("fileChanges" or "duplicates") on and Guardian may use files, as the
    /// settings are now: asked again before each file is changed.
    fn tool_allowed(&self, _switch: &str) -> bool {
        false
    }
    /// Who the file or folder at `path` is, never following a last link; None where that cannot be told, and it is then
    /// left alone.
    fn file_id(&self, _path: &Path) -> Option<FileId> {
        None
    }
    /// The drive that `path` is on.
    fn drive_of(&self, _path: &Path) -> Drive {
        Drive::Unknown
    }
    /// Puts the file `from` at `to` on the same volume: never over anything there, and never by copying it. The caller
    /// asks its last word right before.
    fn move_new(&self, _from: &Path, _to: &Path) -> Result<(), MoveError> {
        Err(MoveError::Failed)
    }
    /// Makes one folder whose parent is there; an error when something is there already.
    fn make_folder(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
    /// Takes away a folder with nothing in it, and only that.
    fn remove_empty_folder(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
    /// Moves a file to the Recycle Bin (the Trash). It is never deleted in any other way: where the bin cannot take it,
    /// it stays where it is, and that is an error.
    fn recycle_file(&self, _path: &Path) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Files can't be moved to the bin here.",
        ))
    }
    /// The text selected in the noted window, while the note is fresh; the clipboard is not touched.
    fn selected_text(&self) -> Option<String> {
        None
    }
    /// Asks the noted window to close, as its close button does: its program's name. The error says why not.
    fn close_noted(&self) -> Result<String, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "I cannot close windows here yet.",
        ))
    }
    /// Brings a window of the program to the front, a minimized one too.
    fn activate(&self, _program: &RunningProcess) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "I cannot switch windows here yet.",
        ))
    }
    /// The screen under the pointer, without Beekeeper's own windows.
    fn capture_screen(&self) -> Result<Picture, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Screenshots aren't here yet.",
        ))
    }
    /// The screen under the pointer and its windows, the topmost first; none where they cannot be told.
    fn visible_windows(&self) -> Option<Screen> {
        None
    }
    /// The PNG with `boxes`, in its pixels, painted black.
    fn black_out(&self, _png: &[u8], _boxes: &[Area]) -> Result<Vec<u8>, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Sensitive programs cannot be blacked out here, so nothing was taken.",
        ))
    }
    /// Writes a new picture file named `stem` (with a number if that is taken) into Pictures/Beekeeper: its path.
    fn save_picture(&self, _stem: &str, _png: &[u8]) -> Result<String, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Screenshots aren't here yet.",
        ))
    }
    /// Takes away a picture that `save_picture` wrote.
    fn remove_picture(&self, _path: &str) -> Result<(), SystemError> {
        Ok(())
    }
    /// Tells the user outside the bar, which may have dropped the request: a notification of the system.
    fn notify(&self, _title: &str, _body: &str) {}
    /// Opens the app's settings window ("open settings") unless `ticket` has ended by the time it does; false where the
    /// app has none.
    fn open_app_settings(&self, _ticket: Ticket) -> bool {
        false
    }
    /// Opens Circle to Search over the screen ("circle to search"); false where the app has none.
    fn open_circle(&self) -> bool {
        false
    }
    /// Opens Circle to Search to copy what is circled at once ("copy text from screen"); false where the app has none.
    fn open_circle_to_copy(&self) -> bool {
        false
    }
    /// The notch's clipboard history, where the app keeps one.
    fn clipboard_history(&self) -> Option<&Clips> {
        None
    }
    /// Runs `act` on the notch's notifications and shows what it changed; false while they are not read.
    fn notch_notifications(&self, _act: &mut dyn FnMut(&mut Center)) -> bool {
        false
    }
    /// The notch's shelf, while it is on.
    fn notch_shelf(&self) -> Option<Arc<Shelf>> {
        None
    }
    /// The AI agents' bubbles, while the notch watches them.
    fn notch_agents(&self) -> Option<Vec<Bubble>> {
        None
    }
    /// Opens a notification, a shelf file or an agent's window as a click on the glass does; false while the notch
    /// cannot.
    fn notch_open(&self, _item: &NotchItem) -> bool {
        false
    }
    /// Presses that button of an agent's card as a click does: a no goes at once, a yes is asked again in a window of
    /// the system. False while the agents are not watched.
    fn notch_press(&self, _choice: &str) -> bool {
        false
    }
    /// Whether a window of the system is open that asks for a yes to an agent.
    fn notch_confirming(&self) -> bool {
        false
    }
    /// Puts a copy of the clipboard history back on the clipboard; false when it could not.
    fn copy_again(&self, _content: &Content) -> bool {
        false
    }
    /// Starts a dictation ("start dictation"); false where the app has none.
    fn start_dictation(&self) -> bool {
        false
    }
    /// Puts text on the clipboard; false when it could not.
    fn copy_text(&self, _text: &str) -> bool {
        false
    }
    /// Puts a PNG on the clipboard.
    fn copy_image(&self, _png: &[u8]) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Pictures can't be copied here yet.",
        ))
    }
    /// Replaces the content of a picture of Pictures/Beekeeper.
    fn overwrite_picture(&self, _path: &str, _png: &[u8]) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Screenshots aren't here yet.",
        ))
    }
    /// Moves a picture of Pictures/Beekeeper to the bin; one that is gone is done.
    fn trash_picture(&self, _path: &str) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Screenshots aren't here yet.",
        ))
    }
    /// Opens a picture of Pictures/Beekeeper, or shows it in its folder; false for any other path.
    fn show_picture(&self, _path: &str, _reveal: bool) -> bool {
        false
    }
    /// The picture that a request took and saved at `path`, to be previewed.
    fn preview_picture(&self, _picture: &Picture, _path: &str) {}
    /// Opens an app of `installed_apps`.
    fn launch_app(&self, _app: &InstalledApp) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "Apps can't be opened here yet.",
        ))
    }
    /// The number that the system counts the changes of the clipboard with; none where it can't be told.
    fn clipboard_sequence(&self) -> Option<u32> {
        None
    }
    /// Who put the copy on the clipboard, the window in front and whether the copy is marked as not to be recorded,
    /// without reading it.
    fn clipboard_source(&self) -> CopySource {
        CopySource::default()
    }
    /// The text on the clipboard; none when it holds no text.
    fn clipboard_text(&self) -> Result<Option<String>, SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "The clipboard can't be read here yet.",
        ))
    }
    /// The clipboard history as it is kept on the disk.
    fn load_clipboard(&self) -> KeptCopies {
        KeptCopies::Nothing
    }
    /// Keeps these bytes, sealed for this user, in place of what was kept; false when they could not be.
    fn save_clipboard(&self, _kept: &[u8]) -> bool {
        false
    }
    /// Removes what is kept of the clipboard history on the disk; true when nothing of it is left.
    fn erase_clipboard(&self) -> bool {
        true
    }
    /// The windows that a paste may go to, the topmost first; none where they can't be told.
    fn app_windows(&self) -> Option<Vec<AppWindow>> {
        None
    }
    /// The window that has the keys now.
    fn front_app_window(&self) -> Option<AppWindow> {
        None
    }
    /// The window noted as the bar opened, while the note is fresh and the window is there.
    fn noted_app_window(&self) -> Option<AppWindow> {
        None
    }
    /// Whether the system would drop keys sent to it (it runs as administrator and Beekeeper does not).
    fn blocks_keys(&self, _window: &AppWindow) -> bool {
        true
    }
    /// Brings this window to the front.
    fn activate_window(&self, _window: &AppWindow) -> Result<(), SystemError> {
        Err(SystemError::new(
            ErrorKind::Unsupported,
            "I cannot switch windows here yet.",
        ))
    }
    /// Presses Ctrl+C or Ctrl+V in the window in front, once Shift, Ctrl, Alt and Win are up and `go_on` says so right
    /// before.
    fn press_keys(&self, _keys: Shortcut, _go_on: &dyn Fn() -> bool) -> Pressed {
        Pressed::Refused
    }
    /// Keeps the bar up while `act` brings another window forward.
    fn hold_bar(&self, act: &mut dyn FnMut()) {
        act();
    }
    /// What the PC does now, for "how hot is my GPU". It takes a moment where a load or a speed is measured over one.
    fn sensors(&self) -> Result<Sensors, SystemError> {
        not_here()
    }
    /// Every program as the System page lists it, the busiest first, its share of the processors taken over the last
    /// moment.
    fn busiest_programs(&self) -> Result<Vec<Program>, SystemError> {
        not_here()
    }
    /// The files still coming into Downloads (`panel::downloads::Downloads`), the largest first.
    fn downloads(&self) -> Result<Vec<Download>, SystemError> {
        not_here()
    }
    /// Each program's own volume in the mixer.
    fn app_sounds(&self) -> Result<Vec<AppSound>, SystemError> {
        not_here()
    }
    /// Sets the volume (0 to 1) of the program of this `AppSound::pid`; above zero it unmutes it, as the panel's slider
    /// does.
    fn set_app_volume(&self, _pid: u32, _level: f32) -> Result<(), SystemError> {
        not_here()
    }
    fn set_app_muted(&self, _pid: u32, _muted: bool) -> Result<(), SystemError> {
        not_here()
    }
    /// The devices that sound can play on, the one that it plays on marked `current`.
    fn audio_outputs(&self) -> Result<Vec<Device>, SystemError> {
        not_here()
    }
    /// Plays the sound on the device of this `Device::id`.
    fn set_audio_output(&self, _id: &str) -> Result<(), SystemError> {
        not_here()
    }
    /// The default microphone; Unsupported where there is none.
    fn mic(&self) -> Result<Mic, SystemError> {
        not_here()
    }
    /// Sets the default microphone's level (0 to 1); above zero it unmutes it, as the panel's slider does.
    fn set_mic_volume(&self, _level: f32) -> Result<(), SystemError> {
        not_here()
    }
    /// Sets the default microphone's level and leaves it muted or not, as it is.
    fn set_mic_level(&self, _level: f32) -> Result<(), SystemError> {
        not_here()
    }
    /// Sets the volume of the program of this `AppSound::pid` and leaves it muted or not, as it is.
    fn set_app_level(&self, _pid: u32, _level: f32) -> Result<(), SystemError> {
        not_here()
    }
    /// Mutes or unmutes the default microphone.
    fn set_mic_muted(&self, _muted: bool) -> Result<(), SystemError> {
        not_here()
    }
    /// What plays or is paused now, None where nothing does.
    fn media(&self) -> Result<Option<Media>, SystemError> {
        not_here()
    }
    /// Moves to this share (0 to 1) of the song.
    fn seek_media(&self, _to: f32) -> Result<(), SystemError> {
        not_here()
    }
    /// Brings the window of the player forward.
    fn open_player(&self) -> Result<(), SystemError> {
        not_here()
    }
    /// Whether the PC is kept awake.
    fn stay_awake(&self) -> Result<bool, SystemError> {
        not_here()
    }
    /// Keeps the PC and its screen awake, or lets them sleep as the power settings say.
    fn set_stay_awake(&self, _on: bool) -> Result<(), SystemError> {
        not_here()
    }
    /// Whether Night light is on; None where that cannot be told.
    fn night_light(&self) -> Result<Option<bool>, SystemError> {
        not_here()
    }
    /// Where it cannot switch it, it opens Windows' Night light page itself and answers Unsupported.
    fn set_night_light(&self, _on: bool) -> Result<(), SystemError> {
        not_here()
    }
    /// Whether the panel is quiet: it holds back its own alerts. Windows' Do Not Disturb no program may switch.
    fn do_not_disturb(&self) -> Result<bool, SystemError> {
        not_here()
    }
    fn set_do_not_disturb(&self, _on: bool) -> Result<(), SystemError> {
        not_here()
    }
    /// The snipping tool's rectangle.
    fn snip_screen(&self) -> Result<(), SystemError> {
        not_here()
    }
    /// Opens the notch panel at this page; false where the app has none.
    fn show_panel(&self, _page: Page) -> bool {
        false
    }
    /// Closes the open panel; false where the app has none.
    fn close_panel(&self) -> bool {
        false
    }
    /// Keeps the panel open, or lets it close again; false where the app has none.
    fn pin_panel(&self, _pinned: bool) -> bool {
        false
    }
    /// Turns the panel's lyrics on or off; false where the app has none.
    fn set_lyrics(&self, _on: bool) -> bool {
        false
    }
    /// Puts a pick in the pill or takes it out, saved in the settings; false where that cannot be done or saved.
    fn set_pick(&self, _pick: Pick, _on: bool) -> bool {
        false
    }
    /// Pins the AI agent called this ("claude") in the AI pick, "" frees it, saved in the settings; false where that
    /// cannot be done or saved, or no agent on this PC is called so.
    fn pin_agent(&self, _agent: &str) -> bool {
        false
    }
    /// Opens Settings > Notch, as the panel's gear does; false where the app has no panel.
    fn open_panel_settings(&self) -> bool {
        false
    }
    /// Saves the city that the weather is for, as the panel's field does; false where that cannot be done or saved.
    fn set_weather_city(&self, _city: &str) -> bool {
        false
    }
}

/// A screen as a PNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// What it shows, where that could be told as it was taken.
    pub shows: Option<Shown>,
    /// The latest capture for Capture Studio that had been asked for when it was taken.
    pub asked: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Shutdown,
    Restart,
    Sleep,
}

/// What a click on the notch's panel opens, asked by voice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotchItem {
    Notification(u64),
    Shelf(u64),
    /// An agent's window, by its bubble's id.
    Agent(String),
}

/// The system's settings pages that requests name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    Wifi,
    Bluetooth,
    Display,
    Sound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAction {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaOutcome {
    Done,
    /// Nothing plays.
    Nothing,
    /// The player did not take it.
    Refused,
}
