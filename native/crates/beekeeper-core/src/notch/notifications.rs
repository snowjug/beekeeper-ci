//! Windows notifications as the notch shows them (notifications.rs, and the stacks of pile.rs): what a toast says, the
//! list and what of it was read or dismissed, what drops down, the stacks by app and what a click opens. The list is in
//! memory only and none of it is logged. Windows keeps its own list: what is dismissed here stays in its notification
//! centre, as in LiquidNotch; unlike there, it stays dismissed after a restart (only Windows' ids and times are kept).
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99)

use std::cmp::Reverse;
use std::collections::HashSet;
use std::fmt;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Local, TimeZone};
use serde_json::Value;

/// How many are kept: grouped by app, more would not be read.
pub const MOST: usize = 50;

/// Seconds from 1601, where Windows' times begin, to 1970.
const TO_1970: i64 = 11_644_473_600;

/// Whether Windows' notifications are read and shown: `notch.notifications` of the settings, on unless switched off.
pub fn enabled(settings: &Value) -> bool {
    settings["notch"]["notifications"] != false
}

/// A toast as Windows' database keeps it.
#[derive(Clone, Default)]
pub struct Toast {
    /// Windows' id of it.
    pub id: u64,
    /// When it arrived, in 100 ns ticks since 1601 (a FILETIME).
    pub arrived: i64,
    /// Its app's AppUserModelId.
    pub app_id: String,
    /// The app's name as the Start menu shows it, where the shell knows one.
    pub app_name: Option<String>,
    /// The toast's XML.
    pub payload: String,
    /// Windows holds this app's banners back (its switches in Settings > System > Notifications).
    pub silent: bool,
}

impl Toast {
    /// A row of the database: id, arrival time, AppUserModelId and payload, each as bytes.
    pub fn from_row(row: Vec<Option<Vec<u8>>>) -> Option<Toast> {
        let mut columns = row.into_iter().map(Option::unwrap_or_default);
        let mut text = || Some(String::from_utf8_lossy(&columns.next()?).into_owned());
        Some(Toast {
            id: text()?.parse().ok()?,
            arrived: text()?.parse().ok()?,
            app_id: text()?,
            app_name: None,
            payload: text()?,
            silent: false,
        })
    }
}

// Not the payload: what a person is told is never logged.
impl fmt::Debug for Toast {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Toast")
            .field("id", &self.id)
            .field("app_id", &self.app_id)
            .finish_non_exhaustive()
    }
}

/// One notification, ready to show. The fields up to `read` are those of the glass' `Notification`.
#[derive(Clone, PartialEq)]
pub struct Notification {
    /// Windows' id of it, the same for as long as it is there.
    pub id: u64,
    /// The AppUserModelId, for the app's icon.
    pub app_id: String,
    /// The app's name.
    pub app: String,
    /// The app's colour.
    pub accent: [u8; 3],
    pub title: String,
    /// The lines under the title, joined with '\n'.
    pub body: String,
    /// When it arrived, "14:05" here.
    pub time: String,
    pub read: bool,
    /// When it arrived, in Unix seconds.
    pub arrived: i64,
    /// What the app gets back on a click (the toast's `launch`).
    pub launch: String,
    /// `launch` is an address to open.
    pub protocol: bool,
    /// Windows holds this app's banners back.
    pub silent: bool,
}

impl Notification {
    /// Whether it drops down as it arrives: not when Windows holds its app's banners back, not the Snipping Tool's while
    /// screenshot alerts say the same, and not over a game (LiquidNotch drops toasts over games too).
    pub fn drops(&self, screenshots: bool, game: bool) -> bool {
        !self.silent && !(screenshots && self.is_screenshot()) && !game
    }

    /// Its age as LiquidNotch's list says it: "now", "12 min", the time, "yesterday" or "3 days". `now` is in Unix
    /// seconds.
    pub fn when(&self, now: i64) -> String {
        match now - self.arrived {
            s if s < 60 => "now".into(),
            s if s < 3_600 => format!("{} min", s / 60),
            s if s < 86_400 => self.time.clone(),
            s if s < 172_800 => "yesterday".into(),
            s => format!("{} days", s / 86_400),
        }
    }

    /// The Snipping Tool's own toast: a screenshot alert says it already, so with those on it need not drop down.
    pub fn is_screenshot(&self) -> bool {
        self.app_id.contains("ScreenSketch")
    }
}

impl fmt::Debug for Notification {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Notification")
            .field("id", &self.id)
            .field("app_id", &self.app_id)
            .field("read", &self.read)
            .finish_non_exhaustive()
    }
}

/// What decides whether a notification that has just arrived drops down, or only waits in the list.
#[derive(Debug, Clone, Copy)]
pub struct Rules {
    /// Do not disturb.
    pub quiet: bool,
    /// The notch's banners are on.
    pub banners: bool,
    /// Screenshot alerts are on, which say what the Snipping Tool's toast says.
    pub screenshots: bool,
    /// A game fills the screen.
    pub game: bool,
}

/// A toast and when it arrived: one that Windows replaces arrives anew.
type Key = (u64, i64);

/// The most dismissals remembered: Windows keeps far fewer toasts.
const DISMISSED: usize = 500;

/// The notch's list of notifications, newest first, kept in memory only.
pub struct Center {
    /// When reading began, in Unix seconds: what arrived before it never drops down.
    started: i64,
    seen: HashSet<Key>,
    /// What was dismissed here, however long Windows keeps it.
    dismissed: HashSet<Key>,
    items: Vec<Notification>,
    /// Where `dismissed` is kept between runs: ids and times, never what was said.
    file: Option<PathBuf>,
    /// The ones `open` took last, for `put_back`.
    opened: Vec<Notification>,
    /// What the last `clear` took off, for `restore`.
    cleared: Vec<Notification>,
}

impl Center {
    pub fn new(started: SystemTime) -> Self {
        let started = started
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64);
        Center {
            started,
            seen: HashSet::new(),
            dismissed: HashSet::new(),
            items: Vec::new(),
            file: None,
            opened: Vec::new(),
            cleared: Vec::new(),
        }
    }

    /// Keeps what is dismissed in `file`, and starts with what it holds.
    pub fn remembering(mut self, file: PathBuf) -> Self {
        self.dismissed = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Vec<Key>>(&bytes).ok())
            .unwrap_or_default()
            .into_iter()
            .collect();
        self.file = Some(file);
        self
    }

    /// Takes all that Windows has now and returns what has just arrived, newest first: what drops down.
    pub fn update(&mut self, toasts: &[Toast]) -> Vec<Notification> {
        let mut items = Vec::new();
        let mut arrivals = Vec::new();
        for toast in toasts {
            let key = (toast.id, unix(toast.arrived));
            if self.dismissed.contains(&key) {
                continue;
            }
            let new = self.seen.insert(key) && key.1 >= self.started;
            let read = !new
                && self
                    .items
                    .iter()
                    .find(|item| (item.id, item.arrived) == key)
                    .is_none_or(|item| item.read);
            let item = shown(toast, read);
            if new {
                arrivals.push(item.clone());
            }
            items.push(item);
        }
        newest_first(&mut items);
        items.truncate(MOST);
        newest_first(&mut arrivals);
        self.items = items;
        arrivals
    }

    /// Takes all that Windows has now and returns the lists to give the glass in turn, at `now` (Unix seconds). The
    /// glass drops down the newest of what is new to it and not read, so when that one is to wait in the list, all that
    /// has just arrived is given to it first as read.
    pub fn arrive(&mut self, toasts: &[Toast], rules: Rules, now: i64) -> Vec<Vec<Notification>> {
        let new = self.update(toasts);
        let list = self.view(now, &new);
        let held = new.first().is_some_and(|item| {
            rules.quiet || !rules.banners || !item.drops(rules.screenshots, rules.game)
        });
        if !held {
            return vec![list];
        }
        let mut first = list.clone();
        for item in &mut first {
            item.read |= new.iter().any(|arrived| arrived.id == item.id);
        }
        vec![first, list]
    }

    /// The list as the glass shows it at `now`: each one's time as LiquidNotch's list says it ("5 min", "yesterday"),
    /// but the clock for those `fresh`, which their drop-down shows.
    pub fn view(&self, now: i64, fresh: &[Notification]) -> Vec<Notification> {
        let mut items = self.items.clone();
        for item in &mut items {
            if !fresh.iter().any(|arrived| arrived.id == item.id) {
                item.time = item.when(now);
            }
        }
        items
    }

    /// Newest first.
    pub fn items(&self) -> &[Notification] {
        &self.items
    }

    pub fn stacks(&self) -> Vec<Stack<'_>> {
        stacks(&self.items)
    }

    /// How many were not read yet, for the bell.
    pub fn missed(&self) -> usize {
        self.items.iter().filter(|item| !item.read).count()
    }

    /// The list is looked at.
    pub fn mark_read(&mut self) {
        for item in &mut self.items {
            item.read = true;
        }
    }

    pub fn dismiss(&mut self, id: u64) {
        self.remove(|item| item.id == id);
    }

    /// A whole stack.
    pub fn dismiss_app(&mut self, app_id: &str) {
        self.remove(|item| item.app_id == app_id);
    }

    pub fn clear(&mut self) {
        let items = self.items.clone();
        self.remove(|_| true);
        if !items.is_empty() {
            self.cleared = items;
        }
    }

    /// Puts back what the last `clear` took off, as read (LiquidNotch has no way back): how many.
    pub fn restore(&mut self) -> usize {
        let cleared = std::mem::take(&mut self.cleared);
        let back = cleared.len();
        for mut item in cleared {
            let key = (item.id, item.arrived);
            self.dismissed.remove(&key);
            self.items.retain(|other| (other.id, other.arrived) != key);
            item.read = true;
            self.items.push(item);
        }
        if back > 0 {
            newest_first(&mut self.items);
            self.items.truncate(MOST);
            self.keep_dismissed();
        }
        back
    }

    /// A click: the notification leaves the list, and this is what to open. `put_back` if that fails.
    pub fn open(&mut self, id: u64) -> Option<Activation> {
        let item = self.items.iter().find(|item| item.id == id)?.clone();
        let activation = Activation {
            app_id: item.app_id.clone(),
            app: item.app.clone(),
            arguments: item.launch.clone(),
            protocol: item.protocol,
        };
        self.dismiss(id);
        self.opened.push(item);
        let extra = self.opened.len().saturating_sub(4);
        self.opened.drain(..extra);
        Some(activation)
    }

    /// The one that `open` took and could not be opened comes back (LiquidNotch loses it).
    pub fn put_back(&mut self, id: u64) -> bool {
        let Some(at) = self.opened.iter().position(|item| item.id == id) else {
            return false;
        };
        let mut item = self.opened.remove(at);
        item.read = true;
        let key = (item.id, item.arrived);
        self.dismissed.remove(&key);
        self.items.retain(|other| (other.id, other.arrived) != key);
        self.items.push(item);
        newest_first(&mut self.items);
        self.items.truncate(MOST);
        self.keep_dismissed();
        true
    }

    fn remove(&mut self, which: impl Fn(&Notification) -> bool) {
        let before = self.dismissed.len();
        self.items.retain(|item| {
            let gone = which(item);
            if gone {
                self.dismissed.insert((item.id, item.arrived));
            }
            !gone
        });
        if self.dismissed.len() != before {
            self.keep_dismissed();
        }
    }

    fn keep_dismissed(&mut self) {
        if self.dismissed.len() > DISMISSED {
            let mut keys: Vec<Key> = self.dismissed.drain().collect();
            keys.sort_by_key(|&(_, arrived)| Reverse(arrived));
            self.dismissed.extend(keys.into_iter().take(DISMISSED));
        }
        let Some(file) = &self.file else { return };
        let keys: Vec<&Key> = self.dismissed.iter().collect();
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let new = file.with_extension("tmp");
        if let Ok(bytes) = serde_json::to_vec(&keys)
            && std::fs::write(&new, bytes).is_ok()
        {
            let _ = std::fs::rename(&new, file);
        }
    }
}

/// One app's notifications, newest first.
pub struct Stack<'a> {
    pub app_id: &'a str,
    pub items: Vec<&'a Notification>,
}

/// A stack for each app of `items` (newest first), in the order of the newest of each.
pub fn stacks(items: &[Notification]) -> Vec<Stack<'_>> {
    let mut stacks: Vec<Stack<'_>> = Vec::new();
    for item in items {
        match stacks.iter_mut().find(|stack| stack.app_id == item.app_id) {
            Some(stack) => stack.items.push(item),
            None => stacks.push(Stack {
                app_id: &item.app_id,
                items: vec![item],
            }),
        }
    }
    stacks
}

fn newest_first(items: &mut [Notification]) {
    items.sort_by_key(|item| Reverse((item.arrived, item.id)));
}

fn shown(toast: &Toast, read: bool) -> Notification {
    let content = parse_toast(&toast.payload);
    let (app, accent) = identity(
        &toast.app_id,
        toast.app_name.as_deref(),
        content.header.as_deref(),
    );
    let title = if content.title.is_empty() {
        &app
    } else {
        &content.title
    };
    let arrived = unix(toast.arrived);
    Notification {
        id: toast.id,
        app_id: toast.app_id.clone(),
        title: truncate(title, 90),
        body: truncate(&content.lines.join("\n"), 220),
        time: clock(arrived, &Local),
        app,
        accent,
        read,
        arrived,
        launch: content.launch,
        protocol: content.protocol,
        silent: toast.silent,
    }
}

/// A FILETIME in Unix seconds.
fn unix(filetime: i64) -> i64 {
    filetime / 10_000_000 - TO_1970
}

fn clock<Zone: TimeZone>(arrived: i64, zone: &Zone) -> String
where
    Zone::Offset: fmt::Display,
{
    zone.timestamp_opt(arrived, 0)
        .single()
        .map_or_else(|| "--:--".into(), |at| at.format("%H:%M").to_string())
}

fn truncate(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    text.chars().take(most - 1).chain(['…']).collect()
}

/// What a toast's XML says.
pub struct Content {
    pub title: String,
    /// The lines under the title.
    pub lines: Vec<String>,
    /// The `<header>`'s title, which groups some of one app's toasts.
    pub header: Option<String>,
    /// What the app gets back on a click.
    pub launch: String,
    /// `launch` is an address.
    pub protocol: bool,
}

pub fn parse_toast(xml: &str) -> Content {
    let toast = start_tag(xml, "toast").map_or("", |(tag, _)| tag);
    let mut texts = Vec::new();
    let mut rest = xml;
    while let Some((tag, after)) = start_tag(rest, "text") {
        rest = after;
        if tag.ends_with('/') || attribute(tag, "placement").as_deref() == Some("attribution") {
            continue;
        }
        let Some(end) = after.find("</text>") else {
            break;
        };
        let text = text_of(after[..end].trim());
        if !text.is_empty() {
            texts.push(text);
        }
        rest = &after[end..];
    }
    let mut texts = texts.into_iter();
    Content {
        title: texts.next().unwrap_or_default(),
        lines: texts.collect(),
        header: start_tag(xml, "header")
            .and_then(|(tag, _)| attribute(tag, "title"))
            .filter(|title| !title.trim().is_empty()),
        launch: attribute(toast, "launch").unwrap_or_default(),
        protocol: attribute(toast, "activationType").as_deref() == Some("protocol"),
    }
}

/// The first `<name …>` start tag in `xml`: what is in it after the name, and what follows it.
fn start_tag<'a>(xml: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    let open = format!("<{name}");
    let mut rest = xml;
    loop {
        let after = &rest[rest.find(&open)? + open.len()..];
        if after.starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/') {
            let end = tag_end(after)?;
            return Some((&after[..end], &after[end + 1..]));
        }
        rest = after;
    }
}

/// Where a tag ends: a '>' inside a quoted value does not end it.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    tag.find(|c: char| match quote {
        Some(open) => {
            if c == open {
                quote = None;
            }
            false
        }
        None => {
            if c == '"' || c == '\'' {
                quote = Some(c);
            }
            c == '>'
        }
    })
}

/// A start tag's attribute, its references read.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some((key, value)) = rest.split_once('=') {
        let value = value.trim_start();
        let quote = value.chars().next().filter(|&c| c == '"' || c == '\'')?;
        let (value, after) = value[1..].split_once(quote)?;
        if key.trim() == name {
            return Some(decode(value));
        }
        rest = after;
    }
    None
}

/// An element's text: CDATA as it is, other text with its references read.
fn text_of(content: &str) -> String {
    match content
        .strip_prefix("<![CDATA[")
        .and_then(|content| content.strip_suffix("]]>"))
    {
        Some(plain) => plain.trim().to_string(),
        None => decode(content),
    }
}

/// Reads XML's character references.
fn decode(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        rest = &rest[at..];
        let (c, length) = reference(rest).unwrap_or(('&', 1));
        decoded.push(c);
        rest = &rest[length..];
    }
    decoded.push_str(rest);
    decoded
}

/// The character that the reference at the start of `text` stands for, and the reference's length.
fn reference(text: &str) -> Option<(char, usize)> {
    let end = text.find(';').filter(|&end| end <= 10)?;
    let c = match &text[1..end] {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        name => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    };
    Some((c, end + 1))
}

/// Apps known by a part of their AppUserModelId, with the name and colour to show; the first that fits wins.
const KNOWN: [(&str, &str, [u8; 3]); 24] = [
    ("discord", "Discord", [88, 101, 242]),
    ("whatsapp", "WhatsApp", [37, 211, 102]),
    ("telegram", "Telegram", [42, 171, 238]),
    ("spotify", "Spotify", [30, 215, 96]),
    ("steam", "Steam", [102, 192, 244]),
    ("brave", "Brave", [251, 84, 43]),
    ("chrome", "Chrome", [66, 133, 244]),
    ("firefox", "Firefox", [255, 113, 57]),
    ("msedge", "Edge", [50, 190, 200]),
    ("outlook", "Outlook", [10, 132, 255]),
    (
        "microsoft.windowscommunicationsapps",
        "Mail",
        [10, 132, 255],
    ),
    ("teams", "Teams", [98, 100, 167]),
    ("slack", "Slack", [224, 30, 90]),
    ("battle.net", "Battle.net", [0, 174, 255]),
    ("epicgames", "Epic Games", [200, 200, 210]),
    ("xbox", "Xbox", [16, 185, 16]),
    ("nvidia", "NVIDIA", [118, 185, 0]),
    ("powershell", "PowerShell", [56, 120, 220]),
    ("windowsterminal", "Terminal", [76, 194, 255]),
    ("windows.defender", "Windows Security", [59, 130, 246]),
    ("securityhealth", "Windows Security", [59, 130, 246]),
    ("windows.systemtoast", "System", [91, 184, 255]),
    ("microsoft.windows.", "System", [91, 184, 255]),
    ("windowsupdate", "Windows Update", [56, 189, 248]),
];

/// An app's name and colour: a known app's, else the shell's name for it, else the toast header's, else a word of its
/// AppUserModelId.
pub fn identity(app_id: &str, shell_name: Option<&str>, header: Option<&str>) -> (String, [u8; 3]) {
    let lower = app_id.to_lowercase();
    if let Some(&(_, name, colour)) = KNOWN.iter().find(|(part, ..)| lower.contains(part)) {
        return (name.to_string(), colour);
    }
    let name = [shell_name, header]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .map_or_else(|| name_of(app_id), str::to_string);
    let colour = colour_of(&name);
    (name, colour)
}

/// "…\WindowsPowerShell\v1.0\powershell.exe" gives "Powershell", "Contoso.Weird_abc!App" gives "Weird".
fn name_of(app_id: &str) -> String {
    let name = app_id.split('!').next().unwrap_or(app_id);
    let name = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let name = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name);
    let name = name.rsplit('.').next().unwrap_or(name);
    let mut letters = name.split('_').next().unwrap_or(name).trim().chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => "App".into(),
    }
}

/// A colour of its own for each name: the name's FNV hash as a hue. Violet to pink (235..345) is left out: the glass has none.
fn colour_of(name: &str) -> [u8; 3] {
    let hash = name.bytes().fold(2_166_136_261_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    let at = (hash % 250) as f32;
    let hue = if at < 235.0 { at } else { at + 110.0 };
    let (saturation, value) = (0.62_f32, 0.95_f32);
    let c = value * saturation;
    let x = c * (1.0 - (((hue / 60.0) % 2.0) - 1.0).abs());
    let m = value - c;
    let (r, g, b) = match (hue / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r, g, b].map(|channel| ((channel + m) * 255.0) as u8)
}

/// What a click on a notification asks Windows for.
#[derive(Clone, PartialEq)]
pub struct Activation {
    pub app_id: String,
    /// The app's name, to say that it could not be opened.
    pub app: String,
    pub arguments: String,
    /// `arguments` is an address.
    pub protocol: bool,
}

impl fmt::Debug for Activation {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Activation")
            .field("app_id", &self.app_id)
            .field("protocol", &self.protocol)
            .finish_non_exhaustive()
    }
}

/// What a click on a notification's address does: kinds that only show something open at once, those that can run code
/// never, and any other only after a yes that shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Open,
    Ask,
    Never,
}

const SHOWS: [&str; 11] = [
    "http",
    "https",
    "mailto",
    "ms-settings",
    "ms-windows-store",
    "msteams",
    "slack",
    "discord",
    "spotify",
    "whatsapp",
    "zoommtg",
];
/// Schemes whose addresses can run code, or have been used to.
const RUNS_CODE: [&str; 15] = [
    "file",
    "shell",
    "javascript",
    "data",
    "vbscript",
    "vbs",
    "ms-msdt",
    "search-ms",
    "ms-appinstaller",
    "ms-officecmd",
    "mk",
    "res",
    "its",
    "ms-its",
    "mhtml",
];

/// The rule for a notification's address; one with characters that could break out of its handler's command line never
/// opens.
pub fn link(address: &str) -> Link {
    let Some((scheme, rest)) = address.split_once(':') else {
        return Link::Never;
    };
    // One letter would be a drive.
    let formed = scheme.len() >= 2
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        && !rest.is_empty()
        && !address.chars().any(|c| c == '"' || c.is_control());
    let scheme = scheme.to_ascii_lowercase();
    if !formed || RUNS_CODE.contains(&scheme.as_str()) {
        Link::Never
    } else if SHOWS.contains(&scheme.as_str()) {
        Link::Open
    } else {
        Link::Ask
    }
}

/// A class id as the registry and manifests write it, "{9F4C2855-…}"; not the empty one.
pub fn parse_guid(text: &str) -> Option<u128> {
    let digits: String = text
        .trim()
        .trim_start_matches('{')
        .trim_end_matches('}')
        .split('-')
        .collect();
    if digits.len() != 32 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&digits, 16)
        .ok()
        .filter(|&class| class != 0)
}

/// The class of the notification activator that a package's `AppxManifest.xml` declares.
pub fn manifest_activator(manifest: &str) -> Option<u128> {
    let (_, after) = manifest.split_once("ToastActivatorCLSID=")?;
    let quote = after.chars().next().filter(|&c| c == '"' || c == '\'')?;
    parse_guid(after[1..].split(quote).next()?)
}

/// Whether the package with this full name ("Name_1.0.0.0_x64__publisher") is that of a Store app's AppUserModelId
/// ("Name_publisher!App"), and not one of its resource splits.
pub fn in_family(app_id: &str, package: &str) -> bool {
    let Some((name, publisher)) = app_id
        .split_once('!')
        .and_then(|(family, _)| family.rsplit_once('_'))
    else {
        return false;
    };
    let package = package.to_lowercase();
    package.starts_with(&format!("{}_", name.to_lowercase()))
        && package.ends_with(&format!("_{}", publisher.to_lowercase()))
        && !package.contains("_neutral_split")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chrono::FixedOffset;

    use super::*;

    fn toast(id: u64, app: &str, at: i64) -> Toast {
        Toast {
            id,
            arrived: (at + TO_1970) * 10_000_000,
            app_id: app.into(),
            payload: format!(
                "<toast launch='{id}'><visual><binding><text>secret {id}</text></binding></visual></toast>"
            ),
            ..Toast::default()
        }
    }

    fn ids(items: &[Notification]) -> Vec<u64> {
        items.iter().map(|item| item.id).collect()
    }

    #[test]
    fn reads_what_a_toast_says_and_where_a_click_goes() {
        let content = parse_toast(
            r#"<toast duration="short" launch="x>y" activationType="protocol"><visual><binding template="ToastGeneric"><text id="1">Scan needed</text><text id="2">Protect your device &amp; data.</text></binding></visual><actions><action content="Ignore" arguments="dismiss"/></actions><header id="d" title="Windows Security" arguments=""/></toast>"#,
        );
        assert_eq!(content.title, "Scan needed");
        assert_eq!(content.lines, ["Protect your device & data."]);
        assert_eq!(content.header.as_deref(), Some("Windows Security"));
        assert_eq!((content.launch.as_str(), content.protocol), ("x>y", true));

        let content = parse_toast(
            "<?xml version='1.0'?><toast launch='chat=5&amp;m=2'><visual><binding><text>Mario</text><text\n id='2'><![CDATA[<3 & co]]></text><text placement=\"attribution\">via Mail</text><text/><text>Ciao &#128512; &lt;3</text></binding></visual><actions><action activationType=\"protocol\"/></actions></toast>",
        );
        assert_eq!(content.title, "Mario");
        assert_eq!(content.lines, ["<3 & co", "Ciao 😀 <3"]);
        assert_eq!(
            (content.launch.as_str(), content.protocol),
            ("chat=5&m=2", false)
        );

        let columns = ["7", "133801000000000000", "a", "<toast/>"];
        let row = columns.map(|column| Some(column.as_bytes().to_vec()));
        let read = Toast::from_row(row.to_vec()).unwrap();
        assert_eq!(
            (read.id, read.arrived, read.app_id.as_str()),
            (7, 133_801_000_000_000_000, "a")
        );
        assert!(Toast::from_row(vec![None; 4]).is_none());
    }

    #[test]
    fn names_the_app() {
        let weird = "Contoso.Weird_abc!App";
        for (app, shell, header, name) in [
            ("com.squirrel.Discord.Discord", None, None, "Discord"),
            ("x.WhatsAppDesktop_cv1g1!App", Some("x"), None, "WhatsApp"),
            ("Windows.Defender.Security", None, None, "Windows Security"),
            (weird, Some("Contoso"), Some("Hub"), "Contoso"),
            (weird, None, Some("Hub"), "Hub"),
            (weird, None, Some("  "), "Weird"),
            (r"{1AC14E77}\tools\backup.exe", None, None, "Backup"),
        ] {
            assert_eq!(identity(app, shell, header).0, name, "{app}");
        }
    }

    #[test]
    fn a_known_app_takes_its_brand_colour_and_any_other_a_hue_of_its_name() {
        let discord = identity("com.squirrel.Discord.Discord", None, None);
        assert_eq!(discord.1, [88, 101, 242]);
        // Saturation .62 and value .95 of the hue
        for name in ["Contoso", "Weird", "Backup"] {
            let [r, g, b] = colour_of(name);
            assert_eq!(
                (r.max(g).max(b), r.min(g).min(b)),
                (242, 92),
                "{name}: {r} {g} {b}"
            );
        }
        assert_ne!(colour_of("Contoso"), colour_of("Backup"));
    }

    #[test]
    fn only_what_arrives_after_the_start_drops_down() {
        let mut center = Center::new(UNIX_EPOCH + Duration::from_secs(1_000));
        let drops = center.update(&[toast(2, "a", 1_100), toast(1, "a", 900)]);
        assert_eq!(ids(&drops), [2]);
        assert_eq!((ids(center.items()), center.missed()), (vec![2, 1], 1));
        // An older one that comes into Windows' newest 50 later is not new.
        let drops = center.update(&[toast(2, "a", 1_100), toast(1, "a", 900), toast(0, "a", 500)]);
        assert!(drops.is_empty() && center.missed() == 1);
        center.mark_read();
        let drops = center.update(&[toast(3, "b", 1_200), toast(2, "a", 1_100)]);
        assert_eq!((ids(&drops), center.missed()), (vec![3], 1));
        assert_eq!(ids(center.items()), [3, 2], "what Windows removed goes");
        let printed = format!("{:?} {drops:?}", toast(9, "a", 0));
        assert!(!printed.contains("secret"), "{printed}");
    }

    #[test]
    fn a_dismissed_one_stays_gone_until_windows_shows_it_anew() {
        let mut center = Center::new(UNIX_EPOCH);
        let toasts = [
            toast(4, "b", 40),
            toast(3, "a", 30),
            toast(2, "c", 20),
            toast(1, "a", 10),
        ];
        center.update(&toasts);
        let order: Vec<u64> = center
            .stacks()
            .iter()
            .flat_map(|stack| &stack.items)
            .map(|item| item.id)
            .collect();
        assert_eq!((center.stacks().len(), order), (3, vec![4, 3, 1, 2]));
        assert_eq!(
            center.open(3),
            Some(Activation {
                app_id: "a".into(),
                app: "A".into(),
                arguments: "3".into(),
                protocol: false,
            })
        );
        center.dismiss(4);
        center.dismiss_app("c");
        center.update(&toasts);
        assert_eq!(ids(center.items()), [1]);
        center.clear();
        let drops = center.update(&[toast(3, "a", 50), toast(1, "a", 10)]);
        assert_eq!((ids(&drops), ids(center.items())), (vec![3], vec![3]));
        center.clear();
        assert_eq!((center.restore(), center.restore()), (1, 0));
        center.update(&[toast(3, "a", 50)]);
        assert_eq!((ids(center.items()), center.missed()), (vec![3], 0));
    }

    #[test]
    fn a_dismissal_outlives_a_restart_and_one_that_did_not_open_comes_back() {
        let dir = std::env::temp_dir().join(format!("beekeeper-dismissed-{}", std::process::id()));
        let file = dir.join("dismissed.json");
        let _ = std::fs::remove_file(&file);
        let toasts = [toast(2, "a", 20), toast(1, "b", 10)];
        let mut center = Center::new(UNIX_EPOCH).remembering(file.clone());
        center.update(&toasts);
        center.dismiss(1);
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(!saved.contains("secret"), "{saved}");
        let mut center = Center::new(UNIX_EPOCH).remembering(file.clone());
        center.update(&toasts);
        assert_eq!(ids(center.items()), [2]);
        center.open(2);
        assert!(center.items().is_empty());
        assert!(center.put_back(2) && !center.put_back(2));
        assert_eq!((ids(center.items()), center.missed()), (vec![2], 0));
        let mut center = Center::new(UNIX_EPOCH).remembering(file);
        center.update(&toasts);
        assert_eq!(ids(center.items()), [2]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn drops_down_unless_windows_or_a_game_hold_it_back() {
        let mut held = toast(1, "a", 10);
        held.silent = true;
        assert!(!shown(&held, false).drops(false, false));
        let snip = shown(
            &toast(2, "Microsoft.ScreenSketch_8wekyb3d8bbwe!App", 10),
            false,
        );
        assert!(snip.drops(false, false));
        assert!(!snip.drops(true, false) && !snip.drops(false, true));
    }

    #[test]
    fn one_to_wait_is_given_to_the_glass_as_read_first() {
        let free = Rules {
            quiet: false,
            banners: true,
            screenshots: true,
            game: false,
        };
        let snip = "Microsoft.ScreenSketch_8wekyb3d8bbwe!App";
        for (rules, app, lists) in [
            (free, "a", 1),
            (
                Rules {
                    quiet: true,
                    ..free
                },
                "a",
                2,
            ),
            (
                Rules {
                    banners: false,
                    ..free
                },
                "a",
                2,
            ),
            (Rules { game: true, ..free }, "a", 2),
            (free, snip, 2),
            (
                Rules {
                    screenshots: false,
                    ..free
                },
                snip,
                1,
            ),
        ] {
            let mut center = Center::new(UNIX_EPOCH);
            let given = center.arrive(&[toast(1, app, 50)], rules, 60);
            assert_eq!(given.len(), lists, "{rules:?} {app}");
            assert_eq!(given[0][0].read, lists == 2, "{rules:?} {app}");
            // It still lands in the list, unread.
            assert!(!given[lists - 1][0].read && center.missed() == 1);
        }
        // Nothing new: one list.
        let mut center = Center::new(UNIX_EPOCH);
        center.arrive(&[toast(1, "a", 50)], free, 60);
        let quiet = Rules {
            quiet: true,
            ..free
        };
        assert_eq!(center.arrive(&[toast(1, "a", 50)], quiet, 70).len(), 1);
    }

    #[test]
    fn the_list_says_how_long_ago_but_the_drop_down_the_clock() {
        let mut center = Center::new(UNIX_EPOCH);
        let clock = shown(&toast(1, "a", 100), false).time;
        let free = Rules {
            quiet: false,
            banners: true,
            screenshots: true,
            game: false,
        };
        assert_eq!(
            center.arrive(&[toast(1, "a", 100)], free, 400)[0][0].time,
            clock
        );
        assert_eq!(center.view(400, &[])[0].time, "5 min");
        assert_eq!(center.view(130, &[])[0].time, "now");
        assert_eq!(
            center.items()[0].time,
            clock,
            "the list itself is unchanged"
        );
    }

    #[test]
    fn the_newest_fifty_are_kept_and_long_words_cut() {
        let toasts: Vec<Toast> = (0..60).map(|id| toast(id, "a", 100 + id as i64)).collect();
        let mut center = Center::new(UNIX_EPOCH);
        center.update(&toasts);
        let kept = ids(center.items());
        assert_eq!(
            (kept.len(), kept.first(), kept.last()),
            (MOST, Some(&59), Some(&10))
        );

        let mut long = toast(1, "Contoso.Weird_abc!App", 10);
        long.payload = format!(
            "<toast><visual><binding><text>{}</text><text>{}</text><text>{}</text></binding></visual></toast>",
            "t".repeat(100),
            "b".repeat(200),
            "c".repeat(100),
        );
        let item = shown(&long, false);
        assert_eq!(item.title, "t".repeat(89) + "…");
        assert_eq!(item.body, "b".repeat(200) + "\n" + &"c".repeat(18) + "…");
        long.payload = "<toast/>".into();
        assert_eq!(
            shown(&long, false).title,
            "Weird",
            "no words: the app's name"
        );
    }

    #[test]
    fn notifications_are_read_unless_switched_off() {
        assert!(enabled(&serde_json::json!({})));
        assert!(enabled(
            &serde_json::json!({ "notch": { "notifications": true } })
        ));
        assert!(!enabled(
            &serde_json::json!({ "notch": { "notifications": false } })
        ));
    }

    #[test]
    fn says_when_it_arrived() {
        let zone = FixedOffset::east_opt(3_600).unwrap();
        assert_eq!(clock(13 * 3_600 + 5 * 60, &zone), "14:05");
        let mut item = shown(&toast(1, "a", 1_000), false);
        item.time = "14:05".into();
        let ages = [30, 400, 7_200, 90_000, 300_000];
        let said = ages.map(|age| item.when(1_000 + age));
        assert_eq!(said, ["now", "6 min", "14:05", "yesterday", "3 days"]);
    }

    #[test]
    fn an_address_opens_at_once_only_when_it_shows_something() {
        for (address, said) in [
            ("https://example.com/x", Link::Open),
            ("ms-settings:display", Link::Open),
            ("discord://channels/1/2", Link::Open),
            ("t3code://threads/a/b", Link::Ask),
            ("steam://run/10", Link::Ask),
            ("file:///C:/x.exe", Link::Never),
            ("shell:startup", Link::Never),
            ("JavaScript:alert(1)", Link::Never),
            ("ms-msdt:/id x", Link::Never),
            ("https://a\" --new-window", Link::Never),
            ("https:", Link::Never),
            ("dismiss", Link::Never),
            (r"C:\x.exe", Link::Never),
            ("", Link::Never),
        ] {
            assert_eq!(link(address), said, "{address}");
        }
    }

    #[test]
    fn finds_a_store_apps_activator() {
        let app = "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App";
        let packages = [
            ("5319275A.WhatsAppDesktop_2.24.1.0_x64__cv1g1gvanyjgm", true),
            (
                "5319275A.WhatsAppDesktop_2.24.1.0_neutral_split.scale-200_cv1g1gvanyjgm",
                false,
            ),
            ("Other.App_1.0.0.0_x64__cv1g1gvanyjgm", false),
        ];
        for (package, ours) in packages {
            assert_eq!(in_family(app, package), ours, "{package}");
        }
        let manifest = r#"<x ToastActivatorCLSID="9e2e3ab8-1a1d-4a5f-8b0a-0b8a5a6a7f10"/>"#;
        let class = 0x9e2e3ab8_1a1d_4a5f_8b0a_0b8a5a6a7f10_u128;
        assert_eq!(manifest_activator(manifest), Some(class));
        assert_eq!(parse_guid("{00000000-0000-0000-0000-000000000000}"), None);
        assert_eq!(parse_guid("{1234}"), None);
    }
}
