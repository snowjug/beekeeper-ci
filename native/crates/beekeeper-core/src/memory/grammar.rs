//! What the user says to the memory, in the few words that it understands (`src/main/memory/grammar.ts`). Read before
//! anything else of a request, so that what is remembered or forgotten goes nowhere but the memory.

use crate::commands::normalize::after_wake;
use crate::commands::web::js::{self, patterns};
use crate::secret::holds_secret;
use crate::text::{as_read, as_shown, js_trim};

/// Why words that begin like a request to remember are not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotUnderstood {
    /// "remember that" and nothing after it.
    Empty,
    /// More than one thing: a second sentence, a "then", something to do besides.
    Compound,
    /// A password, a PIN, a key, a token: never kept.
    Secret,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Remember(String),
    /// "forget that": what was shown last, when that is one thing.
    ForgetThat,
    /// "forget number 2": of the list that was shown last.
    ForgetNumber(u32),
    /// What a button of a card says: the memory and the version that was shown.
    ForgetExact {
        id: String,
        version: u32,
    },
    ForgetAll,
    Show,
    NotUnderstood(NotUnderstood),
}

/// "please", "kindly": how a request to the memory may begin.
macro_rules! polite {
    () => {
        r"(?:(?:please|kindly)[\s,]+)?"
    };
}

const ORDINALS: [&str; 10] = [
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
];

patterns! {
    BLANKS = r"[^\S\r\n]+";
    REMEMBER = concat!(r"(?i)^", polite!(), r"((?:can|could|would|will)\s+you(?:\s+please)?[\s,]+)?remember(?![\w'’])([\s\S]*)$");
    REMEMBER_TAIL = r"(?i)^(?:\s*,?\s*that(?![\w'’])|\s*:)[\s,:]*([\s\S]*)$";
    ENDS_A_QUESTION = r"[\s.!?…]+$";
    ENDS = r"[\s.!…]+$";
    PLEASE = r"(?i)[\s,]*\bplease$";
    SECOND_SENTENCE = r"[.!?]\s+\S";
    // Another request follows: a line, a ";", a "then", or a request after "and" or a comma ("and open it"). Two things
    // that are named are not two requests ("tea and coffee").
    ANOTHER_REQUEST = r"(?i)[\r\n;?]|\bthen\b|(?:\band\b|,)\s+(?:please\s+)?(?:(?:open|launch|google|email|download|install|click|summari[sz]e|remind|schedule)\s+\S|(?:search|find|play|send|write|type|close|delete|run|create|tell|call|save|book|buy|order|read|show)\s+(?:it|this|that|these|those|them|the|my|a|an|me)\b)";
    // A question put as the thing to remember ("can you remember that who is Maya?").
    ASKS_SOMETHING = r"(?i)^(?:who|what|when|where|why|how|which|whose|whom)\s+(?:is|are|was|were|am|do|does|did|can|could|will|would|shall|should|may|might|must|has|have|had)\b";
    FORGET_THAT = concat!(r"(?i)^", polite!(), r"forget\s+(?:that|this)(?:\s+(?:one|item|memory|thing))?[\s.!]*$");
    FORGET_NUMBER = concat!(r"(?i)^", polite!(), r"forget\s+(?:(?:the\s+)?(?:number|item|memory|entry)\s*)?#?\s*(\d{1,3})(?:\s+(?:one|item|memory))?[\s.!]*$");
    FORGET_ORDINAL = concat!(r"(?i)^", polite!(), r"forget\s+the\s+(first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth)(?:\s+(?:one|item|memory|entry))?[\s.!]*$");
    FORGET_ALL = concat!(r"(?i)^", polite!(), r"forget\s+(?:everything|all)(?:\s+of\s+it|\s+(?:that\s+)?you\s+(?:know|remember))?(?:\s+about\s+me)?[\s.!]*$");
    FORGET_EXACT = r"(?i)^forget\s+memory\s+([A-Za-z0-9_-]{8,64})\s+version\s+([1-9]\d{0,6})$";
    SHOW = concat!(r"(?i)^", polite!(), r"(?:what\s+do\s+you\s+(?:remember|know)\s+about\s+me|what\s+do\s+you\s+remember|(?:show|list|tell)\s+(?:me\s+)?(?:what\s+you\s+remember|(?:my|the)\s+memor(?:y|ies)|everything\s+you\s+remember))[\s.!?]*$");
    // "remember" asking for something: first, or after "and", "then" or a comma.
    IMPERATIVE = r"(?i)(?:^|(?:\b(?:and|then|also)\b|[,;.!?])\s*)(?:(?:hey|ok|okay|yo|please|pls|kindly)[\s,]+)*(?:(?:can|could|would|will)\s+(?:you|u|ya)(?:\s+please)?\s+)?(?:i\s+(?:want|need)(?:\s+you)?\s+to\s+)?remember\b";
    REMEMBER_THAT = r"(?i)\bremember\s*(?:that(?![\w'’])|:)";
    JOINED = r"(?i)(?:\b(?:and|then|also)\b|[,;.!?])\s*(?:(?:please|pls|kindly)\s+)?(?:(?:can|could|would|will)\s+(?:you|u|ya)\s+)?remember\b";
    A_REMEMBER = r"(?i)\bremember\b";
}

/// The words of a button that forgets this memory.
pub fn forget_exact_words(id: &str, version: u32) -> String {
    format!("forget memory {id} version {version}")
}

/// What the memory is asked to do by these words, or None when they are no request to it. A wake phrase and fillers
/// before it are passed over.
pub fn parse(text: &str) -> Option<Request> {
    let shown = js::replace_all(&BLANKS, &as_shown(text), " ");
    let shown = after_wake(js_trim(&shown));
    if shown.is_empty() {
        return None;
    }
    // The Turkish I and i are read as I and i: one letter for one, so both have the same stretches.
    let read = shown.replace('\u{130}', "I").replace('\u{131}', "i");
    if let Some(found) = js::captures(&REMEMBER, &read) {
        let rest = found[2].unwrap_or_default();
        let kept = last_chars(shown, rest.chars().count());
        return Some(remember(found[1].is_some(), rest, kept));
    }
    forget(&read).or_else(|| js::test(&SHOW, &read).then_some(Request::Show))
}

/// Words that ask for something to be remembered in a way that `parse` does not take ("mute and remember that …"), or
/// that hold a secret next to "remember": none of them is to be searched, kept in the history or given to a model.
pub fn missed(text: &str) -> Option<NotUnderstood> {
    let read = as_read(after_wake(&as_shown(text)));
    let secret = js::test(&A_REMEMBER, &read) && holds_secret(&read);
    if !(secret || js::test(&IMPERATIVE, &read) || js::test(&REMEMBER_THAT, &read)) {
        return None;
    }
    Some(if js::test(&JOINED, &read) {
        NotUnderstood::Compound
    } else {
        NotUnderstood::Unsupported
    })
}

/// The end of `text` that is `count` characters long.
fn last_chars(text: &str, count: usize) -> &str {
    let skip = text.chars().count().saturating_sub(count);
    text.char_indices()
        .nth(skip)
        .map_or("", |(at, _)| &text[at..])
}

/// `rest` follows "remember"; `shown` is the same stretch as the user wrote it.
fn remember(question: bool, rest: &str, shown: &str) -> Request {
    let refused = |why| Request::NotUnderstood(why);
    let Some(tail) = js::captures(&REMEMBER_TAIL, rest) else {
        return refused(NotUnderstood::Unsupported);
    };
    let payload = tail[1].unwrap_or_default();
    // A question mark at the end is the question that "can you" asked.
    let ends = if question { &ENDS_A_QUESTION } else { &ENDS };
    let said = js::replace_first(ends, payload, "");
    let said = js::replace_first(&PLEASE, &said, "");
    let said = js::replace_first(ends, &said, "");
    if said.is_empty() {
        return refused(NotUnderstood::Empty);
    }
    // A secret is told first: whatever else is wrong with the words comes second.
    if holds_secret(&said) {
        return refused(NotUnderstood::Secret);
    }
    if [&SECOND_SENTENCE, &ANOTHER_REQUEST, &ASKS_SOMETHING]
        .iter()
        .any(|pattern| js::test(pattern, &said))
    {
        return refused(NotUnderstood::Compound);
    }
    // What is kept is the user's words as they are shown, the stretch that the payload was.
    let kept = last_chars(shown, payload.chars().count());
    Request::Remember(kept.chars().take(said.chars().count()).collect())
}

fn forget(read: &str) -> Option<Request> {
    if let Some(exact) = js::captures(&FORGET_EXACT, read) {
        return Some(Request::ForgetExact {
            id: exact[1]?.to_string(),
            version: exact[2]?.parse().ok()?,
        });
    }
    if js::test(&FORGET_THAT, read) {
        return Some(Request::ForgetThat);
    }
    if let Some(number) = js::captures(&FORGET_NUMBER, read).and_then(|found| found[1]) {
        return Some(Request::ForgetNumber(number.parse().ok()?));
    }
    if let Some(ordinal) = js::captures(&FORGET_ORDINAL, read).and_then(|found| found[1]) {
        let at = ORDINALS
            .iter()
            .position(|one| one.eq_ignore_ascii_case(ordinal))?;
        return Some(Request::ForgetNumber(u32::try_from(at + 1).ok()?));
    }
    js::test(&FORGET_ALL, read).then_some(Request::ForgetAll)
}
