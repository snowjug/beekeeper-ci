//! What the engine reads of a request: the port of `src/shared/assistant/normalize.ts`.

use std::sync::LazyLock;

use fancy_regex::Regex;
use icu_normalizer::ComposingNormalizerBorrowed;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// The text exactly as received.
    pub raw: String,
    /// Lower case, the wake phrase and politeness removed, spaces collapsed, no punctuation at the end.
    pub text: String,
    /// `text` split on spaces.
    pub tokens: Vec<String>,
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern of the normaliser")
}

/// The words that wake, where they still stand before the request. "Wake up" and "bee" are taken off only where
/// punctuation or another wake word follows them, so that "wake up the screen" and "bee movie" stay.
static WAKE_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"^(?:(?:",
        r"(?:(?:hey|ok|okay|hi|hello|yo)[\s,]+)?(?:bee[\s-]?keepers?|jarvis)\b",
        r"|(?:hey|ok|okay|hi|hello|yo)[\s,]+bee\b",
        r"|wake up(?=\s*(?:[,.!?:]|$)|[\s,]+(?:jarvis|bee\b|beekeeper|bee[\s-]keeper))",
        r"|bee(?=\s*[,.!?:])",
        r")[\s,:.!?-]*)+",
    ))
});
static LEADING_FILLERS: LazyLock<[Regex; 5]> = LazyLock::new(|| {
    [
        r"^(?:please|pls|kindly|just|um+|uh+|hmm+|er+|so|well|okay|ok|and)\b[\s,]*",
        r"^(?:can|could|would|will) you(?: please)?\b[\s,]*",
        r"^i(?:'d| would| will| want| need|'ll)(?: like)?(?: you)? to\b[\s,]*",
        r"^i want\b(?= (?:the|a|an|you)\b)[\s,]*",
        r"^(?:go ahead and|try to|let's|let us)\b[\s,]*",
    ]
    .map(regex)
});
/// "said volume to thirty": only for a level, which is changed back as easily; a near miss of "set" starts no timer,
/// alarm or reminder.
static HEARD_SAID: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^said (?=(?:(?:the|my) )?(?:volume|brightness|sound)\b)"));
static TRAILING_FILLERS: LazyLock<Regex> =
    LazyLock::new(|| regex(r"[\s,]*\b(?:please|pls|for me|thanks|thank you|right now)$"));
/// Punctuation at the end, but not the colon of a drive named there ("in d:").
static TRAILING_MARKS: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:[\s?!.,;]|(?<!\b(?:in|on|from|under|of|through|across|inside|within|drive)(?: (?:my|the|your))? [a-z]):)+$",
    )
});

static YOU_TUBE: LazyLock<Regex> = LazyLock::new(|| regex(r"\byou tube\b"));
/// Windows heard "brave browser" as "bray browser". It is repaired only where a browser is opened or closed ("open bray
/// browser", "… and close bray browser"), named as the place ("search cats in bray browser", "open youtube and bray
/// browser") or said alone, so that words to be found ("notes about how to open bray browser") and quoted ones stay as
/// said. The browser heard is the group that took something.
static MISHEARD_BRAVE: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"(?:^|\band |\bthen )(?:(?:also|please|then|now) )*(?:open(?: up)?|launch|start(?: up)?|run|close|quit|exit|kill|minimi[sz]e|maximi[sz]e|restore|focus(?: on)?|show(?: me)?|(?:switch(?: over)?|go(?: back)?) to|bring up|pull up|fire up|boot up|take me to|load) (?:(?:the|my) )?((?:bray|braves) browser)\b(?!\.\w)",
        r"|^(?:search|find|look ?up|google|bing) (?:on|in|using|with) (?:(?:the|my) )?((?:bray|braves) browser)(?= for\b)",
        r"|(?<!\bnote )(?<!\bnotes )\b(?:in|on|using|with|via|through|inside|and) (?:(?:the|my) )?((?:bray|braves) browser)(?=(?: (?:instead|now|again|too))?$| (?:and|then)\b)",
    ))
});
static MISHEARD_BRAVE_ALONE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(?:bray|braves) browser$"));
static QUOTED_SPAN: LazyLock<Regex> = LazyLock::new(|| regex(r#""[^"]*"|(?<!\S)'[^']*'(?=\s|$)"#));

fn repair_brave(text: &str) -> String {
    // What is in quotes is wanted as it was said: x's stand for it, byte for byte.
    let mut masked = text.as_bytes().to_vec();
    for quoted in QUOTED_SPAN.find_iter(text).map_while(Result::ok) {
        masked[quoted.start()..quoted.end()].fill(b'x');
    }
    let masked = String::from_utf8_lossy(&masked);
    let mut repaired = String::with_capacity(text.len());
    let mut last = 0;
    for found in MISHEARD_BRAVE
        .captures_iter(masked.as_ref())
        .map_while(Result::ok)
    {
        if let Some(heard) = (1..=3).find_map(|group| found.get(group)) {
            repaired.push_str(&text[last..heard.start()]);
            repaired.push_str("brave browser");
            last = heard.end();
        }
    }
    repaired.push_str(&text[last..]);
    MISHEARD_BRAVE_ALONE
        .replace(&repaired, "brave browser")
        .into_owned()
}

/// "mute" has been heard as "immute", which is no word: read as "mute" where the request is nothing but it (an "unmute"
/// heard so leaves the sound off, which is said again).
static MISHEARD_MUTE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^immute(?=(?: (?:(?:the|my) )?(?:volume|sound|audio|speakers?|pc|computer|laptop|system))?$)",
    )
});

fn strip(pattern: &Regex, text: &str) -> String {
    pattern.replace(text, "").into_owned()
}

fn collapse(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c == '\u{feff}')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `raw` without the wake phrase and the fillers before a request ("hey beekeeper, um, …"), in the case as written;
/// "can you" stays, as it makes the request a question.
pub fn after_wake(raw: &str) -> &str {
    let mut rest = raw.trim_start();
    'strip: loop {
        let lower = rest.to_lowercase();
        let [fillers, _, to, i_want, go_ahead] = &*LEADING_FILLERS;
        for pattern in [&*WAKE_PREFIX, fillers, to, i_want, go_ahead] {
            if let Ok(Some(found)) = pattern.find(&lower)
                && found.end() > 0
            {
                // The same characters of the words as written: what is stripped lowercases one for one.
                let cut = lower[..found.end()].chars().count();
                rest = rest
                    .char_indices()
                    .nth(cut)
                    .map_or("", |(at, _)| &rest[at..]);
                continue 'strip;
            }
        }
        return rest;
    }
}

pub fn normalize(raw: &str) -> Input {
    let folded: String = ComposingNormalizerBorrowed::new_nfkc()
        .normalize(raw)
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{201b}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            other => other,
        })
        .collect::<String>()
        .to_lowercase();
    // The offline recognizer has no "youtube", and writes the two words.
    let folded = YOU_TUBE.replace_all(&folded, "youtube");
    let mut text = strip(&WAKE_PREFIX, &collapse(&folded));
    for _ in 0..4 {
        let before = text.clone();
        for filler in LEADING_FILLERS.iter() {
            text = strip(filler, &text);
        }
        if text == before {
            break;
        }
    }
    // The offline recognizer may write "said" for the "set" that begins a request.
    text = HEARD_SAID.replace(&text, "set ").into_owned();
    for _ in 0..3 {
        let before = text.clone();
        text = strip(&TRAILING_MARKS, &strip(&TRAILING_FILLERS, &text));
        if text == before {
            break;
        }
    }
    // Nor does the offline recognizer always hear "Brave".
    let text = repair_brave(&collapse(&text));
    let text = MISHEARD_MUTE.replace(&text, "mute").into_owned();
    let tokens = text
        .split(' ')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    Input {
        raw: raw.to_string(),
        text,
        tokens,
    }
}
