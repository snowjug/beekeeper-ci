//! What a workspace is (`shared/hive/tools/workspaces`): a name and a few apps, files and web pages that are opened
//! together, as `workspaces.json` holds them, and the one that the windows on the screen make.

use chrono::Utc;
use icu_normalizer::ComposingNormalizerBorrowed;
use serde_json::{Value, json};
use url::Url;

use crate::apps::{AppKind, InstalledApp, Started, program_identity, program_name_of_file};
use crate::arrange::{self, Monitor};
use crate::commands::Context;
use crate::commands::normalize::normalize;
use crate::commands::web::{js, read_workspace};
use crate::scroll::engine::Area;
use crate::security::safe_url;
use crate::text::{is_hidden, js_trim};

pub const MAX_WORKSPACES: usize = 20;
pub const MAX_ITEMS: usize = 8;
pub const MAX_NAME: usize = 40;
const MAX_APP: usize = 60;
const MAX_PATH: usize = 400;
const MAX_URL: usize = 2000;
/// The places of a monitor that a window can be kept in (`SNAPS`).
const SLOTS: [&str; 14] = [
    "left",
    "right",
    "top",
    "bottom",
    "top-left",
    "top-right",
    "bottom-left",
    "bottom-right",
    "left-third",
    "middle-third",
    "right-third",
    "left-two-thirds",
    "right-two-thirds",
    "center",
];
/// How far each edge of a window may be from a place's and still be in it, as a part of the work area.
const SLOT_TOLERANCE: f64 = 0.02;
/// Many apps show their windows in "mmc", the consoles of Windows.
const SHARED_BY_MANY: &str = "mmc";
/// Another program draws the window of a shell: none can be told to be the one that was opened.
const SHELLS: [&str; 3] = ["cmd", "powershell", "pwsh"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A program, by the name that the person knows it by, and the place that its window goes to.
    App {
        app: String,
        slot: Option<&'static str>,
    },
    File {
        path: String,
    },
    Url {
        url: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// A UUID: a name can be changed.
    pub id: String,
    pub name: String,
    pub items: Vec<Item>,
}

/// One line that a reader sees whole (`seenAsOneLine`); the joiners and forms of emoji are let through, and the
/// variation selectors that pick a form of a Han character (in Japanese names).
fn one_line(text: &str) -> bool {
    let mut before = None;
    !text.chars().any(|c| {
        let form_of_han = matches!(c, '\u{e0100}'..='\u{e01ef}') && before.is_some_and(is_han);
        before = Some(c);
        c.is_control()
            || (is_hidden(c)
                && !matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe0e}' | '\u{fe0f}')
                && !form_of_han)
    })
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// `text`, trimmed, when it is one line of at most `max` characters.
fn text_of(text: &str, max: usize) -> Option<&str> {
    let text = js_trim(text);
    (!text.is_empty() && text.encode_utf16().count() <= max && one_line(text)).then_some(text)
}

/// `name` as the kept file holds it, when it can.
pub fn kept_name(name: &str) -> Option<&str> {
    text_of(name, MAX_NAME)
}

/// The name of a program as a workspace keeps it: never a path or a command line (`ProgramNameSchema`).
pub fn app_name(text: &str) -> Option<&str> {
    text_of(text, MAX_APP)
        .filter(|name| !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']))
}

/// A file by its full path on a drive; elsewhere than on Windows, by a path from the root.
fn file_path(text: &str) -> Option<&str> {
    let path = text_of(text, MAX_PATH)?;
    let bytes = path.as_bytes();
    let on_drive = bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && matches!(bytes.get(2), Some(b'\\' | b'/'));
    (on_drive || (!cfg!(windows) && path.starts_with('/'))).then_some(path)
}

/// An https address that names a site, without a name and password.
fn web_address(text: &str) -> Option<&str> {
    let url = text_of(text, MAX_URL)?;
    let site = url
        .get(..8)
        .filter(|start| start.eq_ignore_ascii_case("https://"))
        .and(url.get(8..))?;
    // A slash there would make the first word of the path the site.
    (site.starts_with(|c: char| c != '/' && c != '\\') && safe_url(url).is_some()).then_some(url)
}

/// Whether the object has no other fields than these.
fn only(value: &Value, fields: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|object| object.keys().all(|key| fields.contains(&key.as_str())))
}

impl Item {
    /// None for what is no item of a workspace (`WorkspaceItemSchema`).
    fn read(value: &Value) -> Option<Self> {
        let text = |name: &str| value[name].as_str();
        match text("kind")? {
            "app" if only(value, &["kind", "app", "slot"]) => Some(Self::App {
                app: app_name(text("app")?)?.to_string(),
                slot: match value.get("slot") {
                    None => None,
                    Some(slot) => Some(SLOTS.into_iter().find(|known| slot == *known)?),
                },
            }),
            "file" if only(value, &["kind", "path"]) => Some(Self::File {
                path: file_path(text("path")?)?.to_string(),
            }),
            "url" if only(value, &["kind", "url"]) => Some(Self::Url {
                url: web_address(text("url")?)?.to_string(),
            }),
            _ => None,
        }
    }

    fn to_json(&self) -> Value {
        match self {
            Self::App {
                app,
                slot: Some(slot),
            } => json!({ "kind": "app", "app": app, "slot": slot }),
            Self::App { app, slot: None } => json!({ "kind": "app", "app": app }),
            Self::File { path } => json!({ "kind": "file", "path": path }),
            Self::Url { url } => json!({ "kind": "url", "url": url }),
        }
    }
}

fn is_uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

impl Workspace {
    /// None for what is no workspace as the file holds one (`StoredWorkspaceSchema`).
    pub fn read(value: &Value) -> Option<Self> {
        if !only(value, &["id", "name", "items"]) {
            return None;
        }
        let id = value["id"].as_str().filter(|id| is_uuid(id))?;
        let name = text_of(value["name"].as_str()?, MAX_NAME)?;
        let items = value["items"].as_array()?;
        if items.is_empty() || items.len() > MAX_ITEMS {
            return None;
        }
        Some(Self {
            id: id.to_string(),
            name: name.to_string(),
            items: items.iter().map(Item::read).collect::<Option<Vec<_>>>()?,
        })
    }

    pub fn to_json(&self) -> Value {
        let items: Vec<Value> = self.items.iter().map(Item::to_json).collect();
        json!({ "id": self.id, "name": self.name, "items": items })
    }
}

/// What tells one name from another (`workspaceKey`): lower case, one space between its words, composed one way.
pub fn name_key(name: &str) -> String {
    let composed = ComposingNormalizerBorrowed::new_nfkc().normalize(name);
    js::single_spaces(&composed.to_lowercase())
        .trim()
        .to_string()
}

/// Whether `said`, as the words that start a workspace were read, is this name: itself, or with the "my" or "the" that
/// the words took away (`saysWorkspace`).
pub fn says(said: &str, name: &str) -> bool {
    let kept = name_key(name);
    let key = name_key(said);
    kept == key || kept == format!("my {key}") || kept == format!("the {key}")
}

/// The workspace that a name is, in any case and with any spaces between its words.
pub fn find<'a>(all: &'a [Workspace], name: &str) -> Option<&'a Workspace> {
    let key = name_key(name);
    all.iter()
        .find(|one| !key.is_empty() && name_key(&one.name) == key)
}

/// `find`, also with the "my" or "the" that the words around the name took away.
pub fn lookup<'a>(all: &'a [Workspace], name: &str) -> Option<&'a Workspace> {
    find(all, name)
        .or_else(|| find(all, &format!("my {name}")))
        .or_else(|| find(all, &format!("the {name}")))
}

/// Whether "start <name> workspace" is read back as starting this name, so that it can be started (`isSayable`).
pub fn is_sayable(name: &str) -> bool {
    let input = normalize(&format!("start {name} workspace"));
    let context = Context {
        now: 0,
        zone: &Utc,
        heard: false,
        turns: &[],
    };
    read_workspace(&input, &context).is_some_and(|found| {
        found.slots["action"] == "start"
            && found.slots["name"]
                .as_str()
                .is_some_and(|said| says(said, name))
    })
}

/// "on the left half", "in the center" (`placeWords`).
fn place_words(slot: &str) -> &'static str {
    match slot {
        "left" => "on the left half",
        "right" => "on the right half",
        "top" => "on the top half",
        "bottom" => "on the bottom half",
        "top-left" => "on the top left corner",
        "top-right" => "on the top right corner",
        "bottom-left" => "on the bottom left corner",
        "bottom-right" => "on the bottom right corner",
        "left-third" => "on the left third",
        "middle-third" => "on the middle third",
        "right-third" => "on the right third",
        "left-two-thirds" => "on the left two thirds",
        "right-two-thirds" => "on the right two thirds",
        _ => "in the center",
    }
}

/// What an item is called (`describeItem`): a program and its place, a file by its own name, a page by its site. `quote`
/// is put around the name that the item holds.
pub fn describe(item: &Item, quote: impl Fn(&str) -> String) -> String {
    match item {
        Item::App { app, slot } => {
            let app = quote(program_name_of_file(app));
            match slot {
                Some(slot) => format!("{app}, {}", place_words(slot)),
                None => app,
            }
        }
        Item::File { path } => {
            let name = path
                .split(['\\', '/'])
                .rfind(|part| !part.is_empty())
                .unwrap_or(path);
            format!("the file {}", quote(name))
        }
        Item::Url { url } => {
            let host = Url::parse(url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_string));
            format!(
                "the page {}",
                quote(host.as_deref().unwrap_or("a web address"))
            )
        }
    }
}

/// The address of a page as it is shown: the site and the path, and only a mark where a query or a fragment follows, as
/// they may hold a code or a name (`addressOf`).
pub fn address_of(url: &str) -> String {
    let Ok(parsed) = Url::parse(url) else {
        return "a web address".to_string();
    };
    let query = if parsed.query().is_some_and(|query| !query.is_empty()) {
        "?\u{2026}"
    } else {
        ""
    };
    let fragment = if parsed.fragment().is_some_and(|part| !part.is_empty()) {
        "#\u{2026}"
    } else {
        ""
    };
    format!(
        "{}{}{query}{fragment}",
        parsed.origin().ascii_serialization(),
        parsed.path()
    )
}

/// The place of the work area that a window is in, or none (`slotOf`).
fn slot_of(frame: Area, work: Area) -> Option<&'static str> {
    if frame.width <= 0 || frame.height <= 0 || work.width <= 0 || work.height <= 0 {
        return None;
    }
    let across = f64::from(work.width) * SLOT_TOLERANCE;
    let down = f64::from(work.height) * SLOT_TOLERANCE;
    let off = |a: i32, b: i32, by: f64| f64::from(a.abs_diff(b)) / by;
    SLOTS
        .into_iter()
        .map(|slot| {
            let place = arrange::snap(work, slot);
            let farthest = off(frame.x, place.x, across)
                .max(off(frame.x + frame.width, place.x + place.width, across))
                .max(off(frame.y, place.y, down))
                .max(off(frame.y + frame.height, place.y + place.height, down));
            (slot, farthest)
        })
        .filter(|(_, farthest)| *farthest <= 1.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(slot, _)| slot)
}

/// The name of a window's program as a workspace keeps it; none for one that no workspace may hold.
fn window_name(app: &str) -> Option<String> {
    // The system gives the name without its ".exe": one that still ends in it is that of a file "x.exe.exe".
    let file = if app.to_lowercase().ends_with(".exe") {
        format!("{app}.exe")
    } else {
        app.to_string()
    };
    let name = program_name_of_file(&file).to_lowercase();
    (name == name.trim())
        .then(|| app_name(&name).map(str::to_string))
        .flatten()
}

/// The items that the windows make (`captureItems`), the one on top first: each program once, with the place of its
/// monitor that its window is in. At most as many as a workspace holds.
pub fn captured(windows: &[(&str, Area)], monitors: &[Monitor]) -> Vec<Item> {
    let mut items = Vec::new();
    let mut taken = Vec::new();
    for &(app, frame) in windows {
        if items.len() >= MAX_ITEMS {
            break;
        }
        let Some(app) = window_name(app).filter(|app| !taken.contains(app)) else {
            continue;
        };
        let slot = (!monitors.is_empty())
            .then(|| arrange::monitor_of(frame, monitors))
            .and_then(|monitor| slot_of(frame, monitor.work));
        taken.push(app.clone());
        items.push(Item::App { app, slot });
    }
    items
}

/// How many programs have a window and are not among the items (`programsLeftOut`).
pub fn left_out(windows: &[(&str, Area)], items: &[Item]) -> usize {
    let kept: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            Item::App { app, .. } => Some(app.as_str()),
            _ => None,
        })
        .collect();
    let mut left: Vec<String> = windows
        .iter()
        .filter_map(|&(app, _)| window_name(app))
        .filter(|app| !kept.contains(&app.as_str()))
        .collect();
    left.sort();
    left.dedup();
    left.len()
}

/// The program by which the window of an app that was started is found: the one that it starts, else the name that the
/// workspace holds. None when none is to be looked for (`programOf` of service.ts).
pub fn window_program(app: &InstalledApp, started: Option<Started>, item: &str) -> Option<String> {
    let program = started
        .map(|told| told.program)
        .filter(|program| program != SHARED_BY_MANY)
        .unwrap_or_else(|| program_name_of_file(item).to_string());
    let shell = SHELLS.contains(&program_identity(&program).as_str())
        || (app.kind == AppKind::Builtin
            && SHELLS.contains(&program_identity(&app.target).as_str()));
    (!shell && program == program.trim()).then_some(program)
}
