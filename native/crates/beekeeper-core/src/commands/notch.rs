//! The notch's commands: its notifications, its shelf and the AI agents, in English and Hindi or Hinglish. They are the
//! Rust app's own, so the generated registry of the app's commands does not have them, and their answers stay on this PC.

use std::sync::LazyLock;

use fancy_regex::Regex;
use serde_json::{Value, json};

use super::{Context, Found, Input, Matcher};

pub const MATCHERS: &[(&str, Matcher)] = &[
    ("notch-notifications", notifications),
    ("notch-clear-notifications", clear_notifications),
    ("notch-restore-notifications", restore_notifications),
    ("notch-shelf", shelf),
    ("notch-clear-shelf", clear_shelf),
    ("notch-restore-shelf", restore_shelf),
    ("notch-agents", agents),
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

fn clipboard_history(input: &Input, _: &Context) -> Option<Found> {
    found(&CLIPS_CLEAR, input, 0.96, json!({ "action": "clear" })).or_else(|| {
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
        ] {
            assert_eq!(read(text), Some((id, slots)), "{text}");
        }
        for other in [
            "dismiss the notification",
            "notification settings",
            "allow it",
            "deny access to my camera",
        ] {
            let id = read(other).map(|(id, _)| id);
            assert!(!id.is_some_and(|id| id.starts_with("notch-")), "{other}");
        }
    }
}
