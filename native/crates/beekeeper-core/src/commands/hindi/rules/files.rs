//! Rules for the files of this PC (`rules/files.ts`): finding them ("meri budget wali file dhundo") and picking one of
//! what a search showed ("pehli wali kholo").

use super::super::pipeline::Tok;
use super::super::script::{RawKind, light_key};
use super::super::utterance::{NOISE, Utterance};
use super::common::among;

/// Words and their English: what one of the words says.
type Table = &'static [(&'static str, &'static str)];

/// The nouns that name a file or a folder.
const NOUNS: Table = &[
    ("file", "file फाइल फ़ाइल"),
    ("files", "files फाइलें फ़ाइलें फाइलों फ़ाइलों"),
    ("folder", "folder फोल्डर फ़ोल्डर"),
    ("folders", "folders"),
    ("pdf", "pdf पीडीएफ"),
    ("pdfs", "pdfs"),
    ("document", "document डॉक्यूमेंट दस्तावेज़"),
    ("documents", "documents डॉक्यूमेंट्स"),
    ("photo", "photo फोटो फ़ोटो तस्वीर"),
    ("photos", "photos तस्वीरें"),
    ("picture", "picture"),
    ("pictures", "pictures पिक्चर्स"),
    ("video", "video वीडियो"),
    ("videos", "videos"),
    ("spreadsheet", "spreadsheet excel एक्सेल"),
    ("presentation", "presentation ppt प्रेजेंटेशन"),
];
/// The nouns that only a file can be, whatever else is said.
const FILE_NOUNS: [&str; 4] = ["file", "files", "folder", "folders"];

/// The folders that can be looked in.
const PLACES: Table = &[
    ("downloads", "downloads download डाउनलोड डाउनलोड्स"),
    ("documents", "documents document डॉक्यूमेंट डॉक्यूमेंट्स"),
    ("desktop", "desktop डेस्कटॉप"),
    ("pictures", "pictures पिक्चर्स"),
    ("videos", "videos"),
    ("music", "music म्यूज़िक"),
];

/// The English of the names that files often have, as Hindi writes them: a file is rarely named in Devanagari.
const NAMES: Table = &[
    ("budget", "बजट"),
    ("resume", "रिज्यूमे रिज़्यूमे रिज्यूम"),
    ("report", "रिपोर्ट"),
    ("invoice", "इनवॉइस"),
    ("bill", "बिल"),
    ("ticket", "टिकट"),
    ("certificate", "सर्टिफिकेट"),
    ("marksheet", "मार्कशीट"),
    ("project", "प्रोजेक्ट"),
    ("aadhaar", "आधार"),
];

const POSSESSIVE: &str = "मेरा मेरी मेरे अपना अपनी अपने mera meri mere my apna apni apne";
const NAMED: &str = "नाम naam nam name";
const POINTING: &str = "वाला वाली वाले wala wali wale vala vali vale";
/// Words that join a name, a time or a place to the rest.
const JOINING: [&str; 7] = ["KA", "KO", "IN", "ON", "FROM", "ABOUT", "THAT"];
const ABOUT: &str = "बारे baare bare";
const WEB: &str = "इंटरनेट ऑनलाइन वेब internet online web net";
/// Files are not what these are searched for in: those are other commands.
const ELSEWHERE: [&str; 11] = [
    "NOTE", "NOTES", "TIMER", "ALARM", "REMINDER", "REMIND", "SCREEN", "CIRCLE", "NO", "PAST",
    "DEL",
];
const ENGINES: [&str; 4] = ["google", "youtube", "bing", "file explorer"];

fn key_of(token: &Tok) -> String {
    light_key(&token.text.to_lowercase())
}

fn english_of(table: Table, key: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(_, words)| among(words, key))
        .map(|(english, _)| *english)
}

fn is_app_not_a_name(token: &Tok) -> bool {
    token.sym == "APP"
        && token
            .payload
            .as_deref()
            .is_some_and(|app| ENGINES.contains(&app))
}

fn joins(token: &Tok) -> bool {
    let key = key_of(token);
    JOINING.contains(&token.sym) || among(POINTING, &key) || among(ABOUT, &key)
}

/// "is" and "इस" before a week, month or year say "this", though "is" alone is the English "is".
fn this_period(toks: &[Tok], at: usize) -> bool {
    matches!(toks[at].text.to_lowercase().as_str(), "is" | "iss" | "इस")
        && toks.get(at + 1).is_some_and(|next| period(next).is_some())
}

/// The week, month or year that a word names.
fn period(token: &Tok) -> Option<&'static str> {
    Some(match token.text.to_lowercase().as_str() {
        "hafte" | "hafta" | "week" | "हफ्ते" | "हफ़्ते" | "सप्ताह" => {
            "week"
        }
        "mahine" | "mahina" | "month" | "महीने" => "month",
        "saal" | "sal" | "year" | "साल" => "year",
        _ => return None,
    })
}

/// "kal ki", "pichle hafte ki": the time said, in the words the file search reads, and how many words said it.
fn time_at(words: &[&Tok], at: usize) -> Option<(String, usize)> {
    let token = words[at];
    if token.sym == "TODAY" {
        return Some(("from today".into(), 1));
    }
    if token.sym == "TOMORROW" {
        return Some(("from yesterday".into(), 1));
    }
    let text = token.text.to_lowercase();
    let which = if matches!(text.as_str(), "is" | "iss" | "this" | "इस") {
        "this"
    } else if token.sym == "LAST" || matches!(text.as_str(), "pichle" | "पिछले") {
        "last"
    } else {
        return None;
    };
    let unit = period(words.get(at + 1)?)?;
    Some((format!("from {which} {unit}"), 2))
}

/// "downloads mein", "documents folder se": the folder to look in, and how many words said it.
fn place_at(words: &[&Tok], at: usize) -> Option<(String, usize)> {
    let place = english_of(PLACES, &key_of(words[at]))?;
    let folder = words
        .get(at + 1)
        .is_some_and(|next| english_of(NOUNS, &key_of(next)) == Some("folder"));
    let next = words.get(at + if folder { 2 } else { 1 })?;
    let joined = joins(next);
    if !(joined || folder) {
        return None;
    }
    let length = if folder { 2 } else { 1 } + usize::from(joined);
    let english = match place {
        "desktop" if next.sym == "ON" => "on desktop".into(),
        "desktop" => "in desktop folder".into(),
        _ => format!("in {place}"),
    };
    Some((english, length))
}

/// "... aur use kholo" after the search: what is found is opened. The words of the search, then.
fn then_open<'a>(words: &[&'a Tok]) -> Option<Vec<&'a Tok>> {
    let open = words.iter().position(|token| token.sym == "OPEN")?;
    let and = words.iter().position(|token| {
        token.sym == "AND" || matches!(token.text.as_str(), "phir" | "fir" | "फिर")
    })?;
    if and > open || open != words.len() - 1 {
        return None;
    }
    words[and + 1..open]
        .iter()
        .all(|token| {
            matches!(
                token.text.to_lowercase().as_str(),
                "use" | "usko" | "isko" | "उसे" | "उसको" | "इसे"
            )
        })
        .then(|| words[..and].to_vec())
}

/// "meri budget wali file dhundo", "budget naam ki file khojo", "downloads mein pdf files dhundho": Hindi puts the noun
/// and the verb last, so the words are put in the order of "find my budget file in downloads".
pub fn find(u: &Utterance) -> Option<String> {
    if u.toks.iter().any(|token| {
        ELSEWHERE.contains(&token.sym) || is_app_not_a_name(token) || among(WEB, &key_of(token))
    }) {
        return None;
    }
    let said: Vec<&Tok> = u
        .toks
        .iter()
        .enumerate()
        .filter(|(at, token)| !NOISE.contains(&token.sym) || this_period(&u.toks, *at))
        .map(|(_, token)| token)
        .collect();
    let opened = then_open(&said);
    let words = opened.as_deref().unwrap_or(&said);
    let is_verb = |token: &Tok| matches!(token.sym, "SEARCH" | "TELL");
    let late = words
        .iter()
        .enumerate()
        .filter(|(_, token)| is_verb(token))
        .all(|(at, _)| at + 2 >= words.len());
    if !late || !words.iter().any(|token| is_verb(token)) {
        return None;
    }
    let verbs = || words.iter().filter(|token| is_verb(token));
    let searches =
        verbs().any(|verb| matches!(verb.text.to_lowercase().as_str(), "search" | "सर्च"));

    let (mut time, mut place) = (String::new(), String::new());
    let mut mine = false;
    let mut named: Option<Vec<&Tok>> = None;
    let mut name: Vec<&Tok> = Vec::new();
    let mut nouns: Vec<&str> = Vec::new();
    let mut genitive = false;
    let rest: Vec<&Tok> = words
        .iter()
        .copied()
        .filter(|token| !is_verb(token))
        .collect();
    let mut at = 0;
    while at < rest.len() {
        let token = rest[at];
        if let Some((english, length)) = time_at(&rest, at) {
            time = format!(" {english}");
            at += length;
            at += usize::from(rest.get(at).is_some_and(|next| joins(next)));
            continue;
        }
        if let Some((english, length)) = place_at(&rest, at) {
            place = format!(" {english}");
            at += length;
            continue;
        }
        let key = key_of(token);
        if among(POSSESSIVE, &key) {
            mine = true;
        } else if among(NAMED, &key) && !name.is_empty() && nouns.is_empty() {
            named = Some(std::mem::take(&mut name));
        } else if let Some(noun) = english_of(NOUNS, &key) {
            nouns.push(noun);
        } else if joins(token) {
            genitive |= token.sym == "KA" && !name.is_empty();
        } else if !nouns.is_empty() {
            // A noun comes last: with words after it, the sentence is about something else.
            return None;
        } else {
            name.push(token);
        }
        at += 1;
    }

    let file_noun = nouns.iter().any(|noun| FILE_NOUNS.contains(noun));
    if !file_noun && verbs().any(|verb| verb.sym == "TELL") {
        return None;
    }
    // "billi ki photo" is a photo of a cat, which is for the web; "meri goa ki photos" are the user's.
    let owned = mine || !time.is_empty() || !place.is_empty();
    if !file_noun && place.is_empty() && (nouns.is_empty() || (genitive && !owned)) {
        return None;
    }
    let english = |token: &&Tok| match english_of(NAMES, &key_of(token)) {
        Some(name) => name.to_string(),
        None if token.kind == RawKind::Lat => token.text.to_lowercase(),
        None => token.text.clone(),
    };
    let subject = match named {
        None => {
            let mut words: Vec<String> = name.iter().map(english).collect();
            words.extend(nouns.iter().map(|noun| noun.to_string()));
            words.join(" ")
        }
        Some(named) => {
            let what = if nouns.iter().any(|noun| noun.starts_with("folder")) {
                "folders"
            } else {
                "files"
            };
            let words: Vec<String> = named.iter().chain(&name).map(english).collect();
            format!("{what} named {}", words.join(" "))
        }
    };
    if subject.is_empty() {
        return None;
    }
    let verb = if searches { "search for" } else { "find" };
    let my = if mine { "my " } else { "" };
    let then = if opened.is_some() { " and open it" } else { "" };
    Some(format!("{verb} {my}{subject}{time}{place}{then}"))
}

const ORDINALS: Table = &[
    ("first", "pehla pehli pahla pahli पहला पहली first"),
    ("second", "doosra doosri dusra dusri दूसरा दूसरी दूसरे second"),
    ("third", "teesra teesri tisra tisri तीसरा तीसरी third"),
    ("fourth", "chautha chauthi चौथा चौथी fourth"),
    (
        "fifth",
        "paanchva paanchvi panchva panchvi paanchwa paanchwi पांचवा पांचवी पांचवां पांचवीं fifth",
    ),
    ("sixth", "chhatha chhathi chatha chathi छठा छठी"),
    (
        "seventh",
        "saatva saatvi saatwa saatwi सातवा सातवी सातवां सातवीं",
    ),
    ("eighth", "aathva aathvi aathwa aathwi आठवा आठवी आठवां आठवीं"),
    ("ninth", "nauva nauvi nauwa नौवा नौवी नौवां नौवीं"),
    ("tenth", "dasva dasvi daswa दसवा दसवी दसवां दसवीं"),
];
/// "pehle" is "the first" only of something: alone it is "before".
const FIRST_OF: &str = "पहले pehle pahle";
const NUMBER_WORD: &str = "नंबर नम्बर number nambar";
const THAT_ONE: &str = "वो वह ये यह wo woh vo voh ye yeh";
const IT: &str = "उसे उसको इसे इसको usko isko";

/// A word of a pick.
#[derive(PartialEq)]
enum Code {
    Ordinal(&'static str),
    FirstOf,
    Number(u8),
    Pointing,
    Noun(&'static str),
    Explorer,
    That,
    It,
    Pick,
    Show,
    In,
    Other,
}

fn number_code(value: f64) -> Code {
    if value.fract() == 0.0 && (0.0..100.0).contains(&value) {
        Code::Number(value as u8)
    } else {
        Code::Other
    }
}

/// Each word of a pick as one code, so that the whole of it is matched at once.
fn codes(u: &Utterance) -> Vec<Code> {
    let toks = &u.toks;
    let mut out = Vec::new();
    let mut at = 0;
    while at < toks.len() {
        let token = &toks[at];
        let key = key_of(token);
        let next = toks.get(at + 1);
        at += 1;
        // "number do" is number two, though "do" alone is only "do".
        if among(NUMBER_WORD, &key)
            && let Some(value) = next.and_then(|next| next.value)
        {
            out.push(number_code(value));
            at += 1;
        } else if let Some(value) = token.value
            && among(NUMBER_WORD, &key_of(next.unwrap_or(token)))
        {
            out.push(number_code(value));
            at += 1;
        } else if let Some(ordinal) = english_of(ORDINALS, &key) {
            out.push(Code::Ordinal(ordinal));
        } else if among(FIRST_OF, &key) {
            out.push(Code::FirstOf);
        } else if among(POINTING, &key) {
            out.push(Code::Pointing);
        } else if let Some(noun) = english_of(NOUNS, &key) {
            out.push(Code::Noun(noun));
        } else if token.sym == "APP" && token.payload.as_deref() == Some("file explorer") {
            out.push(Code::Explorer);
        } else if among(THAT_ONE, &key) {
            out.push(Code::That);
        } else if among(IT, &key) {
            out.push(Code::It);
        } else if matches!(token.sym, "OPEN" | "START" | "PLAY") {
            out.push(Code::Pick);
        } else if token.sym == "TELL" {
            out.push(Code::Show);
        } else if matches!(token.sym, "IN" | "ON") {
            out.push(Code::In);
        } else if token.sym != "KO" && !NOISE.contains(&token.sym) {
            out.push(Code::Other);
        }
    }
    out
}

/// "file" or "folder" at the start of the words, and the words after it.
fn pick_noun(words: &[Code]) -> (Option<&'static str>, &[Code]) {
    match words {
        [Code::Noun(noun @ ("file" | "folder")), rest @ ..] => (Some(noun), rest),
        _ => (None, words),
    }
}

/// "pehli wali kholo", "doosri file kholo", "number do kholo", "usko explorer mein dikhao".
pub fn picked(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    let words = codes(u);
    match words.as_slice() {
        [Code::That, Code::Pointing, rest @ ..] => {
            let (noun, rest) = pick_noun(rest);
            return (rest == [Code::Pick]).then(|| format!("open that {}", noun.unwrap_or("one")));
        }
        [Code::It, Code::Explorer, Code::Show]
        | [Code::It, Code::Explorer, Code::In, Code::Show] => {
            return Some("show it in explorer".into());
        }
        _ => {}
    }
    let (first, rest) = words.split_first()?;
    let (pointing, rest) = match rest {
        [Code::Pointing, rest @ ..] => (true, rest),
        _ => (false, rest),
    };
    let (noun, rest) = pick_noun(rest);
    let noun_word = noun.unwrap_or("one");
    let one = match first {
        Code::Ordinal(ordinal) => format!("the {ordinal} {noun_word}"),
        Code::FirstOf if pointing || noun.is_some() => format!("the first {noun_word}"),
        Code::Number(number) => format!("number {number}"),
        _ => return None,
    };
    match rest {
        [Code::Pick] => Some(format!("open {one}")),
        [Code::Explorer, Code::Show] | [Code::Explorer, Code::In, Code::Show] => {
            Some(format!("show {one} in explorer"))
        }
        _ => None,
    }
}
