//! The operating system behind `beekeeper_core::actions::Platform`. Windows calls Win32, COM and WinRT itself, with no
//! program to start on the way of a command; macOS and Linux use the tools of the system.

pub mod apps;
mod browsers;
mod clipboard;
mod clipboard_file;
mod document_reader;
pub mod documents;
mod fast_png;
mod files;
pub mod health;
mod http;
pub mod keys;
pub mod live;
pub mod llm_server;
mod model;
mod model_log;
pub mod notch;
pub mod ocr;
pub mod panel;
pub mod parse;
#[cfg(any(windows, test))]
mod placing;
mod process;
pub mod screen;
pub mod seal;
pub mod shortcut;
#[cfg_attr(not(windows), allow(dead_code))]
mod sound;
mod system_info;
pub mod takeover;
pub mod typing;
mod wallpaper;

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod windows_arrange;
#[cfg(windows)]
mod windows_audio;
#[cfg(windows)]
mod windows_brightness;
#[cfg(windows)]
mod windows_clipboard;
#[cfg(windows)]
mod windows_com;
#[cfg(windows)]
mod windows_files;
#[cfg(windows)]
mod windows_health;
#[cfg(windows)]
mod windows_media;
#[cfg(windows)]
mod windows_paste;
#[cfg(windows)]
mod windows_scroll;
#[cfg(windows)]
mod windows_selection;
#[cfg(windows)]
mod windows_shell;
#[cfg(windows)]
mod windows_theme;
#[cfg(windows)]
mod windows_typing;
#[cfg(windows)]
mod windows_unelevated;
#[cfg(all(unix, not(target_os = "macos")))]
mod x11_scroll;
#[cfg(all(unix, not(target_os = "macos")))]
mod x11_typing;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use beekeeper_core::actions::{
    Battery, Browser, Drive, ErrorKind, FetchError, FileId, MediaAction, MediaOutcome, MoveError,
    NotchItem, Picture, Platform, PowerAction, SettingsPage, SystemError, SystemInfo, Ticket,
    Volume,
};
use beekeeper_core::apps::{AppKind, InstalledApp, Started, builtin_started, merge_apps};
#[cfg(windows)]
use beekeeper_core::arrange::{Arranged, Desktop, Move};
use beekeeper_core::clipboard::KeptCopies;
#[cfg(windows)]
use beekeeper_core::clipboard::{AppWindow, CopySource, Pressed, Shortcut};
use beekeeper_core::document::{DocumentBytes, ReadLimits, ReadRefusal};
use beekeeper_core::file_changes::disk::inside;
use beekeeper_core::file_search::{Files, Folder};
use beekeeper_core::llm::{self, Provider};
use beekeeper_core::notch::agents::Bubble;
use beekeeper_core::notch::alerts::Alert;
use beekeeper_core::notch::clipboard::Clips;
#[cfg(windows)]
use beekeeper_core::notch::clipboard::Content;
use beekeeper_core::notch::notifications::Center;
use beekeeper_core::notch::shelf::Shelf;
use beekeeper_core::panel::{
    Action, AppSound, Device, Download, Media, Mic, Page, Pick, Program, Sensors,
};
use beekeeper_core::processes::RunningProcess;
use beekeeper_core::recorder::Recorder;
use beekeeper_core::scroll::engine::Area;
use beekeeper_core::scroll::service::{Screen, ScrollSystem, picture_shown};
use beekeeper_core::scroll::stitch::Frame;
use beekeeper_core::smart::Post;
use beekeeper_core::studio::Captures;
use beekeeper_core::workflow_page::Question;
use serde_json::Value;

use panel::PanelUi;
use panel::mixer::Mixer;
use panel::player::Player;
use panel::quiet;

pub use clipboard::{Before, copy_text, lend_text, put_back};
pub use files::ChangeFile;
pub use http::{Https, KeyCheck, check_key, ollama_models, post_cloud};
pub use process::{guarded, holding, stopping};
#[cfg(windows)]
pub use windows::{ask_ok_cancel, borderless, composed, elevated, packaged_apps, screen_locked};

#[cfg(all(unix, not(target_os = "macos")))]
use linux as os;
#[cfg(target_os = "macos")]
use macos as os;
#[cfg(windows)]
use windows as os;

/// A frame of the screen as a PNG picture.
pub fn picture_of(frame: &Frame) -> Result<Picture, SystemError> {
    let width = u32::try_from(frame.width).map_err(|_| screen::not_captured())?;
    let height = u32::try_from(frame.height).map_err(|_| screen::not_captured())?;
    screen::from_bgrx(width, height, &frame.data)
}

/// How long a list of apps serves before it is read again, and how soon one that came short is.
const APPS_KEPT: Duration = Duration::from_secs(600);
const APPS_SHORT: Duration = Duration::from_secs(30);
/// Enough for every program that a question about the busiest could be about.
const PROGRAMS_LISTED: usize = 256;

struct AppList {
    read: Instant,
    keep: Duration,
    apps: Vec<InstalledApp>,
    /// The Store's apps as they were last listed; none while they never were.
    packaged: Option<Vec<InstalledApp>>,
}

/// The built-ins and shortcuts, and apart from them the Store's apps, which Windows may fail to list.
type Read = (Vec<InstalledApp>, Result<Vec<InstalledApp>, SystemError>);

/// The list of what was read: the Store's apps of the list `before` stay when they could not be listed again.
fn listed((others, packaged): Read, before: Option<&AppList>) -> AppList {
    let (packaged, keep) = match packaged {
        Ok(packaged) => (Some(packaged), APPS_KEPT),
        Err(error) => {
            eprintln!("The packaged apps could not be listed: {}", error.message);
            let kept = before.and_then(|list| list.packaged.clone());
            (kept, APPS_SHORT)
        }
    };
    let store = packaged.iter().flatten().cloned();
    AppList {
        read: Instant::now(),
        keep,
        apps: merge_apps(others.into_iter().chain(store)),
        packaged,
    }
}

/// How long the window noted at the bar's opening is "this window" (`NOTE_LIFETIME_MS`).
const NOTE_LIFETIME: Duration = Duration::from_secs(600);

/// The window that was in front when the bar was opened.
pub(crate) struct Front {
    /// The window of Windows or X11.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub id: u64,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub pid: u32,
    /// Its program's name.
    pub name: String,
    /// The window inside it that had the keys (Windows: an edit box, say), else `id`.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub focus: u64,
}

/// Takes Beekeeper's own windows off the screen while a picture is taken; what it returns brings them back.
type StepAside = Box<dyn Fn() -> Box<dyn FnOnce()> + Send + Sync>;
/// The app's answer to whether something is allowed now.
type Gate = Box<dyn Fn() -> bool + Send + Sync>;
/// The same, for the tool that a switch of Settings > Tools stands for.
type ToolGate = Box<dyn Fn(&str) -> bool + Send + Sync>;
/// The app's preview of a picture that was taken and saved at the path.
type Preview = Box<dyn Fn(&Picture, &str) + Send + Sync>;
/// The app's notification, with a title and a body.
type Notice = Box<dyn Fn(&str, &str) + Send + Sync>;
/// The app's dictation, its settings window and Circle to Search.
type Dictate = Box<dyn Fn() + Send + Sync>;
type OpenSettings = Box<dyn Fn(Ticket) + Send + Sync>;
type Circle = Box<dyn Fn() + Send + Sync>;
/// The notch's notifications, shelf and agents, as the app keeps them.
type Notifications = Box<dyn Fn(&mut dyn FnMut(&mut Center)) -> bool + Send + Sync>;
type ShelfNow = Box<dyn Fn() -> Option<Arc<Shelf>> + Send + Sync>;
type Agents = Box<dyn Fn() -> Option<Vec<Bubble>> + Send + Sync>;
type Press = Box<dyn Fn(&str) -> bool + Send + Sync>;
type NotchOpen = Box<dyn Fn(&NotchItem) -> bool + Send + Sync>;
type AlertSink = Box<dyn Fn(Alert) + Send + Sync>;
/// The app's models for the smart path, with their keys and its own server.
type Models = Box<dyn Fn(&Value) -> Vec<Provider> + Send + Sync>;
/// Why its own model can't be asked yet, when it is chosen.
type Pending = Box<dyn Fn(&Value) -> Option<String> + Send + Sync>;
/// The app's question in a window of the system, with its words and the steps (or its button).
type Ask = Box<dyn Fn(&str, &str) -> bool + Send + Sync>;
/// What the app's glass does when voice asks; false where it cannot.
type PanelUiHook = Box<dyn Fn(PanelUi) -> bool + Send + Sync>;
/// The app's history of the runs of the saved workflows.
type KeepRun = Box<dyn Fn(&Value) + Send + Sync>;
/// The app's keeping of a new workflow in the Electron app's file.
type KeepNew = Box<dyn Fn(&Value) -> Result<(String, bool), &'static str> + Send + Sync>;

pub struct SystemPlatform {
    /// The app's own data folder.
    data_dir: PathBuf,
    /// Pictures/Beekeeper.
    pictures: Option<PathBuf>,
    /// The folder set for screenshots in Settings.
    capture_folder: Mutex<Option<PathBuf>>,
    aside: OnceLock<StepAside>,
    /// One picture at a time: the windows are back only when the last one that asked for them gone is done.
    capturing: Mutex<()>,
    captures: Captures,
    preview: OnceLock<Preview>,
    notice: OnceLock<Notice>,
    dictate: OnceLock<Dictate>,
    open_settings: OnceLock<OpenSettings>,
    circle: OnceLock<Circle>,
    circle_copy: OnceLock<Circle>,
    /// The notch's clipboard history.
    clips: OnceLock<Arc<Clips>>,
    notifications: OnceLock<Notifications>,
    shelf: OnceLock<ShelfNow>,
    agents: OnceLock<Agents>,
    agent_press: OnceLock<Press>,
    agent_confirming: OnceLock<Box<dyn Fn() -> bool + Send + Sync>>,
    notch_open: OnceLock<NotchOpen>,
    alerts: OnceLock<AlertSink>,
    models: OnceLock<Models>,
    /// The models that answer in words, also those that cannot call tools.
    word_models: OnceLock<Models>,
    pending: OnceLock<Pending>,
    apps: Arc<Mutex<Option<AppList>>>,
    front: Mutex<Option<(Front, Instant)>>,
    /// The Electron app's folder, whose saved workflows run by their voice commands.
    workflows: Option<PathBuf>,
    /// The user's Documents, Desktop, Downloads and Pictures folders, which a file search looks in.
    user_folders: Vec<Folder>,
    /// Whether the files tools may be used, as the settings are now.
    files_gate: OnceLock<Gate>,
    /// Whether a tool that changes files may be used, as the settings are now.
    tools_gate: OnceLock<ToolGate>,
    ask: OnceLock<Ask>,
    hold: OnceLock<StepAside>,
    /// The notch panel's readings that take two looks.
    panel: panel::probes::Probes,
    panel_ui: OnceLock<PanelUiHook>,
    keep_run: OnceLock<KeepRun>,
    /// A workflow that is being recorded.
    recorder: Mutex<Recorder>,
    ask_keep: OnceLock<Ask>,
    keep_new: OnceLock<KeepNew>,
}

/// The most that a file of the saved workflows may weigh.
const WORKFLOW_BYTES: u64 = 4 * 1024 * 1024;

impl SystemPlatform {
    /// Reads the saved workflows of the Electron app from its folder.
    #[must_use]
    pub fn with_workflows(mut self, folder: Option<PathBuf>) -> Self {
        self.workflows = folder;
        self
    }

    /// The folders that a file search looks in, by the names that Windows knows them by.
    #[must_use]
    pub fn with_user_folders(mut self, folders: Vec<Folder>) -> Self {
        self.user_folders = folders;
        self
    }

    /// Set once, by the app, which knows the settings as they are now.
    pub fn files_allowed_while(&self, allowed: impl Fn() -> bool + Send + Sync + 'static) {
        let _ = self.files_gate.set(Box::new(allowed));
    }

    /// Set once, by the app, which knows the settings as they are now: none of the tools is allowed until it is.
    pub fn tools_allowed_while(&self, allowed: impl Fn(&str) -> bool + Send + Sync + 'static) {
        let _ = self.tools_gate.set(Box::new(allowed));
    }

    pub fn new(data_dir: PathBuf, pictures: Option<PathBuf>) -> Self {
        Self {
            data_dir,
            pictures,
            capture_folder: Mutex::default(),
            aside: OnceLock::new(),
            capturing: Mutex::default(),
            captures: Captures::default(),
            preview: OnceLock::new(),
            notice: OnceLock::new(),
            dictate: OnceLock::new(),
            open_settings: OnceLock::new(),
            circle: OnceLock::new(),
            circle_copy: OnceLock::new(),
            clips: OnceLock::new(),
            notifications: OnceLock::new(),
            shelf: OnceLock::new(),
            agents: OnceLock::new(),
            agent_press: OnceLock::new(),
            agent_confirming: OnceLock::new(),
            notch_open: OnceLock::new(),
            alerts: OnceLock::new(),
            models: OnceLock::new(),
            word_models: OnceLock::new(),
            pending: OnceLock::new(),
            apps: Arc::default(),
            front: Mutex::default(),
            workflows: None,
            user_folders: Vec::new(),
            files_gate: OnceLock::new(),
            tools_gate: OnceLock::new(),
            ask: OnceLock::new(),
            hold: OnceLock::new(),
            panel: panel::probes::Probes::default(),
            panel_ui: OnceLock::new(),
            keep_run: OnceLock::new(),
            recorder: Mutex::default(),
            ask_keep: OnceLock::new(),
            keep_new: OnceLock::new(),
        }
    }

    /// Set once, by the app's glass.
    pub fn panel_ui(&self, ui: impl Fn(PanelUi) -> bool + Send + Sync + 'static) {
        let _ = self.panel_ui.set(Box::new(ui));
    }

    /// The readings that the panel shows, which voice asks for too.
    pub fn panel_probes(&self) -> &panel::probes::Probes {
        &self.panel
    }

    /// The user's Downloads folder.
    pub fn downloads_folder(&self) -> Option<&Path> {
        self.user_folders
            .iter()
            .find(|folder| folder.name.eq_ignore_ascii_case("downloads"))
            .map(|folder| folder.path.as_path())
    }

    fn ask_ui(&self, ask: PanelUi) -> bool {
        self.panel_ui.get().is_some_and(|ui| ui(ask))
    }

    /// The folder set for screenshots in Settings, which Capture Studio saves into before Pictures/Beekeeper.
    pub fn set_capture_folder(&self, folder: Option<PathBuf>) {
        *self
            .capture_folder
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = folder;
    }

    /// Where Capture Studio saves, best first: the folder set for it, then Pictures/Beekeeper.
    pub fn capture_folders(&self) -> Vec<PathBuf> {
        let configured = self
            .capture_folder
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        configured
            .into_iter()
            .chain(self.pictures.clone())
            .collect()
    }

    /// The folder that `path`, a picture file, is in, if it is one that screenshots are saved into.
    fn holding(&self, path: &Path) -> Option<PathBuf> {
        let png = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
        png.then(|| {
            self.capture_folders()
                .into_iter()
                .find(|folder| screen::inside(folder, path))
        })
        .flatten()
    }

    /// Set once, by the app that has windows to take off the screen.
    pub fn step_aside_for_pictures(
        &self,
        aside: impl Fn() -> Box<dyn FnOnce()> + Send + Sync + 'static,
    ) {
        let _ = self.aside.set(Box::new(aside));
    }

    /// Set once, by the app that shows a preview.
    pub fn preview_with(&self, preview: impl Fn(&Picture, &str) + Send + Sync + 'static) {
        let _ = self.preview.set(Box::new(preview));
    }

    /// Set once, by the app that shows notifications.
    pub fn notify_with(&self, notify: impl Fn(&str, &str) + Send + Sync + 'static) {
        let _ = self.notice.set(Box::new(notify));
    }

    /// Set once, by the app that can take dictation.
    pub fn dictate_with(&self, dictate: impl Fn() + Send + Sync + 'static) {
        let _ = self.dictate.set(Box::new(dictate));
    }

    /// Set once, by the app that has a settings window, which opens it unless the ticket has ended meanwhile.
    pub fn settings_with(&self, open: impl Fn(Ticket) + Send + Sync + 'static) {
        let _ = self.open_settings.set(Box::new(open));
    }

    /// Set once, by the app that has Circle to Search.
    pub fn circle_with(&self, circle: impl Fn() + Send + Sync + 'static) {
        let _ = self.circle.set(Box::new(circle));
    }

    /// Set once, by the app whose Circle to Search can copy what is circled at once.
    pub fn circle_copies_with(&self, circle: impl Fn() + Send + Sync + 'static) {
        let _ = self.circle_copy.set(Box::new(circle));
    }

    /// Set once, by the app that keeps the notch's clipboard history, which `notch::clipboard::watch` fills.
    pub fn clipboard_with(&self, clips: Arc<Clips>) {
        let _ = self.clips.set(clips);
    }

    /// Set once, by the app whose notch reads the notifications.
    pub fn notifications_with(
        &self,
        read: impl Fn(&mut dyn FnMut(&mut Center)) -> bool + Send + Sync + 'static,
    ) {
        let _ = self.notifications.set(Box::new(read));
    }

    /// Set once, by the app whose notch keeps the shelf.
    pub fn shelf_with(&self, shelf: impl Fn() -> Option<Arc<Shelf>> + Send + Sync + 'static) {
        let _ = self.shelf.set(Box::new(shelf));
    }

    /// Set once, by the app whose notch watches the AI agents.
    pub fn agents_with(&self, agents: impl Fn() -> Option<Vec<Bubble>> + Send + Sync + 'static) {
        let _ = self.agents.set(Box::new(agents));
    }

    /// Set once, by that app: presses a button of an agent's card; false while the agents are not watched.
    pub fn agent_press_with(&self, press: impl Fn(&str) -> bool + Send + Sync + 'static) {
        let _ = self.agent_press.set(Box::new(press));
    }

    /// Set once, by that app: whether a window that asks for a yes to an agent is open.
    pub fn agent_confirming_with(&self, confirming: impl Fn() -> bool + Send + Sync + 'static) {
        let _ = self.agent_confirming.set(Box::new(confirming));
    }

    /// Set once, by that app: opens a notification, a shelf file or an agent's window as a click on the glass does.
    pub fn notch_open_with(&self, open: impl Fn(&NotchItem) -> bool + Send + Sync + 'static) {
        let _ = self.notch_open.set(Box::new(open));
    }

    /// Set once, by the app whose notch shows what its other parts say as live alerts.
    pub fn alerts_with(&self, alert: impl Fn(Alert) + Send + Sync + 'static) {
        let _ = self.alerts.set(Box::new(alert));
    }

    /// A live alert of the app's own ("Text copied"), where the notch takes them.
    pub fn notch_alert(&self, alert: Alert) {
        if let Some(show) = self.alerts.get() {
            show(alert);
        }
    }

    /// Set once, by the app that keeps the model keys and runs its own model.
    pub fn models_with(&self, models: impl Fn(&Value) -> Vec<Provider> + Send + Sync + 'static) {
        let _ = self.models.set(Box::new(models));
    }

    /// Set once, by the same app as `models_with`: the models that answer in words (`llm::word_providers`), also those
    /// that cannot call tools.
    pub fn word_models_with(
        &self,
        models: impl Fn(&Value) -> Vec<Provider> + Send + Sync + 'static,
    ) {
        let _ = self.word_models.set(Box::new(models));
    }

    /// The folder of the clipboard history that is kept over a restart.
    fn history_folder(&self) -> PathBuf {
        self.data_dir.join("clipboard-history")
    }

    /// Set once, by the app whose own model may still be on its way.
    pub fn pending_with(&self, pending: impl Fn(&Value) -> Option<String> + Send + Sync + 'static) {
        let _ = self.pending.set(Box::new(pending));
    }

    /// Set once, by the app that can ask in a window of the system before steps run.
    pub fn asks_with(&self, ask: impl Fn(&str, &str) -> bool + Send + Sync + 'static) {
        let _ = self.ask.set(Box::new(ask));
    }

    /// Set once, by the app that keeps the history of the runs of the saved workflows.
    pub fn keeps_runs_with(&self, keep: impl Fn(&Value) + Send + Sync + 'static) {
        let _ = self.keep_run.set(Box::new(keep));
    }

    /// Set once, by the app that can ask in a window of the system whether to keep a workflow, with the window's words
    /// and the button that keeps it.
    pub fn asks_to_keep_with(&self, ask: impl Fn(&str, &str) -> bool + Send + Sync + 'static) {
        let _ = self.ask_keep.set(Box::new(ask));
    }

    /// Set once, by the app that writes the Electron app's workflows.
    pub fn keeps_workflows_with(
        &self,
        keep: impl Fn(&Value) -> Result<(String, bool), &'static str> + Send + Sync + 'static,
    ) {
        let _ = self.keep_new.set(Box::new(keep));
    }

    /// Forgets where arranged windows were: a private session ended, or arranging was switched off.
    pub fn forget_arrangements(&self) {
        #[cfg(windows)]
        windows_arrange::forget();
    }

    /// Set once, by the app whose bar closes as it loses the keys, which arranging windows takes: what `hold` returns
    /// gives them back.
    pub fn hold_while_arranging(
        &self,
        hold: impl Fn() -> Box<dyn FnOnce()> + Send + Sync + 'static,
    ) {
        let _ = self.hold.set(Box::new(hold));
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn holding_the_bar<T>(&self, act: impl FnOnce() -> T) -> T {
        let release = self.hold.get().map(|hold| hold());
        let result = act();
        if let Some(release) = release {
            release();
        }
        result
    }

    /// The captures for Capture Studio, whose numbers each picture notes.
    pub fn captures(&self) -> &Captures {
        &self.captures
    }

    /// The system as a scroll capture uses it, where it can be done.
    pub fn scroll_system(&self) -> Result<Box<dyn ScrollSystem>, SystemError> {
        os::scroll_system()
    }

    /// The system as dictation types with it; none where typing is not possible (macOS for now, Wayland).
    pub fn typing_system(&self) -> Option<Box<dyn typing::TypingSystem>> {
        os::typing_system()
    }

    /// Opens the folder of the pictures, made if it is not there yet.
    pub fn open_pictures(&self) -> bool {
        self.capture_folders()
            .iter()
            .any(|folder| std::fs::create_dir_all(folder).is_ok() && os::open_file(folder))
    }

    fn pictures(&self) -> Result<&Path, SystemError> {
        self.pictures
            .as_deref()
            .ok_or_else(|| unsupported("There is no Pictures folder."))
    }
}

/// The level after a step, and whether it unmutes: raising it does, as the volume keys do.
pub fn step(volume: Volume, delta: i16) -> (u8, bool) {
    let level = (i16::from(volume.percent) + delta).clamp(0, 100) as u8;
    (level, volume.muted && delta > 0 && level > 0)
}

pub(crate) fn unsupported(message: &str) -> SystemError {
    SystemError::new(ErrorKind::Unsupported, message)
}

/// Only web addresses are handed to a browser.
fn is_web(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && !url.chars().any(char::is_control)
}

/// Only a `mailto:` of an address alone is handed to the mail app: no subject, copies or body come with it.
fn is_mail(link: &str) -> bool {
    link.strip_prefix("mailto:").is_some_and(|address| {
        address.contains('@')
            && !address
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '?' || c == '&')
    })
}

/// Places that a file search never looks into (`main/guardian/protectedPaths.ts`): this app's own data, Windows,
/// installed programs, application data and the folders where keys are kept.
fn protected_places(own: Vec<PathBuf>) -> Vec<PathBuf> {
    const VARIABLES: [&str; 8] = [
        "SystemRoot",
        "windir",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
        "APPDATA",
        "LOCALAPPDATA",
    ];
    const CREDENTIALS: [&str; 7] = [
        ".ssh", ".aws", ".azure", ".gnupg", ".kube", ".docker", ".config",
    ];
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    let mut places = own;
    places.extend(
        VARIABLES
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from),
    );
    if let Some(home) = home.map(PathBuf::from) {
        places.extend(CREDENTIALS.iter().map(|folder| home.join(folder)));
    }
    places.retain(|place| place.is_absolute());
    places
}

/// This program, where it stands in one of the user's folders (a copy run from Downloads): its folder, or the file
/// alone where that folder holds one of the user's.
fn own_program(folders: &[Folder]) -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let folder = program.parent()?;
    let loose = folders.iter().any(|user| inside(folder, &user.path));
    Some(if loose { program } else { folder.to_path_buf() })
}

impl Platform for SystemPlatform {
    fn providers(&self, settings: &Value) -> Vec<Provider> {
        match self.models.get() {
            Some(models) => models(settings),
            None => llm::providers(settings, |_, _| None, None),
        }
    }

    fn word_providers(&self, settings: &Value) -> Vec<Provider> {
        match self.word_models.get() {
            Some(models) => models(settings),
            None => llm::word_providers(settings, |_, _| None, None),
        }
    }

    fn read_document(
        &self,
        path: &str,
        limits: ReadLimits,
        go_on: &dyn Fn() -> bool,
    ) -> Result<DocumentBytes, ReadRefusal> {
        document_reader::read(&self.user_files(), path, limits, go_on)
    }

    fn model_pending(&self, settings: &Value) -> Option<String> {
        self.pending.get().and_then(|pending| pending(settings))
    }

    fn record_model_step(&self, step: &Value) -> bool {
        model_log::append(&self.data_dir, step).is_ok()
    }

    fn open_url(&self, url: &str) -> bool {
        is_web(url) && os::open_url(url)
    }

    fn default_browser(&self, url: &str) -> Option<String> {
        browsers::default_program(url)
    }

    fn open_mail(&self, link: &str) -> bool {
        is_mail(link) && os::open_url(link)
    }

    fn open_mail_draft(&self) -> bool {
        os::open_url("mailto:?subject=Screenshot")
    }

    fn copy_file(&self, path: &str) -> bool {
        let path = Path::new(path);
        self.holding(path).is_some() && clipboard::copy_files(vec![path.to_path_buf()])
    }

    fn open_with(&self, path: &str) -> bool {
        let path = Path::new(path);
        self.holding(path).is_some() && os::open_with(path)
    }

    fn has_browser(&self, browser: Browser) -> bool {
        browsers::installed(browser)
    }

    fn warm_browser(&self, browser: Browser) {
        browsers::warm(browser);
    }

    fn open_in(&self, browser: Browser, url: &str) -> bool {
        is_web(url) && browsers::open(browser, url)
    }

    fn get_json(&self, url: &str, timeout_ms: u64) -> Result<serde_json::Value, FetchError> {
        http::get_json(url, Duration::from_millis(timeout_ms))
    }

    fn post_lines(
        &self,
        post: &Post,
        line: &mut dyn FnMut(&str) -> bool,
    ) -> Result<u16, FetchError> {
        model::post_lines(post, line)
    }

    fn volume(&self) -> Result<Volume, SystemError> {
        os::volume(self)
    }

    fn set_volume(&self, percent: u8) -> Result<Volume, SystemError> {
        os::set_volume(self, percent.min(100))
    }

    fn adjust_volume(&self, delta: i16) -> Result<Volume, SystemError> {
        os::adjust_volume(self, delta.clamp(-100, 100))
    }

    fn set_muted(&self, muted: bool) -> Result<Volume, SystemError> {
        os::set_muted(self, muted)
    }

    fn brightness(&self) -> Result<Option<u8>, SystemError> {
        os::brightness(self)
    }

    fn set_brightness(&self, percent: u8) -> Result<u8, SystemError> {
        os::set_brightness(self, percent.min(100))
    }

    fn battery(&self) -> Result<Battery, SystemError> {
        os::battery(self)
    }

    fn system_info(&self) -> Result<SystemInfo, SystemError> {
        system_info::read()
    }

    fn lock(&self) -> Result<(), SystemError> {
        os::lock()
    }

    fn set_wallpaper(
        &self,
        png: &[u8],
        stamp: &str,
        allowed: &dyn Fn() -> bool,
    ) -> Result<(), SystemError> {
        wallpaper::set(
            &self.data_dir.join("wallpaper"),
            stamp,
            png,
            allowed,
            os::set_wallpaper,
        )
    }

    fn empty_bin(&self, go_on: &dyn Fn() -> bool) -> Result<(), SystemError> {
        os::empty_bin(go_on)
    }

    fn power(&self, action: PowerAction) -> Result<(), SystemError> {
        os::power(action)
    }

    fn open_settings_page(&self, page: SettingsPage) -> Result<(), SystemError> {
        os::open_settings_page(page)
    }

    fn set_dark_mode(&self, dark: Option<bool>) -> Result<bool, SystemError> {
        os::set_dark_mode(self, dark)
    }

    fn open_windows(&self) -> Result<Vec<RunningProcess>, SystemError> {
        os::open_windows(self)
    }

    fn close_windows(&self, programs: &[RunningProcess]) -> Result<Vec<u32>, SystemError> {
        os::close_windows(self, programs)
    }

    fn end_process(&self, program: &RunningProcess) -> Result<(), SystemError> {
        os::end_process(program)
    }

    fn control_media(&self, action: MediaAction) -> Result<MediaOutcome, SystemError> {
        os::control_media(self, action)
    }

    fn note_front(&self) {
        let noted = os::front_window().map(|front| (front, Instant::now()));
        *self.front.lock().unwrap_or_else(PoisonError::into_inner) = noted;
    }

    fn front_app(&self) -> Option<String> {
        let front = self.front.lock().unwrap_or_else(PoisonError::into_inner);
        front
            .as_ref()
            .filter(|(_, noted)| noted.elapsed() < NOTE_LIFETIME)
            .map(|(front, _)| front.name.trim_end_matches(".exe").to_string())
    }

    #[cfg(windows)]
    fn desktop(&self) -> Result<Desktop, SystemError> {
        let front = self.front.lock().unwrap_or_else(PoisonError::into_inner);
        let noted = front
            .as_ref()
            .filter(|(_, noted)| noted.elapsed() < NOTE_LIFETIME)
            .map(|(front, _)| front.id);
        drop(front);
        Ok(windows_arrange::desktop(noted))
    }

    #[cfg(windows)]
    fn arrange_windows(&self, moves: &[Move]) -> Result<Arranged, SystemError> {
        self.holding_the_bar(|| windows_arrange::arrange(moves, None))
    }

    #[cfg(windows)]
    fn arrange_together(&self, moves: &[Move], group: u64) -> Result<Arranged, SystemError> {
        self.holding_the_bar(|| windows_arrange::arrange(moves, Some(group)))
    }

    #[cfg(windows)]
    fn undo_arrange(&self) -> Result<usize, SystemError> {
        self.holding_the_bar(windows_arrange::undo)
    }

    #[cfg(windows)]
    fn keep_minimized(&self, window: (u64, u32)) -> bool {
        windows_arrange::keep_minimized(window)
    }

    fn saved_workflows(&self) -> Option<(String, String)> {
        let folder = self.workflows.as_ref()?;
        let read = |path: PathBuf| {
            let small = std::fs::metadata(&path).is_ok_and(|file| file.len() <= WORKFLOW_BYTES);
            small.then(|| std::fs::read_to_string(&path).ok()).flatten()
        };
        // Electron keeps the workflows in a folder of their own, and their phrases beside it.
        Some((
            read(folder.join("workflows").join("workflows.json"))?,
            read(folder.join("workflow-phrases.json"))?,
        ))
    }

    fn ask_to_run(&self, question: &str, steps: &str) -> bool {
        self.ask.get().is_some_and(|ask| ask(question, steps))
    }

    fn record_workflow_run(&self, run: &Value) {
        if let Some(keep) = self.keep_run.get() {
            keep(run);
        }
    }

    fn recorder(&self) -> Option<&Mutex<Recorder>> {
        Some(&self.recorder)
    }

    fn ask_to_keep(&self, question: &Question) -> bool {
        let text = format!("{}\n\n{}", question.title, question.detail);
        self.ask_keep
            .get()
            .is_some_and(|ask| ask(&text, question.ok))
    }

    fn keep_workflow(&self, workflow: &Value) -> Result<(String, bool), &'static str> {
        self.keep_new
            .get()
            .map_or(Err("failed"), |keep| keep(workflow))
    }

    fn may_use_files(&self) -> bool {
        self.files_gate.get().is_none_or(|allowed| allowed())
    }

    fn user_files(&self) -> Files {
        let own = [Some(&self.data_dir), self.workflows.as_ref()];
        let mut protected = protected_places(own.into_iter().flatten().cloned().collect());
        protected.extend(own_program(&self.user_folders));
        Files {
            folders: self.user_folders.clone(),
            protected,
        }
    }

    fn tool_allowed(&self, switch: &str) -> bool {
        self.tools_gate.get().is_some_and(|allowed| allowed(switch))
    }

    fn file_id(&self, path: &Path) -> Option<FileId> {
        files::file_id(path)
    }

    fn drive_of(&self, path: &Path) -> Drive {
        files::drive_of(path)
    }

    fn move_new(&self, from: &Path, to: &Path) -> Result<(), MoveError> {
        files::move_new(from, to)
    }

    fn make_folder(&self, path: &Path) -> std::io::Result<()> {
        files::make_folder(path)
    }

    fn remove_empty_folder(&self, path: &Path) -> std::io::Result<()> {
        files::remove_empty_folder(path)
    }

    fn recycle_file(&self, path: &Path) -> Result<(), SystemError> {
        files::recycle(path)
    }

    fn open_found(&self, path: &Path) -> bool {
        os::open_file(path)
    }

    fn reveal_found(&self, path: &Path) -> bool {
        os::reveal(path)
    }

    fn selected_text(&self) -> Option<String> {
        let (window, focus) = {
            let front = self.front.lock().unwrap_or_else(PoisonError::into_inner);
            front
                .as_ref()
                .filter(|(_, noted)| noted.elapsed() < NOTE_LIFETIME)
                .map(|(front, _)| (front.id, front.focus))?
        };
        os::selected_text(window, focus)
    }

    fn close_noted(&self) -> Result<String, SystemError> {
        if cfg!(target_os = "macos") {
            return Err(unsupported("Closing this window isn't here on macOS yet."));
        }
        let front = self.front.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((front, _)) = front
            .as_ref()
            .filter(|(_, noted)| noted.elapsed() < NOTE_LIFETIME)
        else {
            return Err(SystemError::new(
                ErrorKind::NotFound,
                "I do not know which window.",
            ));
        };
        os::close_front(front)?;
        Ok(front.name.trim_end_matches(".exe").to_string())
    }

    fn activate(&self, program: &RunningProcess) -> Result<(), SystemError> {
        os::activate(self, program)
    }

    fn installed_apps(&self) -> Result<Vec<InstalledApp>, SystemError> {
        let mut list = self.apps.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(known) = list.as_mut() else {
            let first = process::unstoppable(|| listed(os::installed_apps(&self.data_dir), None));
            let apps = first.apps.clone();
            *list = Some(first);
            return Ok(apps);
        };
        if known.read.elapsed() >= known.keep {
            // The old list serves while it is read again.
            known.read = Instant::now();
            let (data_dir, shared) = (self.data_dir.clone(), Arc::clone(&self.apps));
            std::thread::spawn(move || {
                let read = os::installed_apps(&data_dir);
                let mut list = shared.lock().unwrap_or_else(PoisonError::into_inner);
                *list = Some(listed(read, list.as_ref()));
            });
        }
        Ok(known.apps.clone())
    }

    fn apps_unlisted(&self) -> Option<SystemError> {
        let list = self.apps.lock().unwrap_or_else(PoisonError::into_inner);
        list.as_ref()
            .is_some_and(|list| list.packaged.is_none())
            .then(|| SystemError::new(ErrorKind::Failed, "The Store apps could not be listed."))
    }

    fn capture_screen(&self) -> Result<Picture, SystemError> {
        let _capturing = self
            .capturing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let back = self.aside.get().map(|aside| aside());
        // Read before the pixels: a capture asked for while they are taken is the later one.
        let asked = self.captures.latest();
        let mut system = os::scroll_system().ok();
        // Stopped while the windows stepped aside, or while another capture ran: the screen is not read.
        let picture = if process::stopped() {
            Err(screen::failed("Stopped."))
        } else {
            picture_shown(system.as_deref_mut(), os::capture)
                .map(|picture| Picture { asked, ..picture })
        };
        if let Some(back) = back {
            back();
        }
        picture
    }

    fn visible_windows(&self) -> Option<Screen> {
        self.scroll_system().ok()?.screen().ok()
    }

    fn black_out(&self, png: &[u8], boxes: &[Area]) -> Result<Vec<u8>, SystemError> {
        screen::black_out(png, boxes).ok_or_else(|| {
            screen::failed("Could not black out sensitive programs, so nothing was taken.")
        })
    }

    fn save_picture(&self, stem: &str, png: &[u8]) -> Result<String, SystemError> {
        screen::save(self.pictures()?, stem, png).map(|path| path.to_string_lossy().into_owned())
    }

    fn save_capture(&self, stem: &str, png: &[u8]) -> Result<String, SystemError> {
        let mut failed = unsupported("There is no Pictures folder.");
        for folder in self.capture_folders() {
            match screen::save(&folder, stem, png) {
                Ok(path) => return Ok(path.to_string_lossy().into_owned()),
                Err(error) => failed = error,
            }
        }
        Err(failed)
    }

    fn save_picture_at(&self, path: &str, png: &[u8]) -> Result<(), SystemError> {
        documents::replace(Path::new(path), |file| file.write_all(png))
            .map_err(|_| screen::failed("The picture could not be saved there."))
    }

    fn overwrite_picture(&self, path: &str, png: &[u8]) -> Result<(), SystemError> {
        let path = Path::new(path);
        let folder = self
            .holding(path)
            .ok_or_else(|| screen::failed("Could not save the screenshot."))?;
        screen::overwrite(&folder, path, png)
    }

    fn trash_picture(&self, path: &str) -> Result<(), SystemError> {
        let path = Path::new(path);
        if !path.exists() {
            return Ok(());
        }
        // Asked again right before it: read-only mode may be switched on between two files.
        process::check_change()?;
        if self.holding(path).is_some() && trash::delete(path).is_ok() {
            Ok(())
        } else {
            Err(screen::failed("Could not move the screenshot to the bin."))
        }
    }

    fn show_picture(&self, path: &str, reveal: bool) -> bool {
        let path = Path::new(path);
        self.holding(path).is_some()
            && if reveal {
                os::reveal(path)
            } else {
                os::open_file(path)
            }
    }

    fn copy_image(&self, png: &[u8]) -> Result<(), SystemError> {
        let copied = screen::rgba(png)
            .is_some_and(|(width, height, pixels)| clipboard::copy_pixels(width, height, pixels));
        if copied {
            Ok(())
        } else {
            Err(screen::failed("Could not copy the screenshot."))
        }
    }

    fn preview_picture(&self, picture: &Picture, path: &str) {
        if let Some(preview) = self.preview.get() {
            preview(picture, path);
        }
    }

    fn notify(&self, title: &str, body: &str) {
        if let Some(notify) = self.notice.get() {
            notify(title, body);
        }
    }

    fn copy_text(&self, text: &str) -> bool {
        clipboard::copy_text(text)
    }

    fn start_dictation(&self) -> bool {
        self.dictate.get().map(|dictate| dictate()).is_some()
    }

    fn open_app_settings(&self, ticket: Ticket) -> bool {
        self.open_settings.get().map(|open| open(ticket)).is_some()
    }

    fn open_circle(&self) -> bool {
        self.circle.get().map(|circle| circle()).is_some()
    }

    fn open_circle_to_copy(&self) -> bool {
        self.circle_copy.get().map(|circle| circle()).is_some()
    }

    fn clipboard_history(&self) -> Option<&Clips> {
        self.clips.get().map(Arc::as_ref)
    }

    fn notch_notifications(&self, act: &mut dyn FnMut(&mut Center)) -> bool {
        self.notifications.get().is_some_and(|read| read(act))
    }

    fn notch_shelf(&self) -> Option<Arc<Shelf>> {
        self.shelf.get().and_then(|shelf| shelf())
    }

    fn notch_agents(&self) -> Option<Vec<Bubble>> {
        self.agents.get().and_then(|agents| agents())
    }

    fn notch_open(&self, item: &NotchItem) -> bool {
        self.notch_open.get().is_some_and(|open| open(item))
    }

    fn notch_press(&self, choice: &str) -> bool {
        self.agent_press.get().is_some_and(|press| press(choice))
    }

    fn notch_confirming(&self) -> bool {
        self.agent_confirming
            .get()
            .is_some_and(|confirming| confirming())
    }

    #[cfg(windows)]
    fn copy_again(&self, content: &Content) -> bool {
        notch::clipboard::copy_again(content)
    }

    fn remove_picture(&self, path: &str) -> Result<(), SystemError> {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(screen::failed("The screenshot could not be removed."))
            }
            _ => Ok(()),
        }
    }

    fn launch_app(&self, app: &InstalledApp) -> Result<(), SystemError> {
        os::launch(app)
    }

    fn app_started(&self, app: &InstalledApp) -> Option<Started> {
        match app.kind {
            AppKind::Shortcut => shortcut::started(app.lead.as_deref()?),
            _ => builtin_started(app),
        }
    }

    #[cfg(windows)]
    fn clipboard_sequence(&self) -> Option<u32> {
        windows_clipboard::sequence()
    }

    #[cfg(windows)]
    fn clipboard_source(&self) -> CopySource {
        windows_clipboard::source()
    }

    #[cfg(windows)]
    fn clipboard_text(&self) -> Result<Option<String>, SystemError> {
        windows_clipboard::text()
    }

    fn load_clipboard(&self) -> KeptCopies {
        clipboard_file::load(&self.history_folder())
    }

    fn save_clipboard(&self, kept: &[u8]) -> bool {
        clipboard_file::save(&self.history_folder(), kept)
    }

    fn erase_clipboard(&self) -> bool {
        let own = clipboard_file::erase(&self.history_folder());
        // The Electron app's kept history goes with it.
        let earlier = self
            .workflows
            .as_ref()
            .is_none_or(|folder| clipboard_file::erase(&folder.join("clipboard")));
        own && earlier
    }

    #[cfg(windows)]
    fn app_windows(&self) -> Option<Vec<AppWindow>> {
        Some(windows_paste::windows())
    }

    #[cfg(windows)]
    fn front_app_window(&self) -> Option<AppWindow> {
        windows_paste::front()
    }

    #[cfg(windows)]
    fn noted_app_window(&self) -> Option<AppWindow> {
        let front = self.front.lock().unwrap_or_else(PoisonError::into_inner);
        let (window, pid) = front
            .as_ref()
            .filter(|(_, noted)| noted.elapsed() < NOTE_LIFETIME)
            .map(|(front, _)| (front.id, front.pid))?;
        drop(front);
        windows_paste::noted(window, pid)
    }

    #[cfg(windows)]
    fn blocks_keys(&self, window: &AppWindow) -> bool {
        windows_paste::blocks_keys(window)
    }

    #[cfg(windows)]
    fn activate_window(&self, window: &AppWindow) -> Result<(), SystemError> {
        windows_paste::activate(window)
    }

    #[cfg(windows)]
    fn press_keys(&self, keys: Shortcut, go_on: &dyn Fn() -> bool) -> Pressed {
        windows_paste::press(keys, go_on)
    }

    fn hold_bar(&self, act: &mut dyn FnMut()) {
        self.holding_the_bar(act);
    }

    fn sensors(&self) -> Result<Sensors, SystemError> {
        Ok(self.panel.sensors())
    }

    fn busiest_programs(&self) -> Result<Vec<Program>, SystemError> {
        Ok(self.panel.busiest(PROGRAMS_LISTED))
    }

    fn downloads(&self) -> Result<Vec<Download>, SystemError> {
        let folder = self
            .downloads_folder()
            .ok_or_else(|| unsupported("There is no Downloads folder."))?;
        Ok(self.panel.downloads(folder, true))
    }

    fn app_sounds(&self) -> Result<Vec<AppSound>, SystemError> {
        Mixer::new().app_sounds()
    }

    fn set_app_volume(&self, pid: u32, level: f32) -> Result<(), SystemError> {
        let mut mixer = Mixer::new();
        mixer.set_app_volume(pid, level)?;
        if level > 0.0 {
            mixer.set_app_muted(pid, false)?;
        }
        Ok(())
    }

    fn set_app_muted(&self, pid: u32, muted: bool) -> Result<(), SystemError> {
        Mixer::new().set_app_muted(pid, muted)
    }

    fn audio_outputs(&self) -> Result<Vec<Device>, SystemError> {
        Mixer::new().full_outputs()
    }

    fn set_audio_output(&self, id: &str) -> Result<(), SystemError> {
        Mixer::new().set_output(id)
    }

    fn mic(&self) -> Result<Mic, SystemError> {
        Mixer::new().mic()
    }

    fn set_mic_volume(&self, level: f32) -> Result<(), SystemError> {
        Mixer::new()
            .act(&Action::MicVolume(level))
            .unwrap_or(Ok(()))
    }

    fn set_mic_level(&self, level: f32) -> Result<(), SystemError> {
        Mixer::new().set_mic_level(level)
    }

    fn set_app_level(&self, pid: u32, level: f32) -> Result<(), SystemError> {
        Mixer::new().set_app_volume(pid, level)
    }

    fn set_mic_muted(&self, muted: bool) -> Result<(), SystemError> {
        Mixer::new().set_mic_muted(muted)
    }

    fn media(&self) -> Result<Option<Media>, SystemError> {
        if cfg!(not(windows)) {
            return Err(unsupported("The player needs Windows for now."));
        }
        // As in a private session: nothing of the song is sent to lrclib.net.
        Ok(Player::new().sample(false, true))
    }

    fn seek_media(&self, to: f32) -> Result<(), SystemError> {
        Player::new().act(&Action::Seek(to)).unwrap_or(Ok(()))
    }

    fn open_player(&self) -> Result<(), SystemError> {
        let mut player = Player::new();
        // The player to open is the one that a look finds.
        let _ = player.sample(false, true);
        player.act(&Action::OpenPlayer).unwrap_or(Ok(()))
    }

    fn stay_awake(&self) -> Result<bool, SystemError> {
        Ok(quiet::switches().stay_awake())
    }

    fn set_stay_awake(&self, on: bool) -> Result<(), SystemError> {
        quiet::switches().set_stay_awake(on)
    }

    fn night_light(&self) -> Result<Option<bool>, SystemError> {
        Ok(quiet::night_light())
    }

    fn set_night_light(&self, on: bool) -> Result<(), SystemError> {
        quiet::set_night_light(on)
    }

    fn do_not_disturb(&self) -> Result<bool, SystemError> {
        Ok(quiet::switches().do_not_disturb())
    }

    fn set_do_not_disturb(&self, on: bool) -> Result<(), SystemError> {
        quiet::switches().set_do_not_disturb(on);
        Ok(())
    }

    fn snip_screen(&self) -> Result<(), SystemError> {
        quiet::snip()
    }

    fn show_panel(&self, page: Page) -> bool {
        self.ask_ui(PanelUi::Show(page))
    }

    fn close_panel(&self) -> bool {
        self.ask_ui(PanelUi::Close)
    }

    fn pin_panel(&self, pinned: bool) -> bool {
        self.ask_ui(PanelUi::Pin(pinned))
    }

    fn set_lyrics(&self, on: bool) -> bool {
        self.ask_ui(PanelUi::Lyrics(on))
    }

    fn set_pick(&self, pick: Pick, on: bool) -> bool {
        self.ask_ui(PanelUi::Pick(pick, on))
    }

    fn pin_agent(&self, agent: &str) -> bool {
        self.ask_ui(PanelUi::PinAgent(agent.to_string()))
    }

    fn open_panel_settings(&self) -> bool {
        self.ask_ui(PanelUi::Settings)
    }

    fn set_weather_city(&self, city: &str) -> bool {
        self.ask_ui(PanelUi::City(city.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use beekeeper_core::apps::AppKind;

    use super::*;

    #[test]
    fn only_a_bare_address_goes_to_the_mail_app() {
        assert!(is_mail("mailto:a.b%25c@example.co.uk"));
        for no in [
            "mailto:a@b.com?bcc=c@d.com",
            "mailto:a@b.com&body=x",
            "mailto:a@b.com\r\nBcc:c@d.com",
            "mailto:",
            "https://example.com",
            "file:///etc/passwd",
        ] {
            assert!(!is_mail(no), "{no}");
        }
        assert!(!is_web("mailto:a@b.com"));
    }

    #[test]
    fn the_store_apps_listed_before_stay_and_apps_never_listed_are_told_missing() {
        let others = || {
            vec![InstalledApp::new(
                "Notepad",
                AppKind::Builtin,
                "notepad.exe",
            )]
        };
        let failed = || Err(SystemError::new(ErrorKind::Timeout, "Too slow."));
        let platform = SystemPlatform::new(PathBuf::new(), None);
        let names = || -> Vec<String> {
            let apps = platform.installed_apps().unwrap();
            apps.into_iter().map(|app| app.name).collect()
        };
        let show = |list| *platform.apps.lock().unwrap() = Some(list);

        show(listed((others(), failed()), None));
        assert_eq!(names(), ["Notepad"]);
        assert!(platform.apps_unlisted().is_some());

        let store = InstalledApp::new("Calculator", AppKind::Packaged, "calc!App");
        let first = listed((others(), Ok(vec![store])), None);
        let again = listed((others(), failed()), Some(&first));
        assert_eq!(again.keep, APPS_SHORT);
        show(again);
        assert_eq!(names(), ["Notepad", "Calculator"]);
        assert!(platform.apps_unlisted().is_none());
    }
}
