//! The memory: "remember that …", "what do you remember", "forget that" (`src/main/memory`), answered as the Electron
//! app answers. What is kept is the user's own words: they reach the memory's cards and nothing else, not the history,
//! the follow-ups or a model's context.

pub mod book;
pub mod grammar;
pub mod typed;

use std::collections::HashSet;

use icu_normalizer::ComposingNormalizerBorrowed;
use icu_properties::CodePointMapData;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
use serde_json::{Value, json};

pub use book::{Book, Item, Keep, Kind, Refusal, Stored};
pub use grammar::{NotUnderstood, Request, forget_exact_words, missed, parse};
use typed::{BROWSER_KEY, canonical_browser, typed_of};
pub use typed::{BrowserPreference, browser_called};

/// How long a list that was shown is what "forget that" and the numbers are about.
const SHOWN_FOR_MS: i64 = 5 * 60_000;
/// How many memories one card lists; the rest are in the settings.
const LISTED: usize = 10;
/// The most memories, and characters of them, that a model is given with a request.
const MOST_FOR_MODEL: usize = 8;
const MOST_CHARS: usize = 1200;
/// Words that say nothing of which memory is meant.
const STOP_WORDS: [&str; 16] = [
    "a", "an", "the", "my", "i", "me", "is", "are", "to", "of", "and", "or", "for", "in", "on",
    "it",
];

/// What a request is answered under, as it is asked: looked at once its turn at the memory has come.
pub struct Asked<'a> {
    pub now: i64,
    /// Settings > Memory.
    pub enabled: bool,
    pub private: bool,
    pub read_only: bool,
    pub new_id: &'a dyn Fn() -> String,
    /// Esc, "stop" or a newer request ended this one.
    pub ended: &'a dyn Fn() -> bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub cards: Vec<Value>,
    /// Never what is remembered: a voice may be a service in the cloud.
    pub speech: String,
}

/// What was shown: the memories in the order seen, each with the version seen.
struct Shown {
    items: Vec<(String, u32)>,
    at: i64,
    /// Changes of the book: a forget, an edit or a change of mode since makes it no longer the user's list.
    changes: u64,
}

/// What one answer says that "that" and the numbers are of: None says nothing of it.
#[derive(Default)]
struct Said {
    listed: Option<Option<Shown>>,
    subject: Option<Option<Shown>>,
}

pub struct Memory {
    pub book: Book,
    /// The numbered list shown last: the numbers of "forget number 2" are its numbers.
    listed: Option<Shown>,
    /// What "forget that" is about: what the last answer named.
    subject: Option<Shown>,
}

struct Words {
    tone: &'static str,
    icon: Option<&'static str>,
    title: &'static str,
    detail: Option<&'static str>,
    speech: Option<&'static str>,
}

const fn words(
    tone: &'static str,
    title: &'static str,
    detail: Option<&'static str>,
    speech: Option<&'static str>,
) -> Words {
    Words {
        tone,
        icon: None,
        title,
        detail,
        speech,
    }
}

const READ_ONLY: Words = Words {
    icon: Some("lock"),
    ..words(
        "warning",
        "Read-only mode is on",
        Some(
            "I can look things up, but I won't change anything on this PC. You can turn read-only mode off in Settings > Guardian.",
        ),
        Some("Read-only mode is on, so I can't do that."),
    )
};
const OFF: Words = words(
    "warning",
    "Memory is off",
    Some("Turn it on in Settings > Memory, and I will remember what you ask me to."),
    Some("Memory is off."),
);
const ALREADY: Words = words(
    "neutral",
    "I already remember that",
    None,
    Some("I already know that."),
);
const FORGOTTEN: Words = words("success", "Forgotten", None, Some("Forgotten."));
const SECRET: Words = words(
    "neutral",
    "I do not keep secrets like that",
    Some("I do not remember passwords, PINs, keys or anything that looks like one."),
    None,
);
const FORGET_ALL: Words = words(
    "neutral",
    "Forgetting everything is done in Settings",
    Some("Open Settings > Memory and choose Forget all. I do not do that from here."),
    None,
);

fn refused(reason: Refusal) -> Words {
    match reason {
        Refusal::Off => OFF,
        Refusal::ReadOnly => READ_ONLY,
        Refusal::Private => words(
            "warning",
            "This is a private session",
            Some("Nothing is remembered or forgotten in a private session."),
            Some("This is a private session, so I did not change my memory."),
        ),
        Refusal::Locked => words(
            "warning",
            "I cannot open my memory",
            Some(
                "It was made for another user of Windows, or on another PC, so I left it alone. You can start fresh in Settings > Memory.",
            ),
            Some("I cannot open my memory."),
        ),
        Refusal::Damaged => words(
            "warning",
            "My memory file is damaged",
            Some("I left it as it is. You can start fresh in Settings > Memory."),
            Some("My memory file is damaged."),
        ),
        Refusal::Unavailable => words(
            "warning",
            "I cannot reach my memory right now",
            Some("Another program may be using the file. Try again in a moment."),
            Some("I cannot reach my memory right now."),
        ),
        Refusal::Unsupported => words(
            "neutral",
            "Memory isn't here on this system yet",
            None,
            None,
        ),
        Refusal::Full => words(
            "warning",
            "My memory is full",
            Some("Forget something first, in Settings > Memory."),
            Some("My memory is full."),
        ),
        Refusal::Invalid => words(
            "warning",
            "That is too long to remember",
            Some("Keep it to one sentence of 300 characters at most."),
            Some("That is too long for me to remember."),
        ),
        Refusal::Secret => SECRET,
        Refusal::NotFound => words(
            "neutral",
            "Already forgotten",
            None,
            Some("That is already forgotten."),
        ),
        Refusal::Stale => words(
            "neutral",
            "That has changed",
            Some("It was edited after I showed it. Ask me what I remember to see it again."),
            Some("That has changed since I showed it."),
        ),
        Refusal::Held => words(
            "warning",
            "I already have one like that",
            Some(
                "Something was kept for it at the same time. Ask me what I remember, and tell me again if you still want it.",
            ),
            Some("I already have one like that."),
        ),
        Refusal::WriteFailed => words(
            "warning",
            "I could not save that",
            Some("Nothing was changed."),
            Some("I could not save that."),
        ),
    }
}

fn not_understood(why: NotUnderstood) -> Words {
    match why {
        NotUnderstood::Empty => words(
            "neutral",
            "What should I remember?",
            Some("Say \"remember that\" and then one thing."),
            None,
        ),
        NotUnderstood::Compound => words(
            "neutral",
            "One thing at a time",
            Some(
                "Say \"remember that\" and one sentence, on its own, and ask me the rest separately.",
            ),
            None,
        ),
        NotUnderstood::Secret => SECRET,
        NotUnderstood::Unsupported => words(
            "neutral",
            "Say it like this",
            Some("To teach me something, say \"remember that\" and then what to remember."),
            None,
        ),
    }
}

/// Kept nowhere: for what needs a memory and is given none.
struct Nowhere;

impl Keep for Nowhere {
    fn load(&mut self) -> Stored {
        Stored::Absent
    }
    fn save(&mut self, _file: &[u8]) -> bool {
        false
    }
    fn set_aside(&mut self) -> bool {
        false
    }
}

impl Default for Memory {
    fn default() -> Self {
        Self::new(Box::new(Nowhere))
    }
}

impl Memory {
    pub fn new(keep: Box<dyn Keep>) -> Self {
        Self {
            book: Book::new(keep),
            listed: None,
            subject: None,
        }
    }

    /// What was shown is no longer what "that" and the numbers are of: a private session began or ended, or the memory
    /// was switched on or off. The app says so, since no request may look at the memory in between.
    pub fn forget_shown(&mut self) {
        self.listed = None;
        self.subject = None;
    }

    /// The answer, or None when it is not the memory's to give: "forget that" with nothing of it shown is left to what
    /// dismisses the bar. A request that was ended while it waited changes nothing and says nothing, and one that ends
    /// after its change is not what "that" or a number may mean.
    pub fn answer(&mut self, request: &Request, asked: &Asked) -> Option<Answer> {
        if (asked.ended)() {
            return Some(Answer::default());
        }
        let mut said = Said::default();
        let answer = self.dispatch(request, asked, &mut said);
        if (asked.ended)() {
            return Some(Answer::default());
        }
        if let Some(listed) = said.listed {
            self.listed = listed;
        }
        // "That" is about what the last answer named, and nothing else: one that named nothing leaves it about nothing.
        match said.subject {
            Some(subject) => self.subject = subject,
            None if *request != Request::ForgetThat => {
                self.subject = Some(self.shown(Vec::new(), asked));
            }
            None => {}
        }
        answer
    }

    /// What the memory says of the browser, while it is on; a private session may read it.
    pub fn browser(&mut self, enabled: bool) -> BrowserPreference {
        if !enabled {
            return BrowserPreference::Off;
        }
        self.book
            .items()
            .map_or(BrowserPreference::Unavailable, typed::preferred)
    }

    /// What a model is given with `words` (`recall.ts`, `consent.ts`): the memories that share words with them, one line
    /// each, while the memory is on; a model off this PC only with "Use my memories … in the cloud".
    pub fn for_model(&mut self, words: &str, settings: &Value, local: bool) -> Vec<String> {
        let memory = &settings["memory"];
        if memory["enabled"] != true || !(local || memory["useWithCloud"] == true) {
            return Vec::new();
        }
        self.book
            .items()
            .map(|items| recall(items, words))
            .unwrap_or_default()
    }

    fn dispatch(&mut self, request: &Request, asked: &Asked, said: &mut Said) -> Option<Answer> {
        match request {
            Request::ForgetThat => return self.forget_that(asked, said),
            Request::ForgetAll => return Some(say(asked, &FORGET_ALL)),
            _ if !asked.enabled => return Some(say(asked, &OFF)),
            _ => {}
        }
        Some(match request {
            Request::Remember(text) => self.remember(text, asked, said),
            Request::Show => self.show(asked, said),
            Request::ForgetNumber(number) => self.forget_number(*number, asked, said),
            Request::ForgetExact { .. } if asked.read_only => say(asked, &READ_ONLY),
            Request::ForgetExact { id, version } => self.forget(id, *version, asked, said),
            Request::NotUnderstood(why) => say(asked, &not_understood(*why)),
            Request::ForgetThat | Request::ForgetAll => return None,
        })
    }

    fn remember(&mut self, text: &str, asked: &Asked, said: &mut Said) -> Answer {
        if asked.read_only {
            return say(asked, &READ_ONLY);
        }
        // Said before anything of the memory is looked at: a private session keeps nothing.
        if asked.private {
            return say(asked, &refused(Refusal::Private));
        }
        let typed = typed_of(text);
        if let Some((_, browser)) = &typed
            && let Some(answer) = self.held_browser(browser, asked, said)
        {
            return answer;
        }
        // At least the 8 characters that an id has.
        let id = format!("m-{:012x}-{}", asked.now, (asked.new_id)());
        let kind = if typed.is_some() {
            Kind::Preference
        } else {
            Kind::Fact
        };
        let pair = typed.as_ref().map(|(key, value)| (*key, value.as_str()));
        let mode = (asked.enabled, asked.private);
        // Read first: a stop that came while it was read writes nothing. What follows is only the save.
        if asked.enabled
            && let Err(reason) = self.book.items()
        {
            return say(asked, &refused(reason));
        }
        if (asked.ended)() {
            return Answer::default();
        }
        match self.book.remember(text, kind, pair, id, asked.now, mode) {
            Ok(item) => {
                said.subject = Some(Some(self.shown(vec![(item.id.clone(), 1)], asked)));
                let card = status(
                    asked,
                    "success",
                    "check",
                    "Remembered",
                    Some(&item.text),
                    vec![forget_button(&item.id, item.version, "Forget it")],
                );
                Answer {
                    cards: vec![card],
                    speech: "Remembered.".into(),
                }
            }
            Err(reason) => say(asked, &refused(reason)),
        }
    }

    /// A browser that is kept already: the same one is said to be known, another one is offered for forgetting.
    fn held_browser(&mut self, browser: &str, asked: &Asked, said: &mut Said) -> Option<Answer> {
        let items = self.book.items().ok()?;
        let held = items.iter().filter(|item| {
            item.key.as_deref() == Some(BROWSER_KEY)
                && item.value.as_deref().and_then(canonical_browser).is_some()
        });
        let same = held
            .clone()
            .find(|item| item.value.as_deref().and_then(canonical_browser) == Some(browser));
        let (item, same) = match same {
            Some(item) => (item.clone(), true),
            None => (held.clone().next()?.clone(), false),
        };
        said.subject = Some(Some(
            self.shown(vec![(item.id.clone(), item.version)], asked),
        ));
        if same {
            return Some(say(asked, &ALREADY));
        }
        let card = status(
            asked,
            "warning",
            "warning",
            "I remember a different browser",
            Some(&format!(
                "You told me \"{}\". Forget that first, and then tell me again.",
                item.text
            )),
            vec![forget_button(&item.id, item.version, "Forget it")],
        );
        Some(Answer {
            cards: vec![card],
            speech: "I remember a different browser. Forget that one first.".into(),
        })
    }

    fn show(&mut self, asked: &Asked, said: &mut Said) -> Answer {
        let items = match self.book.items() {
            Ok(items) => newest_first(items),
            Err(reason) => return say(asked, &refused(reason)),
        };
        if items.is_empty() {
            said.listed = Some(None);
            said.subject = Some(None);
            return say(
                asked,
                &words(
                    "neutral",
                    "I do not remember anything yet",
                    Some("Say \"remember that\" and then what to remember."),
                    None,
                ),
            );
        }
        let listed: Vec<Item> = items.iter().take(LISTED).cloned().collect();
        let seen = || {
            listed
                .iter()
                .map(|item| (item.id.clone(), item.version))
                .collect()
        };
        said.listed = Some(Some(self.shown(seen(), asked)));
        said.subject = Some(Some(self.shown(seen(), asked)));
        let more = items.len() - listed.len();
        let footer = (more > 0).then(|| format!("{more} more in Settings > Memory."));
        let card = list(
            asked,
            "What I remember",
            &listed,
            footer.as_deref(),
            Vec::new(),
        );
        let noun = if items.len() == 1 { "thing" } else { "things" };
        Answer {
            cards: vec![card],
            speech: format!("I remember {} {noun}.", items.len()),
        }
    }

    fn forget_that(&mut self, asked: &Asked, said: &mut Said) -> Option<Answer> {
        let changes = self.book.changes(asked.enabled, asked.private);
        self.subject = self
            .subject
            .take()
            .filter(|shown| shown.good(asked.now, changes));
        let shown = self
            .subject
            .as_ref()
            .filter(|shown| !shown.items.is_empty())?;
        if asked.read_only {
            return Some(say(asked, &READ_ONLY));
        }
        if shown.items.len() > 1 {
            let items = shown.items.clone();
            return Some(self.which(&items, asked, said));
        }
        let (id, version) = shown.items[0].clone();
        Some(self.forget(&id, version, asked, said))
    }

    fn forget_number(&mut self, number: u32, asked: &Asked, said: &mut Said) -> Answer {
        if asked.read_only {
            return say(asked, &READ_ONLY);
        }
        let changes = self.book.changes(asked.enabled, asked.private);
        self.listed = self
            .listed
            .take()
            .filter(|shown| shown.good(asked.now, changes));
        let Some(shown) = &self.listed else {
            return say(
                asked,
                &words(
                    "neutral",
                    "Which one?",
                    Some(
                        "Ask me \"what do you remember\", and then say \"forget number\" and its number.",
                    ),
                    Some(
                        "Ask me what I remember first, and then say forget number, and its number.",
                    ),
                ),
            );
        };
        let chosen = usize::try_from(number)
            .ok()
            .and_then(|number| number.checked_sub(1))
            .and_then(|at| shown.items.get(at).cloned());
        match chosen {
            Some((id, version)) => self.forget(&id, version, asked, said),
            None => {
                let count = shown.items.len();
                let card = status(
                    asked,
                    "neutral",
                    "info",
                    &format!("There is no number {number}"),
                    Some(&format!("The list has {count}.")),
                    Vec::new(),
                );
                Answer {
                    cards: vec![card],
                    speech: format!("There is no number {number}."),
                }
            }
        }
    }

    fn forget(&mut self, id: &str, version: u32, asked: &Asked, said: &mut Said) -> Answer {
        // Read first, as for keeping one: a stop that came meanwhile deletes nothing.
        let read = self.book.items().map(|_| ());
        if (asked.ended)() {
            return Answer::default();
        }
        let result = read.and_then(|()| self.book.forget(id, version, asked.private));
        // What was shown is not what the numbers or "that" mean any more.
        said.listed = Some(None);
        said.subject = Some(None);
        match result {
            Ok(()) => say(asked, &FORGOTTEN),
            Err(Refusal::WriteFailed) => say(
                asked,
                &words(
                    "warning",
                    "I could not forget that",
                    Some("Nothing was changed."),
                    Some("I could not forget that."),
                ),
            ),
            Err(reason) => say(asked, &refused(reason)),
        }
    }

    /// Asks which of the memories that were shown is meant, listing them again as they were.
    fn which(&mut self, shown: &[(String, u32)], asked: &Asked, said: &mut Said) -> Answer {
        let items = self.book.items().unwrap_or_default();
        let listed: Vec<Item> = shown
            .iter()
            .filter_map(|(id, _)| items.iter().find(|item| item.id == *id).cloned())
            .collect();
        if listed.len() != shown.len() {
            said.listed = Some(None);
            said.subject = Some(None);
            return say(
                asked,
                &words(
                    "neutral",
                    "That has changed",
                    Some("Ask me what I remember to see it again."),
                    Some("That has changed since I showed it."),
                ),
            );
        }
        let actions = listed
            .iter()
            .enumerate()
            .map(|(at, item)| forget_button(&item.id, item.version, &format!("Forget {}", at + 1)))
            .collect();
        let footer = "Say \"forget number\" and its number.";
        let card = list(asked, "Which one?", &listed, Some(footer), actions);
        Answer {
            cards: vec![card],
            speech: "Which one should I forget? Say forget number, and its number.".into(),
        }
    }

    fn shown(&mut self, items: Vec<(String, u32)>, asked: &Asked) -> Shown {
        Shown {
            items,
            at: asked.now,
            changes: self.book.changes(asked.enabled, asked.private),
        }
    }
}

impl Shown {
    fn good(&self, now: i64, changes: u64) -> bool {
        now - self.at <= SHOWN_FOR_MS && self.changes == changes
    }
}

/// The words of a text, in one form, for telling which memories are about them.
fn words_in(text: &str) -> Vec<String> {
    let categories = CodePointMapData::<GeneralCategory>::new();
    let part = |c: char| {
        let category = categories.get(c);
        GeneralCategoryGroup::Letter.contains(category)
            || GeneralCategoryGroup::Mark.contains(category)
            || GeneralCategoryGroup::Number.contains(category)
    };
    ComposingNormalizerBorrowed::new_nfkc()
        .normalize(text)
        .to_lowercase()
        .split(|c| !part(c))
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// The memories that share words with the request, the best first, as many as a model is given (`recall.ts`).
fn recall(items: &[Item], words: &str) -> Vec<String> {
    // Two letters at least (one character beyond the first plane is no word).
    let all: HashSet<String> = words_in(words)
        .into_iter()
        .filter(|word| word.encode_utf16().count() > 2 || word.chars().count() == 2)
        .collect();
    let counted: HashSet<&str> = all
        .iter()
        .map(String::as_str)
        .filter(|word| !STOP_WORDS.contains(word))
        .collect();
    if counted.is_empty() {
        return Vec::new();
    }
    let mut ranked: Vec<(usize, &Item)> = items
        .iter()
        .filter_map(|item| {
            let keyed = item
                .key
                .as_deref()
                .is_some_and(|key| key.split('_').all(|word| all.contains(word)));
            let shared: HashSet<String> = words_in(&item.text)
                .into_iter()
                .filter(|word| counted.contains(word.as_str()))
                .collect();
            let score = if keyed { 6 } else { 0 } + 2 * shared.len().min(3);
            (score >= 2).then_some((score, item))
        })
        .collect();
    ranked.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.id.cmp(&y.id)));
    let mut given = Vec::new();
    let mut characters = 0;
    for (_, item) in ranked {
        let length = item.text.encode_utf16().count();
        if given.len() >= MOST_FOR_MODEL || length > MOST_CHARS {
            continue;
        }
        if characters + length > MOST_CHARS {
            break;
        }
        characters += length;
        // Nothing in it looks like the end of the block that it is put in.
        let line = item
            .text
            .replace(['<', '˂', '❬', '❮', '❰', '⟨', '⟪', '〈'], "&lt;")
            .replace(['>', '˃', '❭', '❯', '❱', '⟩', '⟫', '〉'], "&gt;");
        given.push(line);
    }
    given
}

/// The most recently made first; of two made at once, the later kept first.
fn newest_first(items: &[Item]) -> Vec<Item> {
    let mut ordered: Vec<(usize, &Item)> = items.iter().enumerate().collect();
    ordered.sort_by(|(a_at, a), (b_at, b)| b.created_at.cmp(&a.created_at).then(b_at.cmp(a_at)));
    ordered.into_iter().map(|(_, item)| item.clone()).collect()
}

fn say(asked: &Asked, words: &Words) -> Answer {
    let icon = words.icon.unwrap_or(match words.tone {
        "success" => "check",
        "warning" => "warning",
        _ => "info",
    });
    let card = status(
        asked,
        words.tone,
        icon,
        words.title,
        words.detail,
        Vec::new(),
    );
    Answer {
        cards: vec![card],
        speech: words
            .speech
            .map_or_else(|| format!("{}.", words.title), str::to_string),
    }
}

fn status(
    asked: &Asked,
    tone: &str,
    icon: &str,
    title: &str,
    detail: Option<&str>,
    actions: Vec<Value>,
) -> Value {
    let mut card = json!({
        "kind": "status",
        "id": (asked.new_id)(),
        "createdAt": asked.now,
        "tone": tone,
        "icon": icon,
        "title": title,
    });
    if let Some(detail) = detail {
        card["detail"] = detail.into();
    }
    if !actions.is_empty() {
        card["actions"] = actions.into();
    }
    card
}

fn list(
    asked: &Asked,
    title: &str,
    items: &[Item],
    footer: Option<&str>,
    actions: Vec<Value>,
) -> Value {
    let lines: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(at, item)| format!("{}. {}", at + 1, plain_markdown(&item.text)))
        .collect();
    let mut markdown = lines.join("\n");
    if let Some(footer) = footer {
        markdown = format!("{markdown}\n\n{footer}");
    }
    let mut card = json!({
        "kind": "text",
        "id": (asked.new_id)(),
        "createdAt": asked.now,
        "title": title,
        "markdown": markdown,
    });
    if !actions.is_empty() {
        card["actions"] = actions.into();
    }
    card
}

fn plain_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\`*_{}[]()#+-.!|<>~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Names the memory and the version that was shown, so that a button pressed late forgets that one and no other.
fn forget_button(id: &str, version: u32, label: &str) -> Value {
    json!({ "type": "command", "label": label, "text": forget_exact_words(id, version) })
}
