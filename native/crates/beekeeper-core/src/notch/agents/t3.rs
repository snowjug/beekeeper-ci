//! T3 Code's database, read only: which conversations work, which finished and were not opened, which wait and what
//! they ask. Should it change shape, nothing shows.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::collections::HashMap;

use super::request::Request;

/// Rows of cells, None for NULL, as the platform's SQLite gives them.
pub type Rows = Vec<Vec<Option<Vec<u8>>>>;

/// A question can stay open after its run ended, and a helper can ask it: only the last run counts then.
const RUNS: &str = "select r.run_id, r.thread_id, r.status, \
    strftime('%s', coalesce(json_extract(r.payload_json,'$.startedAt'), r.requested_at)), \
    ifnull(strftime('%s', r.completed_at),''), ifnull(t.title,''), \
    ifnull(q.quando,''), ifnull(strftime('%s', q.quando),''), ifnull(r.provider_instance_id, r.provider), ifnull(json_extract(r.payload_json,'$.modelSelection.model'),'') \
    from orchestration_v2_projection_runs r join orchestration_v2_projection_threads t on t.thread_id=r.thread_id \
    left join (select thread_id, max(created_at) quando from orchestration_v2_projection_runtime_requests where status='pending' group by 1) q \
    on q.thread_id=r.thread_id where t.deleted_at is null and ((json_extract(t.payload_json,'$.lineage.parentThreadId') is null \
    and (r.completed_at is null or r.completed_at > strftime('%Y-%m-%dT%H:%M:%fZ','now','-60 seconds'))) \
    or (q.quando is not null and t.archived_at is null \
    and not exists(select 1 from orchestration_v2_projection_runs x where x.thread_id=r.thread_id and x.ordinal>r.ordinal))) \
    order by r.requested_at";

/// Finished in the last hours and not opened since (T3 Code notes when each is looked at). Only the last run counts,
/// and not what another agent had work.
const FINISHED: &str = "select r.thread_id, ifnull(t.title,''), strftime('%s', coalesce(json_extract(r.payload_json,'$.startedAt'), r.requested_at)), \
    strftime('%s', r.completed_at), r.status, ifnull(r.provider_instance_id, r.provider), ifnull(json_extract(r.payload_json,'$.modelSelection.model'),'') \
    from orchestration_v2_projection_runs r join orchestration_v2_projection_threads t on t.thread_id=r.thread_id \
    where r.completed_at > strftime('%Y-%m-%dT%H:%M:%fZ','now','-12 hours') and r.status in ('completed','failed') \
    and t.deleted_at is null and t.archived_at is null and json_extract(t.payload_json,'$.lineage.parentThreadId') is null \
    and json_extract(t.payload_json,'$.lastVisitedAt') < r.completed_at and json_extract(t.payload_json,'$.settledAt') is null \
    and not exists(select 1 from orchestration_v2_projection_runs x where x.thread_id=r.thread_id and x.ordinal>r.ordinal) \
    order by r.completed_at desc limit 8";

/// The text of the requests still open.
const ASKED: &str = "select r.thread_id, ifnull(json_extract(t.payload_json,'$.requestKind'),''), \
    ifnull(json_extract(t.payload_json,'$.prompt'),''), ifnull(json_extract(t.payload_json,'$.questions'),'') \
    from orchestration_v2_projection_runtime_requests r join orchestration_v2_projection_turn_items t on t.node_id=r.node_id \
    where r.status='pending' and t.type in ('approval_request','user_input_request') order by r.created_at";

#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
    pub id: String,
    pub title: String,
    /// The provider's instance: "claudeAgent", "codex"…
    pub provider: String,
    /// Seconds since 1970: since when it works or, if it waits, waits.
    pub since: i64,
    pub waiting: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub run: String,
    pub thread: Thread,
    pub status: String,
    pub finished: Option<i64>,
    /// When its last open question was asked; "" when it does not wait.
    pub asked: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    pub thread: Thread,
    pub at: i64,
    pub failed: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub runs: Vec<Run>,
    pub finished: Vec<Finished>,
    /// Each waiting conversation and what it asks.
    pub asked: Vec<(String, Request)>,
    /// T3 Code's environment, for its links.
    pub environment: String,
}

/// What there is to read this time.
#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    /// T3 Code is not running.
    Closed,
    /// Nothing changed since the last time.
    Same,
    New(Snapshot),
}

/// Reads the database through `query`; None when it cannot be read now (busy, or another shape).
pub fn read(query: &mut dyn FnMut(&str) -> Option<Rows>) -> Option<Snapshot> {
    let runs = query(RUNS)?
        .into_iter()
        .filter_map(|row| run(cells::<10>(row)?))
        .collect();
    let finished = query(FINISHED)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| finished(cells::<7>(row)?))
        .collect();
    let asked = query(ASKED)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| {
            let [thread, kind, prompt, questions] = cells::<4>(row)?;
            Some((thread, Request::from_t3(&kind, &prompt, &questions)?))
        })
        .collect();
    Some(Snapshot {
        runs,
        finished,
        asked,
        environment: String::new(),
    })
}

fn cells<const N: usize>(row: Vec<Option<Vec<u8>>>) -> Option<[String; N]> {
    let texts: Vec<String> = row
        .into_iter()
        .map(|cell| cell.map_or_else(String::new, |b| String::from_utf8_lossy(&b).into_owned()))
        .collect();
    texts.try_into().ok()
}

fn thread(id: String, title: &str, provider: String, since: i64, waiting: bool) -> Option<Thread> {
    if id.is_empty() || id.len() > 200 {
        return None;
    }
    let title: String = crate::text::strip_hidden(title)
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    let title = match title.trim() {
        "" => "Conversation".to_string(),
        title => title.to_string(),
    };
    Some(Thread {
        id,
        title,
        provider,
        since,
        waiting,
    })
}

fn run(row: [String; 10]) -> Option<Run> {
    let [
        run,
        id,
        status,
        started,
        completed,
        title,
        asked,
        asked_at,
        provider,
        _model,
    ] = row;
    let waiting = !asked.is_empty();
    let since = asked_at.parse::<i64>().or_else(|_| started.parse()).ok()?;
    Some(Run {
        run,
        thread: thread(id, &title, provider, since, waiting)?,
        status,
        // With a question still open it has not finished.
        finished: completed.parse().ok().filter(|_| !waiting),
        asked,
    })
}

fn finished(row: [String; 7]) -> Option<Finished> {
    let [id, title, started, completed, status, provider, _model] = row;
    Some(Finished {
        thread: thread(id, &title, provider, started.parse().ok()?, false)?,
        at: completed.parse().ok()?,
        failed: status == "failed",
    })
}

#[derive(Debug, PartialEq)]
pub enum Change {
    /// With how long it took, in seconds.
    Done(Thread, i64),
    Failed(Thread),
    Waiting(Thread),
}

/// What changed since the runs that were under way `before` (by run, with when each asked).
pub fn changes(before: &HashMap<String, (Thread, String)>, runs: &[Run]) -> Vec<Change> {
    let mut changes = Vec::new();
    for run in runs {
        let thread = &run.thread;
        match (run.finished, before.contains_key(&run.run)) {
            (None, _) => {
                // The question counts, not the run: between an answer and the next question a look may not come.
                let known = before
                    .values()
                    .any(|(t, asked)| t.id == thread.id && *asked == run.asked);
                let told = changes
                    .iter()
                    .any(|c| matches!(c, Change::Waiting(t) if t.id == thread.id));
                if thread.waiting && !known && !told {
                    changes.push(Change::Waiting(thread.clone()));
                }
            }
            (Some(at), true) => {
                // With another message queued it has not really finished.
                if runs
                    .iter()
                    .any(|r| r.finished.is_none() && r.thread.id == thread.id)
                {
                    continue;
                }
                match run.status.as_str() {
                    "completed" => changes.push(Change::Done(thread.clone(), at - thread.since)),
                    "failed" => changes.push(Change::Failed(thread.clone())),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    changes
}

/// What the conversation's provider is called, and its logo.
pub fn provider(name: &str) -> (String, &'static str) {
    let (called, logo) = match name {
        "claudeAgent" => ("Claude", "claude"),
        "codex" => ("Codex", "codex"),
        "gemini" => ("Gemini", "gemini"),
        "antigravity" => ("Antigravity", "antigravity"),
        "githubCopilot" | "copilot" => ("Copilot", "copilot"),
        "opencode" => ("OpenCode", "opencode"),
        "cursor" => ("Cursor", "cursor"),
        "grok" => ("Grok", "grok"),
        other => {
            let mut chars = other.chars().filter(|c| c.is_alphanumeric()).take(30);
            let called = chars.next().map_or_else(
                || "T3 Code".to_string(),
                |first| first.to_uppercase().chain(chars).collect(),
            );
            return (called, "t3");
        }
    };
    (called.to_string(), logo)
}

/// The link that opens that conversation, when T3 Code's environment is known.
pub fn link(environment: &str, thread: &str) -> Option<String> {
    let environment = environment.trim();
    let safe = !environment.is_empty()
        && environment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    (safe && !thread.is_empty()).then(|| {
        // Conversations opened by another agent have colons in their names.
        let thread: String = thread
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-_.~:".contains(&b) {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        format!("t3code://threads/{environment}/{thread}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cells: &[&str]) -> Vec<Option<Vec<u8>>> {
        cells
            .iter()
            .map(|c| (*c != "NULL").then(|| c.as_bytes().to_vec()))
            .collect()
    }

    #[test]
    fn rows_become_conversations() {
        let snapshot = read(&mut |sql| {
            Some(if sql == RUNS {
                vec![
                    row(&[
                        "1",
                        "a",
                        "running",
                        "100",
                        "",
                        "",
                        "10:00",
                        "300",
                        "claudeAgent",
                        "m",
                    ]),
                    row(&[
                        "2",
                        "b",
                        "completed",
                        "100",
                        "160",
                        "Fix",
                        "",
                        "",
                        "codex",
                        "",
                    ]),
                    row(&["3", "c", "running", "x", "NULL", "", "", "", "codex", ""]),
                    row(&["short"]),
                ]
            } else if sql == FINISHED {
                vec![row(&["d", "Docs", "100", "200", "failed", "codex", ""])]
            } else {
                vec![row(&["a", "command", "ls", ""])]
            })
        })
        .unwrap();
        assert_eq!(snapshot.runs.len(), 2);
        let a = &snapshot.runs[0];
        assert_eq!(
            (a.thread.title.as_str(), a.thread.since, a.thread.waiting),
            ("Conversation", 300, true)
        );
        assert_eq!(
            (snapshot.runs[1].finished, snapshot.runs[1].thread.since),
            (Some(160), 100)
        );
        assert!(snapshot.finished[0].failed && snapshot.finished[0].at == 200);
        assert_eq!(snapshot.asked[0].0, "a");
        assert!(read(&mut |_| None).is_none());
    }

    fn a_run(run: &str, id: &str, status: &str, finished: Option<i64>, waiting: bool) -> Run {
        Run {
            run: run.into(),
            thread: Thread {
                id: id.into(),
                title: id.into(),
                provider: String::new(),
                since: 100,
                waiting,
            },
            status: status.into(),
            finished,
            asked: if waiting {
                "10:00".into()
            } else {
                String::new()
            },
        }
    }

    fn under_way(runs: &[Run]) -> HashMap<String, (Thread, String)> {
        runs.iter()
            .map(|r| (r.run.clone(), (r.thread.clone(), r.asked.clone())))
            .collect()
    }

    #[test]
    fn only_changes_are_told() {
        let before = under_way(&[
            a_run("1", "a", "running", None, false),
            a_run("2", "b", "running", None, false),
            a_run("3", "c", "running", None, true),
        ]);
        let changed = changes(
            &before,
            &[
                a_run("1", "a", "completed", Some(400), false),
                a_run("2", "b", "running", None, true),
                a_run("3", "c", "running", None, true),
                a_run("9", "z", "completed", Some(120), false),
            ],
        );
        assert!(matches!(&changed[0], Change::Done(t, 300) if t.id == "a"));
        assert!(matches!(&changed[1], Change::Waiting(t) if t.id == "b"));
        assert_eq!(changed.len(), 2);
        // A queued message, or an interrupted run, is no end.
        let changed = changes(
            &before,
            &[
                a_run("1", "a", "completed", Some(400), false),
                a_run("5", "a", "queued", None, false),
                a_run("2", "b", "interrupted", Some(400), false),
            ],
        );
        assert!(changed.is_empty(), "{changed:?}");
    }

    #[test]
    fn links_hold_any_name() {
        assert_eq!(
            link("env-1\n", "mcp:launch:0a-9").unwrap(),
            "t3code://threads/env-1/mcp:launch:0a-9"
        );
        assert_eq!(
            link("e", "a/b?c%&\" d").unwrap(),
            "t3code://threads/e/a%2Fb%3Fc%25%26%22%20d"
        );
        assert!(link("../x", "a").is_none() && link("", "a").is_none());
        assert_eq!(provider("claudeAgent"), ("Claude".into(), "claude"));
        assert_eq!(provider("amp"), ("Amp".into(), "t3"));
    }
}
