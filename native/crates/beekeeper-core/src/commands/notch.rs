//! The notch's commands: its notifications, its shelf and the AI agents, in English and Hindi or Hinglish. They are the
//! Rust app's own, so the generated registry of the app's commands does not have them, and their answers stay on this PC.

use std::sync::LazyLock;

use fancy_regex::Regex;
use serde_json::{Value, json};

use super::{Context, Found, Input, Matcher};

pub const MATCHERS: &[(&str, Matcher)] = &[
    ("notch-notifications", notifications),
    ("notch-open-notification", open_notification),
    ("notch-dismiss-notification", dismiss_notification),
    ("notch-clear-notifications", clear_notifications),
    ("notch-restore-notifications", restore_notifications),
    ("notch-shelf", shelf),
    ("notch-open-file", open_file),
    ("notch-remove-file", remove_file),
    ("notch-clear-shelf", clear_shelf),
    ("notch-restore-shelf", restore_shelf),
    ("notch-agents", agents),
    ("notch-show-agent", show_agent),
    ("notch-answer-agent", answer_agent),
    ("clipboard-history", clipboard_history),
];

/// "नोटिफ़िकेशन" and "शेल्फ़", with or without their dot.
const NOTIFICATION: &str = r"नोटिफ\u{093c}?िकेशन(?:्स|ंस)?";
const SHELF: &str = r"शेल्फ\u{093c}?";

fn whole(forms: &[&str]) -> Regex {
    let forms = forms
        .join("|")
        .replace("{notification}", NOTIFICATION)
        .replace("{shelf}", SHELF);
    Regex::new(&format!("^(?:{forms})$")).expect("a pattern of the notch's commands")
}

fn found(pattern: &Regex, input: &Input, score: f64, slots: Value) -> Option<Found> {
    pattern
        .is_match(&input.text)
        .unwrap_or(false)
        .then_some(Found { score, slots })
}

static LIST: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"(?:(?:read|show|list|check|see|get|tell)(?:\s+out)?(?:\s+me)?|what(?:'s| is| are)|any|do i have(?: any)?|have i got(?: any)?)(?:\s+(?:all|the|my|new|unread|latest|recent|are|of))*\s+notifications?(?:\s+(?:out|out loud|to me|do i have|are there|again))?",
        r"(?:(?:my|the|new|unread|latest|recent)\s+)*notifications",
        r"(?:(?:meri|mere|mera|saari|sari|sare|saare|naye|nayi|naya|new)\s+)*notifications?(?:\s+ko)?\s+(?:dikhao|dikha do|dikhado|batao|bata do|padho|padh do|padh ke sunao|padhke sunao|sunao|suna do|sunado|check karo)",
        r"(?:kya\s+)?(?:koi\s+)?(?:(?:naya|nayi|naye|new)\s+)?notifications?\s+(?:hai|hain|aaya|aaya hai|aayi|aayi hai|aaye hain)(?:\s+kya)?",
        r"(?:(?:मेरे|मेरी|सारे|सभी|नए|नये|नई)\s+)*{notification}(?:\s+को)?\s+(?:दिखाओ|दिखा दो|बताओ|बता दो|पढ\u{093c}?ो|पढ\u{093c}? दो|पढ\u{093c}?कर सुनाओ|सुनाओ|सुना दो)",
        r"(?:क्या\s+)?(?:कोई\s+)?(?:(?:नया|नई|नये|नए)\s+)?{notification}\s+(?:है|हैं|आया|आया है|आई|आई है|आए हैं)(?:\s+क्या)?",
    ])
});

/// Words that ask for what was not read yet.
const NEW: [&str; 12] = [
    "new",
    "unread",
    "any",
    "koi",
    "naya",
    "nayi",
    "naye",
    "कोई",
    "नया",
    "नई",
    "नये",
    "नए",
];

fn notifications(input: &Input, _: &Context) -> Option<Found> {
    let new_only = input
        .text
        .split_whitespace()
        .any(|word| NEW.contains(&word));
    found(&LIST, input, 0.95, json!({ "newOnly": new_only }))
}

/// Plural, or "all": "dismiss the notification" is another request.
static CLEAR: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"(?:clear|dismiss|delete|remove|wipe|empty)(?:\s+(?:all(?:\s+of)?|the|my))*\s+notifications",
        r"(?:clear|dismiss|delete|remove)\s+all\s+(?:the\s+|my\s+)?notification",
        r"(?:(?:saari|sari|sare|saare|meri|mere)\s+)*notifications?\s+(?:ko\s+)?(?:saaf|saf|clear|delete|hata|hatao|mitao|mita)(?:\s+(?:karo|kar do|kardo|do))?",
        r"(?:(?:सारे|सारी|सभी|मेरे|मेरी)\s+)*{notification}\s+(?:को\s+)?(?:साफ\u{093c}?|क्लियर|हटा|हटाओ|मिटा|मिटाओ)(?:\s+(?:करो|कर दो|दो))?",
    ])
});

fn clear_notifications(input: &Input, _: &Context) -> Option<Found> {
    found(&CLEAR, input, 0.95, json!({}))
}

static RESTORE: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"(?:restore|bring back|get back|undo (?:clearing|dismissing)(?: of)?)\s+(?:all\s+)?(?:the\s+|my\s+)?notifications",
        r"(?:(?:saari|sari|sare|saare|meri|mere)\s+)*notifications?\s+(?:wapas|vapas|waapas)\s+(?:lao|laao|la do|karo)",
        r"(?:(?:सारे|सारी|सभी|मेरे|मेरी)\s+)*{notification}\s+वापस\s+(?:लाओ|ला दो)",
    ])
});

fn restore_notifications(input: &Input, _: &Context) -> Option<Found> {
    found(&RESTORE, input, 0.95, json!({}))
}

/// The clipboard history's own commands are English (`tools/clipboardHistory.ts`); these are their Hindi and Hinglish.
static CLIPS_LIST: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"(?:(?:meri|mera)\s+)?clipboard(?:\s+history)?\s+(?:dikhao|dikha do|dikhado|batao|kholo)",
        r"(?:(?:मेरा|मेरी)\s+)?क्लिपबोर्ड(?:\s+(?:हिस्ट्री|इतिहास))?\s+(?:दिखाओ|दिखा दो|बताओ|खोलो)",
    ])
});

static CLIPS_CLEAR: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"(?:(?:meri|mera)\s+)?clipboard(?:\s+history)?\s+(?:ko\s+)?(?:khali|saaf|saf|clear|delete|mita|mitao|hatao)(?:\s+(?:karo|kar do|kardo|do))?",
        r"(?:(?:मेरा|मेरी)\s+)?क्लिपबोर्ड(?:\s+(?:हिस्ट्री|इतिहास))?\s+(?:को\s+)?(?:ख\u{093c}?ाली|साफ\u{093c}?|क्लियर|मिटा|मिटाओ|हटाओ)(?:\s+(?:करो|कर दो|दो))?",
    ])
});

static CLIPS_RESTORE: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"(?:restore|bring back|get back|undo (?:clearing|emptying)(?: of)?)\s+(?:the\s+|my\s+)?clipboard(?:\s+history)?",
        r"(?:(?:meri|mera)\s+)?clipboard(?:\s+history)?\s+(?:wapas|vapas|waapas)\s+(?:lao|laao|la do|karo)",
        r"(?:(?:मेरा|मेरी)\s+)?क्लिपबोर्ड(?:\s+(?:हिस्ट्री|इतिहास))?\s+वापस\s+(?:लाओ|ला दो)",
    ])
});

fn clipboard_history(input: &Input, _: &Context) -> Option<Found> {
    found(&CLIPS_CLEAR, input, 0.96, json!({ "action": "clear" }))
        .or_else(|| found(&CLIPS_RESTORE, input, 0.97, json!({ "action": "restore" })))
        .or_else(|| clipboard_item(input))
        .or_else(|| {
            found(
                &CLIPS_LIST,
                input,
                0.96,
                json!({ "action": "list", "query": "" }),
            )
        })
}

static SHELF_LIST: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"(?:what(?:'s| is|s)?|which files are|what files are)\s+(?:on|in)\s+(?:the|my)\s+shelf",
        r"(?:show|list|read|check|see|tell me|display)(?:\s+me)?\s+(?:what(?:'s| is)\s+(?:on|in)\s+)?(?:(?:the\s+|my\s+|all\s+)?files\s+(?:on|in)\s+)?(?:the\s+|my\s+)shelf(?:\s+files)?",
        r"my shelf|shelf files",
        r"(?:(?:meri|mera)\s+)?shelf\s+(?:(?:pe|par|mein|me)\s+(?:kya\s+(?:hai|rakha hai|pada hai)|kaun\s?si files? (?:hai|hain))|dikhao|dikha do|batao)",
        r"(?:(?:मेरी|मेरा)\s+)?{shelf}\s+(?:(?:पे|पर|में)\s+क्या\s+(?:है|रखा है|पड\u{093c}?ा है)|दिखाओ|दिखा दो|बताओ)",
    ])
});

// Above a search of files, which "list files on my shelf" also looks like.
fn shelf(input: &Input, _: &Context) -> Option<Found> {
    found(&SHELF_LIST, input, 0.98, json!({}))
}

static SHELF_CLEAR: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"(?:clear|empty|wipe|clean)(?:\s+out)?\s+(?:the\s+|my\s+)shelf",
        r"(?:remove|delete|clear)\s+(?:all|everything|all (?:the )?files)\s+(?:from|on|off)\s+(?:the|my)\s+shelf",
        r"(?:(?:meri|mera)\s+)?shelf\s+(?:ko\s+)?(?:khali|saaf|saf|clear)(?:\s+(?:karo|kar do|kardo))?",
        r"(?:(?:मेरी|मेरा)\s+)?{shelf}\s+(?:को\s+)?(?:ख\u{093c}?ाली|साफ\u{093c}?)(?:\s+(?:करो|कर दो))?",
    ])
});

fn clear_shelf(input: &Input, _: &Context) -> Option<Found> {
    found(&SHELF_CLEAR, input, 0.98, json!({}))
}

static SHELF_RESTORE: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"(?:restore|bring back|get back|undo (?:clearing|emptying)(?: of)?)\s+(?:the\s+|my\s+)?shelf(?:\s+files)?",
        r"(?:(?:meri|mera)\s+)?shelf\s+(?:wapas|vapas|waapas)\s+(?:lao|laao|la do|karo)",
        r"(?:(?:मेरी|मेरा)\s+)?{shelf}\s+वापस\s+(?:लाओ|ला दो)",
    ])
});

fn restore_shelf(input: &Input, _: &Context) -> Option<Found> {
    found(&SHELF_RESTORE, input, 0.98, json!({}))
}

/// A place in a list (newest first) said as a word or a number, from 1.
const ORDINALS: [&[&str]; 10] = [
    &[
        "first",
        "1st",
        "pehla",
        "pehli",
        "pahla",
        "pahli",
        "पहला",
        "पहली",
    ],
    &[
        "second",
        "2nd",
        "dusra",
        "dusri",
        "doosra",
        "doosri",
        "दूसरा",
        "दूसरी",
    ],
    &[
        "third",
        "3rd",
        "teesra",
        "teesri",
        "tisra",
        "tisri",
        "तीसरा",
        "तीसरी",
    ],
    &["fourth", "4th", "chautha", "chauthi", "चौथा", "चौथी"],
    &[
        "fifth",
        "5th",
        "paanchva",
        "paanchvi",
        "panchva",
        "panchvi",
        "पांचवा",
        "पांचवां",
        "पांचवी",
        "पाँचवाँ",
        "पाँचवीं",
    ],
    &["sixth", "6th"],
    &["seventh", "7th"],
    &["eighth", "8th"],
    &["ninth", "9th"],
    &["tenth", "10th"],
];
/// The newest one, which is the first of its list.
const NEWEST: [&str; 12] = [
    "latest",
    "last",
    "newest",
    "new",
    "aakhri",
    "akhri",
    "naya",
    "nayi",
    "आखिरी",
    "आख़िरी",
    "नया",
    "नई",
];
const NUMBERS: [[&str; 3]; 10] = [
    ["one", "ek", "एक"],
    ["two", "do", "दो"],
    ["three", "teen", "तीन"],
    ["four", "chaar", "चार"],
    ["five", "paanch", "पांच"],
    ["six", "chhe", "छह"],
    ["seven", "saat", "सात"],
    ["eight", "aath", "आठ"],
    ["nine", "nau", "नौ"],
    ["ten", "das", "दस"],
];

fn alternatives<'a>(words: impl Iterator<Item = &'a str>) -> String {
    words.collect::<Vec<_>>().join("|")
}

static NTH: LazyLock<String> = LazyLock::new(|| {
    let words = ORDINALS
        .iter()
        .flat_map(|forms| forms.iter())
        .chain(&NEWEST);
    format!("(?P<n>{})", alternatives(words.copied()))
});

static NUM: LazyLock<String> = LazyLock::new(|| {
    let words = NUMBERS.iter().flatten().copied();
    format!(r"(?P<n>\d{{1,2}}|{})", alternatives(words))
});

/// An app's name as said, never a word that says which one of a list.
const APP: &str = r"(?P<app>(?!(?:the|my|a|an|all|of|any|this|that|every|each|new|old|unread|read|latest|recent|last|newest|first|next|previous|other|notification|notifications|sab|sabhi|saare|sare|meri|mere|सारे|सभी|मेरे|मेरी)\b)[\p{L}\p{N}][\p{L}\p{M}\p{N} .'-]{1,30}?)";

/// An app's name said in Devanagari, as Windows names it.
const APPS_HI: [(&str, &str); 7] = [
    ("व्हाट्सएप", "whatsapp"),
    ("व्हाट्सऐप", "whatsapp"),
    ("वॉट्सऐप", "whatsapp"),
    ("टेलीग्राम", "telegram"),
    ("आउटलुक", "outlook"),
    ("टीम्स", "teams"),
    ("स्लैक", "slack"),
];

fn place(said: &str) -> Option<u64> {
    if NEWEST.contains(&said) {
        return Some(1);
    }
    let ordinal = ORDINALS.iter().position(|forms| forms.contains(&said));
    let number = || NUMBERS.iter().position(|forms| forms.contains(&said));
    ordinal
        .or_else(number)
        .map(|at| at as u64 + 1)
        .or_else(|| said.parse().ok())
}

/// Said of more than one: "the WhatsApp notifications", "WhatsApp ke notification".
fn many(text: &str) -> bool {
    text.ends_with("notifications")
        || ["notifications ", " ke ", " wale ", " के ", " वाले "]
            .iter()
            .any(|sign| text.contains(sign))
}

/// Each form alone, so that each may name its own place or app.
fn each(forms: &[&str]) -> Vec<Regex> {
    forms
        .iter()
        .map(|form| {
            let form = form
                .replace("{nth}", &NTH)
                .replace("{num}", &NUM)
                .replace("{app}", APP);
            whole(&[&form])
        })
        .collect()
}

/// The place or app that the first form to match names.
fn named(forms: &[Regex], input: &Input, score: f64) -> Option<Found> {
    let captures = forms
        .iter()
        .find_map(|form| form.captures(&input.text).ok().flatten())?;
    let mut slots = json!({});
    if let Some(said) = captures.name("n") {
        slots["number"] = json!(place(said.as_str())?);
    }
    if let Some(app) = captures.name("app") {
        let app = app.as_str();
        let spoken = APPS_HI.iter().find(|(hindi, _)| app == *hindi);
        slots["app"] = json!(spoken.map_or(app, |(_, app)| app));
        slots["all"] = json!(many(&input.text));
    }
    Some(Found { score, slots })
}

static OPEN_NOTIFICATION: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    each(&[
        r"open\s+(?:the\s+|my\s+)?{nth}\s+notification",
        r"open\s+(?:the\s+|my\s+)?notification\s+(?:number\s+)?{num}",
        r"open\s+(?:the\s+|my\s+)?(?:(?:latest|last|newest)\s+)?notification\s+from\s+{app}",
        r"open\s+(?:the\s+|my\s+)?{app}(?:'s)?\s+notification",
        r"{nth}\s+notification\s+(?:kholo|khol do|kholdo|open karo|open kar do)",
        r"notification\s+(?:number\s+)?{num}\s+(?:kholo|khol do|kholdo|open karo|open kar do)",
        r"{app}\s+(?:ka|ki|ke|wala|wali)\s+notification\s+(?:kholo|khol do|kholdo|open karo|open kar do)",
        r"{nth}\s+{notification}\s+(?:खोलो|खोल दो|ओपन करो)",
        r"{notification}\s+(?:नंबर\s+)?{num}\s+(?:खोलो|खोल दो|ओपन करो)",
        r"{app}\s+(?:का|की|वाला|वाली)\s+{notification}\s+(?:खोलो|खोल दो|ओपन करो)",
    ])
});

static DISMISS_NOTIFICATION: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    each(&[
        r"(?:dismiss|clear|delete|remove)\s+(?:the\s+|my\s+)?{nth}\s+notification",
        r"(?:dismiss|clear|delete|remove)\s+(?:the\s+|my\s+)?notification\s+(?:number\s+)?{num}",
        r"(?:dismiss|clear|delete|remove)\s+(?:the\s+|my\s+)?(?:(?:latest|last|newest)\s+)?notification\s+from\s+{app}",
        r"(?:dismiss|clear|delete|remove)\s+(?:all\s+)?(?:the\s+|my\s+)?{app}(?:'s)?\s+notifications?",
        r"{nth}\s+notification\s+(?:ko\s+)?(?:hatao|hata do|hatado|delete karo|delete kar do|dismiss karo|mitao|mita do)",
        r"notification\s+(?:number\s+)?{num}\s+(?:ko\s+)?(?:hatao|hata do|hatado|delete karo|delete kar do|dismiss karo|mitao|mita do)",
        r"{app}\s+(?:ka|ki|ke|wala|wali|wale)\s+notifications?\s+(?:hatao|hata do|hatado|delete karo|delete kar do|dismiss karo|mitao|mita do|saaf karo|clear karo)",
        r"{nth}\s+{notification}\s+(?:को\s+)?(?:हटाओ|हटा दो|मिटाओ|मिटा दो|साफ\u{093c}? करो)",
        r"{notification}\s+(?:नंबर\s+)?{num}\s+(?:को\s+)?(?:हटाओ|हटा दो|मिटाओ|मिटा दो)",
        r"{app}\s+(?:का|की|के|वाला|वाली|वाले)\s+{notification}\s+(?:हटाओ|हटा दो|मिटाओ|मिटा दो|साफ\u{093c}? करो)",
    ])
});

fn open_notification(input: &Input, _: &Context) -> Option<Found> {
    named(&OPEN_NOTIFICATION, input, 0.95)
}

fn dismiss_notification(input: &Input, _: &Context) -> Option<Found> {
    named(&DISMISS_NOTIFICATION, input, 0.95)
}

static OPEN_FILE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    each(&[
        r"open\s+(?:the\s+)?{nth}\s+(?:file|item|thing)\s+(?:on|from|in)\s+(?:the|my)\s+shelf",
        r"open\s+(?:file|item)\s+(?:number\s+)?{num}\s+(?:on|from|in)\s+(?:the|my)\s+shelf",
        r"open\s+(?:the\s+|my\s+)?shelf\s+(?:file|item)\s+(?:number\s+)?{num}",
        r"(?:(?:meri|mere)\s+)?shelf\s+(?:ki|ka|se|pe se|par se|mein se|me se)\s+{nth}\s+(?:file|item)\s+(?:kholo|khol do|open karo|open kar do)",
        r"(?:(?:मेरी|मेरे)\s+)?{shelf}\s+(?:की|का|से|पर से|में से)\s+{nth}\s+(?:फ\u{093c}?ाइल|आइटम)\s+(?:खोलो|खोल दो|ओपन करो)",
    ])
});

static REMOVE_FILE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    each(&[
        r"(?:remove|delete|take)\s+(?:the\s+)?{nth}\s+(?:file|item|thing)\s+(?:from|off|on)\s+(?:the|my)\s+shelf",
        r"(?:remove|delete|take)\s+(?:file|item)\s+(?:number\s+)?{num}\s+(?:from|off|on)\s+(?:the|my)\s+shelf",
        r"(?:(?:meri|mere)\s+)?shelf\s+(?:ki|ka|se|pe se|par se|mein se|me se)\s+{nth}\s+(?:file|item)\s+(?:hatao|hata do|hatado|nikalo|nikal do|remove karo)",
        r"(?:(?:मेरी|मेरे)\s+)?{shelf}\s+(?:की|का|से|पर से|में से)\s+{nth}\s+(?:फ\u{093c}?ाइल|आइटम)\s+(?:हटाओ|हटा दो|निकालो|निकाल दो)",
    ])
});

// Above a search of files, as the shelf's list is.
fn open_file(input: &Input, _: &Context) -> Option<Found> {
    named(&OPEN_FILE, input, 0.98)
}

fn remove_file(input: &Input, _: &Context) -> Option<Found> {
    named(&REMOVE_FILE, input, 0.98)
}

/// "Claude's window", "the agent's terminal": not "claude window", which may be the app of that name.
static SHOW_AGENT: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    each(&[
        r"(?:show|open|go to|switch to|bring up|take me to)(?:\s+me)?\s+(?:the\s+|my\s+)?(?:claude code|codex)(?:'s)?(?:\s+agent)?\s+(?:window|terminal|chat)",
        r"(?:show|open|go to|switch to|bring up|take me to)(?:\s+me)?\s+(?:the\s+|my\s+)?(?:claude|gemini|copilot|antigravity|opencode|kilo|qwen)(?:'s)?\s+(?:agent(?:'s)?(?:\s+(?:window|terminal|chat))?|terminal)",
        r"(?:show|open|go to|switch to|bring up|take me to)(?:\s+me)?\s+(?:the\s+|my\s+)?(?:(?:ai|coding)\s+)?agent(?:'s)?(?:\s+(?:window|terminal|chat))?",
        r"(?:claude|codex|gemini|copilot|agent)\s+(?:ki|ka|wali|wala)\s+(?:window|terminal)\s+(?:dikhao|dikha do|kholo|khol do|open karo|pe jao|par jao)",
        r"(?:क्ल(?:ॉ|ाउ)ड|कोडेक्स|एजे(?:ं|न्)ट)\s+(?:की|का|वाली|वाला)\s+(?:विंडो|टर्मिनल)\s+(?:दिखाओ|दिखा दो|खोलो|खोल दो|पर जाओ)",
    ])
});

/// The agents by the names that are said, as their bubbles' logos.
const LOGOS: [(&str, &str); 11] = [
    ("claude", "claude"),
    ("क्लॉड", "claude"),
    ("क्लाउड", "claude"),
    ("codex", "codex"),
    ("कोडेक्स", "codex"),
    ("gemini", "gemini"),
    ("copilot", "copilot"),
    ("antigravity", "antigravity"),
    ("opencode", "opencode"),
    ("kilo", "kilo"),
    ("qwen", "qwen"),
];

fn logo(text: &str) -> &'static str {
    let named = LOGOS.iter().find(|(said, _)| text.contains(said));
    named.map_or("", |(_, logo)| logo)
}

fn show_agent(input: &Input, _: &Context) -> Option<Found> {
    let mut found = named(&SHOW_AGENT, input, 0.96)?;
    found.slots["who"] = json!(logo(&input.text));
    Some(found)
}

/// Copying or deleting one of the clipboard history in Hindi and Hinglish; English is the tool's own.
static CLIPS_ITEM: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    const VERB: &str = r"(?:(?:copy|delete)\s+(?:karo|kar do|kardo)|hatao|hata do|mitao|mita do)";
    const VERB_HI: &str = r"(?:कॉपी करो|कॉपी कर दो|हटाओ|हटा दो|मिटाओ|डिलीट करो)";
    each(&[
        &format!(
            r"(?:(?:meri|mera)\s+)?clipboard(?:\s+history)?\s+(?:ka|ke|ki|se)\s+{{nth}}(?:\s+(?:item|entry))?\s+{VERB}"
        ),
        &format!(
            r"(?:(?:meri|mera)\s+)?clipboard(?:\s+(?:ka|ke|ki|se))?\s+(?:item|entry|number)\s+{{num}}\s+{VERB}"
        ),
        &format!(r"(?:(?:मेरा|मेरी)\s+)?क्लिपबोर्ड\s+(?:का|के|की|से)\s+{{nth}}(?:\s+आइटम)?\s+{VERB_HI}"),
        &format!(
            r"(?:(?:मेरा|मेरी)\s+)?क्लिपबोर्ड(?:\s+(?:का|के|की|से))?\s+(?:आइटम|नंबर)\s+{{num}}\s+{VERB_HI}"
        ),
    ])
});

fn clipboard_item(input: &Input) -> Option<Found> {
    let mut found = named(&CLIPS_ITEM, input, 0.97)?;
    let copies = input.text.contains("copy") || input.text.contains("कॉपी");
    found.slots["action"] = json!(if copies { "recopy" } else { "delete" });
    Some(found)
}

static AGENTS: LazyLock<Regex> = LazyLock::new(|| {
    whole(&[
        r"what(?:'s| is| are)\s+(?:my\s+|the\s+)?(?:ai\s+|coding\s+)?agents?\s+(?:doing|up to|working on)",
        r"(?:show|check|list|see|tell me)(?:\s+me)?\s+(?:my\s+|the\s+)?(?:ai\s+|coding\s+)?agents(?:\s+status)?",
        r"(?:(?:my|the)\s+)?(?:ai\s+)?agents?\s+status|status of (?:my|the) (?:ai )?agents?",
        r"(?:is|are)\s+(?:claude|codex|copilot|gemini|antigravity|(?:my|any)\s+agents?)\s+(?:waiting|done|finished|working|still working)(?:\s+for me)?",
        r"(?:mere\s+)?agents?\s+(?:kya\s+kar\s+(?:rahe|raha)\s+(?:hain|hai)|ka status(?:\s+batao)?|status batao)",
        r"(?:मेरे\s+)?एजे(?:ं|न्)ट(?:्स)?\s+क्या\s+कर\s+(?:रहे|रहा)\s+(?:हैं|है)",
    ])
});

fn agents(input: &Input, _: &Context) -> Option<Found> {
    found(&AGENTS, input, 0.95, json!({}))
}

/// The agents whose questions the notch can answer, as they are named.
const AGENT: &str =
    r"(?:claude(?:\s+code)?|codex|(?:the\s+|my\s+)?(?:(?:ai|coding)\s+)?agent)(?:'s request)?";
const AGENT_HI: &str = r"(?:क्ल(?:ॉ|ाउ)ड|कोडेक्स|एजे(?:ं|न्)ट)";

fn answers(forms: &[&str]) -> Regex {
    let forms: Vec<String> = forms
        .iter()
        .map(|form| {
            form.replace("{agent}", AGENT)
                .replace("{agent_hi}", AGENT_HI)
        })
        .collect();
    whole(&forms.iter().map(String::as_str).collect::<Vec<_>>())
}

static ALLOW_AGENT: LazyLock<Regex> = LazyLock::new(|| {
    answers(&[
        r"(?:allow|approve)\s+{agent}",
        r"let\s+(?:claude(?:\s+code)?|codex|(?:the|my)\s+agent)\s+(?:do it|run it|go ahead)",
        r"{agent}\s+ko\s+(?:(?:allow|approve)\s+(?:karo|kar do|kardo)|(?:ija+zat|permission)\s+(?:do|de do|dedo))",
        r"{agent_hi}\s+को\s+(?:अनुमति|इजाज\u{093c}?त)\s+(?:दो|दे दो)",
    ])
});

static DENY_AGENT: LazyLock<Regex> = LazyLock::new(|| {
    answers(&[
        r"(?:deny|reject|refuse|decline)\s+{agent}",
        r"say no to\s+{agent}",
        r"{agent}\s+ko\s+(?:mana|deny|reject)\s+(?:karo|kar do|kardo)",
        r"{agent_hi}\s+को\s+(?:मना|रिजेक्ट)\s+(?:करो|कर दो)",
    ])
});

fn answer_agent(input: &Input, _: &Context) -> Option<Found> {
    let named = |names: &[&str]| names.iter().any(|name| input.text.contains(name));
    let who = if named(&["claude", "क्लॉड", "क्लाउड"]) {
        "claude"
    } else if named(&["codex", "कोडेक्स"]) {
        "codex"
    } else {
        ""
    };
    found(
        &ALLOW_AGENT,
        input,
        0.96,
        json!({ "allow": true, "who": who }),
    )
    .or_else(|| {
        found(
            &DENY_AGENT,
            input,
            0.96,
            json!({ "allow": false, "who": who }),
        )
    })
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use serde_json::json;

    use crate::commands::{Context, understand};

    #[test]
    fn the_notch_is_asked_in_english_and_hindi() {
        let context = Context {
            now: 0,
            zone: &Utc,
            heard: false,
            turns: &[],
        };
        let read = |text: &str| understand(text, &context).0.map(|i| (i.id, i.slots));
        let new = |new: bool| json!({ "newOnly": new });
        for (text, id, slots) in [
            ("read my notifications", "notch-notifications", new(false)),
            ("any new notifications?", "notch-notifications", new(true)),
            (
                "meri notifications dikhao",
                "notch-notifications",
                new(false),
            ),
            ("नए नोटिफिकेशन पढ़ो", "notch-notifications", new(true)),
            (
                "clear all my notifications",
                "notch-clear-notifications",
                json!({}),
            ),
            (
                "notifications saaf karo",
                "notch-clear-notifications",
                json!({}),
            ),
            (
                "bring back my notifications",
                "notch-restore-notifications",
                json!({}),
            ),
            (
                "नोटिफिकेशन वापस लाओ",
                "notch-restore-notifications",
                json!({}),
            ),
            ("what's on the shelf", "notch-shelf", json!({})),
            ("list files on my shelf", "notch-shelf", json!({})),
            ("shelf pe kya hai", "notch-shelf", json!({})),
            ("empty my shelf", "notch-clear-shelf", json!({})),
            ("restore the shelf", "notch-restore-shelf", json!({})),
            ("what are my agents doing", "notch-agents", json!({})),
            (
                "allow claude",
                "notch-answer-agent",
                json!({ "allow": true, "who": "claude" }),
            ),
            (
                "deny the agent",
                "notch-answer-agent",
                json!({ "allow": false, "who": "" }),
            ),
            (
                "codex ko mana kar do",
                "notch-answer-agent",
                json!({ "allow": false, "who": "codex" }),
            ),
            (
                "क्लॉड को अनुमति दो",
                "notch-answer-agent",
                json!({ "allow": true, "who": "claude" }),
            ),
            (
                "clipboard history dikhao",
                "clipboard-history",
                json!({ "action": "list", "query": "" }),
            ),
            (
                "क्लिपबोर्ड साफ़ करो",
                "clipboard-history",
                json!({ "action": "clear" }),
            ),
            (
                "open the second notification",
                "notch-open-notification",
                json!({ "number": 2 }),
            ),
            (
                "Open the WhatsApp notification",
                "notch-open-notification",
                json!({ "app": "whatsapp", "all": false }),
            ),
            (
                "pehla notification kholo",
                "notch-open-notification",
                json!({ "number": 1 }),
            ),
            (
                "slack ka notification kholo",
                "notch-open-notification",
                json!({ "app": "slack", "all": false }),
            ),
            (
                "आखिरी नोटिफिकेशन खोलो",
                "notch-open-notification",
                json!({ "number": 1 }),
            ),
            (
                "dismiss the latest notification",
                "notch-dismiss-notification",
                json!({ "number": 1 }),
            ),
            (
                "clear the teams notifications",
                "notch-dismiss-notification",
                json!({ "app": "teams", "all": true }),
            ),
            (
                "notification number do hatao",
                "notch-dismiss-notification",
                json!({ "number": 2 }),
            ),
            (
                "व्हाट्सएप के नोटिफिकेशन हटाओ",
                "notch-dismiss-notification",
                json!({ "app": "whatsapp", "all": true }),
            ),
            (
                "open the first file on my shelf",
                "notch-open-file",
                json!({ "number": 1 }),
            ),
            (
                "shelf se doosri file kholo",
                "notch-open-file",
                json!({ "number": 2 }),
            ),
            (
                "शेल्फ़ की पहली फ़ाइल खोलो",
                "notch-open-file",
                json!({ "number": 1 }),
            ),
            (
                "take file 3 off the shelf",
                "notch-remove-file",
                json!({ "number": 3 }),
            ),
            (
                "shelf se teesri file hatao",
                "notch-remove-file",
                json!({ "number": 3 }),
            ),
            (
                "शेल्फ से दूसरी फाइल हटाओ",
                "notch-remove-file",
                json!({ "number": 2 }),
            ),
            (
                "show me claude code's window",
                "notch-show-agent",
                json!({ "who": "claude" }),
            ),
            (
                "go to the agent's terminal",
                "notch-show-agent",
                json!({ "who": "" }),
            ),
            (
                "codex ki window dikhao",
                "notch-show-agent",
                json!({ "who": "codex" }),
            ),
            (
                "क्लॉड की विंडो दिखाओ",
                "notch-show-agent",
                json!({ "who": "claude" }),
            ),
            (
                "clipboard ka doosra item copy karo",
                "clipboard-history",
                json!({ "action": "recopy", "number": 2 }),
            ),
            (
                "clipboard item 3 delete karo",
                "clipboard-history",
                json!({ "action": "delete", "number": 3 }),
            ),
            (
                "क्लिपबोर्ड का पहला आइटम कॉपी करो",
                "clipboard-history",
                json!({ "action": "recopy", "number": 1 }),
            ),
            (
                "bring back my clipboard history",
                "clipboard-history",
                json!({ "action": "restore" }),
            ),
            (
                "clipboard wapas lao",
                "clipboard-history",
                json!({ "action": "restore" }),
            ),
        ] {
            assert_eq!(read(text), Some((id, slots)), "{text}");
        }
        for other in [
            "dismiss the notification",
            "notification settings",
            "allow it",
            "deny access to my camera",
            "open notification settings",
            "open the first file",
            "switch to claude window",
        ] {
            let id = read(other).map(|(id, _)| id);
            assert!(!id.is_some_and(|id| id.starts_with("notch-")), "{other}");
        }
    }
}
