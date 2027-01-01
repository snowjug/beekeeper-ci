//! Finding and removing duplicate files by the words of the user (`commands/tools/duplicateFiles.ts`,
//! `duplicates/present.ts`): off until Settings > Tools has it on. Every file that would go to the Recycle Bin is named,
//! one of each set stays, and nothing goes without a yes. What holds names of files stays on this PC.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use super::files::code_span;
use super::organize::{
    ask, counted, halted, named_folder, sentence, still_there, told, visible, which_folder,
};
use super::{Done, Drive, Outcome, Pending, Run, lock};
use crate::file_changes::disk::{Disk, Refusal};
use crate::file_changes::duplicates::{
    DuplicatePlan, Keep, Left, MAX_REMOVALS, Removed, Request, make_duplicate_plan, remove_copies,
};
use crate::file_changes::{Halt, Look, Unread};
use crate::file_query;

/// The switch of Settings > Tools.
const SWITCH: &str = "duplicates";

/// Off in Settings > Tools, or Guardian's permission to use the files is taken away.
fn held(run: &Run) -> Option<Outcome> {
    if run.tools[SWITCH] != true {
        let detail = Some("Turn it on in Settings > Tools.");
        Some(told(
            run,
            "neutral",
            "settings",
            "Finding duplicate files is off",
            detail,
        ))
    } else if run.files_denied {
        let detail = Some("You switched it off in Settings > Guardian.");
        Some(told(
            run,
            "warning",
            "lock",
            "Using your files is off",
            detail,
        ))
    } else {
        None
    }
}

fn refused(run: &Run, title: &str, detail: &str) -> Outcome {
    told(run, "warning", "warning", title, Some(detail))
}

/// The words that ask for a search of a folder with these choices: what a button says.
fn search_words(request: &Request, folder: &str) -> String {
    let noun = match request.kinds.first() {
        Some(file_query::Kind::Image) => "photos",
        Some(file_query::Kind::Video) => "videos",
        Some(file_query::Kind::Document) => "documents",
        Some(file_query::Kind::Audio) => "music",
        _ => "files",
    };
    let all = if request.all { "all " } else { "" };
    let keep = if request.keep == Keep::Original {
        String::new()
    } else {
        format!(", keep the {}", request.keep.name())
    };
    format!("find {all}duplicate {noun} in my {folder}{keep}")
}

/// `formatBytes`: "1.5 GB", "12 MB", "1 KB".
fn bytes_text(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let bytes = bytes as f64;
    if bytes >= GIB {
        format!("{} GB", (bytes / GIB * 10.0).round() / 10.0)
    } else if bytes >= MIB {
        format!("{} MB", (bytes / MIB).round())
    } else {
        format!("{} KB", (bytes / KIB).round().max(1.0))
    }
}

fn left_word(why: Left) -> (&'static str, &'static str) {
    match why {
        Left::Hidden => ("hidden thing", "hidden things"),
        Left::Link => ("link", "links"),
        Left::Downloading => (
            "file that is being downloaded",
            "files that are being downloaded",
        ),
        Left::Placeholder => (
            "file or folder that is not on this PC",
            "files or folders that are not on this PC",
        ),
        Left::Linked => ("file with a second name", "files with a second name"),
        Left::Recent => ("file changed a moment ago", "files changed a moment ago"),
        Left::Name => (
            "thing with a name that Windows would misread",
            "things with names that Windows would misread",
        ),
        Left::Unreadable => (
            "thing that could not be read",
            "things that could not be read",
        ),
        Left::Empty => ("empty file", "empty files"),
        Left::Shortcut => ("shortcut or system file", "shortcuts and system files"),
        Left::Program => (
            "folder of a program, a project, a game or a saved page",
            "folders of programs, projects, games or saved pages",
        ),
        Left::Protected => ("protected folder", "protected folders"),
        Left::Deep => (
            "folder that is too deep to look in",
            "folders that are too deep to look in",
        ),
    }
}

fn left_words(left: &BTreeMap<Left, usize>) -> String {
    let parts: Vec<String> = left
        .iter()
        .map(|(&why, &count)| {
            let (one, many) = left_word(why);
            counted(count, one, many)
        })
        .collect();
    parts.join(", ")
}

/// Whether a folder is one that OneDrive keeps on the user's other devices too.
fn in_one_drive(path: &Path) -> bool {
    path.components().any(|part| {
        let name = part.as_os_str().to_string_lossy().to_lowercase();
        name == "onedrive" || name.starts_with("onedrive - ")
    })
}

/// Each set: the file that stays, and every one that would go.
fn removal_lines(plan: &DuplicatePlan) -> String {
    let relative = |path: &Path| {
        let below = path.strip_prefix(&plan.root).unwrap_or(path);
        code_span(&visible(&below.to_string_lossy()))
    };
    let lines: Vec<String> = plan
        .sets
        .iter()
        .map(|set| {
            let gone: Vec<String> = set.remove.iter().map(|file| relative(&file.path)).collect();
            let each = if set.remove.len() > 1 { " each" } else { "" };
            format!(
                "- Keep {} · remove {} ({}{each})",
                relative(&set.keeper.path),
                gone.join(", "),
                bytes_text(set.size)
            )
        })
        .collect();
    lines.join("\n")
}

/// What was found, and the question about removing it.
fn found(run: &Run, plan: DuplicatePlan) -> Outcome {
    let read_only = (run.read_only)();
    let name = plan.name.clone();
    let none = plan.removals == 0 && plan.elsewhere == 0;
    let title = if none {
        format!("No duplicate files in {name}")
    } else if plan.removals == 0 {
        format!("Some files in {name} are the same")
    } else {
        format!("{} in {name}", counted(plan.removals, "copy", "copies"))
    };
    let mut parts = Vec::new();
    if none {
        parts.push("no file is a copy of another".to_string());
    } else if plan.removals == 0 {
        parts.push("the same files are in other folders and stay".to_string());
    } else {
        parts.push(format!(
            "{} in {}, {}; one of each set stays",
            counted(plan.removals, "file", "files"),
            counted(plan.sets.len(), "set", "sets"),
            bytes_text(plan.bytes)
        ));
        if plan.elsewhere > 0 {
            parts.push(format!("{} more in other folders stay", plan.elsewhere));
        }
    }
    if plan.capped {
        parts.push(format!("only the first {MAX_REMOVALS} are listed"));
    }
    if plan.partial {
        parts.push("not everything was looked at".to_string());
    }
    if plan.unreadable > 0 {
        parts.push(format!("{} could not be read", plan.unreadable));
    }
    let left = left_words(&plan.left);
    if !left.is_empty() {
        parts.push(format!("left alone: {left}"));
    }
    if plan.removals > 0 && in_one_drive(&plan.root_real) {
        parts.push("removing them removes them from your other devices too".to_string());
    }
    if plan.removals > 0 && read_only {
        parts.push("read-only mode is on, so nothing can be removed".to_string());
    }
    let icon = if none { "check" } else { "app" };
    let mut fields =
        json!({ "tone": "neutral", "icon": icon, "title": title, "detail": sentence(&parts) });
    if plan.elsewhere > 0 && !plan.request.all {
        let wider = Request {
            all: true,
            ..plan.request.clone()
        };
        let text = search_words(&wider, &name.to_lowercase());
        fields["actions"] =
            json!([{ "type": "command", "label": "Include other folders", "text": text }]);
    }
    let mut cards = vec![run.card("status", fields)];
    if plan.removals > 0 {
        cards.push(run.card("text", json!({ "markdown": removal_lines(&plan) })));
    }
    if plan.removals == 0 || read_only {
        return Outcome {
            cards,
            speech: Some(format!("{title}.")),
            keeps_here: true,
            ..Outcome::default()
        };
    }
    let copies = counted(plan.removals, "copy", "copies");
    let question = format!("Move {copies} in {name} to the Recycle Bin?");
    let pending = Pending::RemoveCopies(Arc::new(plan));
    ask(
        run,
        cards,
        pending,
        "remove-copies",
        &question,
        "You can restore them from the Recycle Bin.",
        "Move to Recycle Bin",
    )
}

pub(super) fn find(slots: &Value, run: &Run) -> Outcome {
    if let Some(off) = held(run) {
        return off;
    }
    let Some(request) = Request::read(slots) else {
        return refused(
            run,
            "I could not make sense of that",
            "Nothing was looked at.",
        );
    };
    let Some(folder) = slots["folder"].as_str() else {
        return which_folder(run, "Which folder should I look for copies in?", |name| {
            search_words(&request, name)
        });
    };
    let files = run.platform.user_files();
    let Some(root) = named_folder(&files, folder) else {
        let names: Vec<&str> = files
            .folders
            .iter()
            .map(|folder| folder.name.as_str())
            .collect();
        let detail = format!("I can look in {}.", names.join(", "));
        return refused(run, "I cannot look there", &detail);
    };
    let disk = Disk::new(run.platform, &files);
    let real = match disk.check_root(&root.path, None) {
        Ok(real) => real,
        Err(Refusal::Protected) => {
            return refused(run, "That folder is protected", "Nothing was looked at.");
        }
        Err(Refusal::NotLocal) => {
            return refused(
                run,
                "That folder is not on this PC",
                "Nothing was looked at.",
            );
        }
        Err(Refusal::Unreadable | Refusal::Moved) => {
            return refused(
                run,
                "That folder could not be read",
                "Nothing was looked at.",
            );
        }
    };
    // Copies are removed only where there is a Recycle Bin for sure.
    if run.platform.drive_of(&real) != Drive::Fixed {
        let detail = "Copies are removed only where there is a Recycle Bin.";
        return refused(run, "That folder is not on a fixed drive", detail);
    }
    // A search that loses the switch or the permission looks no further.
    let stopped = || run.ticket.ended() || !run.platform.tool_allowed(SWITCH);
    let look = Look {
        zone: run.context.zone,
        now: run.context.now,
        stopped: &stopped,
    };
    let plan = make_duplicate_plan(&disk, root, &real, request, &look);
    if run.ticket.ended() {
        return Outcome::default();
    }
    if !run.platform.tool_allowed(SWITCH) {
        let detail = "It was switched off meanwhile.";
        return refused(run, "Finding duplicate files is off", detail);
    }
    match plan {
        Ok(plan) => found(run, plan),
        Err(Unread::Stopped) => Outcome::default(),
        Err(Unread::Unreadable) => {
            refused(run, "That folder could not be read", "Nothing was removed.")
        }
    }
}

fn removed_card(run: &Run, done: &Removed) -> Value {
    let mut problems = Vec::new();
    if done.changed > 0 {
        problems.push(format!(
            "{} changed since the search and stayed",
            done.changed
        ));
    }
    if done.failed > 0 {
        problems.push(format!("{} could not go to the Recycle Bin", done.failed));
    }
    match done.stopped_by {
        Some(Halt::Stop) => problems.push("stopped before all of them".to_string()),
        Some(Halt::Hold) => {
            problems.push("turned off before all of them".to_string());
        }
        None => {}
    }
    let clean = problems.is_empty();
    let detail = if !clean {
        Some(sentence(&problems))
    } else if done.removed > 0 {
        Some("Restore them from the Recycle Bin if needed.".to_string())
    } else {
        None
    };
    let title = if done.removed == 0 {
        "No file was removed".to_string()
    } else {
        let files = counted(done.removed, "file", "files");
        format!("Moved {files} to the Recycle Bin")
    };
    let (tone, icon) = if clean {
        ("success", "check")
    } else {
        ("warning", "warning")
    };
    run.status(tone, icon, &title, detail.as_deref())
}

/// The removal that was agreed to: each file is looked at again right before it goes.
pub(super) fn remove_asked(plan: &DuplicatePlan, run: &Run) -> Done {
    // One change of the user's files at a time, so that two removals never take both files of a pair.
    let mut journal = lock(run.journal);
    if let Some(refused) = run.refused_yes() {
        return refused;
    }
    if !run.platform.tool_allowed(SWITCH) {
        return Done::Executed(Some(run.status(
            "warning",
            "lock",
            "Finding duplicate files is off",
            Some("Nothing was removed."),
        )));
    }
    let files = run.platform.user_files();
    let disk = Disk::new(run.platform, &files);
    let fixed = still_there(&disk, &files, &plan.root, &plan.root_real)
        .is_some_and(|real| run.platform.drive_of(&real) == Drive::Fixed);
    if !fixed {
        return Done::Executed(Some(run.status(
            "warning",
            "warning",
            "That folder is not as it was",
            Some("Nothing was removed."),
        )));
    }
    let private = (run.private_now)();
    let halt = || halted(run, SWITCH);
    let done = remove_copies(&disk, plan, &halt);
    // A private session that ended meanwhile takes with it that copies were removed.
    if done.removed > 0 && (!private || (run.private_now)()) {
        journal.note_removal(run.context.now, private);
    }
    Done::Executed(Some(removed_card(run, &done)))
}
