//! Web searches and websites (`commands/apps-web`, `commands/fallback.ts`).

use serde_json::{Value, json};

use super::open::unvetted;
use super::{Browser, Outcome, Run, scheduled, steps, vetted};
use crate::commands::this_pc;
use crate::memory::BrowserPreference;
use crate::secret::holds_value;

/// Keeps the encoded URL well below the 2048 character limit, even for non-Latin text.
const MAX_QUERY: usize = 200;
const MAX_SPOKEN: usize = 80;

/// JavaScript's `encodeURIComponent`.
pub(crate) fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The first `limit` UTF-16 units, as JavaScript's `slice`, without halving a character.
pub(super) fn head(text: &str, limit: usize) -> &str {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        units += c.len_utf16();
        if units > limit {
            return &text[..at];
        }
    }
    text
}

/// A long query is not read out in full.
fn spoken(text: &str) -> String {
    let start = head(text, MAX_SPOKEN);
    if start.len() < text.len() {
        format!("{start}…")
    } else {
        start.to_string()
    }
}

fn search_card(
    run: &Run,
    engine: &str,
    query: &str,
    url: &str,
    copy: Option<&str>,
    browser: Option<Browser>,
) -> Value {
    let mut fields = json!({
        "engine": engine,
        "query": query,
        "url": url,
        "openUrl": url,
        "copyText": copy,
    });
    if let Some(browser) = browser {
        fields["openIn"] = browser.id().into();
    }
    run.card("search", fields)
}

fn searched(card: Value, say: String) -> Outcome {
    Outcome {
        cards: vec![card],
        speech: Some(say),
        auto_close_ms: Some(3000),
        ..Outcome::default()
    }
}

/// The browser that a request names, and how it is told. "My browser" is the one that the memory says: it is shown,
/// never said, as what is remembered stays on this PC.
struct Named {
    browser: Option<Browser>,
    /// " in Brave" on a card, " in your browser" as it is spoken of the user's own.
    shown: String,
    said: String,
    mine: bool,
}

/// The browser that the request names; the answer to give instead when the memory cannot tell which "my browser" is.
fn browser_of(slots: &Value, run: &Run) -> Result<Named, Outcome> {
    if slots["browser"] != "mine" {
        let browser = slots["browser"].as_str().and_then(Browser::named);
        let shown = in_named(browser);
        return Ok(Named {
            browser,
            said: shown.clone(),
            shown,
            mine: false,
        });
    }
    let why = match super::lock(run.memory).browser(run.memory_on) {
        BrowserPreference::Known(name) => match Browser::named(&name.to_ascii_lowercase()) {
            Some(browser) => {
                return Ok(Named {
                    browser: Some(browser),
                    shown: in_named(Some(browser)),
                    said: " in your browser".to_string(),
                    mine: true,
                });
            }
            None => "I can open pages only in Brave, Chrome, Edge or Firefox.",
        },
        BrowserPreference::Conflict(_) => "I remember more than one browser. Say which one.",
        BrowserPreference::Off => "Memory is off, so I do not know your browser.",
        BrowserPreference::Unavailable => "I cannot read my memory, so I do not know your browser.",
        BrowserPreference::Unknown => {
            "I do not know your browser yet. Say \"remember that my browser is Edge\"."
        }
    };
    let card = run.status("warning", "web", "Nothing was opened", Some(why));
    Err(Outcome {
        cards: vec![card],
        speech: Some(why.to_string()),
        pin: true,
        ..Outcome::default()
    })
}

/// " in Brave" after what is said of a request that names a browser.
fn in_named(browser: Option<Browser>) -> String {
    browser.map_or_else(String::new, |browser| format!(" in {}", browser.title()))
}

/// The default browser as a model's step is held to it: its program, or that none could be told.
pub(super) fn browser_identity(program: Option<&str>) -> String {
    format!("browser:{}", program.unwrap_or_default())
}

/// Whether the default browser, which opens `url`, is still the one that a model's step was judged by; the user's own
/// words may open any.
pub(super) fn same_default(slots: &Value, url: &str, run: &Run) -> bool {
    slots.get("vetted").is_none()
        || vetted(
            slots,
            &browser_identity(run.platform.default_browser(url).as_deref()),
        )
}

/// Opens the address in the browser that was named, or in the default one.
fn open(run: &Run, browser: Option<Browser>, url: &str) -> bool {
    match browser {
        Some(browser) => run.platform.open_in(browser, url),
        None => run.platform.open_url(url),
    }
}

fn not_opened(run: &Run, named: &Named) -> Outcome {
    let Some(browser) = named.browser else {
        return run.browser_failure();
    };
    // Switched on while the browser was looked for: it was not started.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let title = format!("I couldn't open {}", browser.title());
    let said = if named.mine {
        "Sorry, I couldn't open your browser.".to_string()
    } else {
        format!("Sorry, {title}.")
    };
    Outcome {
        cards: vec![run.status("error", "web", &title, Some("Is it installed?"))],
        speech: Some(said),
        ..Outcome::default()
    }
}

/// Opens the results, or shows what would have been searched and that the browser did not start.
fn search_for(
    run: &Run,
    slots: &Value,
    engine: &str,
    query: &str,
    url: &str,
    named: &Named,
    say: String,
) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    if named.browser.is_none() && !same_default(slots, url, run) {
        return unvetted(run);
    }
    let opened = open(run, named.browser, url);
    // A browser that did not open is not tried again by the card's "Open in browser".
    let browser = named.browser.filter(|_| opened);
    let card = search_card(run, engine, query, url, Some(query), browser);
    if opened {
        return searched(card, say);
    }
    let failure = not_opened(run, named);
    let mut cards = vec![card];
    cards.extend(failure.cards);
    Outcome { cards, ..failure }
}

const GOOGLE: &str = "https://www.google.com/search?q=";
const BING: &str = "https://www.bing.com/search?q=";

/// Whether the words ask for Bing, which the app's parser takes when none is named.
fn asks_bing(text: &str) -> bool {
    // "plumbing" and "climbing" do not: only the name as a word of its own.
    text.split(|c: char| c.is_whitespace() || c.is_ascii_punctuation() || c == '।')
        .any(|word| word.eq_ignore_ascii_case("bing") || word == "बिंग")
}

pub(super) fn search(slots: &Value, text: &str, run: &Run) -> Outcome {
    let query = slots["query"].as_str().unwrap_or_default();
    // A spoken search opens Google, in Chrome where it is installed (the owner, 2 January); a model's step goes where
    // it was judged to go.
    let spoken_by_him = run.context.heard && slots.get("vetted").is_none();
    let google = slots["engine"] == "google" || spoken_by_him && !asks_bing(text);
    let (engine, label, base) = if google {
        ("google", "Google", GOOGLE)
    } else {
        ("bing", "Bing", BING)
    };
    let url = format!("{base}{}", encode_component(query));
    let mut named = match browser_of(slots, run) {
        Ok(named) => named,
        Err(unknown) => return unknown,
    };
    let say = format!("Searching {label} for {}{}.", spoken(query), named.said);
    if spoken_by_him && named.browser.is_none() && run.platform.has_browser(Browser::Chrome) {
        named.browser = Some(Browser::Chrome);
    }
    kept_if_mine(
        search_for(run, slots, engine, query, &url, &named, say),
        &named,
    )
}

/// What the memory says of the browser, which the cards name, stays on this PC.
fn kept_if_mine(outcome: Outcome, named: &Named) -> Outcome {
    Outcome {
        keeps_here: outcome.keeps_here || named.mine,
        ..outcome
    }
}

pub(super) fn youtube(slots: &Value, run: &Run) -> Outcome {
    let query = slots["query"].as_str().unwrap_or_default();
    let url = format!(
        "https://www.youtube.com/results?search_query={}",
        encode_component(query)
    );
    let named = match browser_of(slots, run) {
        Ok(named) => named,
        Err(unknown) => return unknown,
    };
    let say = format!("Searching YouTube for {}{}.", spoken(query), named.said);
    kept_if_mine(
        search_for(run, slots, "youtube", query, &url, &named, say),
        &named,
    )
}

pub(super) fn open_website(slots: &Value, run: &Run) -> Outcome {
    let url = slots["url"].as_str().unwrap_or_default();
    let host = slots["host"].as_str().unwrap_or_default();
    let web = url.starts_with("https://") || url.starts_with("http://");
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let named = match browser_of(slots, run) {
        Ok(named) => named,
        Err(unknown) => return unknown,
    };
    if named.browser.is_none() && web && !same_default(slots, url, run) {
        return unvetted(run);
    }
    if !web || !open(run, named.browser, url) {
        return kept_if_mine(not_opened(run, &named), &named);
    }
    let title = format!("Opening {host}{}", named.shown);
    let mut fields = json!({
        "tone": "success",
        "icon": "web",
        "title": title,
        "detail": url,
        "copyText": url,
        "openUrl": url,
    });
    if let Some(browser) = named.browser {
        fields["openIn"] = browser.id().into();
    }
    let card = run.card("status", fields);
    let opened = Outcome {
        cards: vec![card],
        speech: Some(format!("Opening {host}{}.", named.said)),
        auto_close_ms: Some(1500),
        ..Outcome::default()
    };
    kept_if_mine(opened, &named)
}

/// A card that says why nothing was searched.
fn kept_back(title: &str, detail: &str, run: &Run) -> Outcome {
    Outcome {
        cards: vec![run.status("warning", "search", title, Some(detail))],
        speech: Some(format!("{title}. {detail}")),
        ..Outcome::default()
    }
}

fn refusal(text: &str, run: &Run) -> Outcome {
    let (title, detail) = if text.is_empty() {
        ("I didn't catch that", "Try saying or typing it again.")
    } else {
        (
            "That asks about your own PC",
            "I did not send it to the web. Say “search everything for …”.",
        )
    };
    kept_back(title, detail, run)
}

/// What becomes of a request that no command read: a typed one is searched on the web; a spoken one only shows the words
/// that were heard, with a button that searches (a television that woke Beekeeper must not open a browser).
pub(super) fn fallback(query: &str, run: &Run) -> Outcome {
    // "stop the alarm" once it has rung: it is answered, and goes to no search.
    if let Some(rung) = scheduled::rung_alarm(query, run) {
        return rung;
    }
    let words = query.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = head(&words, MAX_QUERY);
    if holds_value(query) {
        return kept_back(
            "That has a password or key in it",
            "I did not send it to the web or to a model off this PC.",
            run,
        );
    }
    if text.is_empty() || this_pc::keeps_said(query) {
        return refusal(text, run);
    }
    // The words would leave for a search engine, if only by a click: not in read-only mode, and never while questions stay
    // on this PC, since the user asked for an answer and not for a search.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    if run.local_only {
        let (title, detail, said) = if run.model_here {
            (
                "Kept on this PC",
                "Say “search …” to search the web.",
                "I did not search the web.",
            )
        } else {
            (
                "Keep questions on this PC is on",
                "No model on this PC can answer that, and I will not search the web with your words. Set up a model on this PC in Settings > AI, or turn \"Keep questions on this PC\" off.",
                "No model on this PC can answer that, so I did not search the web.",
            )
        };
        return Outcome {
            cards: vec![run.status("warning", "lock", title, Some(detail))],
            speech: Some(said.into()),
            ..Outcome::default()
        };
    }
    let base = if run.context.heard { GOOGLE } else { BING };
    let url = format!("{base}{}", encode_component(text));
    if run.context.heard {
        let card = run.card(
            "status",
            json!({
                "tone": "neutral",
                "icon": "search",
                "title": format!("“{text}”"),
                "actions": [{ "type": "url", "label": "Search", "url": url }],
            }),
        );
        return Outcome {
            cards: vec![card],
            ..Outcome::default()
        };
    }
    if let Some(outcome) = steps::search_only(query, run) {
        return outcome;
    }
    if !run.platform.open_url(&url) {
        return run.browser_failure();
    }
    let card = search_card(run, "web", text, &url, None, None);
    searched(card, format!("Searching the web for {}", spoken(text)))
}
