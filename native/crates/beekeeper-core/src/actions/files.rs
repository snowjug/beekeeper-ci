//! Looking for files by name (`commands/tools/searchFiles.ts`), while it is on in Settings > Tools: the files found, and
//! opening or showing one of them by its number. Names and paths keep to this PC.

use std::path::Path;

use serde_json::{Value, json};

use super::{Outcome, Run};
use crate::commands::Zone;
use crate::commands::web::js;
use crate::file_query::{self, Query, day_text, size_text};
use crate::file_search::{FoundFile, Limits, Walked};
use crate::text::{js_trim, strip_hidden};

/// The most that is listed.
const LISTED: usize = 10;
const TRUNCATED: &str =
    " I looked at a part of your folders only: say more about what you want to be sure.";
const UNREAD: &str = " Some folders could not be read.";

/// What the search could not see, said after what it found.
fn missed(walked: &Walked) -> String {
    let truncated = if walked.truncated { TRUNCATED } else { "" };
    let unread = if walked.unread { UNREAD } else { "" };
    format!("{truncated}{unread}")
}

/// Off in Settings > Tools, or Guardian's permission to read files is taken away.
fn unavailable(run: &Run) -> Option<Outcome> {
    let (tone, icon, title, detail) = if !run.files_on {
        (
            "neutral",
            "settings",
            "Looking for files is off",
            "Turn it on in Settings > Tools. It reads the names of the files and folders in your Documents, Desktop, \
             Downloads and Pictures folders. What it finds stays on this PC.",
        )
    } else if run.files_denied {
        (
            "warning",
            "lock",
            "Reading your files is off",
            "You turned off Beekeeper's permission to read files in Settings > Guardian.",
        )
    } else {
        return None;
    };
    Some(Outcome {
        cards: vec![run.status(tone, icon, title, Some(detail))],
        speech: Some(format!("{title}.")),
        ..Outcome::default()
    })
}

/// Whether the files tools may be used: Settings > Tools has finding files on, and Guardian may read files.
pub fn files_allowed(settings: &Value) -> bool {
    settings["tools"]["files"] == true && settings["guardian"]["fileAccess"] != "deny"
}

/// Whether Settings > Tools has `switch` ("fileChanges" or "duplicates") on, and Guardian may use files.
pub fn tool_allowed(settings: &Value, switch: &str) -> bool {
    settings["tools"][switch] == true && settings["guardian"]["fileAccess"] != "deny"
}

/// Switched off, or the permission taken away, while the files were looked at.
fn withdrawn(run: &Run) -> Option<Outcome> {
    (!run.platform.may_use_files()).then(|| Outcome {
        cards: vec![run.status(
            "warning",
            "lock",
            "Looking for files is off",
            Some("It was switched off meanwhile, so nothing was shown or opened."),
        )],
        speech: Some("Looking for files is off.".to_string()),
        keeps_here: true,
        ..Outcome::default()
    })
}

pub(super) fn search(slots: &Value, run: &Run) -> Outcome {
    if let Some(refused) = unavailable(run) {
        return refused;
    }
    let zone = run.context.zone;
    let request = slots["request"].as_str().unwrap_or_default();
    let query = file_query::parse(request, run.context.now, zone);
    if query.is_empty() {
        let detail = "For example: \"find PDFs about taxes from last month\".";
        return Outcome {
            cards: vec![run.status("neutral", "search", "What should I look for?", Some(detail))],
            speech: Some("What should I look for?".to_string()),
            ..Outcome::default()
        };
    }
    let files = run.platform.user_files();
    let walked = files.search(&query, LISTED, Limits::default(), &|| run.ticket.ended());
    if run.ticket.ended() {
        return Outcome::default();
    }
    if let Some(refused) = withdrawn(run) {
        return refused;
    }
    let places: Vec<&str> = files
        .folders
        .iter()
        .map(|folder| folder.name.as_str())
        .collect();
    let count = walked.found.len();
    if count == 0 {
        let detail = nothing_found(&query, &walked, &places, zone);
        return Outcome {
            cards: vec![run.status("neutral", "search", "Nothing matches", Some(&detail))],
            speech: Some("I found nothing.".to_string()),
            keeps_here: true,
            ..Outcome::default()
        };
    }
    let listed: Vec<Value> = walked
        .found
        .iter()
        .map(|file| {
            let kind = if file.size.is_some() {
                "file"
            } else {
                "folder"
            };
            json!({ "path": file.path.to_string_lossy(), "kind": kind })
        })
        .collect();
    let many = if count == 1 {
        "1 match".to_string()
    } else {
        format!("{count} matches")
    };
    let description = query.describe(zone);
    let mut letters = description.chars();
    let detail = format!(
        "{}{}.{}",
        letters
            .next()
            .map(|first| first.to_uppercase().to_string())
            .unwrap_or_default(),
        letters.as_str(),
        missed(&walked),
    );
    let mut actions = Vec::new();
    if walked
        .found
        .first()
        .is_some_and(|first| first.size.is_some())
    {
        actions.push(json!({ "type": "command", "label": "Open 1", "text": "open 1" }));
    }
    actions.push(
        json!({ "type": "command", "label": "Show 1 in Explorer", "text": "show 1 in explorer" }),
    );
    let copy: Vec<String> = walked
        .found
        .iter()
        .map(|file| format!("{}\t{}", file.name, file.path.to_string_lossy()))
        .collect();
    let list = run.card(
        "text",
        json!({ "markdown": rows(&walked.found, zone), "copyText": copy.join("\n"), "actions": actions }),
    );
    let said = if count == 1 {
        "one match".to_string()
    } else {
        many.clone()
    };
    Outcome {
        cards: vec![
            run.status("success", "search", &format!("Found {many}"), Some(&detail)),
            list,
        ],
        speech: Some(format!("I found {said}. They are on the screen.")),
        context: Some(json!({ "found": listed })),
        keeps_here: true,
        ..Outcome::default()
    }
}

/// Where it looked, or why it looked nowhere.
fn nothing_found(query: &Query, walked: &Walked, places: &[&str], zone: &dyn Zone) -> String {
    let description = query.describe(zone);
    if !walked.searched.is_empty() {
        // A request that named a folder says where it looked in its own words.
        let looked = match query.root {
            None => format!(" in {}", walked.searched.join(", ")),
            Some(_) => String::new(),
        };
        return format!(
            "I looked for {description}{looked} and found nothing.{}",
            missed(walked)
        );
    }
    let all = places.join(", ");
    let why = match &query.root {
        _ if places.is_empty() => "There is no folder set up to look in.".to_string(),
        None => format!(
            "None of the folders that I look in ({all}) could be looked in: they are out of sight, not there or \
             not readable."
        ),
        Some(root) => match places.iter().find(|place| place.to_lowercase() == *root) {
            Some(place) => {
                format!(
                    "I could not look in {place}: it is out of sight, not there or not readable."
                )
            }
            None => format!("That is not one of the folders that I look in ({all})."),
        },
    };
    format!("I did not look for {description}. {why}")
}

/// On one line, with what cannot be seen taken out, and cut when it is long.
pub(super) fn shown(text: &str, most: usize) -> String {
    let flat = js::single_spaces(&strip_hidden(text));
    let flat = js_trim(&flat);
    if flat.chars().count() <= most {
        return flat.to_string();
    }
    let cut: String = flat.chars().take(most.saturating_sub(1)).collect();
    format!("{}\u{2026}", cut.trim_end())
}

/// Inline code: shown as it is, never as markdown, whatever a name holds.
pub(super) fn code_span(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let padded = text.starts_with('`')
        || text.ends_with('`')
        || (text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty());
    let space = if padded { " " } else { "" };
    format!("{fence}{space}{text}{space}{fence}")
}

/// Numbered as a person says them ("open 2"): the name and where it is, then its path.
pub(super) fn rows(found: &[FoundFile], zone: &dyn Zone) -> String {
    let rows: Vec<String> = found
        .iter()
        .enumerate()
        .map(|(index, file)| {
            let what = file.size.map_or_else(|| "folder".to_string(), size_text);
            // Two spaces end the line without ending the item.
            format!(
                "{}. {} · {} · {what} · {}  \n   {}",
                index + 1,
                code_span(&shown(&file.name, 100)),
                code_span(&shown(&file.folder, 80)),
                day_text(zone, file.modified),
                code_span(&shown(&file.path.to_string_lossy(), 300)),
            )
        })
        .collect();
    rows.join("\n")
}

/// "open 2", "show 3 in explorer": an entry of the list that the last answer showed.
pub(super) fn found_file(slots: &Value, run: &Run) -> Outcome {
    if let Some(refused) = unavailable(run) {
        return refused;
    }
    let listed = &slots["listed"];
    let context = Some(json!({ "found": listed }));
    let Some(path) = slots["entry"]["path"].as_str() else {
        let count = listed.as_array().map_or(0, Vec::len);
        let entries = if count == 1 {
            "one entry".to_string()
        } else {
            format!("{count} entries")
        };
        let title = format!("There is no number {} in that list", slots["number"]);
        return Outcome {
            cards: vec![run.status(
                "warning",
                "search",
                &title,
                Some(&format!("It has {entries}.")),
            )],
            context,
            keeps_here: true,
            ..Outcome::default()
        };
    };
    // A folder is shown, never opened: there is nothing in it that the user chose.
    let show = slots["action"] == "reveal" || slots["entry"]["kind"] == "folder";
    let files = run.platform.user_files();
    let target = if show {
        files.may_show(path)
    } else {
        files.may_open(path)
    };
    // Looking at it took a moment: Esc, read-only mode or a change of the settings may have come.
    if let Some(refused) = run.refused_now().or_else(|| withdrawn(run)) {
        return refused;
    }
    let done = target.is_some_and(|target| {
        if show {
            run.platform.reveal_found(&target)
        } else {
            run.platform.open_found(&target)
        }
    });
    let name = Path::new(path)
        .file_name()
        .map_or_else(|| path.into(), |name| name.to_string_lossy());
    let name = shown(&name, 60);
    let (tone, title, detail, summary) = match (done, show) {
        (true, true) => (
            "success",
            format!("Showing {name} in File Explorer"),
            None,
            "Showed a search result in File Explorer",
        ),
        (true, false) => (
            "success",
            format!("Opened {name}"),
            None,
            "Opened a search result",
        ),
        (false, true) => (
            "error",
            format!("I couldn't show {name}"),
            Some("It may have moved, or it is not in one of the folders that I look in."),
            "I couldn't show a search result",
        ),
        (false, false) => (
            "error",
            format!("I couldn't open {name}"),
            Some("It may have moved, or it is not a kind of file that I open."),
            "I couldn't open a search result",
        ),
    };
    let icon = if done { "search" } else { "error" };
    let mut card = run.status(tone, icon, &title, detail);
    // What the history keeps of it, which holds no names of files.
    card["summary"] = json!(summary);
    Outcome {
        cards: vec![card],
        context,
        auto_close_ms: done.then_some(1500),
        keeps_here: true,
        ..Outcome::default()
    }
}
