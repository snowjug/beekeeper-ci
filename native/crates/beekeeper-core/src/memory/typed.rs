//! The one memory that code reads: the user's browser (`src/main/memory/typed.ts`), from a plain statement of it.

use crate::commands::web::js::{self, patterns};
use crate::text::{as_read, js_trim};

pub const BROWSER_KEY: &str = "default_browser";

/// Each browser with the names that it is called.
const BROWSERS: [(&str, &str); 7] = [
    ("Edge", "microsoft edge|ms edge|edge"),
    ("Chrome", "google chrome|chrome"),
    ("Firefox", "mozilla firefox|firefox"),
    ("Brave", "brave"),
    // Opera and Opera GX are two apps: neither is the other.
    ("Opera GX", "opera gx"),
    ("Opera", "opera"),
    ("Vivaldi", "vivaldi"),
];

macro_rules! any_browser {
    () => {
        "(microsoft edge|ms edge|edge|google chrome|chrome|mozilla firefox|firefox|brave|opera gx|opera|vivaldi)"
    };
}
macro_rules! my_browser {
    () => {
        "my (?:default |main |favou?rite |preferred )?(?:web )?browser"
    };
}
macro_rules! as_my_browser {
    () => {
        "(?: (?:as|for) my (?:default |main )?(?:web )?browser)?"
    };
}

patterns! {
    IS_THE = concat!("^", my_browser!(), " is (?:the )?", any_browser!(), "$");
    NAMED_FIRST = concat!("^", any_browser!(), " is ", my_browser!(), "$");
    PREFER = concat!("^(?:i )?prefer ", any_browser!(), as_my_browser!(), "$");
    USE_AS = concat!("^(?:please )?use ", any_browser!(), " as my (?:default |main )?(?:web )?browser$");
    I_USE_AS = concat!("^i (?:always |usually )?use ", any_browser!(), " as my (?:default |main )?(?:web )?browser$");
}

/// The name that is kept for a browser called so, or None when it is not one that is known.
pub fn canonical_browser(called: &str) -> Option<&'static str> {
    let plain = plain(called);
    BROWSERS
        .iter()
        .find(|(_, names)| names.split('|').any(|name| name == plain))
        .map(|(kept, _)| *kept)
}

fn plain(words: &str) -> String {
    js_trim(&js::single_spaces(&as_read(words))).to_lowercase()
}

/// The key and value that a statement gives, or None: it is kept as words and no code reads it.
pub fn typed_of(said: &str) -> Option<(&'static str, String)> {
    let plain = plain(said);
    let plain = plain.trim_end_matches(|c: char| js::is_space(c) || c == '.' || c == '!');
    [&IS_THE, &NAMED_FIRST, &PREFER, &USE_AS, &I_USE_AS]
        .iter()
        .find_map(|statement| {
            let named = js::captures(statement, plain)?[1]?;
            canonical_browser(named).map(|browser| (BROWSER_KEY, browser.to_string()))
        })
}
