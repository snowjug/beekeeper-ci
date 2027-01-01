//! The notch panel's voice commands (`crate::panel`): this PC's figures, the panel's pages, one program's volume, the
//! output device and the quiet toggles, in English, Hindi and Hinglish. The Electron app has none of them, so they are
//! not among `matchers()`, whose readings are held to it: `natural::understand_naturally` reads them first, and each
//! pattern takes a whole request only.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::{Value, json};

use super::normalize::normalize;
use super::web::js::{self, Regex, patterns};
use super::{Intent, hindi, plain_request, words};

/// A command's id and its slots.
type Read = (&'static str, Value);

/// Longer words are no command of the panel.
const MOST_CHARS: usize = 120;

/// What the words ask of the panel, if anything.
pub fn read(text: &str) -> Option<Intent> {
    let said = plain_request(text);
    if said.chars().count() > MOST_CHARS {
        return None;
    }
    let spelled = canonical(&said);
    let (id, slots) = english(&said)
        .or_else(|| hinglish(&spelled))
        .or_else(|| (spelled != said).then(|| english(&spelled)).flatten())?;
    Some(Intent {
        id,
        score: 1.0,
        slots,
        input: normalize(text),
    })
}

fn english(text: &str) -> Option<Read> {
    toggles(text)
        .or_else(|| figures(text))
        .or_else(|| pages(text))
        .or_else(|| outputs(text))
        .or_else(|| app_volume(text))
}

/// Hindi and Hinglish, as `canonical` writes them.
fn hinglish(text: &str) -> Option<Read> {
    hindi_toggles(text)
        .or_else(|| hindi_figures(text))
        .or_else(|| hindi_pages(text))
        .or_else(|| hindi_outputs(text))
        .or_else(|| hindi_app_volume(text))
}

/// The groups of a match; "" for one that took no part.
fn groups<'t>(pattern: &Regex, text: &'t str) -> Option<Vec<&'t str>> {
    let found = js::captures(pattern, text)?;
    Some(found.into_iter().map(Option::unwrap_or_default).collect())
}

/// Whether a state word switches on.
fn is_on(word: &str) -> bool {
    matches!(word, "on" | "enable" | "activate" | "start" | "unmute")
}

fn toggle(what: &str, on: bool) -> Read {
    ("quiet-toggle", json!({ "what": what, "on": on }))
}

/// As "turn on do not disturb" is read.
fn do_not_disturb(on: bool) -> Read {
    let action = if on { "start" } else { "end" };
    ("focus", json!({ "action": action, "doNotDisturb": true }))
}

/// As "turn on night light" is read: the Display settings, where it is switched when it can be.
fn night_light(state: &str) -> Read {
    (
        "settings-pages",
        json!({ "page": "display", "nightLight": state }),
    )
}

fn figure(stat: &str) -> Read {
    ("pc-stats", json!({ "stat": stat }))
}

/// Whose temperature: the processor's, the graphics card's, or for the whole PC both.
fn temperature_of(part: &str) -> &'static str {
    match part {
        "cpu" | "processor" => "cpu-temp",
        "pc" | "computer" | "laptop" => "temps",
        _ => "gpu-temp",
    }
}

fn load_of(part: &str) -> &'static str {
    match part {
        "cpu" | "processor" => "cpu-load",
        _ => "gpu-load",
    }
}

fn page(page: &str) -> Read {
    let page = match page {
        "controls" | "quick controls" => "controls",
        "media" | "music" | "now playing" | "gaana" => "media",
        "system" | "system monitor" => "system",
        "timer" => "timer",
        _ => "home",
    };
    ("show-panel", json!({ "page": page }))
}

fn output(device: &str) -> Read {
    (
        "audio-output",
        json!({ "action": "switch", "device": device }),
    )
}

// English

macro_rules! my {
    () => {
        r"(?:(?:my|the|this) )?"
    };
}
macro_rules! the {
    () => {
        r"(?:(?:the|my) )?"
    };
}
macro_rules! the_pc {
    () => {
        r"(?:(?:my|the|this) )?(?:pc|computer|laptop|machine|system|screen|display)"
    };
}

patterns! {
    MIC_MUTE = r"^(un)?mute (?:me|(?:(?:my|the) )?(?:mic|microphone|mike))$";
    MIC_STATE = r"^(?:(?:my|the) )?(?:mic|microphone|mike) (on|off|mute|unmute)$";
    STATE_MIC = r"^(?:(?:turn|switch) )?(on|off|enable|disable) (?:(?:my|the) )?(?:mic|microphone|mike)$";
    MIC_TURNED = r"^(?:turn|switch) (?:(?:my|the) )?(?:mic|microphone|mike) (on|off)$";
    // "turn on do not disturb" is the focus command's.
    DND_STATE = r"^(?:(?:turn|switch) )?(?:do not disturb|don'?t disturb|dnd)(?: mode)? (on|off)$";
    STATE_DND = r"^(?:(?:turn|switch) (on|off)|(enable|disable|activate|deactivate)) dnd(?: mode)?$";
    NIGHT_STATE = r"^(?:(?:turn|switch) (on|off) (?:the )?night ?light|(?:(?:turn|switch) )?(?:the )?night ?light (on|off))$";
    NIGHT_VERB = r"^(enable|activate|start|disable|deactivate|stop) (?:the )?night ?light$";
    NIGHT_TOGGLE = r"^(?:turn|switch|toggle) (?:the )?night ?light$";
    AWAKE_ON = concat!(
        r"^(?:(?:keep|leave) ", the_pc!(), r" (?:awake|on|from (?:sleeping|going to sleep))(?: for now)?",
        r"|(?:don'?t|do not) let ", the_pc!(), r" (?:go to sleep|sleep|fall asleep|turn off)",
        r"|(?:stop|prevent|block) ", the_pc!(), r" from (?:sleeping|going to sleep)",
        r"|(?:stay|keep) awake|(?:don'?t|do not) (?:go to )?sleep",
        r"|(?:(?:turn|switch) on|enable|activate|start) (?:stay|keep) awake(?: mode)?",
        r"|(?:stay|keep) awake(?: mode)? on)$"
    );
    AWAKE_OFF = concat!(
        r"^(?:(?:let|allow) ", the_pc!(), r" (?:to )?(?:go to )?sleep(?: again| now)?",
        r"|allow sleep(?: again)?",
        r"|(?:stop keeping|don'?t keep) ", the_pc!(), r" (?:awake|on)(?: now| anymore)?",
        r"|(?:(?:turn|switch) off|disable|deactivate|stop) (?:stay|keep) awake(?: mode)?",
        r"|(?:stay|keep) awake(?: mode)? off)$"
    );
}

/// The switches: the microphone, Do Not Disturb, night light and staying awake.
fn toggles(text: &str) -> Option<Read> {
    if let Some(g) = groups(&MIC_MUTE, text) {
        return Some(toggle("mic", g[1] == "un"));
    }
    for pattern in [&MIC_STATE, &STATE_MIC, &MIC_TURNED] {
        if let Some(g) = groups(pattern, text) {
            return Some(toggle("mic", is_on(g[1])));
        }
    }
    if let Some(g) = groups(&DND_STATE, text) {
        return Some(do_not_disturb(is_on(g[1])));
    }
    if let Some(g) = groups(&STATE_DND, text) {
        return Some(do_not_disturb(is_on(g[1]) || is_on(g[2])));
    }
    if let Some(g) = groups(&NIGHT_STATE, text) {
        let on = g[1] == "on" || g[2] == "on";
        return Some(night_light(if on { "on" } else { "off" }));
    }
    if let Some(g) = groups(&NIGHT_VERB, text) {
        return Some(night_light(if is_on(g[1]) { "on" } else { "off" }));
    }
    if js::test(&NIGHT_TOGGLE, text) {
        return Some(night_light("toggle"));
    }
    if js::test(&AWAKE_ON, text) {
        return Some(toggle("stay-awake", true));
    }
    js::test(&AWAKE_OFF, text).then(|| toggle("stay-awake", false))
}

macro_rules! ask {
    () => {
        r"(?:(?:what(?:'s|s| is| are)|check|tell me|show(?: me)?|get|read out) )?"
    };
}
macro_rules! now {
    () => {
        r"(?: (?:right now|at the moment|currently|now))?"
    };
}
macro_rules! part {
    () => {
        r"(gpu|graphics card|video card|graphics|cpu|processor|pc|computer|laptop)(?:'s)?"
    };
}
macro_rules! gpu {
    () => {
        r"(?:gpu|graphics card|video card)"
    };
}
macro_rules! vram {
    () => {
        r"(?:vram|video memory|gpu memory|graphics memory)"
    };
}

// "CPU usage" and "how much RAM is used" are the system information command's.
patterns! {
    HOW_HOT = concat!(r"^how (?:hot|warm) is ", my!(), part!(), r"(?: running| getting)?", now!(), "$");
    TEMPERATURE = concat!("^", ask!(), my!(), part!(), r" temp(?:erature)?s?", now!(), "$");
    TEMPERATURE_OF = concat!("^", ask!(), r"(?:the )?temp(?:erature)? of ", my!(), part!(), now!(), "$");
    MY_TEMPS = r"^(?:(?:check|show(?: me)?|what are) )?my temps$";
    HOW_BUSY = concat!(r"^how (?:busy|loaded|hard) is ", my!(), r"(gpu|graphics card|cpu|processor)(?: working)?", now!(), "$");
    AM_I_USING = concat!(r"^how much (?:of ", my!(), r")?(gpu|cpu) am i using", now!(), "$");
    GPU_LOAD = concat!("^", ask!(), my!(), gpu!(), r" (?:usage|load|utili[sz]ation)", now!(), "$");
    CPU_UTILIZATION = concat!("^", ask!(), my!(), r"(?:cpu|processor) utili[sz]ation", now!(), "$");
    GPU_USED = concat!(r"^how much gpu is (?:being )?used", now!(), "$");
    RAM = concat!(r"^how much (?:of ", my!(), r")?(?:ram|memory) (?:am i using|is my (?:pc|computer|laptop) using|are my apps using)", now!(), "$");
    VRAM = concat!("^", ask!(), my!(), vram!(), r"(?: (?:usage|use))?", now!(), "$");
    HOW_MUCH_VRAM = concat!(r"^how much ", vram!(), r"(?: (?:am i using|is (?:my (?:gpu|pc) )?using|is (?:being )?used|is in use|is free|is left|do i have(?: left| free)?))?", now!(), "$");
    NETWORK_SPEED = concat!("^", ask!(), my!(), r"(?:current )?(?:network|internet|net|download|upload|download and upload) speeds?", now!(), "$");
    NETWORK_USAGE = concat!(r"^(?:", ask!(), my!(), r"(?:network|internet|bandwidth) usage|how much bandwidth am i using)", now!(), "$");
    GPU_POWER = concat!(r"^(?:how (?:many watts|much power) is ", my!(), gpu!(), r" (?:using|drawing|pulling|taking)|", ask!(), my!(), gpu!(), r" (?:power(?: draw| usage)?|wattage|watts))", now!(), "$");
    GPU_INFO = concat!("^", ask!(), my!(), gpu!(), r" (?:stats|status|info|details)$");
}

fn figures(text: &str) -> Option<Read> {
    for pattern in [&HOW_HOT, &TEMPERATURE, &TEMPERATURE_OF] {
        if let Some(g) = groups(pattern, text) {
            return Some(figure(temperature_of(g[1])));
        }
    }
    if let Some(g) = groups(&HOW_BUSY, text).or_else(|| groups(&AM_I_USING, text)) {
        return Some(figure(load_of(g[1])));
    }
    [
        (&MY_TEMPS, "temps"),
        (&GPU_LOAD, "gpu-load"),
        (&CPU_UTILIZATION, "cpu-load"),
        (&GPU_USED, "gpu-load"),
        (&RAM, "ram"),
        (&VRAM, "vram"),
        (&HOW_MUCH_VRAM, "vram"),
        (&NETWORK_SPEED, "network"),
        (&NETWORK_USAGE, "network"),
        (&GPU_POWER, "gpu-power"),
        (&GPU_INFO, "gpu"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, stat)| figure(stat))
}

macro_rules! show {
    () => {
        r"(?:show(?: me)?|open|bring up|pull up|display)"
    };
}
macro_rules! look {
    () => {
        r"(?:show(?: me)?|bring up|pull up|display)"
    };
}

// "show my timer" lists the timers, "open control panel" is Windows' own and "open music" opens a player.
patterns! {
    PAGE_NAMED = concat!("^", show!(), " ", my!(), r"(quick controls|controls|media|music|now playing|system monitor|system|timer) (?:page|panel|tab|view|screen)$");
    HOME_PAGE = concat!(r"^(?:", look!(), " ", my!(), r"home(?: (?:page|panel|tab|view|screen))?|open ", my!(), r"home (?:panel|tab|view))$");
    PANEL = concat!("^", show!(), " ", my!(), r"(?:notch|panel|notch panel|beekeeper panel)$");
    CONTROLS = concat!("^", show!(), " ", my!(), r"(?:quick )?controls$");
    SYSTEM_MONITOR = concat!("^(?:", show!(), " )?", my!(), r"system monitor$");
    MEDIA = concat!(r"^(?:", look!(), " ", my!(), r"(?:music|media|now playing|media controls|music controls|what(?:'s| is) playing|current song)|open ", my!(), r"(?:media|media controls|music controls|now playing))$");
    TIMER = concat!(r"^(?:open|bring up|pull up) ", my!(), "timer$");
}

fn pages(text: &str) -> Option<Read> {
    if let Some(g) = groups(&PAGE_NAMED, text) {
        return Some(page(g[1]));
    }
    [
        (&HOME_PAGE, "home"),
        (&PANEL, "home"),
        (&CONTROLS, "controls"),
        (&SYSTEM_MONITOR, "system"),
        (&MEDIA, "media"),
        (&TIMER, "timer"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, name)| page(name))
}

macro_rules! kind {
    () => {
        r"(headphones?|headset|earphones?|earbuds|airpods|speakers?)"
    };
}

patterns! {
    OUTPUT_TO = concat!(r"^(?:switch|change|move|set|send|route|put|swap) ", the!(), r"(?:audio|sound|sound output|audio output|speaker output|output|output device|audio device|sound device|playback device) (?:to|over to|onto|through|on) ", the!(), r"(.+)$");
    SWITCH_TO = concat!(r"^(?:switch|change|swap)(?: over)? to ", the!(), kind!(), "$");
    USE = concat!(r"^use ", the!(), r"(?:(\S+(?: \S+){0,2}) )?", kind!(), r"(?: (?:instead|for (?:audio|sound)|for output|as (?:the )?output))?$");
    PLAY_THROUGH = concat!(r"^(?:play|output) (?:the )?(?:audio|sound) (?:through|on|from|via|to) ", the!(), r"(.+)$");
    OUTPUTS = concat!(r"^(?:what are|which are|show(?: me)?|list) ", the!(), r"(?:audio|sound|output|playback) (?:devices|outputs|output devices)$");
    WHICH_OUTPUT = r"^(?:which|what) (?:audio|sound|output) (?:device|output)(?: is (?:active|selected|being used|on)| am i using)?$";
}

/// Words that name no output: "switch the sound to mute" is no device.
#[rustfmt::skip]
const NOT_DEVICES: &[&str] = &[
    "and", "dark", "default", "english", "full", "half", "hindi", "hinglish", "it", "light", "loud", "louder", "max",
    "maximum", "min", "minimum", "mode", "mute", "muted", "off", "on", "percent", "quiet", "quieter", "silent", "that",
    "then", "this", "unmute", "vibrate",
];

/// An output as said; a device's own name may have anything in its brackets.
fn device_name(said: &str) -> Option<&str> {
    let device = said.trim();
    let head = device.split('(').next().unwrap_or_default();
    let fine = head.chars().any(char::is_alphabetic)
        && device.split(' ').count() <= 10
        && !head.contains(',')
        && !head.split(' ').any(|word| NOT_DEVICES.contains(&word));
    fine.then_some(device)
}

fn outputs(text: &str) -> Option<Read> {
    if js::test(&OUTPUTS, text) || js::test(&WHICH_OUTPUT, text) {
        return Some(("audio-output", json!({ "action": "list" })));
    }
    if let Some(g) = groups(&OUTPUT_TO, text).or_else(|| groups(&PLAY_THROUGH, text)) {
        return device_name(g[1]).map(output);
    }
    if let Some(g) = groups(&SWITCH_TO, text) {
        return Some(output(g[1]));
    }
    let g = groups(&USE, text)?;
    // "use my bluetooth speaker": the words before say which.
    let device = format!("{} {}", g[1], g[2]);
    device_name(&device).map(output)
}

macro_rules! loudness {
    () => {
        r"(?:volume|sound|audio)"
    };
}
macro_rules! turn {
    () => {
        r"(?:turn|bring|take|crank|pump|bump)"
    };
}
macro_rules! raising {
    () => {
        r"(increase|raise|boost|lower|reduce|decrease|drop)"
    };
}
macro_rules! by {
    () => {
        r"(?: by (\d{1,3})(?: ?%| percent)?)?"
    };
}
macro_rules! a_bit {
    () => {
        r"(?: a (?:bit|little|notch)| a lot| slightly| some)?"
    };
}

patterns! {
    MUTE_APP = concat!(r"^(un)?mute ", the!(), r"(.+?)(?: app| application)?$");
    MUTE_SOUND_OF = concat!(r"^(un)?mute (?:the )?", loudness!(), r" (?:of|from|on|in|for) ", the!(), r"(.+)$");
    APP_MUTE = concat!("^", the!(), r"(.+?) (un)?mute$");
    SOUND_SWITCHED = concat!(r"^(?:turn|switch) ", the!(), r"(.+?)(?:'s)? ", loudness!(), r" (off|on)$");
    SWITCH_SOUND = concat!(r"^(?:turn|switch) (off|on) (?:the )?", loudness!(), r" (?:of|for|on|from|in) ", the!(), r"(.+)$");
    SET_VOLUME_OF = concat!(r"^(?:(?:set|change|put|turn|make) )?(?:the )?", loudness!(), r" (?:of|for|on) ", the!(), r"(.+?) (?:to|at) (.+)$");
    SET_APP_VOLUME = concat!(r"^(?:(?:set|change|put|turn|make) )?", the!(), r"(.+?)(?:'s)? volume (?:(?:to|at) )?(.+)$");
    SET_VOLUME_ON = r"^(?:set|change|put|turn) (?:the )?volume (?:to|at) (.+?) (?:on|for|in) (?:(?:the|my) )?(.+)$";
    SET_APP_PERCENT = concat!(r"^(?:set|turn|put) ", the!(), r"(.+?) to (\d{1,3} ?(?:%|percent))$");
    TURN_WAY_VOLUME = concat!("^", turn!(), r" (up|down) ", the!(), r"(.+?)(?:'s)? ", loudness!(), by!(), "$");
    TURN_VOLUME_WAY = concat!("^", turn!(), " ", the!(), r"(.+?)(?:'s)? ", loudness!(), r"(?: back)? (up|down)", a_bit!(), by!(), "$");
    RAISE_VOLUME = concat!("^", raising!(), " ", the!(), r"(.+?)(?:'s)? ", loudness!(), by!(), "$");
    RAISE_VOLUME_OF = concat!("^", raising!(), r" (?:the )?", loudness!(), r" (?:of|for|on|in) ", the!(), r"(.+?)", by!(), "$");
    VOLUME_WAY = concat!("^", the!(), r"(.+?)(?:'s)? (?:volume|sound) (up|down)", by!(), "$");
    TURN_WAY_VOLUME_OF = concat!("^", turn!(), r" (up|down) (?:the )?", loudness!(), r" (?:of|on|for|in) ", the!(), r"(.+?)", by!(), "$");
    TURN_VOLUME_WAY_OF = concat!("^", turn!(), r" (?:the )?", loudness!(), r" (up|down) (?:of|on|for|in) ", the!(), r"(.+?)", by!(), "$");
    MAKE_VOLUME = concat!("^make ", the!(), r"(.+?)(?:'s)? ", loudness!(), r" (?:a (?:bit|little) )?(louder|quieter|softer)$");
    MAKE_APP = concat!("^make ", the!(), r"(.+?) (?:a (?:bit|little) )?(louder|quieter|softer)$");
    TURN_WAY_APP = concat!("^", turn!(), r" (up|down) ", the!(), r"(.+?)", by!(), "$");
    TURN_APP_WAY = concat!("^", turn!(), " ", the!(), r"(.+?)(?: back)? (up|down)", a_bit!(), by!(), "$");
    RAISE_APP = concat!("^", raising!(), " ", the!(), r"(.+?)", by!(), "$");
    VOLUME_QUERY = r"^(what(?:'s|s| is) )?(?:(?:the|my) )?(.+?)(?:'s)? volume(?: level)?$";
    VOLUME_OF = r"^(?:what(?:'s|s| is) )?(?:the )?volume (?:of|for|on) (?:(?:the|my) )?(.+)$";
    HOW_LOUD = r"^how loud is (?:(?:the|my) )?(.+)$";
}

/// Words that no program's name has: pronouns, what is asked, levels, the PC and its sound, and Hinglish's small words.
#[rustfmt::skip]
const NOT_IN_APPS: &[&str] = &[
    "a", "all", "an", "and", "any", "at", "by", "every", "everyone", "everything", "for", "from", "her", "him", "his",
    "in", "it", "its", "me", "my", "myself", "of", "on", "one", "or", "our", "some", "that", "the", "their", "them",
    "then", "these", "this", "those", "to", "until", "us", "with", "you", "your", "yourself",
    "back", "boost", "bring", "bump", "change", "check", "click", "close", "crank", "decrease", "down", "drop", "get",
    "hit", "how", "increase", "is", "lock", "lower", "make", "mute", "muted", "off", "open", "pause", "play", "press",
    "pump", "put", "raise", "reduce", "set", "show", "start", "stop", "take", "tap", "tell", "turn", "un", "unmute",
    "unmuted", "up", "what", "what's", "whats",
    "current", "default", "full", "global", "half", "highest", "lowest", "main", "master", "max", "maximum", "min",
    "minimum", "overall", "percent", "zero",
    "ad", "ads", "alarm", "alarms", "audio", "beekeeper", "brightness", "call", "computer", "earbuds", "earphones",
    "headphones", "headset", "laptop", "meeting", "mic", "microphone", "mike", "minute", "minutes", "notification",
    "notifications", "pc", "reminder", "reminders", "sound", "sounds", "speaker", "speakers", "system", "tab", "tabs",
    "timer", "timers", "volume",
    "aap", "ab", "abhi", "apna", "aur", "awaaz", "badhao", "band", "bas", "batao", "chalu", "chup", "dheere",
    "dikhao", "hai", "hamara", "ise", "isko", "ka", "kam", "karao", "karo", "karwao", "khud", "kitna", "ko", "koi",
    "kholo", "kya", "lagao", "mein", "mera", "mujhe", "pe", "sab", "sabhi", "thoda", "toh", "tu", "tum", "usko",
    "wapas", "wo", "woh", "ye", "yeh", "zara", "zyada",
];
/// Whole names that are no program's, though a program's name may have them ("apple music").
#[rustfmt::skip]
const NOT_APPS: &[&str] = &[
    "bluetooth", "camera", "chat", "fan", "internet", "light", "lights", "media", "mode", "monitor", "movie", "music",
    "network", "night light", "people", "phone", "screen", "song", "songs", "television", "tv", "video", "videos",
    "wi fi", "wifi", "windows",
];
/// Programs that sound: these alone are turned up or down without "volume" said ("turn Chrome down").
#[rustfmt::skip]
const KNOWN_APPS: &[&str] = &[
    "aimp", "apple music", "brave", "chrome", "discord", "edge", "firefox", "foobar", "foobar2000", "google chrome",
    "itunes", "media player", "microsoft edge", "microsoft teams", "musicbee", "netflix", "obs", "opera", "plex",
    "potplayer", "prime video", "skype", "slack", "spotify", "steam", "teams", "telegram", "twitch", "vlc", "whatsapp",
    "winamp", "windows media player", "youtube", "youtube music", "zoom",
];

/// Whether a name means the PC's own sound rather than a program's.
pub(crate) fn is_system_sound(name: &str) -> bool {
    [
        "all",
        "audio",
        "computer",
        "everything",
        "laptop",
        "mic",
        "microphone",
        "pc",
        "sound",
        "speakers",
        "system",
        "system sounds",
        "volume",
        "windows",
    ]
    .contains(&name)
}

/// The program named, or None where the words name something else.
fn app_name(said: &str) -> Option<String> {
    let name = said.trim().trim_end_matches("'s");
    let fine = name.chars().any(char::is_alphabetic)
        && name.split(' ').count() <= 3
        && !name.contains([',', '"'])
        && !name.chars().any(|c| ('\u{900}'..='\u{97f}').contains(&c))
        && !NOT_APPS.contains(&name)
        && !name
            .split(' ')
            .any(|word| word.ends_with(['.', '!', '?', '%']) || NOT_IN_APPS.contains(&word));
    fine.then(|| name.to_string())
}

fn known(app: &str) -> bool {
    KNOWN_APPS.contains(&app)
}

/// A change of a program's volume, when the words name a program.
fn on_app(app: &str, mut slots: Value) -> Option<Read> {
    slots["app"] = app_name(app)?.into();
    Some(("app-volume", slots))
}

fn muting(muted: bool) -> Value {
    json!({ "action": if muted { "mute" } else { "unmute" } })
}

fn percentage(value: f64) -> Option<u8> {
    (0.0..=100.0).contains(&value).then(|| value.round() as u8)
}

/// "30", "30%", "thirty" and "half" as a percentage.
fn level_of(said: &str) -> Option<u8> {
    let said = said.trim();
    let said = said
        .strip_suffix('%')
        .or_else(|| said.strip_suffix("percent"))
        .unwrap_or(said)
        .trim();
    let value = match said {
        "max" | "maximum" | "full" => 100.0,
        "half" => 50.0,
        "min" | "minimum" => 0.0,
        _ => match said.parse::<u32>() {
            Ok(value) => f64::from(value),
            Err(_) => {
                let tokens: Vec<String> = said.split(' ').map(str::to_string).collect();
                words::find_number(&tokens, 0)
                    .filter(|number| number.start == 0 && number.end == tokens.len())?
                    .value
            }
        },
    };
    percentage(value)
}

/// "Mute Spotify", "turn Chrome down", "set Spotify volume to 30".
fn app_volume(text: &str) -> Option<Read> {
    for pattern in [&MUTE_APP, &MUTE_SOUND_OF] {
        if let Some(read) =
            groups(pattern, text).and_then(|g| on_app(g[2], muting(g[1].is_empty())))
        {
            return Some(read);
        }
    }
    groups(&APP_MUTE, text)
        .and_then(|g| {
            // "press mute" is no program's.
            app_name(g[1]).filter(|app| known(app))?;
            on_app(g[1], muting(g[2].is_empty()))
        })
        .or_else(|| {
            let g = groups(&SOUND_SWITCHED, text)?;
            on_app(g[1], muting(g[2] == "off"))
        })
        .or_else(|| {
            let g = groups(&SWITCH_SOUND, text)?;
            on_app(g[2], muting(g[1] == "off"))
        })
        .or_else(|| set_level(text))
        .or_else(|| step_level(text))
        .or_else(|| get_level(text))
}

fn set_level(text: &str) -> Option<Read> {
    let set = |app: &str, amount: &str| {
        let percent = level_of(amount)?;
        on_app(app, json!({ "action": "set", "percent": percent }))
    };
    for pattern in [&SET_VOLUME_OF, &SET_APP_VOLUME] {
        if let Some(read) = groups(pattern, text).and_then(|g| set(g[1], g[2])) {
            return Some(read);
        }
    }
    if let Some(read) = groups(&SET_VOLUME_ON, text).and_then(|g| set(g[2], g[1])) {
        return Some(read);
    }
    let g = groups(&SET_APP_PERCENT, text)?;
    app_name(g[1]).filter(|app| known(app))?;
    set(g[1], g[2])
}

fn step_level(text: &str) -> Option<Read> {
    // The pattern, its groups of the program and of the way, and whether only a program that is known is meant. A third
    // group is the number of percent.
    let steps: [(&Regex, usize, usize, bool); 12] = [
        (&TURN_WAY_VOLUME, 2, 1, false),
        (&TURN_VOLUME_WAY, 1, 2, false),
        (&RAISE_VOLUME, 2, 1, false),
        (&RAISE_VOLUME_OF, 2, 1, false),
        (&VOLUME_WAY, 1, 2, false),
        (&TURN_WAY_VOLUME_OF, 2, 1, false),
        (&TURN_VOLUME_WAY_OF, 2, 1, false),
        (&MAKE_VOLUME, 1, 2, false),
        (&MAKE_APP, 1, 2, true),
        (&TURN_WAY_APP, 2, 1, true),
        (&TURN_APP_WAY, 1, 2, true),
        (&RAISE_APP, 2, 1, true),
    ];
    steps
        .into_iter()
        .find_map(|(pattern, app, way, only_known)| {
            let g = groups(pattern, text)?;
            if only_known && !app_name(g[app]).is_some_and(|app| known(&app)) {
                return None;
            }
            let up = matches!(g[way], "up" | "increase" | "raise" | "boost" | "louder");
            let amount = g
                .get(3)
                .and_then(|by| by.parse::<u8>().ok())
                .filter(|by| (1..=100).contains(by))
                .unwrap_or(10);
            let direction = if up { "up" } else { "down" };
            on_app(
                g[app],
                json!({ "action": "step", "direction": direction, "amount": amount }),
            )
        })
}

fn get_level(text: &str) -> Option<Read> {
    let get = |app: &str| on_app(app, json!({ "action": "get" }));
    groups(&VOLUME_QUERY, text)
        .and_then(|g| {
            // Said without "what", only of a program that is known: "Spotify volume".
            if g[1].is_empty() {
                app_name(g[2]).filter(|app| known(app))?;
            }
            get(g[2])
        })
        .or_else(|| groups(&VOLUME_OF, text).and_then(|g| get(g[1])))
        .or_else(|| {
            let g = groups(&HOW_LOUD, text)?;
            app_name(g[1]).filter(|app| known(app))?;
            get(g[1])
        })
}

// Hindi and Hinglish

/// A word and the ways that it is also written or said (`fold` leaves nukta out of both).
#[rustfmt::skip]
const SPELLINGS: &[(&str, &str)] = &[
    ("hai", "hain है हैं"), ("kya", "kyaa क्या"), ("kitna", "kitni kitne कितना कितनी कितने"),
    ("garam", "garm garma गरम गर्म"), ("ka", "ki ke का की के"), ("ko", "को"), ("pe", "par pr पे पर"),
    ("mein", "mei में"), ("mera", "meri mere मेरा मेरी मेरे"), ("mujhe", "मुझे"),
    ("karo", "kro karein karen kijiye करो करें करे करिए कीजिए"), ("kar", "कर"), ("do", "दो डू"), ("de", "दे"),
    ("dijiye", "दीजिए"), ("band", "bandh बंद"), ("chalu", "chaalu chaloo चालू"), ("on", "ऑन ओन"), ("off", "ऑफ ओफ"),
    ("kam", "कम"), ("badhao", "बढ़ाओ"), ("badha", "बढ़ा"), ("tez", "तेज़"), ("dheere", "dhire dheema dheemi धीरे धीमा धीमी"),
    ("zyada", "jyada zada ज़्यादा"), ("awaaz", "awaz aawaz aavaz avaaz आवाज़"), ("volume", "वॉल्यूम वोल्यूम वाल्यूम"),
    ("sound", "साउंड"), ("mute", "म्यूट"), ("unmute", "अनम्यूट"), ("an", "अन"), ("chup", "चुप"),
    ("dikhao", "dikhaiye दिखाओ दिखाइए"), ("dikha", "दिखा"), ("kholo", "kholiye खोलो खोलिए"), ("khol", "खोल"),
    ("batao", "bataiye बताओ बताइए"), ("bata", "बता"), ("lagao", "लगाओ"), ("laga", "लगा"), ("chalao", "चलाओ"),
    ("chala", "चला"), ("bhejo", "भेजो"), ("switch", "स्विच"), ("use", "यूज़"), ("istemal", "istemaal इस्तेमाल"),
    ("gpu", "जीपीयू"), ("cpu", "सीपीयू"), ("ji", "जी"), ("pi", "पी"), ("yu", "यू"), ("si", "सी"), ("vi", "वी"),
    ("ram", "रैम रेम"), ("vram", "वीरैम वीरेम"), ("temperature", "temp taapman tapman तापमान टेम्परेचर टेंपरेचर टेम्प"),
    ("usage", "यूसेज"), ("load", "लोड"), ("network", "नेटवर्क"), ("internet", "इंटरनेट"), ("speed", "स्पीड"),
    ("pc", "पीसी"), ("computer", "कंप्यूटर कम्प्यूटर"), ("laptop", "लैपटॉप लेपटॉप"), ("system", "सिस्टम"),
    ("monitor", "मॉनिटर मोनिटर"), ("screen", "स्क्रीन"), ("music", "म्यूज़िक म्यूजिक"), ("gaana", "gana gaane गाना गाने"),
    ("timer", "टाइमर"), ("controls", "कंट्रोल कंट्रोल्स"), ("home", "होम"), ("panel", "पैनल पेनल"), ("notch", "नॉच"),
    ("media", "मीडिया"), ("page", "पेज"), ("headphones", "headphone हेडफ़ोन हेडफोन्स हैडफोन"),
    ("speakers", "speaker स्पीकर स्पीकर्स"), ("earphones", "ईयरफ़ोन ईयरफोन्स इयरफोन"), ("headset", "हेडसेट"),
    ("mic", "माइक"), ("microphone", "माइक्रोफ़ोन"), ("night", "नाइट"), ("light", "लाइट"),
    ("night light", "nightlight नाइटलाइट"), ("not", "नॉट नाट"), ("disturb", "डिस्टर्ब"), ("dnd", "डीएनडी"),
    ("jagte", "jaagte जागते"), ("jaga", "jaaga जगा"), ("jagaye", "jagae जगाए जगाये"), ("rakho", "rakhiye रखो रखें"),
    ("raho", "रहो"), ("rehne", "रहने"), ("sone", "सोने"), ("so", "सो"), ("jaane", "जाने"), ("hone", "होने"),
    ("mat", "मत"), ("na", "ना"), ("ho", "हो"), ("raha", "rahi rahe रहा रही रहे"), ("gaya", "gayi गया गई"),
    ("bacha", "bachi बचा बची"), ("khali", "खाली"), ("bhara", "bhari भरा भरी"), ("watt", "watts वाट"), ("le", "ले"),
    ("thoda", "थोड़ा"), ("aur", "और"), ("zara", "jara ज़रा"), ("ab", "अब"), ("abhi", "अभी"), ("yaar", "yar यार"),
    ("bhai", "भाई"), ("please", "plz प्लीज़"), ("arre", "अरे"),
    ("spotify", "स्पॉटिफ़ाई स्पोटिफाई स्पॉटीफाई"), ("chrome", "क्रोम"), ("discord", "डिस्कॉर्ड डिस्कोर्ड डिसकॉर्ड"),
    ("edge", "एज"), ("firefox", "फ़ायरफ़ॉक्स फायरफाक्स"), ("brave", "ब्रेव"), ("vlc", "वीएलसी"), ("steam", "स्टीम"),
    ("zoom", "ज़ूम"), ("teams", "टीम्स"), ("whatsapp", "व्हाट्सएप वॉट्सऐप वाट्सएप व्हाट्सऐप"), ("telegram", "टेलीग्राम"),
    ("youtube", "यूट्यूब"), ("slack", "स्लैक"), ("skype", "स्काइप"), ("obs", "ओबीएस"), ("netflix", "नेटफ्लिक्स"),
];

/// Words that are one: "जी पी यू" is a gpu, and "kar do" is karo.
const PHRASES: [(&str, &str); 16] = [
    (" ji pi yu ", " gpu "),
    (" si pi yu ", " cpu "),
    (" vi ram ", " vram "),
    (" pi si ", " pc "),
    (" an mute ", " unmute "),
    (" jaga kar ka rakho ", " jaga ka rakho "),
    (" jaga kar rakho ", " jaga ka rakho "),
    (" kar do ", " karo "),
    (" kar de ", " karo "),
    (" kar dijiye ", " karo "),
    (" khol do ", " kholo "),
    (" dikha do ", " dikhao "),
    (" bata do ", " batao "),
    (" badha do ", " badhao "),
    (" laga do ", " lagao "),
    (" chala do ", " chalao "),
];

/// Said before or after a request, and asking nothing.
const BEFORE: [&str; 7] = ["ab", "abhi", "arre", "bhai", "please", "yaar", "zara"];
const AFTER: [&str; 7] = ["ab", "abhi", "bhai", "ji", "na", "please", "yaar"];

static WORDS: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
    SPELLINGS
        .iter()
        .flat_map(|&(meant, said)| said.split(' ').map(move |word| (fold(word), meant)))
        .collect()
});

/// Without the marks that are written or left out, so that "आवाज़" is "आवाज", and with ASCII digits.
fn fold(word: &str) -> String {
    word.chars()
        .filter_map(|c| match c {
            '\u{93c}' | '\u{200c}' | '\u{200d}' => None,
            '\u{901}' => Some('\u{902}'),
            '\u{966}'..='\u{96f}' => char::from_digit(u32::from(c) - 0x966, 10),
            other => Some(other),
        })
        .collect()
}

/// Hindi and Hinglish spellings as one: "आवाज़ कम कर दो" and "awaaz kam karo" are the same.
fn canonical(text: &str) -> String {
    let spelled: Vec<String> = text
        .split_whitespace()
        .map(|word| {
            let word = fold(word.trim_matches(|c| matches!(c, ',' | '.' | '?' | '!' | '।')));
            WORDS
                .get(word.as_str())
                .map_or(word, |known| (*known).to_string())
        })
        .collect();
    let mut joined = format!(" {} ", spelled.join(" "));
    for (said, meant) in PHRASES {
        joined = joined.replace(said, meant);
    }
    let mut words: Vec<&str> = joined.split_whitespace().collect();
    let start = words.iter().position(|word| !BEFORE.contains(word));
    words.drain(..start.unwrap_or(words.len()));
    while words.last().is_some_and(|word| AFTER.contains(word)) {
        words.pop();
    }
    // A verb left short at the end: "band kar", "timer khol".
    if let Some(last) = words.last_mut() {
        *last = match *last {
            "kar" => "karo",
            "khol" => "kholo",
            "dikha" => "dikhao",
            "bata" => "batao",
            "badha" => "badhao",
            "laga" => "lagao",
            "chala" => "chalao",
            other => other,
        };
    }
    words.join(" ")
}

macro_rules! mera {
    () => {
        r"(?:(?:mera|mujhe|apna|hamara) )?"
    };
}
macro_rules! hindi_part {
    () => {
        r"(gpu|graphics card|cpu|processor|pc|computer|laptop)"
    };
}
macro_rules! hindi_pc {
    () => {
        r"(?:pc|computer|laptop|system|screen)"
    };
}
macro_rules! hindi_device {
    () => {
        r"(headphones|headset|earphones|earbuds|airpods|bluetooth headphones|bluetooth speakers|speakers|tv|monitor|hdmi)"
    };
}

// `canonical` writes "ki" and "ke" as "ka", "par" as "pe" and "rahi" as "raha". What the app reads keeps its reading:
// "cpu kitna use ho raha hai" is the system information, and "mujhe mute karo" mutes the sound.
patterns! {
    MIC_KARO = concat!("^", mera!(), r"(?:mic|microphone)(?: ko| ka awaaz)? (?:(mute|band|off)|(unmute|chalu|on))(?: karo)?$");
    DND_KARO = r"^(?:do not disturb|dnd)(?: mode)?(?: ko)? (?:(chalu|on|lagao)|(band|off|hatao))(?: karo)?$";
    NIGHT_KARO = r"^night ?light(?: ko)? (?:(chalu|on|jalao|lagao)|(band|off|hatao))(?: karo)?$";
    AWAKE_RAKHO = concat!("^", mera!(), hindi_pc!(), r"(?: ko)? (?:jagte raho|jagta rakho|jagte rakho|jaga ka rakho|jaga rakho|jagaye rakho|jagte rehne do|awake rakho|on rakho|sone mat do|sone na do|sleep mat hone do|sleep mat karne do)$");
    SONE_DO = concat!("^", mera!(), hindi_pc!(), r"(?: ko)? (?:sone do|sleep hone do|so jaane do)$");
    KITNA_GARAM = concat!("^", mera!(), hindi_part!(), r"(?: ka temperature)? kitna garam(?: hai| ho raha hai| ho gaya hai| chal raha hai)?$");
    KA_TEMPERATURE = concat!("^", mera!(), hindi_part!(), r"(?: ka)? temperature(?: kya| kitna)?(?: hai)?(?: batao| dikhao)?$");
    KITNA_BUSY = concat!("^", mera!(), r"gpu kitna (?:use|busy)(?: ho)?(?: raha)?(?: hai)?$");
    GPU_KA_LOAD = concat!("^", mera!(), r"gpu(?: ka)? (?:usage|load)(?: kitna| kya)?(?: hai)?(?: batao| dikhao)?$");
    VRAM_KITNA = concat!("^", mera!(), r"(?:vram(?: ka usage)? (?:kitna(?: use ho raha| bacha| khali| free| bhara)?(?: hai)?|batao|dikhao)|kitna vram(?: use ho raha| bacha| khali| free)?(?: hai)?)$");
    KA_SPEED = concat!("^", mera!(), r"(?:network|internet|net|download|upload)(?: ka)? speed(?: kya| kitna)?(?: hai)?(?: batao| dikhao)?$");
    KITNA_WATT = concat!("^", mera!(), r"gpu kitna watt (?:le|use kar) raha(?: hai)?$");
    PAGE_DIKHAO = concat!("^", mera!(), r"(media|system monitor|quick controls|controls|home|panel|notch)(?: wala)?(?: page)? (?:dikhao|kholo)$");
    NAMED_PAGE = concat!("^", mera!(), r"(system|timer|music|gaana)(?: wala)? page (?:dikhao|kholo)$");
    MUSIC_DIKHAO = concat!("^", mera!(), r"(music|gaana) dikhao$");
    TIMER_KHOLO = concat!("^", mera!(), r"(timer) kholo$");
    DEVICE_PE = concat!(r"^(?:(?:awaaz|audio|sound|output)(?: ko)? )?", hindi_device!(), r" (?:pe|mein) (?:switch karo|switch|karo|chalao|bhejo|lagao|daalo)$");
    DEVICE_USE = concat!("^", hindi_device!(), r" (?:use karo|istemal karo|lagao)$");
    APP_MUTE_KARO = r"^(.+?)(?: ko)? (mute|unmute|chup)(?: karo| karao| karwao)?$";
    MUTE_KARO_APP = r"^(mute|unmute) karo (.+?)(?: ko)?$";
    APP_SOUND_STATE = r"^(.+?)(?: ka| ko)? (?:awaaz|volume|sound) (?:(band|mute)|(chalu|on|unmute))(?: karo)?$";
    APP_SOUND_STEP = r"^(.+?)(?: ka| ko)? (?:awaaz|volume|sound)(?: thoda| aur| thoda aur)? (?:(kam|dheere)|(badhao|tez|zyada))(?: karo)?$";
    APP_SOUND_SET = r"^(.+?)(?: ka| ko)? (?:awaaz|volume|sound) (\S+?)(?: ?%| percent)?(?: pe| tak)?(?: karo| rakho| set karo)?$";
}

fn hindi_toggles(text: &str) -> Option<Read> {
    if let Some(g) = groups(&MIC_KARO, text) {
        return Some(toggle("mic", !g[2].is_empty()));
    }
    if let Some(g) = groups(&DND_KARO, text) {
        return Some(do_not_disturb(g[2].is_empty()));
    }
    if let Some(g) = groups(&NIGHT_KARO, text) {
        return Some(night_light(if g[2].is_empty() { "on" } else { "off" }));
    }
    if js::test(&AWAKE_RAKHO, text) {
        return Some(toggle("stay-awake", true));
    }
    js::test(&SONE_DO, text).then(|| toggle("stay-awake", false))
}

fn hindi_figures(text: &str) -> Option<Read> {
    if let Some(g) = groups(&KITNA_GARAM, text).or_else(|| groups(&KA_TEMPERATURE, text)) {
        return Some(figure(temperature_of(g[1])));
    }
    [
        (&KITNA_BUSY, "gpu-load"),
        (&GPU_KA_LOAD, "gpu-load"),
        (&VRAM_KITNA, "vram"),
        (&KA_SPEED, "network"),
        (&KITNA_WATT, "gpu-power"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, stat)| figure(stat))
}

fn hindi_pages(text: &str) -> Option<Read> {
    [&PAGE_DIKHAO, &NAMED_PAGE, &MUSIC_DIKHAO, &TIMER_KHOLO]
        .into_iter()
        .find_map(|pattern| groups(pattern, text))
        .map(|g| page(g[1]))
}

fn hindi_outputs(text: &str) -> Option<Read> {
    let g = groups(&DEVICE_PE, text).or_else(|| groups(&DEVICE_USE, text))?;
    Some(output(g[1]))
}

fn hindi_app_volume(text: &str) -> Option<Read> {
    groups(&APP_MUTE_KARO, text)
        .and_then(|g| on_app(g[1], muting(g[2] != "unmute")))
        .or_else(|| {
            let g = groups(&MUTE_KARO_APP, text)?;
            on_app(g[2], muting(g[1] != "unmute"))
        })
        .or_else(|| {
            let g = groups(&APP_SOUND_STATE, text)?;
            on_app(g[1], muting(!g[2].is_empty()))
        })
        .or_else(|| {
            let g = groups(&APP_SOUND_STEP, text)?;
            let direction = if g[3].is_empty() { "down" } else { "up" };
            let slots = json!({ "action": "step", "direction": direction, "amount": 10 });
            on_app(g[1], slots)
        })
        .or_else(|| {
            let g = groups(&APP_SOUND_SET, text)?;
            let percent =
                level_of(g[2]).or_else(|| hindi::number_word(g[2]).and_then(percentage))?;
            on_app(g[1], json!({ "action": "set", "percent": percent }))
        })
}
