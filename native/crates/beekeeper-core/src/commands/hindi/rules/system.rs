//! Rules for the PC controls: volume, brightness, theme, screenshot, lock, power, recycle bin, dashboard and settings
//! (`rules/system.ts`).

use super::super::script::light_key;
use super::super::utterance::Utterance;
use super::common::{accounted, is_statement};
use crate::commands::words::js_string;

fn said(command: &str) -> Option<String> {
    Some(command.to_string())
}

// Volume and brightness: "आवाज़ बढ़ाओ", "ब्राइटनेस 70 प्रतिशत करो", "म्यूट करो"

const LEVEL_ALLOWED: &[&str] = &[
    "INC", "DEC", "NUM", "PERCENT", "SET", "THODA", "MAX", "MINW", "KA", "KO", "ON", "TELL",
    "HOWMUCH", "WHAT", "ME", "MY", "NOW", "HOW", "FOR", "IN", "TILL", "SCREEN",
];

/// Shared grammar of the 0-100 levels: step up or down, set to a number or a named level, ask.
fn level(u: &Utterance, noun: &str) -> Option<String> {
    let up = u.has(&["INC"]);
    let down = u.has(&["DEC"]);
    if up && down {
        return None;
    }
    let amount = u.find("NUM").and_then(|number| number.value);
    if u.count("NUM") > 1 {
        return None;
    }

    if u.has(&["MAX"]) {
        return Some(format!("set {noun} to max"));
    }
    if u.has(&["MINW"]) {
        return Some(format!("set {noun} to minimum"));
    }
    let named = amount.is_some_and(|amount| amount > 0.0 && amount < 1.0) && !u.has(&["PERCENT"]);
    if let Some(amount) = amount
        && (named || !(up || down) || u.has(&["TILL"]))
    {
        if named {
            return Some(format!("set {noun} to half"));
        }
        let percent = js_string(amount.clamp(0.0, 100.0).round());
        return Some(format!("set {noun} to {percent}%"));
    }
    if up || down {
        if let Some(amount) = amount {
            let change = if up { "increase" } else { "decrease" };
            return Some(format!("{change} {noun} by {}", js_string(amount)));
        }
        let word = if up { "up" } else { "down" };
        let little = if u.has(&["THODA"]) { " a little" } else { "" };
        return Some(format!("{noun} {word}{little}"));
    }
    u.has(&["HOWMUCH", "WHAT", "TELL"])
        .then(|| format!("what's the {noun}"))
}

pub fn volume(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) || !u.has(&["VOLUME", "SOUND", "MUTE", "UNMUTE"]) {
        return None;
    }
    let allowed = [
        LEVEL_ALLOWED,
        &[
            "VOLUME", "SOUND", "MUTE", "UNMUTE", "OFF", "START", "PC", "AGAIN",
        ],
    ]
    .concat();
    if !accounted(u, &allowed, &[]) {
        return None;
    }
    let noun = u.has(&["VOLUME", "SOUND"]);
    let direction = u.has(&["INC", "DEC"]);
    if u.has(&["UNMUTE"]) {
        return said("unmute");
    }
    if u.has(&["MUTE"]) {
        return said(if u.has(&["OFF"]) { "unmute" } else { "mute" });
    }
    if noun && u.has(&["OFF"]) && !direction {
        return said("mute");
    }
    if noun && u.has(&["START"]) && !direction {
        return said("unmute");
    }
    if !noun {
        return None;
    }
    level(u, "volume")
}

pub fn brightness(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"])
        || !u.has(&["BRIGHT"])
        || !accounted(u, &[LEVEL_ALLOWED, &["BRIGHT"]].concat(), &[])
    {
        return None;
    }
    level(u, "brightness")
}

// Media: "गाना रोको", "agla gaana lagao", "पिछला गाना", "gaana pause karo". Plain "गाना चलाओ" (which song?) and
// "गाना बंद करो" stay out.

const MEDIA_ALLOWED: &[&str] = &[
    "LAST", "STOPW", "PLAY", "START", "SET", "PUT", "KA", "KO", "ME", "MY", "NOW", "THAT", "ON",
    "GO",
];
// Media words are matched as words, not concepts: elsewhere they are names ("music kholo", "gaana band karo").
const SONG: &str =
    "गाना गाने गीत संगीत म्यूज़िक सॉन्ग ट्रैक वीडियो gaana gaane gane geet sangeet music song track video";
const NEXT_ONE: &str = "अगला अगली अगले नेक्स्ट agla agli agle next";
const PAUSE: &str = "पॉज़ pause";
/// "पिछला गाना" goes back; "latest gaane" (also LAST) asks for new songs, not the one before.
const PREVIOUS: &str = "पिछला पिछली पिछले pichla pichhla pichli previous";

fn among(words: &str, key: &str) -> bool {
    words.split(' ').any(|word| light_key(word) == key)
}

pub fn media(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) || is_statement(u) {
        return None;
    }
    let keys: Vec<String> = u
        .toks
        .iter()
        .map(|token| light_key(&token.text.to_lowercase()))
        .collect();
    let has = |words: &str| keys.iter().any(|key| among(words, key));
    let media: Vec<usize> = keys
        .iter()
        .enumerate()
        .filter(|(_, key)| {
            [SONG, NEXT_ONE, PAUSE, PREVIOUS]
                .iter()
                .any(|words| among(words, key))
        })
        .map(|(index, _)| index)
        .collect();
    if !accounted(u, MEDIA_ALLOWED, &media) {
        return None;
    }
    let song = has(SONG);
    let previous = has(PREVIOUS);
    if u.has(&["LAST"]) && !previous {
        return None;
    }
    if has(NEXT_ONE) || previous {
        if !song && !u.has(&["PLAY", "START", "SET"]) {
            return None;
        }
        return said(if previous {
            "previous song"
        } else {
            "next song"
        });
    }
    if has(PAUSE) || (song && u.has(&["STOPW"])) {
        said("pause")
    } else {
        None
    }
}

// Dark mode: "डार्क मोड चालू करो", "लाइट थीम लगाओ", "डार्क मोड बदलो"

pub fn dark_mode(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) || !u.has(&["DARK", "LIGHTM"]) || !u.has(&["MODE", "THEME"]) {
        return None;
    }
    if u.has(&["DARK"]) && u.has(&["LIGHTM"]) {
        return None;
    }
    let allowed = [
        "DARK", "LIGHTM", "MODE", "THEME", "START", "OFF", "CHANGE", "SET", "PLAY", "KA", "KO",
        "ME", "NOW", "ON", "IN", "PUT",
    ];
    if !accounted(u, &allowed, &[]) {
        return None;
    }
    let theme = if u.has(&["DARK"]) { "dark" } else { "light" };
    if u.has(&["CHANGE"]) {
        return said("toggle dark mode");
    }
    if u.has(&["START"]) {
        return Some(format!("turn on {theme} mode"));
    }
    if u.has(&["OFF"]) {
        return Some(format!("turn off {theme} mode"));
    }
    if u.has(&["SET", "PLAY", "PUT"]) {
        return Some(format!("switch to {theme} mode"));
    }
    Some(format!("{theme} mode"))
}

// Screenshot, lock, recycle bin

pub fn screenshot(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    let direct = u.has(&["SCREENSHOT"]);
    let via_screen = u.has(&["SCREEN"]) && u.has(&["CAPTURE", "PHOTO"]);
    if !direct && !via_screen {
        return None;
    }
    let allowed = [
        "SCREENSHOT",
        "SCREEN",
        "CAPTURE",
        "PHOTO",
        "TAKE",
        "KA",
        "KO",
        "ME",
        "MY",
        "NOW",
        "THAT",
        "ON",
    ];
    if !accounted(u, &allowed, &[]) {
        return None;
    }
    said(if direct || u.has(&["PHOTO"]) {
        "take a screenshot"
    } else {
        "capture the screen"
    })
}

pub fn lock(u: &Utterance) -> Option<String> {
    let allowed = [
        "LOCK", "PC", "SCREEN", "KO", "KA", "MY", "NOW", "ME", "THAT",
    ];
    if u.has(&["NO", "PAST"])
        || is_statement(u)
        || !u.has(&["LOCK"])
        || !accounted(u, &allowed, &[])
    {
        return None;
    }
    if u.has(&["PC"]) {
        return said("lock my pc");
    }
    said(if u.has(&["SCREEN"]) {
        "lock screen"
    } else {
        "lock"
    })
}

pub fn recycle_bin(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"])
        || is_statement(u)
        || !u.has(&["RECYCLE"])
        || !u.has(&["EMPTY", "DEL"])
    {
        return None;
    }
    let allowed = [
        "RECYCLE", "EMPTY", "DEL", "KA", "KO", "MY", "ME", "NOW", "IN", "THAT", "ALL", "FROM",
    ];
    accounted(u, &allowed, &[]).then(|| "empty the recycle bin".to_string())
}

// Power: "कंप्यूटर बंद करो", "लैपटॉप रीस्टार्ट करो", "कंप्यूटर को स्लीप मोड में डालो"

const POWER_ALLOWED: &[&str] = &[
    "PC", "KO", "KA", "MY", "ME", "NOW", "THAT", "MODE", "PUT", "IN", "ON", "AGAIN", "START", "OFF",
];

pub fn power(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) || is_statement(u) {
        return None;
    }
    let pc = u.has(&["PC"]);
    let only = |sym: &'static str| accounted(u, &[POWER_ALLOWED, &[sym]].concat(), &[]);
    if u.has(&["SHUTDOWN"]) && only("SHUTDOWN") {
        return said(if pc { "shut down my pc" } else { "shut down" });
    }
    if u.has(&["RESTART"]) && only("RESTART") {
        return said(if pc { "restart my pc" } else { "restart" });
    }
    if u.has(&["SLEEPM"]) && only("SLEEPM") {
        return said(if pc { "put my pc to sleep" } else { "sleep" });
    }
    if pc && u.has(&["AGAIN"]) && u.has(&["START"]) && accounted(u, POWER_ALLOWED, &[]) {
        return said("restart my pc");
    }
    if pc && u.has(&["OFF"]) && !u.has(&["AGAIN", "START"]) && accounted(u, POWER_ALLOWED, &[]) {
        return said("turn off my pc");
    }
    None
}

// The dashboard: "डैशबोर्ड खोलो", "मेरा डैशबोर्ड दिखाओ"

pub fn dashboard(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"])
        || !u.has(&["DASHBOARD"])
        || !u.has(&["OPEN", "START", "TELL", "PLAY"])
    {
        return None;
    }
    let allowed = [
        "DASHBOARD",
        "OPEN",
        "START",
        "TELL",
        "PLAY",
        "KA",
        "KO",
        "ME",
        "MY",
        "NOW",
        "ON",
        "THAT",
        "PUT",
    ];
    accounted(u, &allowed, &[]).then(|| "open dashboard".to_string())
}

// Settings: "वाईफाई सेटिंग्स खोलो", "ब्लूटूथ खोलो", "सेटिंग्स खोलो"

fn page_name(sym: &str) -> Option<&'static str> {
    match sym {
        "WIFI" => Some("wifi"),
        "BLUETOOTH" => Some("bluetooth"),
        "DISPLAY" | "BRIGHT" => Some("display"),
        "SOUND" => Some("sound"),
        _ => None,
    }
}

pub fn settings(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) || !u.has(&["OPEN", "START", "TELL", "PLAY"]) {
        return None;
    }
    let pages: Vec<_> = u
        .toks
        .iter()
        .filter_map(|token| Some((token.sym, page_name(token.sym)?)))
        .collect();
    let allowed = [
        "SETTINGS", "OPEN", "START", "TELL", "PLAY", "KA", "KO", "ME", "MY", "NOW", "ON", "THAT",
        "PUT",
    ];
    let Some(&(sym, name)) = pages.first() else {
        let open = u.has(&["SETTINGS"]) && accounted(u, &allowed, &[]);
        return open.then(|| "open settings".to_string());
    };
    if pages.len() != 1 || !accounted(u, &[&allowed[..], &[sym]].concat(), &[]) {
        return None;
    }
    if matches!(sym, "DISPLAY" | "BRIGHT" | "SOUND") && !u.has(&["SETTINGS"]) {
        return None;
    }
    Some(format!("open {name} settings"))
}
