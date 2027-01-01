//! Sorting a folder, renaming many files, putting them back and suggesting how to sort, by the words of the user
//! (`commands/tools/organizeFiles.ts`, `renameFiles.ts`, `suggestOrganize.ts`, `changes/present.ts`): off until
//! Settings > Tools has it on, and everything is shown before a yes. What holds names of files stays on this PC.

use std::collections::BTreeMap;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use super::files::{code_span, shown};
use super::{Done, Outcome, Pending, Run, lock};
use crate::file_changes::apply::{Applied, ApplyRefusal, Doing, Undone, apply_plan, undo_batch};
use crate::file_changes::disk::{Disk, Refusal, same_path};
use crate::file_changes::names::WAITING_PREFIX;
use crate::file_changes::organize::{
    Counts, Sorting, Strategy, Suggestion, Survey, make_organize_plan, rules_of, suggest_way,
    survey,
};
use crate::file_changes::rename::{Case, Request, Spaces, Step, make_rename_plan};
use crate::file_changes::{FilePlan, Halt, Look, PlanFolder, PlanKind, Skip, Unread};
use crate::file_search::{Files, Folder};
use crate::text::is_hidden;

/// The switch of Settings > Tools.
const SWITCH: &str = "fileChanges";
const NAMES_PER_FOLDER: usize = 4;
const MAX_FOLDER_LINES: usize = 14;
const MAX_RENAME_LINES: usize = 12;

/// "1 file", "3 files".
pub(super) fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn capitalize(text: &str) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(letters)
        .collect()
}

/// The parts as one sentence; nothing for none.
pub(super) fn sentence(parts: &[String]) -> String {
    if parts.is_empty() {
        return String::new();
    }
    format!("{}.", capitalize(&parts.join("; ")))
}

/// One card, said as its title.
pub(super) fn told(
    run: &Run,
    tone: &str,
    icon: &str,
    title: &str,
    detail: Option<&str>,
) -> Outcome {
    let speech = if title.ends_with('?') {
        title.to_string()
    } else {
        format!("{title}.")
    };
    Outcome {
        cards: vec![run.status(tone, icon, title, detail)],
        speech: Some(speech),
        ..Outcome::default()
    }
}

/// Off in Settings > Tools, or Guardian's permission to use the files is taken away.
fn held(run: &Run) -> Option<Outcome> {
    if run.tools[SWITCH] != true {
        let detail = Some("Turn it on in Settings > Tools.");
        Some(told(
            run,
            "neutral",
            "settings",
            "Organizing files is off",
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

/// Why nothing more may be changed: Esc, "stop" or Cancel; or since the yes read-only mode, the switch or the
/// permission.
pub(super) fn halted(run: &Run, switch: &str) -> Option<Halt> {
    if run.ticket.ended() {
        Some(Halt::Stop)
    } else if (run.read_only)() || !run.platform.tool_allowed(switch) {
        Some(Halt::Hold)
    } else {
        None
    }
}

/// Where the folder of a change really is, if it is still one of the user's and still where it was.
pub(super) fn still_there(
    disk: &Disk,
    files: &Files,
    root: &Path,
    root_real: &Path,
) -> Option<PathBuf> {
    files
        .folders
        .iter()
        .any(|folder| same_path(&folder.path, root))
        .then(|| disk.check_root(root, Some(root_real)).ok())
        .flatten()
}

/// The user's folder by the name that it goes by ("downloads").
pub(super) fn named_folder<'f>(files: &'f Files, name: &str) -> Option<&'f Folder> {
    files
        .folders
        .iter()
        .find(|folder| folder.name.eq_ignore_ascii_case(name))
}

/// The name at the end of a path: a file's, or the directory's that a folder is.
fn last_part(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Asks which folder, with a button for each that asks `ask` of it.
pub(super) fn which_folder(run: &Run, title: &str, ask: impl Fn(&str) -> String) -> Outcome {
    let actions: Vec<Value> = run
        .platform
        .user_files()
        .folders
        .iter()
        .map(|folder| {
            json!({ "type": "command", "label": folder.name, "text": ask(&folder.name.to_lowercase()) })
        })
        .collect();
    let card = run.card(
        "status",
        json!({ "tone": "neutral", "icon": "app", "title": title, "actions": actions }),
    );
    Outcome {
        cards: vec![card],
        speech: Some(title.to_string()),
        ..Outcome::default()
    }
}

/// What is shown, then the question whose button does it.
pub(super) fn ask(
    run: &Run,
    preview: Vec<Value>,
    pending: Pending,
    action: &str,
    title: &str,
    detail: &str,
    label: &str,
) -> Outcome {
    let mut outcome = run.ask_first(
        pending,
        action,
        title,
        Some(detail),
        label,
        title.to_string(),
    );
    // Ended or forgotten meanwhile: nothing is shown.
    let Some(card) = outcome.cards.first_mut() else {
        return outcome;
    };
    card["danger"] = json!(action == "remove-copies");
    card["summary"] = json!(title);
    let mut cards = preview;
    cards.append(&mut outcome.cards);
    outcome.cards = cards;
    outcome.keeps_here = true;
    outcome
}

enum NoPlan {
    NoSuchFolder,
    NoRules,
    RulesElsewhere,
    BadRequest,
    Refused(Refusal),
    Unread(Unread),
}

fn no_plan(run: &Run, why: NoPlan, files: &Files) -> Outcome {
    let folders: Vec<&str> = files
        .folders
        .iter()
        .map(|folder| folder.name.as_str())
        .collect();
    let places = format!("I sort {}.", folders.join(", "));
    let (tone, icon, title, detail) = match why {
        NoPlan::NoSuchFolder => (
            "neutral",
            "search",
            "I don't sort that folder",
            places.as_str(),
        ),
        NoPlan::NoRules => (
            "neutral",
            "settings",
            "You have no rules yet",
            "Add them in Settings > Tools > Rules for Downloads.",
        ),
        NoPlan::RulesElsewhere => (
            "neutral",
            "info",
            "Your rules are for Downloads",
            "Say \"organize my downloads by my rules\".",
        ),
        NoPlan::BadRequest => (
            "warning",
            "warning",
            "I could not make sense of that",
            "Nothing was changed.",
        ),
        NoPlan::Refused(Refusal::Protected) => (
            "warning",
            "lock",
            "That folder is protected",
            "I don't change it.",
        ),
        NoPlan::Refused(Refusal::NotLocal) => (
            "warning",
            "warning",
            "That folder is not on this PC",
            "I only change folders of this PC.",
        ),
        NoPlan::Unread(Unread::Stopped) => return Outcome::default(),
        NoPlan::Refused(Refusal::Unreadable | Refusal::Moved)
        | NoPlan::Unread(Unread::Unreadable) => (
            "warning",
            "warning",
            "I could not read that folder",
            "Nothing was changed.",
        ),
    };
    told(run, tone, icon, title, Some(detail))
}

fn skip_words(skip: Skip, kind: PlanKind) -> (&'static str, &'static str) {
    match skip {
        Skip::Folder => ("folder", "folders"),
        Skip::Link => ("link", "links"),
        Skip::Hidden => ("hidden file", "hidden files"),
        Skip::Placeholder => (
            "file that is only in the cloud",
            "files that are only in the cloud",
        ),
        Skip::Downloading => (
            "file that is still downloading",
            "files that are still downloading",
        ),
        Skip::Recent => ("file changed a moment ago", "files changed a moment ago"),
        Skip::Linked => (
            "file with more than one name",
            "files with more than one name",
        ),
        Skip::Protected => ("file of Beekeeper itself", "files of Beekeeper itself"),
        Skip::Name if kind == PlanKind::Rename => (
            "file whose new name Windows would refuse",
            "files whose new names Windows would refuse",
        ),
        Skip::Name => (
            "file whose name Windows would refuse",
            "files whose names Windows would refuse",
        ),
        Skip::Place => (
            "file whose folder is taken by something else",
            "files whose folder is taken by something else",
        ),
        Skip::HiddenPlace => (
            "file whose folder is hidden or only in the cloud",
            "files whose folders are hidden or only in the cloud",
        ),
        Skip::Unreadable => (
            "thing that could not be read",
            "things that could not be read",
        ),
        Skip::Unchanged => (
            "file that the steps leave as it is",
            "files that the steps leave as they are",
        ),
        Skip::Done => (
            "file that was renamed so already",
            "files that were renamed so already",
        ),
        Skip::Taken => (
            "file whose new name is taken",
            "files whose new names are taken",
        ),
        Skip::Extension => (
            "file whose extension would change",
            "files whose extensions would change",
        ),
    }
}

/// What is left where it is, in words: "3 folders, 2 hidden files".
fn left_words(skipped: &BTreeMap<Skip, usize>, kind: PlanKind) -> String {
    let parts: Vec<String> = skipped
        .iter()
        .map(|(&skip, &count)| {
            let (one, many) = skip_words(skip, kind);
            counted(count, one, many)
        })
        .collect();
    parts.join(", ")
}

/// A folder of a plan as it is shown: bold when it is plain, else as code, so that it is no link or formatting.
fn folder_text(parts: &[String]) -> String {
    let name = parts.join(MAIN_SEPARATOR_STR);
    let text = shown(&name, 60);
    if name
        .chars()
        .all(|c| c.is_alphanumeric() || " ()-".contains(c))
    {
        format!("**{text}**")
    } else {
        code_span(&text)
    }
}

/// A line for each folder that files would go to, the fullest first, with a few of the names.
fn plan_lines(plan: &FilePlan) -> String {
    let mut folders: Vec<&PlanFolder> = plan.folders.iter().collect();
    folders.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.parts.cmp(&b.parts)));
    let mut lines: Vec<String> = folders
        .iter()
        .take(MAX_FOLDER_LINES)
        .map(|folder| {
            let names: Vec<String> = plan
                .moves
                .iter()
                .filter(|one| one.folder == folder.parts)
                .take(NAMES_PER_FOLDER)
                .map(|one| code_span(&shown(&last_part(&one.from), 60)))
                .collect();
            let more = folder.count.saturating_sub(names.len());
            let mut list = names.join(", ");
            if more > 0 {
                list = format!("{list} and {more} more");
            }
            let new = if folder.exists { "" } else { " · new folder" };
            format!(
                "- {} · {}{new}: {list}",
                folder_text(&folder.parts),
                counted(folder.count, "file", "files")
            )
        })
        .collect();
    if folders.len() > MAX_FOLDER_LINES {
        let hidden = folders.len() - MAX_FOLDER_LINES;
        lines.push(format!(
            "- and {}",
            counted(hidden, "more folder", "more folders")
        ));
    }
    lines.join("\n")
}

/// A name as it is, whole: each character that cannot be seen is written as its code, so that it is not taken for
/// another.
pub(super) fn visible(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || is_hidden(c) {
                format!("\\u{{{:X}}}", u32::from(c))
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// A step as it is read, with the words that the user typed as code.
fn step_words(step: &Step) -> String {
    match step {
        Step::Replace { find, with } if with.is_empty() => format!("take out {}", code_span(find)),
        Step::Replace { find, with } => {
            format!("replace {} with {}", code_span(find), code_span(with))
        }
        Step::Prefix(text) => format!("put {} at the start", code_span(text)),
        Step::Suffix(text) => format!("put {} at the end, before the extension", code_span(text)),
        Step::Number {
            start,
            digits,
            name,
            by_date,
        } => {
            let from = format!(
                "from {start}, with at least {}",
                counted(*digits, "digit", "digits")
            );
            let order = if *by_date {
                "the oldest first"
            } else {
                "in the order of the names"
            };
            match name {
                None => format!("put a number at the end of each name ({from}; {order})"),
                Some(name) => format!(
                    "name each file {} and a number ({from}; {order})",
                    code_span(name)
                ),
            }
        }
        Step::Case(Case::Lower) => "make the letters small".to_string(),
        Step::Case(Case::Upper) => "make the letters capital".to_string(),
        Step::Case(Case::Title) => "give each word a capital letter".to_string(),
        Step::Spaces(Spaces::Removed) => "take out the spaces".to_string(),
        Step::Spaces(Spaces::Underscore) => "replace the spaces with underscores".to_string(),
        Step::Spaces(Spaces::Hyphen) => "replace the spaces with hyphens".to_string(),
        Step::Date { at_end } => format!(
            "put the day that the file was last changed at the {}",
            if *at_end { "end" } else { "start" }
        ),
    }
}

/// The steps, then the old and the new name of the first files.
fn rename_lines(plan: &FilePlan) -> String {
    let steps: Vec<String> = plan.steps.iter().map(step_words).collect();
    let mut lines = vec![format!("Steps: {}.", steps.join("; then ")), String::new()];
    lines.extend(plan.moves.iter().take(MAX_RENAME_LINES).map(|one| {
        format!(
            "- {} → {}",
            code_span(&visible(&last_part(&one.from))),
            code_span(&visible(&last_part(&one.to)))
        )
    }));
    if plan.moves.len() > MAX_RENAME_LINES {
        let more = plan.moves.len() - MAX_RENAME_LINES;
        lines.push(format!(
            "- and {}",
            counted(more, "more file", "more files")
        ));
    }
    lines.join("\n")
}

/// What is shown of a plan and what is asked about it.
fn ask_about(run: &Run, plan: FilePlan) -> Outcome {
    let name = plan.name.clone();
    let files = counted(plan.moves.len(), "file", "files");
    let left = left_words(&plan.skipped, plan.kind);
    let rename = plan.kind == PlanKind::Rename;
    let mut parts = Vec::new();
    let (title, markdown, question, detail, label) = if rename {
        parts.push(format!("{files} would get another name"));
        (
            format!("Rename files in {name}"),
            rename_lines(&plan),
            format!("Rename {files} in {name}?"),
            "Endings like .pdf stay, and you can undo it.",
            "Rename the files",
        )
    } else {
        let folders = counted(plan.folders.len(), "folder", "folders");
        parts.push(format!("{files} into {folders}"));
        let way = plan.strategy.map_or("", Strategy::words);
        (
            format!("Sort {name} {way}"),
            plan_lines(&plan),
            format!("Move {files} into {folders} in {name}?"),
            "Nothing is replaced or deleted, and you can undo it.",
            "Move the files",
        )
    };
    if !left.is_empty() {
        parts.push(format!("left: {left}"));
    }
    if plan.capped {
        parts.push("the rest next time".to_string());
    }
    let preview = vec![
        run.status("neutral", "app", &title, Some(&sentence(&parts))),
        run.card("text", json!({ "markdown": markdown })),
    ];
    let pending = Pending::ChangeFiles(Arc::new(plan));
    ask(
        run,
        preview,
        pending,
        "file-changes",
        &question,
        detail,
        label,
    )
}

fn nothing(run: &Run, title: &str, detail: &str) -> Outcome {
    let mut outcome = told(run, "neutral", "check", title, Some(detail));
    outcome.keeps_here = true;
    outcome
}

pub(super) fn organize(slots: &Value, run: &Run) -> Outcome {
    if let Some(off) = held(run) {
        return off;
    }
    let said = slots["strategy"].as_str().and_then(Strategy::named);
    let Some(folder) = slots["folder"].as_str() else {
        let way = said.map_or_else(String::new, |way| format!(" {}", way_words(way).1));
        return which_folder(run, "Which folder should I sort?", |name| {
            format!("organize my {name}{way}")
        });
    };
    let files = run.platform.user_files();
    let Some(root) = named_folder(&files, folder) else {
        return no_plan(run, NoPlan::NoSuchFolder, &files);
    };
    let rules = rules_of(run.tools);
    let downloads = folder == "downloads";
    // The user's rules are used when asked for, and when nothing is said of how and there are some.
    let strategy = said.unwrap_or(if downloads && !rules.is_empty() {
        Strategy::Rules
    } else {
        Strategy::Kind
    });
    if strategy == Strategy::Rules && rules.is_empty() {
        return no_plan(run, NoPlan::NoRules, &files);
    }
    if strategy == Strategy::Rules && !downloads {
        return no_plan(run, NoPlan::RulesElsewhere, &files);
    }
    let disk = Disk::new(run.platform, &files);
    let real = match disk.check_root(&root.path, None) {
        Ok(real) => real,
        Err(why) => return no_plan(run, NoPlan::Refused(why), &files),
    };
    let directory = last_part(&root.path);
    let sorting = Sorting {
        strategy,
        root_name: &directory,
        rules: &rules,
    };
    let stopped = || run.ticket.ended();
    let look = Look {
        zone: run.context.zone,
        now: run.context.now,
        stopped: &stopped,
    };
    let plan = match make_organize_plan(&disk, root, &real, &sorting, &look) {
        Ok(plan) => plan,
        Err(why) => return no_plan(run, NoPlan::Unread(why), &files),
    };
    if plan.moves.is_empty() {
        let left = left_words(&plan.skipped, PlanKind::Organize);
        let detail = if left.is_empty() {
            format!("No file in {} may be moved.", plan.name)
        } else {
            format!("Left where they are: {left}.")
        };
        return nothing(run, "There is nothing to sort", &detail);
    }
    ask_about(run, plan)
}

/// What was not understood of a renaming, with a way of saying it that is.
fn help(run: &Run, problem: Option<&str>) -> Outcome {
    let (title, detail) = match problem {
        Some("quotes") => ("A quote is not closed", "Close the quotes, like \"2026-\"."),
        Some("folder") => (
            "Which folder should I rename files in?",
            "For example: rename my files in Documents to lowercase.",
        ),
        Some("selection") => (
            "Which files should I rename?",
            "For example: rename my photos in my pictures folder to lowercase.",
        ),
        _ => (
            "What should I change in the names?",
            "For example: rename my files in downloads: add \"2026-\" at the start.",
        ),
    };
    told(run, "neutral", "info", title, Some(detail))
}

pub(super) fn rename(slots: &Value, run: &Run) -> Outcome {
    if let Some(off) = held(run) {
        return off;
    }
    if slots["ok"] != true {
        return help(run, slots["problem"].as_str());
    }
    let files = run.platform.user_files();
    let Some(request) = Request::read(slots) else {
        return no_plan(run, NoPlan::BadRequest, &files);
    };
    let Some(root) = slots["folder"]
        .as_str()
        .and_then(|folder| named_folder(&files, folder))
    else {
        return no_plan(run, NoPlan::NoSuchFolder, &files);
    };
    let disk = Disk::new(run.platform, &files);
    let real = match disk.check_root(&root.path, None) {
        Ok(real) => real,
        Err(why) => return no_plan(run, NoPlan::Refused(why), &files),
    };
    let done = lock(run.journal).done_before(&real, &request.digest, run.context.now);
    // It may have waited for a change under way.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let stopped = || run.ticket.ended();
    let look = Look {
        zone: run.context.zone,
        now: run.context.now,
        stopped: &stopped,
    };
    let plan = match make_rename_plan(&disk, root, &real, &request, &done, &look) {
        Ok(plan) => plan,
        Err(why) => return no_plan(run, NoPlan::Unread(why), &files),
    };
    if !plan.moves.is_empty() {
        return ask_about(run, plan);
    }
    let left = left_words(&plan.skipped, PlanKind::Rename);
    // Part of a folder with nothing to rename says nothing of the rest of it.
    if plan.capped {
        let mut parts = vec!["try a kind, like photos or pdf".to_string()];
        if !left.is_empty() {
            parts.push(format!("left: {left}"));
        }
        return nothing(
            run,
            "I only looked at part of that folder",
            &sentence(&parts),
        );
    }
    let detail = if left.is_empty() {
        format!("No file in {} may be renamed.", plan.name)
    } else {
        format!("Left as they are: {left}.")
    };
    nothing(run, "There is nothing to rename", &detail)
}

/// The label of a way of sorting and the words that the command of sorting reads for it.
fn way_words(strategy: Strategy) -> (&'static str, &'static str) {
    match strategy {
        Strategy::Kind => ("Sort by kind", "by type"),
        Strategy::Month => ("Sort by month", "by month"),
        Strategy::KindAndMonth => ("Sort by kind and month", "by type and month"),
        Strategy::Rules => ("Sort by my rules", "by my rules"),
    }
}

/// For each way, how many folders and the fullest of them.
fn way_lines(ways: &[&(Strategy, Counts)]) -> String {
    let lines: Vec<String> = ways
        .iter()
        .map(|(strategy, folders)| {
            let mut named: Vec<String> = folders
                .iter()
                .take(4)
                .map(|(parts, count)| format!("{} {count}", folder_text(parts)))
                .collect();
            if folders.len() > 4 {
                named.push(format!("and {} more", folders.len() - 4));
            }
            format!(
                "- {} · {}: {}",
                capitalize(strategy.words()),
                counted(folders.len(), "folder", "folders"),
                named.join(", ")
            )
        })
        .collect();
    lines.join("\n")
}

fn reason(suggestion: &Suggestion, files: usize) -> String {
    let all = counted(files, "file", "files");
    match suggestion {
        Suggestion::Rules { placed } => {
            format!("your rules for Downloads place {placed} of the {all}")
        }
        Suggestion::OnePlace if files == 1 => "there is only 1 file".to_string(),
        Suggestion::OnePlace => format!("all {all} are of one kind and one month"),
        Suggestion::OneKind { folder, months } => {
            format!("all {all} are {folder}, from {months} months")
        }
        Suggestion::MostlyOneKind {
            folder,
            count,
            months,
        } => format!("{count} of the {all} are {folder}, over {months} months"),
        Suggestion::Many { kinds, months } => {
            format!("{all} of {kinds} kinds over {months} months")
        }
        Suggestion::Kinds { kinds } => format!("{all} of {kinds} kinds"),
    }
}

/// The way suggested and why, the ways that there are, and a button for each (the preview and the yes come after).
fn suggestion_cards(run: &Run, name: &str, folder: &str, survey: &Survey) -> Outcome {
    let left = left_words(&survey.left, PlanKind::Organize);
    if survey.files == 0 {
        let mut parts = vec![format!("no file in {name} may be moved")];
        if !left.is_empty() {
            parts.push(format!("left: {left}"));
        }
        return nothing(run, "There is nothing to sort", &sentence(&parts));
    }
    let suggestion = suggest_way(survey);
    let mut parts = vec![reason(&suggestion, survey.files)];
    if survey.capped {
        parts.push("one sorting moves at most 500 files".to_string());
    }
    if !left.is_empty() {
        parts.push(format!("left: {left}"));
    }
    let suggested = suggestion.strategy();
    // The suggested way first, then the others.
    let mut ways: Vec<&(Strategy, Counts)> = survey.ways.iter().collect();
    ways.sort_by_key(|(strategy, _)| Some(*strategy) != suggested);
    let title = match suggested {
        Some(way) => format!("Suggested for {name}: sort {}", way.words()),
        None => format!("Sorting would not tell the files of {name} apart"),
    };
    let detail = sentence(&parts);
    let mut fields = json!({ "tone": "neutral", "icon": "app", "title": title, "detail": detail });
    if suggested.is_some() {
        fields["actions"] = ways
            .iter()
            .map(|(strategy, _)| {
                let (label, say) = way_words(*strategy);
                json!({ "type": "command", "label": label, "text": format!("organize my {folder} {say}") })
            })
            .collect();
    }
    let mut cards = vec![run.card("status", fields)];
    if suggested.is_some() {
        cards.push(run.card("text", json!({ "markdown": way_lines(&ways) })));
    }
    Outcome {
        cards,
        speech: Some(format!("{title}.")),
        keeps_here: true,
        ..Outcome::default()
    }
}

pub(super) fn suggest(slots: &Value, run: &Run) -> Outcome {
    if let Some(off) = held(run) {
        return off;
    }
    let Some(folder) = slots["folder"].as_str() else {
        return which_folder(run, "Which folder should I look at?", |name| {
            format!("how should i organize my {name}")
        });
    };
    let files = run.platform.user_files();
    let Some(root) = named_folder(&files, folder) else {
        return no_plan(run, NoPlan::NoSuchFolder, &files);
    };
    let disk = Disk::new(run.platform, &files);
    if let Err(why) = disk.check_root(&root.path, None) {
        return no_plan(run, NoPlan::Refused(why), &files);
    }
    let rules = if folder == "downloads" {
        rules_of(run.tools)
    } else {
        Vec::new()
    };
    let directory = last_part(&root.path);
    let sorting = Sorting {
        strategy: Strategy::Kind,
        root_name: &directory,
        rules: &rules,
    };
    let stopped = || run.ticket.ended();
    let look = Look {
        zone: run.context.zone,
        now: run.context.now,
        stopped: &stopped,
    };
    match survey(&disk, &root.path, sorting, &look) {
        Ok(found) => suggestion_cards(run, &root.name, folder, &found),
        Err(why) => no_plan(run, NoPlan::Unread(why), &files),
    }
}

/// Copies are put back from the Recycle Bin; nothing is taken out of it.
fn recycle_bin_card(run: &Run) -> Outcome {
    let detail = Some("Open it, select them and press Restore.");
    let mut outcome = told(
        run,
        "neutral",
        "info",
        "Those copies are in the Recycle Bin",
        detail,
    );
    outcome.speech = Some("Those files are in the Recycle Bin.".to_string());
    outcome
}

pub(super) fn undo(slots: &Value, run: &Run) -> Outcome {
    let kind = match slots["kind"].as_str() {
        Some("organize") => Some(PlanKind::Organize),
        Some("rename") => Some(PlanKind::Rename),
        _ => None,
    };
    let (last, removed) = {
        let mut journal = lock(run.journal);
        (journal.latest(run.context.now), journal.last_removal())
    };
    // An older change is not what an "undo" right after removing copies is about.
    if kind.is_none() && removed.is_some_and(|at| at >= last.as_ref().map_or(0, |last| last.at)) {
        return recycle_bin_card(run);
    }
    if slots["copies"] == true {
        let detail = Some("No copy was removed.");
        return told(run, "neutral", "info", "There is nothing to undo", detail);
    }
    if let Some(off) = held(run) {
        return off;
    }
    // It may have waited for a change under way, while read-only mode was switched on or the request was stopped.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let Some(last) = last else {
        return told(run, "neutral", "info", "There is nothing to undo", None);
    };
    if kind.is_some_and(|kind| kind != last.kind) {
        let was = if last.kind == PlanKind::Rename {
            "The last change was a renaming"
        } else {
            "The last change was a sorting"
        };
        let detail = Some("Say \"undo\" to put that back.");
        let mut outcome = told(run, "neutral", "info", was, detail);
        outcome.speech = Some(format!("{was}, and nothing was put back."));
        return outcome;
    }
    let folder = last_part(&last.root);
    let files = counted(last.standing(), "file", "files");
    // An undo that was cut off after the files were back left folders that the sorting made.
    let (title, detail, label) = if last.standing() == 0 {
        (
            format!("Remove the empty sorting folders in {folder}?"),
            "Only empty folders that the sorting made are removed.",
            "Remove the folders",
        )
    } else if last.kind == PlanKind::Rename {
        (
            format!("Put back the old names of {files} in {folder}?"),
            "Files changed since then keep their names.",
            "Put the names back",
        )
    } else {
        (
            format!("Put back {files} in {folder}?"),
            "Files changed since then stay where they are.",
            "Put them back",
        )
    };
    let pending = Pending::UndoChange { batch: last.id };
    ask(
        run,
        Vec::new(),
        pending,
        "file-changes",
        &title,
        detail,
        label,
    )
}

fn not_as_it_was(run: &Run, detail: &str) -> Value {
    run.status(
        "warning",
        "warning",
        "That folder is not as it was",
        Some(detail),
    )
}

fn switched_off(run: &Run, detail: &str) -> Value {
    run.status("warning", "lock", "Organizing files is off", Some(detail))
}

/// What was done, in numbers, with the way back.
fn applied_card(run: &Run, applied: &Applied, plan: &FilePlan, undoable: bool) -> Value {
    let rename = plan.kind == PlanKind::Rename;
    let Applied {
        moved,
        skipped,
        failed,
        stranded,
        unmade,
        shut,
        taken,
        stopped_by,
    } = *applied;
    let mut problems = Vec::new();
    if let Some(halt) = stopped_by {
        let why = if halt == Halt::Stop {
            "stopped"
        } else {
            "turned off"
        };
        problems.push(format!("{why} after {moved} of {}", plan.moves.len()));
    }
    let changed = skipped.saturating_sub(shut + taken);
    if changed > 0 && stopped_by.is_none() {
        problems.push(format!("{changed} changed since the preview and stayed"));
    }
    if taken > 0 {
        problems.push(format!("{taken} stayed: the name is taken"));
    }
    let busy = failed.saturating_sub(stranded + unmade);
    if busy > 0 {
        let verb = if rename { "renamed" } else { "moved" };
        problems.push(format!("{busy} could not be {verb} (open elsewhere?)"));
    }
    if unmade > 0 {
        problems.push(format!("{unmade} stayed: a folder could not be made"));
    }
    if shut > 0 {
        problems.push(format!("{shut} stayed: the folder cannot take files now"));
    }
    if stranded > 0 {
        problems.push(format!(
            "{stranded} left under a temporary name that begins with {WAITING_PREFIX}"
        ));
    }
    if !undoable && (moved > 0 || stranded > 0) {
        problems.push("the private session ended, so this cannot be undone".to_string());
    }
    let detail = if !problems.is_empty() {
        Some(sentence(&problems))
    } else if moved > 0 {
        let hint = if rename {
            "Say \"undo\" to put the old names back."
        } else {
            "Say \"undo\" to put them back."
        };
        Some(hint.to_string())
    } else {
        None
    };
    let title = match (moved, rename) {
        (0, false) => "No file was moved".to_string(),
        (0, true) => "No file was renamed".to_string(),
        (_, false) => format!("Moved {}", counted(moved, "file", "files")),
        (_, true) => format!("Renamed {}", counted(moved, "file", "files")),
    };
    let tone = if moved == 0 || !undoable || stranded > 0 {
        "warning"
    } else {
        "success"
    };
    let mut fields = json!({ "tone": tone, "icon": "check", "title": title, "detail": detail });
    if (moved > 0 || stranded > 0) && undoable {
        // Words that only this kind of undo takes, whatever was asked since.
        let words = if rename {
            "undo the renaming"
        } else {
            "undo the sorting"
        };
        fields["actions"] = json!([{ "type": "command", "label": "Undo", "text": words }]);
    }
    run.card("status", fields)
}

/// The plan that was agreed to, done: what came of it takes the question's place.
pub(super) fn apply_asked(plan: &FilePlan, run: &Run) -> Done {
    // One change of the user's files at a time.
    let mut journal = lock(run.journal);
    if let Some(refused) = run.refused_yes() {
        return refused;
    }
    if !run.platform.tool_allowed(SWITCH) {
        return Done::Executed(Some(switched_off(run, "Nothing was changed.")));
    }
    let files = run.platform.user_files();
    let disk = Disk::new(run.platform, &files);
    let Some(real) = still_there(&disk, &files, &plan.root, &plan.root_real) else {
        return Done::Executed(Some(not_as_it_was(run, "Nothing was changed.")));
    };
    let halt = || halted(run, SWITCH);
    let private = (run.private_now)();
    let mut doing = Doing {
        disk: &disk,
        journal: &mut journal,
        halted: &halt,
        now: run.context.now,
    };
    match apply_plan(&mut doing, plan, &real, (run.new_id)(), private) {
        Ok(applied) => {
            // A change of a private session that ended meanwhile is forgotten with it.
            let undoable = !private || (run.private_now)();
            Done::Executed(Some(applied_card(run, &applied, plan, undoable)))
        }
        Err(ApplyRefusal::NoRecord) => Done::Executed(Some(run.status(
            "error",
            "error",
            "I changed nothing",
            Some("The record for undo could not be written."),
        ))),
        Err(ApplyRefusal::Stopped) => Done::Stopped,
    }
}

/// What is said of the folders that a sorting made, after an undo.
#[derive(Clone, Copy)]
enum Folders {
    /// Some are still there.
    Left,
    /// The undo was only for them, and none is.
    Cleared,
}

fn undone_card(run: &Run, undone: &Undone, folders: Option<Folders>) -> Value {
    let Undone {
        restored,
        left,
        kept,
        stranded,
        stopped_by,
    } = *undone;
    if restored == 0 && left == 0 && stopped_by.is_none() {
        return match folders {
            Some(Folders::Left) => run.status(
                "neutral",
                "info",
                "Some empty folders are still there",
                Some("Say \"undo\" again to remove them."),
            ),
            Some(Folders::Cleared) => run.status(
                "neutral",
                "check",
                "Nothing more to put back",
                Some("The empty folders that the sorting made are gone."),
            ),
            None => run.status(
                "neutral",
                "check",
                "The files are where they were",
                Some("Nothing needed to be moved."),
            ),
        };
    }
    let mut problems = Vec::new();
    let gone = left.saturating_sub(stranded + kept);
    if gone > 0 {
        problems.push(format!("{gone} changed since or gone, left as is"));
    }
    if kept > 0 {
        problems.push(format!(
            "{kept} stayed for now (the old place is taken, or it is in use)"
        ));
    }
    if stranded > 0 {
        problems.push(format!(
            "{stranded} left under a temporary name that begins with {WAITING_PREFIX}"
        ));
    }
    if stopped_by.is_some() {
        problems.push("stopped early".to_string());
    }
    let remain = matches!(folders, Some(Folders::Left)) && stopped_by.is_none();
    if remain {
        problems.push("some empty folders remain".to_string());
    }
    if kept > 0 || stranded > 0 || stopped_by.is_some() || remain {
        problems.push("say \"undo\" again".to_string());
    }
    let detail = (!problems.is_empty()).then(|| sentence(&problems));
    let title = if restored == 0 {
        "No file was put back".to_string()
    } else {
        format!("Put back {}", counted(restored, "file", "files"))
    };
    let tone = if restored == 0 { "warning" } else { "success" };
    run.status(tone, "check", &title, detail.as_deref())
}

/// The putting back that was agreed to, if the change asked about is still the last one.
pub(super) fn undo_asked(asked: &str, run: &Run) -> Done {
    let mut journal = lock(run.journal);
    if let Some(refused) = run.refused_yes() {
        return refused;
    }
    if !run.platform.tool_allowed(SWITCH) {
        return Done::Executed(Some(switched_off(run, "Nothing was put back.")));
    }
    let Some(batch) = journal.latest(run.context.now) else {
        let card = run.status("neutral", "info", "There is nothing to undo", None);
        return Done::Executed(Some(card));
    };
    // A yes is for the change that was asked about: another may have been made since.
    if batch.id != asked {
        return Done::Executed(Some(run.status(
            "warning",
            "info",
            "That is not the last change any more",
            Some("Say \"undo\" to see the last one."),
        )));
    }
    let files = run.platform.user_files();
    let disk = Disk::new(run.platform, &files);
    if still_there(&disk, &files, &batch.root, &batch.root_real).is_none() {
        return Done::Executed(Some(not_as_it_was(run, "Nothing was moved.")));
    }
    let folders_only = batch.standing() == 0;
    let halt = || halted(run, SWITCH);
    let mut doing = Doing {
        disk: &disk,
        journal: &mut journal,
        halted: &halt,
        now: run.context.now,
    };
    let undone = undo_batch(&mut doing, batch);
    let folders = if journal
        .latest(run.context.now)
        .is_some_and(|after| after.id == asked && after.standing() == 0)
    {
        Some(Folders::Left)
    } else if folders_only {
        Some(Folders::Cleared)
    } else {
        None
    };
    Done::Executed(Some(undone_card(run, &undone, folders)))
}
