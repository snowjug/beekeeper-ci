//! The words of a document that is summarized (`main/hive/tools/files/summaries/`): which kinds are read and how much of
//! one, and the text taken out of its bytes. Nothing is run or followed, and what cannot be read is not guessed.

mod html;
mod office;
pub mod untrusted;
pub mod zip;

use std::fmt;
use std::io::{ErrorKind, Read};
use std::sync::LazyLock;

use regex_lite::Regex;

use crate::file_query::extension_of;
use crate::text::{is_js_space, js_trim};

pub use office::{MAX_PART_BYTES, MAX_SLIDES};

const TEXT_EXTENSIONS: [&str; 12] = [
    ".txt",
    ".md",
    ".markdown",
    ".log",
    ".csv",
    ".tsv",
    ".json",
    ".xml",
    ".yaml",
    ".yml",
    ".ini",
    ".rst",
];
/// The most that is read of a text file (its start is enough).
pub const TEXT_BYTES: u64 = 400_000;
/// The most that a Word, PowerPoint or OpenDocument file may be: its list of parts is at its end.
pub const PACKAGE_BYTES: u64 = 20 * 1024 * 1024;
/// The most of the words of a web page that are taken: more than is ever given to a model.
const MAX_TEXT_CHARS: usize = 200_000;
const CHUNK: usize = 64 * 1024;

/// The kinds of document that are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    Text,
    Html,
    Word,
    Slides,
    OpenDocument,
}

impl DocumentKind {
    /// How much of a file of this kind is read.
    pub fn limits(self) -> ReadLimits {
        let partial = matches!(self, Self::Text | Self::Html);
        let max_bytes = if partial { TEXT_BYTES } else { PACKAGE_BYTES };
        ReadLimits { max_bytes, partial }
    }
}

/// The kind that a name says, or None for one that is not read.
pub fn document_kind(name: &str) -> Option<DocumentKind> {
    Some(match extension_of(name)?.as_str() {
        extension if TEXT_EXTENSIONS.contains(&extension) => DocumentKind::Text,
        ".html" | ".htm" => DocumentKind::Html,
        ".docx" => DocumentKind::Word,
        ".pptx" => DocumentKind::Slides,
        ".odt" | ".odp" => DocumentKind::OpenDocument,
        _ => return None,
    })
}

/// Whether a file of this name holds keys, passwords or tokens, and is not read (`isSecretName`).
pub fn secret_name(name: &str) -> bool {
    static SECRET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^\.env(?:$|\.)|\.env$",
            r"|^\.(?:envrc|dev\.vars|npmrc|pypirc|netrc|git-credentials|htpasswd|yarnrc|yarnrc\.yml|dockercfg)$",
            r"|^(?:_netrc|shadow|gradle\.properties|nuget\.config|local\.settings\.json|wp-config\.php)$",
            r"|^(?:database\.yml|master\.key)$",
            r"|\.(?:pem|key|p12|pfx|p8|jks|keystore|kdbx|ppk|keytab|ovpn|rdp|asc|gpg|pgp|mobileprovision)$",
            r"|\.(?:secret|secrets)$|\.tfstate(?:\.|$)|\.tfvars(?:\.json)?$|^id_(?:rsa|dsa|ecdsa|ed25519)",
            r"|^appsettings.*\.json$|^(?:secrets?|credentials?)$",
            r"|(?:secret|credential)s?[^.]*\.(?:json|ya?ml|ini|toml|properties|xml|txt|cfg|conf|csv)$",
            r"|service[-_.]?account.*\.json$|^(?:auth|token)\.json$",
            r"|^(?:\.pgpass|pgpass\.conf|\.s3cfg|\.boto|\.sentryclirc|\.terraformrc|terraform\.rc|\.vault-token)$",
            r"|(?:^|\.)kubeconfig$|\.credentials$",
        ))
        .expect("a pattern of names")
    });
    SECRET.is_match(&name.to_lowercase())
}

/// How much of a file is read, and whether the start of a longer one is enough.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadLimits {
    pub max_bytes: u64,
    pub partial: bool,
}

/// What was read of a file.
#[derive(Clone, PartialEq, Eq)]
pub struct DocumentBytes {
    pub bytes: Vec<u8>,
    /// The file is longer than what was read.
    pub cut: bool,
}

impl fmt::Debug for DocumentBytes {
    /// Never its words.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DocumentBytes")
            .field("len", &self.bytes.len())
            .field("cut", &self.cut)
            .finish()
    }
}

/// Why a file was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadRefusal {
    Gone,
    NotAFile,
    /// A link, or a file with more than one name.
    Linked,
    Hidden,
    /// Its bytes are only in the cloud.
    Cloud,
    TooLarge,
    /// Not in one of the user's folders, in a protected place or on another PC.
    Outside,
    Secret,
    Changed,
    Unreadable,
    Stopped,
}

/// What `limits` allow of an open file of `size` bytes, read a piece at a time while `go_on` says so.
pub fn read_bounded(
    file: &mut dyn Read,
    size: u64,
    limits: ReadLimits,
    go_on: &dyn Fn() -> bool,
) -> Result<DocumentBytes, ReadRefusal> {
    if size > limits.max_bytes && !limits.partial {
        return Err(ReadRefusal::TooLarge);
    }
    let wanted = usize::try_from(size.min(limits.max_bytes)).map_err(|_| ReadRefusal::TooLarge)?;
    let mut bytes = vec![0; wanted];
    let mut read = 0;
    while read < wanted {
        if !go_on() {
            return Err(ReadRefusal::Stopped);
        }
        match file.read(&mut bytes[read..wanted.min(read + CHUNK)]) {
            Ok(0) => break,
            Ok(got) => read += got,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return Err(ReadRefusal::Unreadable),
        }
    }
    bytes.truncate(read);
    Ok(DocumentBytes {
        cut: size > read as u64,
        bytes,
    })
}

/// The text of a document.
#[derive(Debug, PartialEq, Eq)]
pub struct Extracted {
    pub text: String,
    /// Words of it were left out.
    pub cut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractError {
    Binary,
    Unreadable,
    Empty,
}

/// The words of a document; `cut` says that `bytes` are only the start of the file.
pub fn extract_text(
    kind: DocumentKind,
    bytes: &[u8],
    cut: bool,
) -> Result<Extracted, ExtractError> {
    let (raw, left) = match kind {
        DocumentKind::Text => (decode(bytes, cut).ok_or(ExtractError::Binary)?, false),
        DocumentKind::Html => {
            let page = decode(bytes, cut).ok_or(ExtractError::Binary)?;
            (html::to_text(&page, MAX_TEXT_CHARS), false)
        }
        DocumentKind::Word | DocumentKind::Slides | DocumentKind::OpenDocument => {
            office::text(kind, bytes).ok_or(ExtractError::Unreadable)?
        }
    };
    let text = tidy(&raw);
    if text.is_empty() {
        return Err(ExtractError::Empty);
    }
    Ok(Extracted { text, cut: left })
}

/// Text of the bytes: the encoding by its mark, else UTF-8, else the code page of Western Windows. None for what is not
/// text (it has a zero in it). `cut` says that the bytes may end inside a character.
fn decode(bytes: &[u8], cut: bool) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe][..]) {
        return Some(utf16(rest, u16::from_le_bytes));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff][..]) {
        return Some(utf16(rest, u16::from_be_bytes));
    }
    let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf][..]).unwrap_or(bytes);
    if body.contains(&0) {
        return None;
    }
    let utf8 = if cut { without_partial(body) } else { body };
    Some(match std::str::from_utf8(utf8) {
        Ok(text) => text.to_string(),
        Err(_) => body.iter().map(|&byte| windows_1252(byte)).collect(),
    })
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units = bytes.chunks_exact(2).map(|pair| unit([pair[0], pair[1]]));
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// UTF-8 bytes without the start of a character that the end of what was read cut off.
fn without_partial(bytes: &[u8]) -> &[u8] {
    for back in 1..=bytes.len().min(3) {
        let byte = bytes[bytes.len() - back];
        if byte < 0x80 {
            return bytes;
        }
        if byte >= 0xc0 {
            let length = if byte >= 0xf0 {
                4
            } else if byte >= 0xe0 {
                3
            } else {
                2
            };
            return if length > back {
                &bytes[..bytes.len() - back]
            } else {
                bytes
            };
        }
    }
    bytes
}

fn windows_1252(byte: u8) -> char {
    const HIGH: [u16; 32] = [
        0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039,
        0x152, 0x8d, 0x17d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
        0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178,
    ];
    match byte {
        0x80..=0x9f => char::from_u32(u32::from(HIGH[usize::from(byte - 0x80)]))
            .unwrap_or(char::REPLACEMENT_CHARACTER),
        _ => char::from(byte),
    }
}

/// Blank lines and spaces that say nothing, taken out.
fn tidy(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(text.len());
    let mut breaks: usize = 0;
    for (index, line) in text.split('\n').enumerate() {
        let line = line.trim_end_matches(is_js_space);
        breaks += usize::from(index > 0);
        if !line.is_empty() {
            out.push_str(&"\n".repeat(breaks.min(2)));
            breaks = 0;
            out.push_str(line);
        }
    }
    js_trim(&out).to_string()
}

/// Each "&…;" whose name `entity` knows, replaced by what it stands for; anything else stays as written.
fn decode_entities(text: &str, entity: impl Fn(&str) -> Option<char>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // The longest name that is known has 32 characters.
        let found = rest
            .bytes()
            .take(34)
            .position(|byte| byte == b';')
            .and_then(|end| Some((entity(&rest[1..end])?, end)));
        match found {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The number that `digits` write, of at most `most` of them.
fn number(digits: &str, radix: u32, most: usize) -> Option<u32> {
    if digits.is_empty() || digits.len() > most || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    u32::from_str_radix(digits, radix).ok()
}
