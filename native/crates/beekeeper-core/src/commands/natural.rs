//! Plain requests that no command reads as they are said, put as one does read them: "shut chrome down", "the screen
//! is too dim, make it brighter". Only words that nothing understands (and "bring up the … window") are read this way,
//! so nothing else that is understood changes. The notch panel's commands, which the Electron app has none of, are read
//! first (`panel`).

use super::normalize::{after_wake, normalize};
use super::this_pc::keeps_said;
use super::web::js::{self, Regex, patterns};
use super::{Context, Intent, panel, understand, understand_keeping};

/// A command left once a reason said beside it is dropped is taken only when it is sure.
const SURE: f64 = 0.9;

patterns! {
    TRAILING = r"(?i)[\s,]*(?:\b(?:please|pls|for me|thanks|thank you|right now|now)|[.!?])$";
    // What stands before a request and asks for it no other way.
    POLITE = r"(?i)^(?:(?:hey|hi|hello|yo|alright|all right)(?:\s+there)?[\s,]+|(?:can|could|would|will)\s+you(?:\s+please)?\b[\s,]*)";
    // A reason said beside a command: what is felt or true, not what is to be done.
    REASON = r"(?i)^(?:(?:because|since|as)\s+)?(?:i'?m|i am|i can'?t|i cannot|it'?s|it is|(?:the|my)\s+(?:\w+\s+){1,2}is)\b";
    DOING = r"(?i)\b(?:close|quit|open|mute|unmute|lock|shut|sleep|set|turn|play|pause|send|delete|remove|empty|start|stop|search|restart)\b";
    SHUT_THE_PC = r"(?i)^shut\s+((?:(?:my|the|this)\s+)?(?:pc|computer|laptop|system|machine))\s+down$";
    SHUT_APP = r"(?i)^shut\s+(?!(?:down|it|this|that|everything|(?:the\s+)?(?:music|sound))\b)(.+?)\s+down$";
    PREVIOUS = r"(?i)^go\s+back\s+(?:to\s+)?(?:the\s+)?(?:previous|last)\s+(?:song|track|video)$";
    ON_THE_TIMER = r"(?i)^(?:give\s+me|put)\s+(.+?)\s+on\s+(?:the|a|my)\s+timer$";
    // "10 minute tea timer": the timer command reads the words in another order.
    NAMED_TIMER = r"(?i)^(?:(?:a|an)\s+)?((?:\d{1,4}|one|two|three|four|five|six|seven|eight|nine|ten|fifteen|twenty|thirty|forty\s+five|forty|sixty)[\s-]*(?:seconds?|secs?|minutes?|mins?|hours?|hrs?))\s+(?!(?:ka|ki|ke)\s)(.+?)\s+timer$";
    DONT_FORGET = r"(?i)^(?:don'?t|do\s+not)\s+let\s+me\s+forget\s+to\s+(.+)$";
    DYING = r"(?i)^(?:is\s+(?:my|the)\s+(?:laptop|pc|computer|battery)\s+(?:about\s+to\s+die|dying|running\s+(?:low|out)|almost\s+(?:dead|empty))|how\s+long\s+(?:will|can)\s+(?:my|the)\s+(?:laptop|battery)\s+last)$";
    THE_SOUND = r"(?i)^(?:(?:turn|switch)\s+(?:the\s+)?sound\s+(up|down)|(?:turn|switch)\s+(up|down)\s+(?:the\s+)?sound|(lower|reduce|decrease|raise|increase)\s+(?:the\s+)?sound|sound\s+(up|down))(?:\s+(?:a\s+(?:bit|little)|a\s+notch))?$";
    ALL_THE_WAY = r"(?i)^(?:(?:turn|put|set|bring|crank)\s+(?:(up|down)\s+)?)?(?:the\s+)?(volume|sound|brightness)(?:\s+(up|down))?\s+all\s+the\s+way(?:\s+(up|down))?$";
    BRING_UP_WINDOW = r"(?i)^(?:bring|pull)\s+up\s+(?:the\s+|my\s+)?(.+?)\s+window$";
    PULL_UP_YOUTUBE = r"(?i)^(?:bring|pull)\s+up\s+(youtube\b.*)$";
    // "music chalu karo": the music is started again.
    MUSIC_ON = r"(?i)^(?:music|म्यूजिक|म्यूज़िक)\s+(?:chalu|chaalu|on|चालू|ऑन)\s+(?:karo|kar\s+do|kardo|करो|कर\s+दो)$";
    // Radios are not switched from here: their settings page is opened, as "bluetooth chalu karo" opens it.
    RADIO = r"(?i)^(?:(?:turn|switch)\s+(?:(?:on|off)\s+)?|(?:enable|disable)\s+)(?:the\s+|my\s+)?(wi-?fi|wi\s+fi|bluetooth)(?:\s+(?:on|off))?$";
    SHOW_DESKTOP = r"(?i)^show\s+(?:me\s+)?(?:the\s+|my\s+)?desktop$";
    HALF = r"(?i)^(?:(?:set|put|turn)\s+)?(?:the\s+)?(volume|brightness)\s+(?:to\s+)?half$";
    // "i need notepad": only the apps that everyone has, so that "i need a break" opens nothing.
    NEED_APP = r"(?i)^i\s+need\s+(?:the\s+|my\s+)?(notepad|calculator|calc|paint|chrome|edge|firefox|brave|spotify|file\s+explorer|task\s+manager|settings|camera)$";
    // "पंद्रह प्रतिशत ऑफ दो हज़ार": "of" said in English in a Hindi sum.
    PERCENT_OF = r"^(.+?)\s+(?:प्रतिशत|परसेंट)\s+(?:ऑफ|ऑफ़|आफ|of)\s+(.+?)(?:\s+कितना\s+(?:होता\s+)?है)?\s*[?।]?$";
}

/// The request with a polite word or a full stop at its end taken off.
fn bare(mut words: &str) -> &str {
    while let Some((end, _)) = js::find_from(&TRAILING, words, 0) {
        words = &words[..end];
    }
    words.trim()
}

/// The words from the request on, as written: without greetings, the wake phrase and what asks politely ("could you"),
/// which `understand` reads past.
fn asked(mut words: &str) -> &str {
    loop {
        let mut next = after_wake(words);
        if let Some((0, end)) = js::find_from(&POLITE, next, 0) {
            next = &next[end..];
        }
        if next.len() == words.len() {
            return words;
        }
        words = next;
    }
}

/// The words put another way, or None when they are not known to mean something else.
fn rephrased(words: &str) -> Option<String> {
    let part = |pattern: &Regex| {
        js::captures(pattern, words).map(|groups| groups.get(1).copied().flatten().unwrap_or(""))
    };
    if let Some(pc) = part(&SHUT_THE_PC) {
        return Some(format!("shut down {pc}"));
    }
    if let Some(app) = part(&SHUT_APP) {
        return Some(format!("close {app}"));
    }
    if js::test(&PREVIOUS, words) {
        return Some("previous song".to_string());
    }
    if let Some(time) = part(&ON_THE_TIMER) {
        return Some(format!("set a timer for {time}"));
    }
    if let Some(found) = js::captures(&NAMED_TIMER, words) {
        return Some(format!("set a {} {} timer", found[1]?, found[2]?));
    }
    if let Some(task) = part(&DONT_FORGET) {
        return Some(format!("remind me to {task}"));
    }
    if js::test(&DYING, words) {
        return Some("battery level".to_string());
    }
    if let Some(found) = js::captures(&THE_SOUND, words) {
        let said = [1, 2, 3, 4].into_iter().find_map(|at| found[at])?;
        let up = matches!(said.to_lowercase().as_str(), "up" | "raise" | "increase");
        return Some(format!(
            "turn the volume {}",
            if up { "up" } else { "down" }
        ));
    }
    if let Some(found) = js::captures(&ALL_THE_WAY, words) {
        let said = [1, 3, 4].into_iter().find_map(|at| found[at])?;
        let setting = match found[2]?.to_lowercase().as_str() {
            "brightness" => "brightness",
            _ => "volume",
        };
        let level = if said.eq_ignore_ascii_case("up") {
            100
        } else {
            0
        };
        return Some(format!("set the {setting} to {level}"));
    }
    if let Some(name) = part(&BRING_UP_WINDOW) {
        return Some(format!("switch to {name}"));
    }
    if let Some(rest) = part(&PULL_UP_YOUTUBE) {
        return Some(format!("open {rest}"));
    }
    if js::test(&MUSIC_ON, words) {
        return Some("play music".to_string());
    }
    if let Some(radio) = part(&RADIO) {
        let page = if radio.to_lowercase().starts_with('b') {
            "bluetooth"
        } else {
            "wifi"
        };
        return Some(format!("open {page} settings"));
    }
    if let Some(setting) = part(&HALF) {
        return Some(format!("set the {} to 50", setting.to_lowercase()));
    }
    if let Some(app) = part(&NEED_APP) {
        return Some(format!("open {app}"));
    }
    let sum = js::captures(&PERCENT_OF, words)?;
    Some(format!("{} का {} प्रतिशत कितना होता है", sum[2]?, sum[1]?))
}

/// "…, i'm stepping away" and "the screen is too dim, …": the command without the reason said beside it.
fn without_reason(words: &str) -> Option<&str> {
    let (one, other) = words
        .split_once(',')
        .or_else(|| words.split_once(" because "))?;
    let (one, other) = (one.trim(), other.trim());
    let reason = |part: &str| js::test(&REASON, part) && !js::test(&DOING, part);
    if reason(one) {
        Some(other)
    } else {
        reason(other).then_some(one)
    }
}

/// `understand`, and when nothing reads the words, what they plainly ask in other words; the words read are given too.
/// What the words as said keep to this PC, the other words keep too.
pub fn understand_naturally(text: &str, context: &Context) -> (Option<Intent>, Option<String>) {
    if let Some(intent) = panel::read(text) {
        return (Some(intent), None);
    }
    let read = understand(text, context);
    let words = bare(asked(text));
    // "show desktop" minimizes every window, on every monitor: not an arrangement of Settings > Tools.
    if read.0.is_none() && js::test(&SHOW_DESKTOP, words) {
        let intent = Intent {
            id: "arrange-windows",
            score: 1.0,
            slots: serde_json::json!({ "action": "desktop" }),
            input: normalize(words),
        };
        return (Some(intent), None);
    }
    // "bring up the word window" reads as opening an app called "word window": the window is meant.
    let window = read
        .0
        .as_ref()
        .is_some_and(|intent| intent.id == "open-app")
        && js::test(&BRING_UP_WINDOW, words);
    if read.0.is_some() && !window {
        return read;
    }
    let (plain, least) = match rephrased(words) {
        Some(plain) => (plain, 0.0),
        None => match without_reason(words) {
            Some(command) => {
                if let Some(intent) = panel::read(command) {
                    return (Some(intent), Some(command.to_string()));
                }
                (bare(command).to_string(), SURE)
            }
            None => return read,
        },
    };
    // A part dropped ("the file is C:\…, …") may be what says that nothing of this goes to a search.
    match understand_keeping(&plain, context, keeps_said(text)) {
        (Some(intent), english) if intent.score >= least => {
            (Some(intent), Some(english.unwrap_or(plain)))
        }
        _ => read,
    }
}
