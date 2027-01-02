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
use crate::panel::Pick;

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
    pill_words(text)
        .or_else(|| toggles(text))
        .or_else(|| view(text))
        .or_else(|| places(text))
        .or_else(|| states(text))
        .or_else(|| figures(text))
        .or_else(|| busiest(text))
        .or_else(|| downloads(text))
        .or_else(|| pages(text))
        .or_else(|| songs(text))
        .or_else(|| timers(text))
        .or_else(|| mic_level(text))
        .or_else(|| outputs(text))
        .or_else(|| snip(text))
        .or_else(|| app_volume(text))
}

/// Hindi and Hinglish, as `canonical` writes them.
fn hinglish(text: &str) -> Option<Read> {
    hindi_pill(text)
        .or_else(|| hindi_toggles(text))
        .or_else(|| hindi_view(text))
        .or_else(|| hindi_places(text))
        .or_else(|| hindi_states(text))
        .or_else(|| hindi_figures(text))
        .or_else(|| hindi_busiest(text))
        .or_else(|| hindi_downloads(text))
        .or_else(|| hindi_pages(text))
        .or_else(|| hindi_songs(text))
        .or_else(|| hindi_timers(text))
        .or_else(|| hindi_mic_level(text))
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
        "agents" | "agent" | "ai agents" | "ai agent" | "ai limits" | "agent limits" => "agents",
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

/// Closes, pins or unpins the panel.
fn panel_view(action: &str) -> Read {
    ("show-panel", json!({ "action": action }))
}

/// The output after the one that plays, as a click on its tile in the panel takes it.
fn next_output() -> Read {
    ("audio-output", json!({ "action": "next" }))
}

/// "Is night light on": how a switch is now.
fn asked(what: &str) -> Read {
    ("quiet-toggle", json!({ "what": what, "action": "get" }))
}

fn busiest_by(resource: &str) -> Read {
    let memory = matches!(resource, "ram" | "memory");
    figure(if memory {
        "busiest-memory"
    } else {
        "busiest-cpu"
    })
}

fn download(action: &str) -> Read {
    ("download-status", json!({ "action": action }))
}

fn song(action: &str) -> Read {
    ("song", json!({ "action": action }))
}

fn seek(key: &str, value: u32) -> Read {
    let mut slots = json!({ "action": "seek" });
    slots[key] = value.into();
    ("song", slots)
}

fn timer_control(action: &str) -> Read {
    ("timer-control", json!({ "action": action }))
}

/// More time on the timer: "" is one of the unit.
fn more_time(count: &str, unit: &str) -> Option<Read> {
    let count = match count {
        "" | "a" | "an" | "another" => 1.0,
        _ => match count.parse::<u32>() {
            Ok(count) => f64::from(count),
            Err(_) => hindi::number_word(count).or_else(|| english_number(count))?,
        },
    };
    let unit_ms = match unit.chars().next() {
        Some('h') => 3_600_000.0,
        Some('s') => 1_000.0,
        _ => 60_000.0,
    };
    let ms = (count * unit_ms).round();
    (1_000.0..=86_400_000.0)
        .contains(&ms)
        .then(|| ("timer-control", json!({ "action": "add", "ms": ms as u64 })))
}

/// "Two", "twenty five".
fn english_number(said: &str) -> Option<f64> {
    let tokens: Vec<String> = said.split(' ').map(str::to_string).collect();
    words::find_number(&tokens, 0)
        .filter(|number| number.start == 0 && number.end == tokens.len())
        .map(|number| number.value)
}

fn mic_set(said: &str) -> Option<Read> {
    let percent = level_of(said).or_else(|| hindi::number_word(said).and_then(percentage))?;
    Some(("mic-volume", json!({ "action": "set", "percent": percent })))
}

/// The microphone turned up or down; `by` is "" for a tenth.
fn mic_step(way: &str, by: &str) -> Read {
    let up = matches!(way, "up" | "increase" | "raise" | "boost");
    let direction = if up { "up" } else { "down" };
    let amount = by
        .parse::<u8>()
        .ok()
        .filter(|by| (1..=100).contains(by))
        .unwrap_or(10);
    (
        "mic-volume",
        json!({ "action": "step", "direction": direction, "amount": amount }),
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
    PAGE_NAMED = concat!("^", show!(), " ", my!(), r"(quick controls|controls|media|music|now playing|system monitor|system|timer|ai agents|agents|ai limits|agent limits) (?:page|panel|tab|view|screen)$");
    HOME_PAGE = concat!(r"^(?:", look!(), " ", my!(), r"home(?: (?:page|panel|tab|view|screen))?|open ", my!(), r"home (?:panel|tab|view))$");
    PANEL = concat!("^", show!(), " ", my!(), r"(?:notch|panel|notch panel|beekeeper panel)$");
    CONTROLS = concat!("^", show!(), " ", my!(), r"(?:quick )?controls$");
    SYSTEM_MONITOR = concat!("^(?:", show!(), " )?", my!(), r"system monitor$");
    MEDIA = concat!(r"^(?:", look!(), " ", my!(), r"(?:music|media|now playing|media controls|music controls|what(?:'s| is) playing|current song)|open ", my!(), r"(?:media|media controls|music controls|now playing))$");
    TIMER = concat!(r"^(?:open|bring up|pull up) ", my!(), "timer$");
    SYSTEM_PAGE = r"^open (?:the )?system$";
    GO_TO_PAGE = concat!("^go to ", my!(), r"(quick controls|controls|system monitor|system|timer|ai agents|agents|ai limits) (?:page|tab|view)$");
}

fn pages(text: &str) -> Option<Read> {
    if let Some(g) = groups(&PAGE_NAMED, text).or_else(|| groups(&GO_TO_PAGE, text)) {
        return Some(page(g[1]));
    }
    [
        (&HOME_PAGE, "home"),
        (&PANEL, "home"),
        (&CONTROLS, "controls"),
        (&SYSTEM_MONITOR, "system"),
        (&SYSTEM_PAGE, "system"),
        (&MEDIA, "media"),
        (&TIMER, "timer"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, name)| page(name))
}

macro_rules! notch {
    () => {
        r"(?:(?:the|my) )?(?:notch|panel|notch panel|beekeeper panel)"
    };
}
macro_rules! switched {
    () => {
        r"(?:on|off|enabled)"
    };
}

patterns! {
    CLOSE_PANEL = concat!(r"^(?:close|hide|dismiss|collapse|shrink|minimi[sz]e) ", notch!(), "$");
    PIN_PANEL = concat!(r"^(?:pin ", notch!(), r"|keep ", notch!(), r" (?:open|pinned))$");
    UNPIN_PANEL = concat!(r"^(?:unpin|stop pinning) ", notch!(), "$");
    // What Do Not Disturb hushes is the notch.
    HUSH = r"^(?:(?:don'?t|do not) disturb(?: me)?|(?:silence|hush|mute|quiet) (?:the )?(?:notch|panel)|(?:silence|mute) (?:my |the )?notifications)$";
    UNHUSH = r"^(?:unmute|unsilence) (?:(?:the )?(?:notch|panel)|(?:my |the )?notifications)$";
    QUIET_MODE = r"^(?:(?:turn|switch) (on|off) quiet mode|(?:(?:turn|switch) )?quiet mode (on|off))$";
    NIGHT_ASKED = concat!(r"^(?:is (?:the |my )?night ?light ", switched!(), r"|night ?light status)$");
    DND_ASKED = concat!(r"^(?:is (?:do not disturb|don'?t disturb|dnd|quiet mode)(?: mode)? ", switched!(), r"|(?:do not disturb|dnd) status)$");
    AWAKE_ASKED = concat!(r"^(?:is (?:my |the |this )?(?:pc|computer|laptop) (?:staying|being kept) awake|is (?:stay|keep) awake(?: mode)? ", switched!(), r"|(?:stay|keep) awake status)$");
    MIC_ASKED = r"^(?:is (?:my |the )?(?:mic|microphone|mike) (?:on|off|muted|unmuted|live)|(?:mic|microphone) status)$";
}

patterns! {
    NOTCH_SETTINGS = concat!("^(?:(?:", show!(), "|go to) )?", my!(), r"(?:notch|panel|pill|notch panel|beekeeper panel) (?:settings|preferences)$");
    WEATHER_CITY = r"^(?:set|change) (?:(?:my|the) )?(?:weather (?:city|location)|city(?: for (?:the )?weather)?) (?:to|as) (.+)$";
}

fn weather_city(city: &str) -> Read {
    ("weather-city", json!({ "city": city }))
}

/// The notch's settings, and the city that the weather is for.
fn places(text: &str) -> Option<Read> {
    if js::test(&NOTCH_SETTINGS, text) {
        return Some(panel_view("settings"));
    }
    groups(&WEATHER_CITY, text).map(|g| weather_city(g[1]))
}

/// Closing and pinning the panel.
fn view(text: &str) -> Option<Read> {
    [
        (&CLOSE_PANEL, "close"),
        (&PIN_PANEL, "pin"),
        (&UNPIN_PANEL, "unpin"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, action)| panel_view(action))
}

/// The notch hushed, and how each switch is.
fn states(text: &str) -> Option<Read> {
    if js::test(&HUSH, text) {
        return Some(do_not_disturb(true));
    }
    if js::test(&UNHUSH, text) {
        return Some(do_not_disturb(false));
    }
    if let Some(g) = groups(&QUIET_MODE, text) {
        return Some(do_not_disturb(g[1] == "on" || g[2] == "on"));
    }
    [
        (&NIGHT_ASKED, "night-light"),
        (&DND_ASKED, "do-not-disturb"),
        (&AWAKE_ASKED, "stay-awake"),
        (&MIC_ASKED, "mic"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, what)| asked(what))
}

macro_rules! running {
    () => {
        r"(?:app|program|process|application)s?"
    };
}
macro_rules! taking {
    () => {
        r"(?:using|taking(?: up)?|eating(?: up)?|hogging|consuming)"
    };
}
macro_rules! resource {
    () => {
        r"(?:(?:my|the|this) )?(cpu|processor|memory|ram)"
    };
}

patterns! {
    MOST_USED = concat!(r"^(?:(?:which|what) ", running!(), r"(?: is| are)?|what(?:'s|s| is| are)?) ", taking!(), r" (?:the )?most(?: (?:of )?(?:", resource!(), r"|(?:(?:my|the) )?(?:resources|power)))?", now!(), "$");
    EATING = concat!(r"^(?:what(?:'s|s| is)|(?:which|what) ", running!(), r" (?:is|are)) ", taking!(), r" (?:all )?", resource!(), now!(), "$");
    SLOWING = concat!(r"^(?:what(?:'s|s| is)|(?:which|what) ", running!(), r" (?:is|are)) slowing (?:down )?(?:my |the |this )?(?:pc|computer|laptop)(?: down)?", now!(), "$");
    HEAVIEST = concat!(r"^(?:(?:which|what)(?:'s| is) )?(?:the |my )?(?:heaviest|busiest) ", running!(), now!(), "$");
}

/// "Which app is using the most": the busiest programs, by the processor unless memory is named.
fn busiest(text: &str) -> Option<Read> {
    if let Some(g) = groups(&MOST_USED, text).or_else(|| groups(&EATING, text)) {
        return Some(busiest_by(g[1]));
    }
    (js::test(&SLOWING, text) || js::test(&HEAVIEST, text)).then(|| busiest_by("cpu"))
}

patterns! {
    DOWNLOAD_STATUS = concat!(
        r"^(?:", ask!(), my!(), r"download (?:status|progress)",
        r"|how(?:'s| is) ", my!(), r"download(?: going| doing| coming(?: along)?)?",
        r"|is ", my!(), r"(?:file )?download(?:ed| finished| done)?(?: done| finished| complete| over)?(?: yet)?",
        r"|how (?:far|much) (?:is|along is) ", my!(), r"download",
        r"|how much (?:is|has) (?:been )?downloaded",
        r"|what(?:'s| is) (?:being )?downloading",
        r"|is (?:anything|something) downloading",
        r"|check ", my!(), r"download)", now!(), "$"
    );
    DOWNLOAD_SHOW = concat!(r"^(?:show(?: me)?|reveal) ", my!(), r"(?:current )?download(?:ing file)?$");
}

/// The files still coming into Downloads; "show my downloads" stays a file search.
fn downloads(text: &str) -> Option<Read> {
    if js::test(&DOWNLOAD_SHOW, text) {
        return Some(download("show"));
    }
    js::test(&DOWNLOAD_STATUS, text).then(|| download("status"))
}

macro_rules! a_song {
    () => {
        r"(?:song|track|tune)"
    };
}

patterns! {
    SONG_NAME = concat!(
        r"^(?:(?:what|which) ", a_song!(), r" is (?:this|that|playing|on)",
        r"|what(?:'s| is) (?:this |that |the )?", a_song!(), r"(?: (?:playing|is this|called))?",
        r"|what(?:'s| is) playing",
        r"|name (?:this|that) ", a_song!(),
        r"|who(?:'s| is)? (?:singing|sings)(?: this(?: ", a_song!(), r")?)?)", now!(), "$"
    );
    LYRICS = concat!(r"^(?:(?:(?:show(?: me)?|open|display|turn on|what are) )?(?:the )?lyrics(?: on)?|(?:show(?: me)?|what are) the lyrics (?:of|for|to) (?:this|the) ", a_song!(), ")$");
    NO_LYRICS = r"^(?:(?:hide|turn off|close|stop) (?:the )?lyrics|(?:(?:turn|switch) )?lyrics off)$";
    RESTART_SONG = concat!(r"^(?:(?:restart|replay) (?:this |the )?", a_song!(), r"|(?:play|start) (?:this |the )?", a_song!(), r" (?:again|over|(?:over )?(?:again )?from (?:the )?(?:start|beginning|top))|start (?:the |this )?", a_song!(), r" over)$");
    SEEK_PERCENT = concat!(r"^(?:seek|skip|jump) (?:to )?(\d{1,3}) ?(?:%|percent)(?: (?:of|into|in) (?:the|this) ", a_song!(), r")?$");
    SEEK_TIME = concat!(r"^(?:seek|skip|jump) to (\d{1,2}):([0-5]\d)(?: (?:of|into|in) (?:the|this) ", a_song!(), r")?$");
    SEEK_MIDDLE = concat!(r"^(?:seek|skip|jump|go) to (?:the )?(?:middle|half ?way)(?: (?:point )?of (?:the|this) ", a_song!(), r")?$");
    PLAYER = r"^(?:show(?: me)? (?:the )?(?:(?:music|media) )?player|go to (?:the )?(?:(?:music|media) )?player|open (?:the app that(?:'s| is) playing|what(?:'s| is) playing)|bring (?:the )?(?:(?:music|media) )?player (?:up|forward|to the front))$";
}

/// What plays: its name, its lyrics, moving in it and its player.
fn songs(text: &str) -> Option<Read> {
    if let Some(g) = groups(&SEEK_PERCENT, text) {
        let percent = g[1].parse::<u32>().ok().filter(|&percent| percent <= 100)?;
        return Some(seek("percent", percent));
    }
    if let Some(g) = groups(&SEEK_TIME, text) {
        let (minutes, seconds): (u32, u32) = (g[1].parse().ok()?, g[2].parse().ok()?);
        return Some(seek("seconds", minutes * 60 + seconds));
    }
    if js::test(&SEEK_MIDDLE, text) {
        return Some(seek("percent", 50));
    }
    [
        (&SONG_NAME, "name"),
        (&LYRICS, "lyrics"),
        (&NO_LYRICS, "hide-lyrics"),
        (&RESTART_SONG, "restart"),
        (&PLAYER, "player"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, action)| song(action))
}

macro_rules! timer {
    () => {
        r"(?:(?:the|my|this) )?timer"
    };
}

// "Stop the timer" cancels it, as the timer command reads it.
patterns! {
    TIMER_PAUSE = concat!(r"^(?:pause|hold|freeze) ", timer!(), "$");
    TIMER_RESUME = concat!(r"^(?:resume|continue|unpause) ", timer!(), "$");
    TIMER_ADD = concat!(r"^(?:add|give me(?=.* (?:another|more|extra)\b)) (?:another )?(?:(\d{1,3}|a|an|one|two|three|four|five|ten|fifteen) )?(?:more |extra )?(minute|min|second|sec|hour)s?(?: more)?(?: (?:to|on) ", timer!(), ")?$");
    ONE_MORE = r"^(?:one|1|another) more minute$";
    TIMER_RESET = concat!(r"^reset ", timer!(), "$");
    TIMER_RESTART = concat!(r"^(?:restart ", timer!(), r"|start ", timer!(), r" (?:again|over))$");
}

fn timers(text: &str) -> Option<Read> {
    if let Some(g) = groups(&TIMER_ADD, text) {
        return more_time(g[1], g[2]);
    }
    if js::test(&ONE_MORE, text) {
        return more_time("", "minute");
    }
    [
        (&TIMER_PAUSE, "pause"),
        (&TIMER_RESUME, "resume"),
        (&TIMER_RESET, "reset"),
        (&TIMER_RESTART, "restart"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, action)| timer_control(action))
}

patterns! {
    SNIP = r"^(?:(?:take|start|grab) (?:a )?snip|snip(?: it| karo| lo)?|screen snip)$";
}

/// The snipping tool's rectangle.
fn snip(text: &str) -> Option<Read> {
    js::test(&SNIP, text).then(|| ("snip", json!({})))
}

macro_rules! kind {
    () => {
        r"(headphones?|headset|earphones?|earbuds|airpods|speakers?)"
    };
}

patterns! {
    NEXT_OUTPUT = r"^(?:next|cycle(?: through)?|switch|change|swap|toggle) (?:(?:the|my) )?(?:(?:audio|sound) (?:output|device|output device)s?|output(?: device)?s?|speaker output)$";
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
    if js::test(&NEXT_OUTPUT, text) {
        return Some(next_output());
    }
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
    "headphones", "headset", "laptop", "meeting", "mic", "microphone", "mike", "minute", "minutes", "notch",
    "notification", "notifications", "panel", "pc", "reminder", "reminders", "sound", "sounds", "speaker", "speakers",
    "system", "tab", "tabs", "timer", "timers", "volume",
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

macro_rules! mic {
    () => {
        r"(?:(?:my|the) )?(?:mic|microphone|mike)"
    };
}
macro_rules! gain {
    () => {
        r"(?:(?:'s)? (?:volume|level|gain))"
    };
}

patterns! {
    MIC_SET = concat!(r"^(?:(?:set|change|put|turn|make) )?", mic!(), r"(?:", gain!(), r"(?: (?:to|at))?| (?:to|at)) (.+)$");
    MIC_SET_OF = concat!(r"^(?:set|change|put|turn) (?:the )?(?:volume|level) (?:of|on) ", mic!(), r" (?:to|at) (.+)$");
    MIC_TURN = concat!("^", turn!(), r" (up|down) ", mic!(), gain!(), "?", by!(), "$");
    MIC_TURNED_WAY = concat!("^", turn!(), " ", mic!(), gain!(), r"? (up|down)", a_bit!(), by!(), "$");
    MIC_RAISE = concat!("^", raising!(), " ", mic!(), gain!(), by!(), "$");
    MIC_WAY = concat!("^", mic!(), gain!(), r"? (up|down)", by!(), "$");
    MIC_LEVEL = concat!("^", ask!(), mic!(), gain!(), "$");
}

/// The microphone's own level.
fn mic_level(text: &str) -> Option<Read> {
    if let Some(g) = groups(&MIC_SET, text).or_else(|| groups(&MIC_SET_OF, text))
        && let Some(read) = mic_set(g[1])
    {
        return Some(read);
    }
    let found = [&MIC_TURN, &MIC_RAISE, &MIC_TURNED_WAY, &MIC_WAY]
        .into_iter()
        .find_map(|pattern| groups(pattern, text));
    if let Some(g) = found {
        return Some(mic_step(g[1], g[2]));
    }
    js::test(&MIC_LEVEL, text).then(|| ("mic-volume", json!({ "action": "get" })))
}

// The pill next to the clock: its picks and the AI agent that it shows.

/// What the picks are called, as `bare_name` leaves the words.
const SAID_PICKS: [(Pick, &str); 12] = [
    (
        Pick::GpuTemp,
        "gpu|gpu temp|gpu temps|gpu temperature|graphics card|graphics card temperature|video card temperature|graphics temperature",
    ),
    (
        Pick::CpuTemp,
        "cpu|cpu temp|cpu temps|cpu temperature|processor|processor temperature",
    ),
    (
        Pick::GpuLoad,
        "gpu load|gpu usage|gpu use|gpu utilization|gpu utilisation|graphics card load|graphics card usage",
    ),
    (
        Pick::CpuLoad,
        "cpu load|cpu usage|cpu use|cpu utilization|cpu utilisation|processor load|processor usage",
    ),
    (Pick::Ram, "ram|ram usage|memory|memory usage"),
    (
        Pick::Vram,
        "vram|vram usage|video memory|gpu memory|graphics memory",
    ),
    (
        Pick::GpuWatts,
        "gpu watts|gpu watt|gpu wattage|gpu power|gpu power draw|watts|wattage|power draw",
    ),
    (
        Pick::Network,
        "network|network speed|network usage|internet|internet speed|net speed|download speed|upload speed",
    ),
    (Pick::Weather, "weather|mausam"),
    (Pick::Date, "date|tareekh"),
    (
        Pick::Battery,
        "battery|battery level|battery percentage|battery percent",
    ),
    (
        Pick::AiUsage,
        "ai agent|ai agents|ai usage|ai limits|ai|agent|agents|agent usage|ai agent usage|ai agent limits",
    ),
];

/// The agents that voice pins by name.
const AGENTS: [&str; 7] = [
    "antigravity",
    "claude",
    "codex",
    "copilot",
    "cursor",
    "gemini",
    "gpt",
];

/// Words beside a pick's or an agent's name that add nothing: "the weather card", "gpu ka temperature".
const FILLING: [&str; 13] = [
    "a", "aaj", "card", "current", "info", "ka", "ko", "my", "pick", "reading", "the", "today's",
    "wala",
];

fn bare_name(said: &str) -> String {
    said.split(' ')
        .filter(|word| !FILLING.contains(word))
        .collect::<Vec<_>>()
        .join(" ")
}

fn pick_said(said: &str) -> Option<Pick> {
    let name = bare_name(said);
    SAID_PICKS
        .iter()
        .find(|(_, names)| names.split('|').any(|one| one == name))
        .map(|&(pick, _)| pick)
}

fn agent_said(said: &str) -> Option<&'static str> {
    let name = bare_name(said);
    let name = if name == "claude code" {
        "claude"
    } else {
        &name
    };
    AGENTS.into_iter().find(|&agent| agent == name)
}

fn pill_pick(pick: Pick, on: bool) -> Read {
    ("pill-pick", json!({ "pick": pick.name(), "on": on }))
}

/// "" with `on` false frees whichever agent is pinned.
fn agent_pin(agent: &str, on: bool) -> Read {
    ("agent-pin", json!({ "agent": agent, "on": on }))
}

macro_rules! the_pill {
    () => {
        r"(?:(?:the|my) )?(?:pill|notch)"
    };
}
macro_rules! by_the_clock {
    () => {
        r"(?:next to|beside|by|near) (?:the )?clock"
    };
}

patterns! {
    PILL_ON = concat!(r"^(?:show(?: me)?|add|put|display|include|pin|keep|turn on|enable) (.+?) (?:(in|on) ((?:the|my) )?(?:pill|notch)|(?:to|into|onto) ", the_pill!(), "|", by_the_clock!(), ")$");
    PILL_OFF = concat!(r"^(?:remove|hide|delete|take|drop|unpin|turn off|disable|get rid of|stop showing) (.+?) (?:from|off|out of|in|on) ", the_pill!(), "$");
    CLOCK_OFF = concat!(r"^(?:remove|hide|delete) (.+?) (?:from )?", by_the_clock!(), "$");
    AGENT_PIN = concat!(r"^(?:pin|show|add|put|display|keep) (.+?)(?: agent)? (?:in|on|to|into) ", the_pill!(), "$");
    AGENT_PIN_ONE = r"^pin (?:(?:the|my) )?(.+?) agent$";
    AGENT_UNPIN = concat!(r"^unpin (?:(?:the|my) )?(?:ai )?agents?(?: (?:from|in|on) ", the_pill!(), ")?$");
    AGENT_UNPIN_ONE = concat!(r"^(?:unpin (.+?)(?: agent)?(?: (?:from|in|on) ", the_pill!(), r")?|(?:remove|take|hide) (.+?)(?: agent)? (?:from|off|out of) ", the_pill!(), ")$");
}

/// "Show RAM in the pill", "remove the date from the notch", "pin Claude in the pill", "unpin the agent".
fn pill_words(text: &str) -> Option<Read> {
    if js::test(&AGENT_UNPIN, text) {
        return Some(agent_pin("", false));
    }
    if let Some(g) = groups(&AGENT_UNPIN_ONE, text) {
        let said = if g[1].is_empty() { g[2] } else { g[1] };
        if let Some(agent) = agent_said(said) {
            return Some(agent_pin(agent, false));
        }
    }
    let pinned = groups(&AGENT_PIN, text).or_else(|| groups(&AGENT_PIN_ONE, text));
    if let Some(agent) = pinned.and_then(|g| agent_said(g[1])) {
        return Some(agent_pin(agent, true));
    }
    if let Some(g) = groups(&PILL_ON, text) {
        let pick = pick_said(g[1])?;
        // "Show weather in pill" stays the weather command's: Pill is a place.
        let a_place = !g[2].is_empty() && g[3].is_empty();
        return (pick != Pick::Weather || !a_place).then(|| pill_pick(pick, true));
    }
    let g = groups(&PILL_OFF, text).or_else(|| groups(&CLOCK_OFF, text))?;
    pick_said(g[1]).map(|pick| pill_pick(pick, false))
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
    ("chala", "चला"), ("beech", "bich बीच"), ("bhejo", "भेजो"), ("switch", "स्विच"), ("use", "यूज़"), ("istemal", "istemaal इस्तेमाल"),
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
    ("jao", "jaao जाओ"), ("chalo", "चलो"),
    ("thoda", "थोड़ा"), ("aur", "और"), ("zara", "jara ज़रा"), ("ab", "अब"), ("abhi", "अभी"), ("yaar", "yar यार"),
    ("bhai", "भाई"), ("please", "plz प्लीज़"), ("arre", "अरे"),
    ("spotify", "स्पॉटिफ़ाई स्पोटिफाई स्पॉटीफाई"), ("chrome", "क्रोम"), ("discord", "डिस्कॉर्ड डिस्कोर्ड डिसकॉर्ड"),
    ("edge", "एज"), ("firefox", "फ़ायरफ़ॉक्स फायरफाक्स"), ("brave", "ब्रेव"), ("vlc", "वीएलसी"), ("steam", "स्टीम"),
    ("zoom", "ज़ूम"), ("teams", "टीम्स"), ("whatsapp", "व्हाट्सएप वॉट्सऐप वाट्सएप व्हाट्सऐप"), ("telegram", "टेलीग्राम"),
    ("youtube", "यूट्यूब"), ("slack", "स्लैक"), ("skype", "स्काइप"), ("obs", "ओबीएस"), ("netflix", "नेटफ्लिक्स"),
    ("pause", "पॉज़ पॉज पौज"), ("resume", "रिज्यूम रिज़्यूम"), ("reset", "रीसेट रिसेट"), ("restart", "रीस्टार्ट रिस्टार्ट"),
    ("dobara", "dubara doobara दोबारा दुबारा"), ("shuru", "shuroo शुरू"), ("phir", "fir फिर"), ("se", "से"),
    ("wapas", "waapas वापस"), ("minute", "minat मिनट मिनिट"), ("ek", "एक"), ("jodo", "jod जोड़ो जोड़"),
    ("pin", "पिन"), ("unpin", "अनपिन"), ("hatao", "हटाओ"), ("hata", "हटा"), ("chhupao", "chupao chhipao छुपाओ छिपाओ"),
    ("khula", "khulla खुला"), ("kaun", "kon कौन"), ("sa", "सा"), ("kaunsa", "konsa कौनसा"), ("ye", "yeh ये यह"),
    ("is", "iss इस"), ("chal", "चल"), ("baj", "बज"), ("naam", "nam नाम"), ("gaa", "ga गा"), ("bol", "बोल"),
    ("lyrics", "लिरिक्स"), ("singer", "सिंगर"), ("player", "प्लेयर"), ("bajao", "बजाओ"), ("sunao", "सुनाओ"),
    ("sabse", "सबसे"), ("app", "ऐप एप"), ("heavy", "bhaari भारी"), ("kha", "खा"), ("slow", "स्लो"),
    ("download", "डाउनलोड"), ("hua", "हुआ"), ("file", "फ़ाइल फाइल"), ("status", "स्टेटस"), ("wala", "wali wale वाला वाली वाले"),
    ("pareshan", "pareshaan परेशान"), ("notifications", "notification नोटिफ़िकेशन नोटिफिकेशन"), ("badlo", "बदलो"),
    ("badal", "बदल"), ("output", "आउटपुट"), ("device", "डिवाइस"), ("change", "चेंज"), ("audio", "ऑडियो ओडियो"),
    ("snip", "स्निप"), ("lo", "लो"),
    ("pill", "पिल pil"), ("battery", "बैटरी बेटरी"), ("mausam", "मौसम"), ("weather", "वेदर"), ("date", "डेट"),
    ("tareekh", "तारीख तारीख़ तारिख tarikh taareekh"), ("aaj", "आज"), ("memory", "मेमोरी"), ("clock", "क्लॉक"),
    ("ghadi", "घड़ी घडी"), ("paas", "पास"), ("add", "ऐड एड"), ("show", "शो"), ("remove", "रिमूव"),
    ("delete", "डिलीट"), ("daalo", "डालो dalo"), ("nikalo", "nikaalo nikal निकालो निकाल"),
    ("claude", "क्लॉड क्लाउड क्लोड"), ("codex", "कोडेक्स"), ("antigravity", "एंटीग्रेविटी ऐंटीग्रेविटी"),
    ("gemini", "जेमिनी"), ("agent", "एजेंट एजेन्ट"), ("ai", "एआई"), ("agents", "एजेंट्स एजेन्ट्स"),
    ("shehar", "sheher shehr shahar शहर"), ("city", "सिटी"), ("location", "लोकेशन"),
    ("settings", "setting सेटिंग सेटिंग्स"),
];

/// Words that are one: "जी पी यू" is a gpu, and "kar do" is karo.
const PHRASES: [(&str, &str); 23] = [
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
    (" badal do ", " badlo "),
    (" hata do ", " hatao "),
    (" jodo do ", " jodo "),
    (" suna do ", " sunao "),
    (" baja do ", " bajao "),
    (" kaun sa ", " kaunsa "),
    (" nikalo do ", " nikalo "),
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
    PAGE_DIKHAO = concat!("^", mera!(), r"(media|system monitor|system|quick controls|controls|home|panel|notch)(?: wala)?(?: (?:page|tab))? (?:dikhao|kholo)$");
    NAMED_PAGE = concat!("^", mera!(), r"(system|timer|music|gaana|ai agents?|agents?|ai limits)(?: wala)? (?:page|tab) (?:dikhao|kholo)$");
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

// `canonical` writes "kaun sa" as "kaunsa".
patterns! {
    CLOSE_KARO = r"^(?:notch|panel)(?: ko)? (?:band karo|hatao|chhupao)$";
    PIN_KARO = r"^(?:notch|panel)(?: ko)? (?:(pin|khula rakho)|(unpin))(?: karo)?$";
    PARESHAN_MAT = r"^(?:mujhe )?(?:pareshan|disturb) mat karo$";
    NOTICES_KARO = r"^notifications(?: ko)? (?:(band|mute)|(chalu|on|unmute))(?: karo)?$";
    NIGHT_POOCHO = r"^(?:kya )?night ?light (?:on|chalu|off|band) hai(?: kya)?$";
    DND_POOCHO = r"^(?:kya )?(?:do not disturb|dnd)(?: mode)? (?:on|chalu|off|band) hai(?: kya)?$";
    MIC_POOCHO = concat!(r"^(?:kya )?", mera!(), r"(?:mic|microphone) (?:on|chalu|off|band|mute) hai(?: kya)?$");
    SABSE_APP = r"^sabse (?:zyada )?(?:heavy|busy) (?:app|program)(?: kaunsa)?(?: hai)?$";
    SABSE_ZYADA = r"^(?:kaunsa app )?sabse zyada (cpu|ram|memory)(?: ka use)?(?: kaun)? (?:le|kha|use kar) raha(?: hai)?$";
    SLOW_KAUN = r"^(?:kaunsa app|kaun) (?:pc|computer|laptop)(?: ko)? slow kar raha(?: hai)?$";
    DOWNLOAD_HUA = concat!("^", mera!(), r"(?:file )?download (?:kitna (?:hua|ho gaya|bacha)(?: hai)?|ho (?:gaya|raha)(?: hai)?(?: kya)?|status)$");
    DOWNLOAD_DIKHAO = concat!("^", mera!(), r"download (?:wala )?file dikhao$");
    KAUNSA_GAANA = r"^(?:ye )?kaunsa gaana(?: (?:hai|(?:chal|baj) raha(?: hai)?))?$";
    GAANE_KA_NAAM = r"^(?:(?:is|ye) )?gaana ka naam(?: kya)?(?: hai| batao)?$";
    KAUN_GAA = r"^(?:ye )?(?:kaun gaa raha(?: hai)?|singer kaun(?: hai)?)$";
    BOL = r"^(?:(?:(?:is|ye) )?gaana ka )?(?:lyrics|bol) (?:(dikhao|on karo|chalu karo)|(band karo|hatao|off karo))$";
    SHURU_SE = r"^(?:ye )?gaana (?:shuru se|dobara|phir se)(?: (?:chalao|bajao|sunao|karo))?$";
    SEEK_PE = r"^(?:ye )?gaana(?: ko)? (\d{1,2}):([0-5]\d) pe (?:(?:le )?(?:jao|chalo)|karo|kar do|chalao|bajao)$";
    BEECH_SE = r"^(?:ye )?gaana (?:beech|half) (?:se|mein se) (?:chalao|bajao|sunao|karo)$";
    PLAYER_DIKHAO = r"^(?:music )?player dikhao$";
    TIMER_PAUSE_KARO = r"^(?:mera )?timer(?: ko)? pause(?: karo)?$";
    TIMER_WAPAS = r"^(?:mera )?timer(?: ko)? (?:resume|continue|wapas chalu|phir chalu|phir se chalu)(?: karo)?$";
    TIMER_RESET_KARO = r"^(?:mera )?timer(?: ko)? reset(?: karo)?$";
    TIMER_DOBARA = r"^(?:mera )?timer(?: ko)? (?:restart|dobara shuru|phir se shuru|dobara chalu)(?: karo)?$";
    AUR_MINUTE = r"^(?:(?:mera )?timer (?:mein|pe) )?(?:(\S+) (minute|second) (?:aur|aur do|badhao|jodo|add karo)|(?:aur (\S+)|(\S+) aur) (minute|second))$";
    MIC_AWAAZ_STEP = concat!("^", mera!(), r"(?:mic|microphone)(?: ka)? (?:awaaz|volume|sound)(?: thoda| aur| thoda aur)? (?:(kam|dheere)|(badhao|tez|zyada))(?: karo)?$");
    MIC_AWAAZ_SET = concat!("^", mera!(), r"(?:mic|microphone)(?: ka)? (?:awaaz|volume) (\S+?)(?: ?%| percent)?(?: pe| tak)?(?: karo| rakho| set karo)?$");
    OUTPUT_BADLO = r"^(?:(?:(?:audio|sound) (?:output|device)|output)(?: ko)? (?:badlo|change karo|switch karo)|speakers badlo)$";
    SETTINGS_KHOLO = r"^(?:notch|panel|pill)(?: (?:ka|wala))? settings (?:kholo|dikhao)$";
    SHEHAR_KARO = r"^(?:(?:mera|apna) (?:shehar|city)|(?:(?:mera|apna) )?(?:mausam|weather)(?: ka| wala)? (?:shehar|city|location))(?: ko)? (.+?)(?: (?:pe|mein))? (?:set karo|karo|rakho)$";
}

// "pill me battery dikhao", "battery pill mein dikhao", "pill se date hatao", "pill mein Codex pin karo".
patterns! {
    PILL_MEIN = r"^(?:pill|notch) (?:mein|me|pe) (.+?)(?: ko)? (?:dikhao|add karo|jodo|lagao|rakho|daalo|pin karo|show karo|chalu karo)$";
    MEIN_PILL = r"^(.+?)(?: ko)? (?:pill|notch) (?:mein|me|pe) (?:dikhao|add karo|jodo|lagao|rakho|daalo|pin karo|show karo)$";
    CLOCK_MEIN = r"^(?:(?:clock|ghadi) ka paas (.+?)|(.+?) (?:clock|ghadi) ka paas)(?: ko)? (?:dikhao|lagao|rakho|jodo)$";
    PILL_SE = r"^(?:pill|notch) (?:mein |pe )?se (.+?)(?: ko)? (?:hatao|nikalo|remove karo|delete karo|band karo|unpin karo)$";
    SE_PILL = r"^(.+?)(?: ko)? (?:pill|notch) (?:mein |pe )?se (?:hatao|nikalo|remove karo|delete karo|band karo|unpin karo)$";
    AGENT_PIN_KARO = r"^(?:(?:pill|notch) (?:mein|me|pe) (.+?)(?: agent)?(?: ko)?|(.+?)(?: agent)?(?: ko)? (?:pill|notch) (?:mein|me|pe)) pin karo$";
    AGENT_UNPIN_KARO = r"^(?:(?:pill|notch) se )?(.+?)(?: ko)? unpin karo$";
}

fn hindi_pill(text: &str) -> Option<Read> {
    if let Some(g) = groups(&AGENT_UNPIN_KARO, text) {
        if matches!(bare_name(g[1]).as_str(), "agent" | "ai agent") {
            return Some(agent_pin("", false));
        }
        let said = g[1].strip_suffix(" agent").unwrap_or(g[1]);
        if let Some(agent) = agent_said(said) {
            return Some(agent_pin(agent, false));
        }
    }
    if let Some(g) = groups(&AGENT_PIN_KARO, text) {
        let said = if g[1].is_empty() { g[2] } else { g[1] };
        if let Some(agent) = agent_said(said) {
            return Some(agent_pin(agent, true));
        }
    }
    let added = groups(&PILL_MEIN, text).or_else(|| groups(&MEIN_PILL, text));
    if let Some(pick) = added.and_then(|g| pick_said(g[1])) {
        return Some(pill_pick(pick, true));
    }
    if let Some(g) = groups(&CLOCK_MEIN, text) {
        let said = if g[1].is_empty() { g[2] } else { g[1] };
        return pick_said(said).map(|pick| pill_pick(pick, true));
    }
    let g = groups(&PILL_SE, text).or_else(|| groups(&SE_PILL, text))?;
    pick_said(g[1]).map(|pick| pill_pick(pick, false))
}

fn hindi_view(text: &str) -> Option<Read> {
    if js::test(&CLOSE_KARO, text) {
        return Some(panel_view("close"));
    }
    let g = groups(&PIN_KARO, text)?;
    Some(panel_view(if g[2].is_empty() { "pin" } else { "unpin" }))
}

fn hindi_places(text: &str) -> Option<Read> {
    if js::test(&SETTINGS_KHOLO, text) {
        return Some(panel_view("settings"));
    }
    let city = groups(&SHEHAR_KARO, text)?[1];
    // "mera city change karo" names no city.
    let verb = matches!(
        city,
        "change" | "badal" | "set" | "kya" | "kaunsa" | "on" | "off" | "band" | "chalu"
    );
    (!verb).then(|| weather_city(city))
}

fn hindi_states(text: &str) -> Option<Read> {
    if js::test(&PARESHAN_MAT, text) {
        return Some(do_not_disturb(true));
    }
    if let Some(g) = groups(&NOTICES_KARO, text) {
        return Some(do_not_disturb(g[2].is_empty()));
    }
    [
        (&NIGHT_POOCHO, "night-light"),
        (&DND_POOCHO, "do-not-disturb"),
        (&MIC_POOCHO, "mic"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, what)| asked(what))
}

fn hindi_busiest(text: &str) -> Option<Read> {
    if let Some(g) = groups(&SABSE_ZYADA, text) {
        return Some(busiest_by(g[1]));
    }
    (js::test(&SABSE_APP, text) || js::test(&SLOW_KAUN, text)).then(|| busiest_by("cpu"))
}

fn hindi_downloads(text: &str) -> Option<Read> {
    if js::test(&DOWNLOAD_DIKHAO, text) {
        return Some(download("show"));
    }
    js::test(&DOWNLOAD_HUA, text).then(|| download("status"))
}

fn hindi_songs(text: &str) -> Option<Read> {
    if let Some(g) = groups(&SEEK_PE, text) {
        let (minutes, seconds): (u32, u32) = (g[1].parse().ok()?, g[2].parse().ok()?);
        return Some(seek("seconds", minutes * 60 + seconds));
    }
    if let Some(g) = groups(&BOL, text) {
        let action = if g[1].is_empty() {
            "hide-lyrics"
        } else {
            "lyrics"
        };
        return Some(song(action));
    }
    if js::test(&BEECH_SE, text) {
        return Some(seek("percent", 50));
    }
    [
        (&KAUNSA_GAANA, "name"),
        (&GAANE_KA_NAAM, "name"),
        (&KAUN_GAA, "name"),
        (&SHURU_SE, "restart"),
        (&PLAYER_DIKHAO, "player"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, action)| song(action))
}

fn hindi_timers(text: &str) -> Option<Read> {
    if let Some(g) = groups(&AUR_MINUTE, text) {
        let count = [g[1], g[3], g[4]]
            .into_iter()
            .find(|count| !count.is_empty())?;
        let unit = if g[2].is_empty() { g[5] } else { g[2] };
        return more_time(count, unit);
    }
    [
        (&TIMER_PAUSE_KARO, "pause"),
        (&TIMER_WAPAS, "resume"),
        (&TIMER_RESET_KARO, "reset"),
        (&TIMER_DOBARA, "restart"),
    ]
    .into_iter()
    .find(|(pattern, _)| js::test(pattern, text))
    .map(|(_, action)| timer_control(action))
}

fn hindi_mic_level(text: &str) -> Option<Read> {
    if let Some(g) = groups(&MIC_AWAAZ_STEP, text) {
        let way = if g[1].is_empty() { "up" } else { "down" };
        return Some(mic_step(way, ""));
    }
    let g = groups(&MIC_AWAAZ_SET, text)?;
    mic_set(g[1])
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
    if js::test(&OUTPUT_BADLO, text) {
        return Some(next_output());
    }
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
