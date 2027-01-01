//! What of the clipboard may be kept, read, rewritten or pasted (`shared/hive/tools/clipboard`, and Guardian's say on a
//! paste, `clipboard/pasteRules.ts`). Pure: nothing here reads the system.

use icu_properties::props::{
    Emoji, EmojiPresentation, ExtendedPictographic, GeneralCategory, GeneralCategoryGroup, Script,
};
use icu_properties::{CodePointMapData, CodePointSetData};
use serde_json::Value;

use super::{AppWindow, CopyApp, CopySource, ITEM_CHARS};
use crate::commands::web::js::{self, patterns};
use crate::context::PRIVATE_PROGRAMS;
use crate::guardian;
use crate::secret::holds_value;
use crate::text::{as_matched, as_shown, is_hidden, js_trim, strip_hidden};

/// Programs that keep or ask for passwords: a copy of one of them is never kept or read (`PASSWORD_PROGRAMS`).
const PASSWORD_PROGRAMS: [&str; 14] = [
    "1password",
    "bitwarden",
    "dashlane",
    "enpass",
    "keepass",
    "keepassxc",
    "lastpass",
    "nordpass",
    "roboform",
    "credwiz",
    "consent",
    "credentialuibroker",
    "logonui",
    "lockapp",
];

fn password_program(name: &str) -> bool {
    let name = guardian::program(name);
    PASSWORD_PROGRAMS.contains(&name.as_str()) || PRIVATE_PROGRAMS.contains(&name.as_str())
}

/// The length that the app measures a text by (`.length`).
pub fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Why a copy is not kept in the history (`SkipReason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    Excluded,
    UnknownSource,
    Own,
    OffLimits,
    Blank,
    TooLong,
    Secret,
}

/// A program that nobody can be asked about: a password manager, one of the never-touch list, or one that the user's
/// rules say never or ask of.
fn off_limits(settings: &Value, app: &CopyApp, title: &str, cut: bool) -> bool {
    let name = app.name.as_deref().unwrap_or_default();
    password_program(name) || guardian::held_back(settings, name, title, cut)
}

/// Whether a copy may be looked at for the history, asked before its text is read (`checkSource`): where it came from
/// is known and is no program that is never touched. The program, as the history names it.
pub fn check_source(source: &CopySource, self_pid: u32, settings: &Value) -> Result<String, Skip> {
    // A format that says "do not record" is believed first, and one that cannot be told may be there.
    if source.excluded != Some(false) {
        return Err(Skip::Excluded);
    }
    let owner = source
        .owner
        .as_ref()
        .filter(|owner| owner.name.is_some())
        .ok_or(Skip::UnknownSource)?;
    let front = match &source.front {
        Some(front) if front.name.is_none() => return Err(Skip::UnknownSource),
        front => front.as_ref(),
    };
    if owner.pid == self_pid {
        return Err(Skip::Own);
    }
    // The owner is often a hidden window of the program in front: its rules are held to that window's caption.
    let (title, cut) = match front {
        Some(front) if owner.title.is_empty() && front.pid == owner.pid => {
            (front.title.as_str(), front.title_cut)
        }
        _ => (owner.title.as_str(), owner.title_cut),
    };
    if off_limits(settings, owner, title, cut)
        || front.is_some_and(|front| off_limits(settings, front, &front.title, front.title_cut))
    {
        return Err(Skip::OffLimits);
    }
    Ok(guardian::program(owner.name.as_deref().unwrap_or_default()))
}

/// Whether a text is worth keeping (`checkText`): one with more than blanks, not too long, and nothing that looks like
/// a secret or a card number.
pub fn check_text(text: &str) -> Result<(), Skip> {
    if js_trim(&strip_hidden(text)).is_empty() {
        return Err(Skip::Blank);
    }
    if units(text) > ITEM_CHARS {
        return Err(Skip::TooLong);
    }
    if holds_value(text) || holds_card_number(text) || looks_generated(text) {
        return Err(Skip::Secret);
    }
    Ok(())
}

/// Why the copy on the clipboard is not read when asked for (`SourceRefusal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyRefusal {
    Unreadable,
    Excluded,
    UnknownSource,
    PasswordProgram,
}

/// `checkCopySource`: what Beekeeper copied and what a terminal copied are read; what a password manager copied, or
/// what cannot be told, is not.
pub fn check_copy_source(source: &CopySource, self_pid: u32) -> Result<(), CopyRefusal> {
    match source.excluded {
        None => return Err(CopyRefusal::Unreadable),
        Some(true) => return Err(CopyRefusal::Excluded),
        Some(false) => {}
    }
    if source
        .owner
        .as_ref()
        .is_some_and(|owner| owner.pid == self_pid)
    {
        return Ok(());
    }
    match source
        .owner
        .as_ref()
        .and_then(|owner| owner.name.as_deref())
    {
        None => Err(CopyRefusal::UnknownSource),
        Some(name) if password_program(name) => Err(CopyRefusal::PasswordProgram),
        Some(_) => Ok(()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRefusal {
    Blank,
    Secret,
}

patterns! {
    // "My password is hunter2", "the PIN is 4937": the value has a digit, so "the password is long" is read.
    SECRET_SAID = r"(?i)\b(?:password|passcode|passphrase|pwd|pin|otp)\s+is\b\s*:?\s*(?=\S*\p{N})\S{4,}";
    ADDRESS_OR_PATH = r"(?i)^(?:https?://|www\.)|^[^@]+@[^@]+\.[^@]+$|^(?:[a-z]:)?[\\/]";
    CARD_SOLID = r"(?<!\d)\d{13,19}(?!\d)";
    CARD_FOURS = r"(?<!\d)\d{4}[ -]\d{4}[ -]\d{4}[ -]\d{1,7}(?!\d)";
    CARD_AMEX = r"(?<!\d)\d{4}[ -]\d{6}[ -]\d{4,5}(?!\d)";
    DASH_BLANKS = r" ?- ?";
    ADDRESSES = r#"(?i)\bhttps?://[^\s<>"'()]+|\bwww\.[^\s<>"'()]+|[\w.+-]+@[\w-]+(?:\.[\w-]+)+"#;
}

/// The text of a copy as a model or a window is given it (`checkCopyText`), with what no reader sees left out.
pub fn check_copy_text(text: &str) -> Result<String, TextRefusal> {
    let seen = as_asked(text);
    if js_trim(&strip_hidden(&seen)).is_empty() {
        return Err(TextRefusal::Blank);
    }
    let secret = holds_value(text)
        || js::completed(|| js::test(&SECRET_SAID, &seen)).unwrap_or(true)
        || holds_card_number(text)
        || looks_like_a_password(&seen);
    if secret {
        return Err(TextRefusal::Secret);
    }
    Ok(seen)
}

/// A single word with letters, digits and signs in it, which is not an address or a path (`looksLikeAPassword`).
fn looks_like_a_password(text: &str) -> bool {
    let word = js_trim(text);
    if !(8..=128).contains(&units(word)) || word.chars().any(char::is_whitespace) {
        return false;
    }
    if js::test(&ADDRESS_OR_PATH, word) {
        return false;
    }
    word.chars().any(char::is_alphabetic)
        && word.chars().any(char::is_numeric)
        && word.chars().any(|c| !c.is_alphanumeric())
}

/// A generated password alone ("Tr7$kLm9!q"): capitals, small letters, digits and a sign of those that passwords use
/// and file names and code rarely do. The history keeps no such word.
fn looks_generated(text: &str) -> bool {
    let word = js_trim(text);
    looks_like_a_password(word)
        && !word.starts_with(['@', '#'])
        && word.chars().any(char::is_uppercase)
        && word.chars().any(char::is_lowercase)
        && word.chars().any(|c| "!@#$%^&*+=?~|".contains(c))
}

/// The check that the numbers of payment cards pass (Luhn).
fn passes_card_check(digits: &[u32]) -> bool {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(at, &digit)| match at % 2 {
            0 => digit,
            _ if digit > 4 => digit * 2 - 9,
            _ => digit * 2,
        })
        .sum();
    sum.is_multiple_of(10)
}

/// Whether a text holds a payment card's number, in one of the shapes it is written in (`holdsCardNumber`).
pub fn holds_card_number(text: &str) -> bool {
    let spaced = js::single_spaces(&as_shown(text));
    let dashed: String = spaced
        .chars()
        .map(|c| match c {
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            other => other,
        })
        .collect();
    js::completed(|| {
        let plain = js::replace_all(&DASH_BLANKS, &dashed, "-");
        [&CARD_SOLID, &CARD_FOURS, &CARD_AMEX].iter().any(|shape| {
            js::match_all(shape, &plain)
                .into_iter()
                .any(|(start, end)| {
                    let digits: Vec<u32> = plain[start..end]
                        .chars()
                        .filter_map(|c| c.to_digit(10))
                        .collect();
                    passes_card_check(&digits)
                })
        })
    })
    .unwrap_or(true)
}

/// The viramas of the scripts of India and Sri Lanka, after which a joiner asks for a conjunct.
const VIRAMAS: [char; 10] = [
    '\u{94d}', '\u{9cd}', '\u{a4d}', '\u{acd}', '\u{b4d}', '\u{bcd}', '\u{c4d}', '\u{ccd}',
    '\u{d4d}', '\u{dca}',
];

fn letter(c: char) -> bool {
    GeneralCategoryGroup::Letter.contains(CodePointMapData::<GeneralCategory>::new().get(c))
}

fn script(c: char) -> Script {
    CodePointMapData::<Script>::new().get(c)
}

fn pictographic(c: char) -> bool {
    CodePointSetData::new::<ExtendedPictographic>().contains(c)
}

/// Whether the hidden character at `at` changes what is drawn, and so is seen by what it does (`changesDrawing`).
fn changes_drawing(chars: &[char], at: usize) -> bool {
    let before = at.checked_sub(1).map(|at| chars[at]);
    let after = chars.get(at + 1).copied();
    // Joins the letters of the scripts of India ("क्‍ष") or of Arabic (the half-space of Persian).
    let after_virama = || {
        before.zip(after).is_some_and(|(virama, right)| {
            VIRAMAS.contains(&virama) && letter(right) && script(right) == script(virama)
        })
    };
    let between_arabic = || {
        let marks = CodePointMapData::<GeneralCategory>::new();
        let left = chars[..at]
            .iter()
            .rev()
            .find(|&&c| marks.get(c) != GeneralCategory::NonspacingMark || is_hidden(c));
        left.zip(after).is_some_and(|(&left, right)| {
            [left, right]
                .iter()
                .all(|&c| letter(c) && script(c) == Script::Arabic)
        })
    };
    // Between two pictures of an emoji of several ("👨‍👩‍👧"), with skin tones and the picture selector.
    let in_emoji = || {
        let left = chars[..at]
            .iter()
            .rev()
            .find(|&&c| !matches!(c, '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}'));
        left.zip(after)
            .is_some_and(|(&left, right)| pictographic(left) && pictographic(right))
    };
    match chars[at] {
        '\u{200d}' => in_emoji() || after_virama() || between_arabic(),
        '\u{200c}' => after_virama() || between_arabic(),
        '\u{fe0f}' => before.is_some_and(|c| {
            pictographic(c) || (matches!(c, '#' | '*' | '0'..='9') && after == Some('\u{20e3}'))
        }),
        '\u{fe0e}' => before.is_some_and(|c| {
            c > '\u{7f}'
                && CodePointSetData::new::<Emoji>().contains(c)
                && (c <= '\u{ffff}' || !CodePointSetData::new::<EmojiPresentation>().contains(c))
        }),
        '\u{e0100}'..='\u{e01ef}' => before.is_some_and(|c| script(c) == Script::Han),
        _ => false,
    }
}

/// The text with what no reader sees left out (`asAsked`).
pub fn as_asked(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    chars
        .iter()
        .enumerate()
        .filter(|&(at, &c)| !is_hidden(c) || changes_drawing(&chars, at))
        .map(|(_, &c)| c)
        .collect()
}

/// Whether it has a character that a reader does not see (`hasUnseen`): what a question shows would not be what is
/// pasted.
pub fn has_unseen(text: &str) -> bool {
    as_asked(text).len() != text.len()
}

/// The web and email addresses of a text, lower case, without the punctuation that ends a sentence.
fn addresses(text: &str) -> Vec<String> {
    js::match_all(&ADDRESSES, text)
        .into_iter()
        .map(|(start, end)| {
            text[start..end]
                .trim_end_matches(['.', ',', ';', ':', '!', '?'])
                .to_lowercase()
        })
        .collect()
}

/// Whether an answer holds an address that the given text did not: a text can tell a model to add one (`addsAddress`).
pub fn adds_address(given: &str, answer: &str) -> bool {
    let before = addresses(given);
    addresses(answer)
        .iter()
        .any(|address| !before.contains(address))
}

/// One line of it: what is not seen taken out, blanks as one space, cut to `max` characters (`singleLine`).
pub fn single_line(text: &str, max: usize) -> String {
    let visible = strip_hidden(text);
    let flat = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
    format!("{}\u{2026}", cut.trim_end())
}

patterns! {
    URL_LIKE = r"(?i)^(?:https?://|www\.)\S+$";
    EMAIL = r"^[^\s@]+@[^\s@]+\.[^\s@]+$";
    WINDOWS_PATH = r"^(?:[A-Za-z]:[\\/]|\\\\[^\\/\s]+[\\/])[^\r\n]+$";
    NUMBER = r"^[-+]?[$€£¥₹]?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?%?$";
    KEYWORD_LINE = r"^\s*(?:const|let|var|function|class|import|export|def|public|private|protected|static|return|if|else|for|while|switch|try|catch)\b";
    ENDS_LIKE_CODE = r"[;{}]\s*$";
    BRACES = r"(?s)\{.*\}";
    ASSIGNS = r"\w\s*=\s*\S";
    CALLS = r"\w\(";
    INDENTED = r"^(?: {2,}|\t)\S";
}

/// What a copied text looks like, as a label of the list (`detectKind`).
pub fn detect_kind(text: &str) -> &'static str {
    let trimmed = js_trim(text);
    let is = |pattern| js::test(pattern, trimmed);
    match trimmed {
        "" => "text",
        _ if is(&URL_LIKE) => "url",
        _ if is(&EMAIL) => "email",
        _ if is(&WINDOWS_PATH) => "path",
        _ if is(&NUMBER) => "number",
        _ if marks_of_code(trimmed) >= 2 => "code",
        _ => "text",
    }
}

fn marks_of_code(text: &str) -> usize {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !js_trim(line).is_empty())
        .collect();
    let any = |pattern| lines.iter().any(|line| js::test(pattern, line));
    let indented = lines
        .iter()
        .filter(|line| js::test(&INDENTED, line))
        .count()
        >= 2;
    [
        any(&KEYWORD_LINE),
        any(&ENDS_LIKE_CODE),
        js::test(&BRACES, text),
        js::test(&ASSIGNS, text),
        js::test(&CALLS, text),
        text.contains("=>"),
        indented,
    ]
    .into_iter()
    .filter(|&mark| mark)
    .count()
}

/// Terminals and SSH clients (`TERMINALS`): a line break runs a command there.
const TERMINALS: [&str; 26] = [
    "cmd",
    "conhost",
    "powershell",
    "powershell_ise",
    "pwsh",
    "windowsterminal",
    "wt",
    "wsl",
    "bash",
    "git-bash",
    "mintty",
    "alacritty",
    "wezterm",
    "wezterm-gui",
    "conemu",
    "conemu64",
    "tabby",
    "hyper",
    "fluent-terminal",
    "terminus",
    "putty",
    "kitty",
    "mobaxterm",
    "securecrt",
    "xshell",
    "termius",
];
/// The window classes of consoles and terminals, in lower case.
const TERMINAL_CLASSES: [&str; 6] = [
    "consolewindowclass",
    "cascadia_hosting_window_class",
    "virtualconsoleclass",
    "mintty",
    "putty",
    "kitty",
];
/// Remote desktops and virtual machines: another computer, where the cursor may be in a shell.
const REMOTE: [&str; 19] = [
    "mstsc",
    "msrdc",
    "msrdcw",
    "vmconnect",
    "vmware",
    "vmware-vmx",
    "vmplayer",
    "virtualbox",
    "virtualboxvm",
    "wfica32",
    "cdviewer",
    "anydesk",
    "teamviewer",
    "rustdesk",
    "parsecd",
    "vncviewer",
    "tvnviewer",
    "remotehelp",
    "quickassist",
];
/// Where what is typed starts programs.
const LAUNCHERS: [&str; 10] = [
    "explorer",
    "searchhost",
    "searchapp",
    "searchui",
    "startmenuexperiencehost",
    "shellexperiencehost",
    "powertoys.powerlauncher",
    "flow.launcher",
    "wox",
    "listary",
];
/// Editors and IDEs with a terminal inside, where pasted line breaks run what is on each line.
const WITH_TERMINAL: [&str; 19] = [
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "devenv",
    "idea",
    "idea64",
    "pycharm64",
    "webstorm64",
    "clion64",
    "rider64",
    "goland64",
    "phpstorm64",
    "rubymine64",
    "rustrover64",
    "datagrip64",
    "studio64",
    "zed",
    "sublime_text",
];
const BROWSERS: [&str; 8] = [
    "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "iexplore",
];

/// Why nothing is pasted into a window (`PasteRefusal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteRefusal {
    Own,
    Unknown,
    Terminal,
    Remote,
    Launcher,
    Protected,
    Multiline,
}

/// `checkPasteTarget`: what cannot be told is a refusal.
pub fn check_paste_target(window: &AppWindow, text: &str) -> Result<(), PasteRefusal> {
    if window.own {
        return Err(PasteRefusal::Own);
    }
    if window.app.is_empty() || window.class.is_empty() {
        return Err(PasteRefusal::Unknown);
    }
    let app = guardian::program(&window.app);
    let app = app.as_str();
    let class = window.class.to_lowercase();
    if TERMINALS.contains(&app) || TERMINAL_CLASSES.contains(&class.as_str()) {
        return Err(PasteRefusal::Terminal);
    }
    if crate::processes::is_blocked(app) || password_program(app) {
        return Err(PasteRefusal::Protected);
    }
    if REMOTE.contains(&app) {
        return Err(PasteRefusal::Remote);
    }
    if LAUNCHERS.contains(&app) {
        return Err(PasteRefusal::Launcher);
    }
    let lines = text.contains(['\n', '\r', '\u{2028}', '\u{2029}']);
    if WITH_TERMINAL.contains(&app) && lines {
        return Err(PasteRefusal::Multiline);
    }
    Ok(())
}

/// Why Ctrl+C is not pressed in a window to take what is selected there (`checkCopyFrom`): true for a terminal, where
/// it stops what runs, false for one that is left alone.
pub fn check_copy_from(window: &AppWindow) -> Result<(), bool> {
    match check_paste_target(window, "") {
        Err(PasteRefusal::Terminal) => Err(true),
        Err(_) => Err(false),
        Ok(()) if WITH_TERMINAL.contains(&guardian::program(&window.app).as_str()) => Err(true),
        Ok(()) => Ok(()),
    }
}

pub fn is_browser(app: &str) -> bool {
    BROWSERS.contains(&guardian::program(app).as_str())
}

patterns! {
    SENSITIVE_TITLE = r"(?i)\b(password|passcode|sign ?in|log ?in|payment|checkout|banking|bank|credit card|wallet|seed phrase|recovery key|two-factor|authenticator)\b";
}

/// What Guardian says of a paste the user asked for (`pasteRules`): no in a never-touch window, else what the question
/// warns of.
pub fn guardian_says(
    settings: &Value,
    window: &AppWindow,
) -> Result<Vec<&'static str>, &'static str> {
    if guardian::off_limits(settings, &window.app, &window.title, window.title_cut) {
        return Err("This app is on the never-touch list.");
    }
    if js::test(&SENSITIVE_TITLE, &as_matched(&window.title)) {
        Ok(vec![
            "This window looks like a sign-in, payment or banking page.",
        ])
    } else if window.title_cut {
        Ok(vec![
            "The title of this window is too long to be read whole, so it cannot be told what it is.",
        ])
    } else {
        Ok(Vec::new())
    }
}
