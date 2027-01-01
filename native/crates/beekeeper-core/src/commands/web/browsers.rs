//! "Open youtube in brave", "open brave and go to youtube" (`apps-web/browsers.ts`): the browser that a page or a search
//! is asked for in. A question about a browser ("how to clear cache in chrome") keeps its words.

use super::js::{self, patterns};
use crate::commands::words::match_leading_verb;

/// The browser (or search site) that is opened for what follows; the first group is its name.
macro_rules! open_browser {
    () => {
        r"(?:open|go\s+to|launch|start|take\s+me\s+to)\s+(google\s+chrome(?:\s+browser)?|google|bing|(?:chrome|microsoft\s+edge|edge|mozilla\s+firefox|firefox|fire\s+fox|brave)(?:\s+browser)?|(?:(?:the|my)\s+)?browser)\s+(?:and\s+(?:then\s+)?|then\s+)"
    };
}
pub(super) use open_browser;

/// Each browser's names, as they are typed or heard.
macro_rules! names {
    () => {
        r"google\s+chrome|chrome|microsoft\s+edge|edge|mozilla\s+firefox|firefox|fire\s+fox|brave"
    };
}
macro_rules! preposition {
    () => {
        r"(?:in|on|using|with|via|through|inside)"
    };
}
macro_rules! also_other {
    () => {
        r"(?:cache|cookies|javascript|tabs?)"
    };
}
macro_rules! done_to_them {
    () => {
        r"(?:clear(?:ing)?|delet(?:e|ing)|enabl(?:e|ing)|disabl(?:e|ing)|block(?:ing)?|allow(?:ing)?|turn(?:ing)?\s+(?:on|off)|manag(?:e|ing)|view(?:ing)?|see|reset(?:ting)?|remov(?:e|ing)|restor(?:e|ing)|reopen(?:ing)?|stored)"
    };
}

// What is done to tabs, cookies or JavaScript only in a browser ("pin tabs", "export cookies", "inspect javascript"),
// and how many tabs one takes.
macro_rules! browser_deeds {
    () => {
        r"(?:un)?pin(?:n(?:ed|ing))?\b.*\btabs?|tabs?\b.*\b(?:un)?pinn(?:ed|ing)|(?:(?:un)?mut(?:e|ed|ing)|(?:group|sync)(?:ed|ing)?)\b.*\btabs?|(?:ex|im)port(?:ed|ing)?\b.*\b(?:cookies|tabs?)|(?:inspect|debug)(?:g?ing)?\b.*\bjavascript|(?:max(?:imum)?|number|limit)\s+(?:(?:number|limit)\s+)?(?:(?:of|on)\s+)?(?:open\s+)?tabs?|tabs?\s+limit|too\s+many\s+(?:open\s+)?tabs?"
    };
}

patterns! {
    SUFFIX = concat!(
        r"^(.*?\S)\s+", preposition!(), r"\s+(?:(the|my|a)\s+)?(?:(", names!(), r")(\s+browser)?|(browser))$"
    );
    // "in" heard as "and": "open youtube and brave browser". The site opened in that browser does both.
    AND_BROWSER = concat!(r"^(.*?\S)\s+and\s+(?:the\s+)?(", names!(), r")\s+browser$");
    YOUTUBE_THEN = concat!(
        r"^((?:open|go\s+to|launch|take\s+me\s+to)\s+you\s?tube)\s+", preposition!(), r"\s+(?:(?:the|my)\s+)?(",
        names!(), r")(?:\s+browser)?(?=\s+(?:and|then)\s)"
    );
    // "on edge" as a state of mind, not a browser: "why am i on edge".
    ON_EDGE = r"\b(?:feel(?:s|ing)?|felt|am|i'm|is|are|was|be|being|get(?:ting)?|so|very|bit|me|us)\s+on\s+edge$";
    // What a browser does or has, which makes it the topic of a search and not where it is made ("how to clear cache in
    // chrome"); hair and file extensions are no browser's. Cache, cookies, JavaScript and tabs are food, programming
    // and music too: a browser's only with something done to them.
    BROWSER_HELP = concat!(
        r"\b(?:(?:browsing|search)\s+history|(?:clear(?:ing)?|delet(?:e|ing))\s+(?:(?:the|my)\s+)?history|(?<!\b(?:hair|lash|eyelash|nail|file|tape[\s-]in|clip[\s-]in)\s)extensions?|add-?ons?|bookmarks?|incognito|private\s+(?:window|mode|browsing)|pop-?ups?|passwords?|default\s+(?:search|browser)|home\s?page|notifications?|settings|(?:new|closed)\s+tabs?|autofill|dev(?:eloper)?\s?tools|view\s+source|keeps?\s+crashing|not\s+(?:working|loading|opening)|",
        browser_deeds!(), r"|", done_to_them!(), r"\b.*\b", also_other!(), r"|", also_other!(), r"\b.*\b", done_to_them!(), r")\b"
    );
    // A place that is searched, after which a browser is where it is searched ("… on youtube in chrome").
    AT_A_SITE = r"\s(?:on|in)\s+(?:the\s+)?(?:you\s?tube|google|bing|web|internet)$";
    // "open brave and go to …", after `open_browser!`.
    THEN_GO = r"^(?:go\s+to|open|visit|navigate\s+to)\s+(.+)$";
    EDGE_NAME = r"^(?:microsoft\s+)?edge";
    FIRE_FOX = r"fire\s?fox";
    MY_BROWSER = r"^my\s+browser$";
}

const BROWSER_VERBS: [&str; 14] = [
    "open",
    "go to",
    "visit",
    "navigate to",
    "browse to",
    "browse",
    "take me to",
    "head to",
    "load",
    "launch",
    "start",
    "show me",
    "pull up",
    "bring up",
];

/// A browser that is named ("chrome"), or the user's own ("mine"), or none in particular (None).
pub(crate) type Asked = Option<&'static str>;

pub(super) fn browser_named(name: &str) -> Asked {
    if name.contains("chrome") {
        Some("chrome")
    } else if js::test(&EDGE_NAME, name) {
        Some("edge")
    } else if js::test(&FIRE_FOX, name) {
        Some("firefox")
    } else if name.starts_with("brave") {
        Some("brave")
    } else {
        js::test(&MY_BROWSER, name).then_some("mine")
    }
}

/// The words without the browser, and the browser.
pub(super) struct InBrowser {
    pub rest: String,
    pub browser: Asked,
    /// The words say "browser": it is where, whatever the words are about.
    explicit: bool,
}

/// The browser that the words end with: "open youtube in brave browser".
fn split_browser(text: &str) -> Option<InBrowser> {
    let found = js::captures(&SUFFIX, text)?;
    let rest = found[1].unwrap_or_default().to_string();
    let article = found[2];
    if found[5].is_some() {
        let browser = (article == Some("my")).then_some("mine");
        return Some(InBrowser {
            rest,
            browser,
            explicit: true,
        });
    }
    let name = found[3].unwrap_or_default();
    // "on the edge", "with the brave": words of their own, unless they say "browser" or "my".
    let idiom = found[4].is_none()
        && ((matches!(article, Some("the" | "a")) && matches!(name, "edge" | "brave"))
            || js::test(&ON_EDGE, text));
    // "using brave" and "via brave" say where, whatever the words are about.
    let after = text[rest.len()..].trim_start();
    let says_where = after.starts_with("using ") || after.starts_with("via ");
    (!idiom).then(|| InBrowser {
        rest,
        browser: browser_named(name),
        explicit: found[4].is_some() || says_where,
    })
}

/// The browser that a search is asked for in; none where the words ask about a browser.
pub(super) fn search_browser(text: &str) -> Option<InBrowser> {
    let split = split_browser(text)?;
    (split.explicit || js::test(&AT_A_SITE, &split.rest) || !js::test(&BROWSER_HELP, &split.rest))
        .then_some(split)
}

/// "open youtube in brave and search for cats": the words as "open youtube and search for cats", and the browser.
pub(super) fn youtube_in_browser(text: &str) -> Option<InBrowser> {
    let found = js::captures(&YOUTUBE_THEN, text)?;
    let whole = found[0].unwrap_or_default();
    Some(InBrowser {
        rest: format!("{}{}", found[1].unwrap_or_default(), &text[whole.len()..]),
        browser: browser_named(found[2].unwrap_or_default()),
        explicit: false,
    })
}

/// What is to be opened in a browser that is named.
pub(super) struct Opened {
    pub target: String,
    pub browser: Asked,
    pub exact: bool,
}

/// "open youtube in brave", "open brave and go to youtube": what follows the words that open something. `browser_first`
/// matches "open <browser> and …" with the browser as its first group.
pub(super) fn opened_in_browser(text: &str, browser_first: &js::Regex) -> Option<Opened> {
    if let Some(first) = js::captures(browser_first, text) {
        let name = first[1].unwrap_or_default();
        let browser = browser_named(name);
        // "open google and go to …": a search site, not a browser to open it in.
        if browser.is_none() && !name.ends_with("browser") {
            return None;
        }
        let after = &text[first[0].unwrap_or_default().len()..];
        let target = js::captures(&THEN_GO, after)?[1]?.to_string();
        return Some(Opened {
            target,
            browser,
            exact: true,
        });
    }
    let split = split_browser(text).or_else(|| and_browser(text))?;
    let verb = match_leading_verb(&split.rest, &BROWSER_VERBS)?;
    Some(Opened {
        target: verb.rest,
        browser: split.browser,
        exact: verb.exact,
    })
}

fn and_browser(text: &str) -> Option<InBrowser> {
    let found = js::captures(&AND_BROWSER, text)?;
    Some(InBrowser {
        rest: found[1].unwrap_or_default().to_string(),
        browser: browser_named(found[2].unwrap_or_default()),
        explicit: true,
    })
}
