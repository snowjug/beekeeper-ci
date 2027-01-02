//! What the app tells the glass, and what the glass tells back. Plain data, for every system: the app maps its own
//! state into these (the bar's page for the voice, its stores for the rest). The panel's own data and actions are
//! `beekeeper_core::panel`'s.

use std::path::PathBuf;
use std::sync::Arc;

use beekeeper_core::panel::Page as Data;
use serde::Deserialize;
use serde_json::Value;

/// What Beekeeper is doing; the glass swells and glows for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceState {
    /// The plain pill.
    #[default]
    Idle,
    /// Open with a box to type into.
    Open,
    Listening,
    Thinking,
    Speaking,
}

/// The bar as the page has it now, sent whole at every change.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Voice {
    pub state: VoiceState,
    /// The words heard so far, or the request that is answered.
    pub words: String,
    /// What is typed into the box while it is Open.
    pub input: String,
    /// What the empty box says.
    pub hint: String,
    pub answer: Option<Answer>,
    pub notice: Option<Notice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tone {
    #[default]
    Neutral,
    Success,
    Warning,
    Error,
    /// A button that does something that can't be undone.
    Danger,
    Primary,
}

/// One answer of Beekeeper, as the bar's card shows it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Answer {
    /// Tells one answer from the next; the same id only changes it (an answer that streams grows).
    pub id: String,
    /// A card icon's name (`CardIcon` in src/shared/cards.ts).
    pub icon: String,
    pub tone: Tone,
    pub title: String,
    pub detail: String,
    /// Plain text, wrapped and scrolled.
    pub body: String,
    pub rows: Vec<Row>,
    pub buttons: Vec<Button>,
    /// A quiet line under it.
    pub footnote: String,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Row {
    pub icon: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Button {
    /// Sent back in `Event::Button`.
    pub id: String,
    pub label: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Notice {
    pub text: String,
    pub tone: Tone,
    pub button: Option<Button>,
}

/// A drop-down under the pill: a notification or a live alert (a new song, a USB drive, headphones, a screenshot).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Alert {
    pub id: u64,
    /// A Phosphor icon's name; with `app` set, that app's own icon is drawn instead.
    pub icon: String,
    pub app: String,
    pub title: String,
    pub detail: String,
    /// Its colour; [0; 3] for the usual one.
    pub accent: [u8; 3],
    /// 0..=1 for one with a bar (a download, a battery).
    pub progress: Option<f32>,
    /// How long it stays; 0 for the usual time.
    pub seconds: f32,
    /// A click tells `Event::Alert`.
    pub clickable: bool,
    /// A thumbnail in place of the icon (a screenshot).
    pub picture: Option<Picture>,
    /// What it is about, which picks its gesture.
    pub kind: AlertKind,
}

/// What a drop-down is about: each of these has its own gesture, as the original's; `Other` draws `icon` or the
/// app's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlertKind {
    #[default]
    Other,
    /// A new song: its cover turns like a card.
    Track,
    AudioOutput,
    /// A finished download: the ring closes and the arrow turns into a tick.
    Download,
    Screenshot,
    TextCopied,
    NoText,
    Drive,
    DriveGone,
    Controller,
    ControllerGone,
    /// Another program started to use the microphone or the camera.
    Microphone,
    Camera,
    MicOn,
    MicOff,
    CapsOn,
    CapsOff,
    Unlock,
    Charging,
    OnBattery,
    BatteryLow,
    /// The graphics card or the processor is hot.
    Hot,
    /// A game ended.
    Playtime,
    /// An AI agent's limit is nearly used.
    Quota,
    Update,
    Updated,
    /// An AI agent finished, stopped with an error or waits for a reply: its logo with a tick, a cross or a question
    /// mark. The card of a waiting agent (`Notch::agents`) already says the last, which is then left out.
    AgentDone,
    AgentFailed,
    AgentWaiting,
}

/// How much of an AI agent's subscription limits is used, as its own files tell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage {
    /// "Claude", "Codex".
    pub name: String,
    /// Its group of models when it limits them apart ("Gemini", "Claude + GPT"); else empty.
    pub group: String,
    /// The shortest window first.
    pub windows: Vec<Window>,
    /// One of its sessions works now, or did a few minutes ago.
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub minutes: u32,
    /// 0..=100.
    pub used_percent: f32,
    /// When it starts again, Unix seconds.
    pub resets: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Notification {
    pub id: u64,
    /// The AppUserModelId, for its icon.
    pub app_id: String,
    pub app: String,
    pub accent: [u8; 3],
    pub title: String,
    pub body: String,
    /// "14:05".
    pub time: String,
    /// When it arrived, in Unix seconds, so that the list can say how long ago; 0 shows `time`.
    pub arrived: i64,
    pub read: bool,
}

/// A file kept on the shelf.
#[derive(Debug, Clone, PartialEq)]
pub struct ShelfItem {
    pub id: u64,
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
}

/// One thing of the clipboard history, as it is shown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Clip {
    pub id: u64,
    /// The first words of a text; for a picture, what to call it, such as its size "2560 × 1440" (empty: the
    /// thumbnail's size).
    pub text: String,
    pub picture: Option<Picture>,
    /// When it was copied, Unix seconds.
    pub copied: Option<i64>,
}

/// A small picture, premultiplied BGRA, `width * height * 4` bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bgra: Arc<[u8]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AgentState {
    #[default]
    Working,
    /// Waits for an answer: the whole notch glows.
    Waiting,
    Done,
    Failed,
}

/// An AI agent's bubble next to the pill.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Agent {
    pub id: String,
    pub name: String,
    /// "claude", "codex", "gemini", "copilot"…: its logo.
    pub logo: String,
    pub state: AgentState,
    /// What it does or asks, for the pill when pointed at.
    pub detail: String,
    /// Seconds in this state.
    pub seconds: u32,
    /// For one that finished or failed, how long it had worked, in seconds; None says no time.
    pub took: Option<u32>,
    /// While it waits: its own window is in front, so no card drops for it.
    pub quiet: bool,
    /// While it waits: the card that drops under the pill, with what it asks and the answers it takes.
    pub ask: Option<Ask>,
}

/// What a waiting agent asks, drawn word for word. The glass offers a yes, or one of a question's answers, only when
/// all of `body` shows on the card and hides nothing (no bidi or invisible characters): otherwise only a no (if the
/// agent takes one) and the way to the agent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ask {
    pub kind: AskKind,
    /// The command, the file change, what the permission is for, or the question, as it is: it must name the tool and
    /// everything that it will do.
    pub body: String,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AskKind {
    /// Drawn as code.
    Command,
    /// Drawn as code, its last line (what changes) dimmed.
    File,
    /// Another permission.
    Other,
    #[default]
    Question,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// Given back by `Event::AgentAnswer`. Best unique to this very question, so that a late click answers no other.
    pub id: String,
    pub label: String,
    pub reply: Reply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Allow,
    Deny,
    /// One of a question's ready answers: such a question shows just them (four at most; more go to the agent).
    Pick,
}

/// Which camera or microphone users the pill marks with a dot (the name of the program).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InUse {
    pub microphone: Option<String>,
    pub camera: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// Part of the top edge of the screen.
    Attached,
    /// A pill a little below it, as the original has it.
    #[default]
    Floating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// Clear liquid glass.
    Crystal,
    /// Darker, like smoked glass.
    #[default]
    Smoked,
}

/// The pages of the panel that can be switched off (Controls is always there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pages {
    pub home: bool,
    pub media: bool,
    pub system: bool,
    pub timer: bool,
    pub shelf: bool,
    pub clipboard: bool,
    pub agents: bool,
}

impl Default for Pages {
    fn default() -> Self {
        Pages {
            home: true,
            media: true,
            system: true,
            timer: true,
            shelf: true,
            clipboard: true,
            agents: false,
        }
    }
}

/// What may show as a bubble next to the pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bubbles {
    pub timer: bool,
    pub notifications: bool,
    pub agents: bool,
    /// An agent that finished, until its chat is opened.
    pub finished: bool,
    pub shelf: bool,
    pub downloads: bool,
}

impl Default for Bubbles {
    fn default() -> Self {
        Bubbles {
            timer: true,
            notifications: true,
            agents: false,
            finished: true,
            shelf: true,
            downloads: true,
        }
    }
}

/// The notch's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub style: Style,
    pub theme: Theme,
    /// Percent, 70 to 160.
    pub pill_size: u32,
    pub panel_size: u32,
    /// "" for the main screen, "pointer" to follow the mouse, or a monitor's name.
    pub monitor: String,
    pub pages: Pages,
    pub bubbles: Bubbles,
    /// Out of the way while something is full screen.
    pub hide_in_fullscreen: bool,
    /// What it does when other windows come where it is.
    pub other_windows: OtherWindows,
    /// Over a full screen video, pushing the pointer to the top centre brings it down.
    pub call_from_edge: bool,
    /// Opens only on a click, not when the pointer rests on it.
    pub open_on_click: bool,
    /// The glass bends and blurs what is behind it.
    pub live_glass: bool,
    pub animations: bool,
    /// Shown in screenshots and screen sharing.
    pub capturable: bool,
    pub clock_12h: bool,
    /// The panel stays open (`Event::Pinned` tells of a change made on the glass).
    pub pinned: bool,
    /// Windows notifications drop down; off, they only wait in its list.
    pub notification_banners: bool,
    /// A screenshot has the notch's own drop-down, so the Snipping Tool's banner is not shown too.
    pub screenshot_alerts: bool,
    /// The "Copy text" button on the Controls page.
    pub copy_text: bool,
    /// What a waiting agent asks drops as a card; off, only its row.
    pub agent_cards: bool,
    /// The light around the pill while an agent waits.
    pub waiting_glow: bool,
    /// How long drop-downs stay.
    pub lasting: Lasting,
    pub performance: Performance,
    /// The AI pick is among the picks: its rings are in the pill.
    pub ai_in_view: bool,
    /// The agent pinned in the AI pick; "" follows those in use.
    pub agent: String,
    /// AI limits say what is left rather than what is used.
    pub ai_left: bool,
    /// While a song plays the pill shows it.
    pub music_in_pill: bool,
    /// The Controls page's second slider is the screen's brightness, not the microphone's level.
    pub brightness_slider: bool,
}

/// Stays over other windows (the original's default), steps aside while one is maximized or snapped under it, or shows
/// only on the desktop. Alerts still drop down, and the pointer held at the top centre calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OtherWindows {
    #[default]
    Visible,
    StepAside,
    DesktopOnly,
}

/// Fewer frames save the battery: on it only (`Auto`), never (`Smooth`) or always (`Saver`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Performance {
    #[default]
    Auto,
    Smooth,
    Saver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lasting {
    Short,
    #[default]
    Normal,
    Long,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            style: Style::default(),
            theme: Theme::default(),
            pill_size: 100,
            panel_size: 100,
            monitor: String::new(),
            pages: Pages::default(),
            bubbles: Bubbles::default(),
            hide_in_fullscreen: true,
            other_windows: OtherWindows::Visible,
            call_from_edge: true,
            open_on_click: false,
            live_glass: true,
            animations: true,
            capturable: false,
            clock_12h: false,
            pinned: false,
            notification_banners: true,
            screenshot_alerts: true,
            copy_text: true,
            agent_cards: true,
            waiting_glow: true,
            lasting: Lasting::Normal,
            performance: Performance::Auto,
            ai_in_view: false,
            agent: String::new(),
            ai_left: true,
            music_in_pill: true,
            brightness_slider: false,
        }
    }
}

impl Config {
    /// `settings.notch` (the app's `src/shared/notch/settings.ts`) as the glass takes it; what is not there is the
    /// original's default. The page and bubble switches of the original that it does not have yet (`pageHome`,
    /// `pageMedia`, `pageSystem`, `pageTimer`, `bubbleTimer`, `waitingGlow`) are read too.
    pub fn from_settings(notch: &Value) -> Config {
        let on = |key: &str, otherwise| notch[key].as_bool().unwrap_or(otherwise);
        let percent = |key: &str| notch[key].as_u64().map_or(100, |v| v.clamp(70, 160) as u32);
        Config {
            style: if notch["shape"] == "bezel" {
                Style::Attached
            } else {
                Style::Floating
            },
            theme: if notch["glass"] == "crystal" {
                Theme::Crystal
            } else {
                Theme::Smoked
            },
            pill_size: percent("pillScale"),
            panel_size: percent("panelScale"),
            monitor: notch["monitor"].as_str().unwrap_or_default().to_string(),
            pages: Pages {
                home: on("pageHome", true),
                media: on("pageMedia", true),
                system: on("pageSystem", true),
                timer: on("pageTimer", true),
                shelf: on("shelf", true),
                clipboard: on("clipboard", true),
                agents: on("agents", false),
            },
            bubbles: Bubbles {
                timer: on("bubbleTimer", true),
                notifications: on("notifications", true) && on("bubbleNotifications", true),
                agents: on("agents", false),
                finished: on("bubbleFinished", true),
                shelf: on("shelf", true) && on("bubbleShelf", true),
                downloads: on("downloads", true),
            },
            hide_in_fullscreen: on("hideInFullscreen", true),
            other_windows: match notch["otherWindows"].as_str() {
                Some("stepAside") => OtherWindows::StepAside,
                Some("desktopOnly") => OtherWindows::DesktopOnly,
                _ => OtherWindows::Visible,
            },
            call_from_edge: on("callFromEdge", true),
            open_on_click: on("openOnClick", false),
            live_glass: on("liveGlass", true),
            animations: on("animations", true),
            capturable: on("capturable", false),
            clock_12h: on("hour12", false),
            pinned: on("pinned", false),
            notification_banners: on("notificationBanners", true),
            screenshot_alerts: on("alerts", true) && on("alertScreenshots", true),
            copy_text: on("copyText", true),
            agent_cards: on("agentsShowAsks", true),
            waiting_glow: on("waitingGlow", true),
            lasting: match notch["alertDuration"].as_str() {
                Some("short") => Lasting::Short,
                Some("long") => Lasting::Long,
                _ => Lasting::Normal,
            },
            performance: match notch["performance"].as_str() {
                Some("smooth") => Performance::Smooth,
                Some("saver") => Performance::Saver,
                _ => Performance::Auto,
            },
            ai_in_view: notch["picks"]
                .as_array()
                .is_some_and(|picks| picks.iter().any(|pick| pick == "ai-usage")),
            agent: notch["aiAgent"].as_str().unwrap_or_default().to_string(),
            ai_left: on("aiLeft", true),
            music_in_pill: on("musicInPill", true),
            brightness_slider: on("brightnessSlider", false),
        }
    }
}

/// A page of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// One of the data pages (`beekeeper_core::panel`).
    Data(Data),
    Shelf,
    Clipboard,
    Agents,
    Notifications,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemAction {
    /// Open, restore or go to it.
    Open,
    Remove,
    /// All of them.
    Clear,
}

/// A file's worth of bytes, named as the program it was dragged from names it.
#[derive(Clone, PartialEq)]
pub struct Bytes {
    pub name: String,
    pub data: Vec<u8>,
}

impl std::fmt::Debug for Bytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({} bytes)", self.name, self.data.len())
    }
}

/// A click or drop on the glass. Typing stays in the bar's page (it keeps the keyboard); panel actions (volume, media,
/// timer…) go to `beekeeper_core::panel::Panel`.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A button of the answer or of the notice.
    Button(String),
    /// Esc or the close mark while the glass has the voice.
    Cancel,
    /// The microphone button.
    Listen,
    /// A drop-down was clicked.
    Alert(u64),
    Notification(u64, ItemAction),
    /// On `Open`, the app opens only kinds it knows are safe to open, and shows anything else in its folder.
    Shelf(u64, ItemAction),
    Clipboard(u64, ItemAction),
    /// An agent's bubble or row.
    Agent(String),
    /// A button of a waiting agent's card was pressed: the agent, and the `id` of that choice.
    AgentAnswer(String, String),
    /// The notifications list, the shelf, the clipboard or the agents came into view.
    Opened(Page),
    /// The panel, at any page or list, opened or closed.
    Shown(bool),
    /// Files dropped on the notch.
    Dropped(Vec<PathBuf>),
    /// What was dropped from inside another program, which is no file on disk (a picture of a browser, an attachment
    /// of mail): the app saves it.
    DroppedBytes(Vec<Bytes>),
    /// Copy text from the screen.
    CopyText,
    /// "Keep open" was switched on the glass.
    Pinned(bool),
    /// The gear: the notch's settings.
    Settings,
    /// The glass can no longer draw (a lost graphics device that did not come back): the bar should show again.
    Broken,
    /// "Restart Beekeeper" in the right-click menu.
    Restart,
    /// "Update to …" in the right-click menu, which `Notch::update` adds.
    Update,
    /// "Quit" in the right-click menu.
    Quit,
    /// He hid the glass (its menu or `Notch::hide`), or it came back, for a "Show" or "Hide" entry.
    Hidden(bool),
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_settings_reach_the_glass() {
        // Nothing set: the original's look.
        assert_eq!(Config::from_settings(&json!(null)), Config::default());
        let config = Config::from_settings(&json!({
            "shape": "bezel", "glass": "crystal", "pillScale": 500, "hour12": true,
            "clipboard": false, "agents": true, "shelf": false, "pinned": true,
            "alertDuration": "long", "copyText": false, "bubbleFinished": false, "performance": "saver",
            "otherWindows": "stepAside",
        }));
        assert_eq!(config.other_windows, OtherWindows::StepAside);
        assert_eq!(
            (config.lasting, config.copy_text, config.bubbles.finished),
            (Lasting::Long, false, false)
        );
        assert_eq!(config.performance, Performance::Saver);
        let mine = Config::from_settings(&json!({
            "picks": ["gpu", "ai-usage"], "aiAgent": "Claude", "aiLeft": false, "musicInPill": false,
            "brightnessSlider": true,
        }));
        assert_eq!(
            (mine.ai_in_view, mine.agent.as_str(), mine.ai_left),
            (true, "Claude", false)
        );
        assert_eq!((mine.music_in_pill, mine.brightness_slider), (false, true));
        assert_eq!(
            (
                config.style,
                config.theme,
                config.pill_size,
                config.clock_12h,
                config.pinned
            ),
            (Style::Attached, Theme::Crystal, 160, true, true)
        );
        assert_eq!(
            (
                config.pages.clipboard,
                config.pages.agents,
                config.pages.shelf,
                config.bubbles.shelf
            ),
            (false, true, false, false)
        );
    }
}
