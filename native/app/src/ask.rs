//! Requests and the buttons of cards: they can take a while, so they run off the main thread.

use std::sync::PoisonError;
use std::time::Duration;

use beekeeper_core::actions::{self, Browser, Machine, Platform, Ticket};
use beekeeper_core::memory::book::TEXT_CHARS;
use beekeeper_core::memory::typed::typed_of;
use beekeeper_core::security::safe_url;
use beekeeper_core::text::js_trim;
use beekeeper_platform::{SystemPlatform, copy_text, holding, stopping};
use chrono::{Local, Utc};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::desk::{self, Desk};
use crate::focus_mode;
use crate::guardian_page;
use crate::latency;
use crate::preferences;
use crate::shell::{self, ASSISTANT, Shell};
use crate::workflows_page;

/// Answers with the app's machine; `ticket` ends what runs, its helpers too.
pub(crate) fn with_machine<T>(
    app: &AppHandle,
    ticket: &Ticket,
    answer: impl FnOnce(&Machine) -> T,
) -> T {
    let zone_name = iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into());
    latency::reached("zone");
    let recording = workflows_page::recording_changes(app);
    let platform = app.state::<SystemPlatform>();
    let desk = app.state::<Desk>();
    let new_id = || desk.new_id();
    let save = || {
        let saved = desk.save();
        latency::reached("saved");
        saved
    };
    let shell = app.state::<Shell>();
    let read_only_now = || shell.read_only();
    let keeps_history = || shell.keeps_history();
    let private_now = || shell.private();
    let switch_on = |name: &str| shell.settings()["tools"][name] == true;
    let settings_now = || shell.settings();
    let machine = Machine {
        now: Utc::now().timestamp_millis(),
        zone: &Local,
        zone_name: &zone_name,
        platform: platform.inner(),
        new_id: &new_id,
        weather: &desk.weather,
        timers: &desk.timers,
        notes: &desk.notes,
        history: &desk.history,
        keeps_history: &keeps_history,
        turns: &desk.turns,
        last_answer: &desk.last_answer,
        recent: &desk.recent,
        memory: &desk.memory,
        private_now: &private_now,
        save: &save,
        read_only_now: &read_only_now,
        confirms: &desk.confirms,
        focus: &desk.focus,
        routines: &desk.routines,
        ticket,
        workspaces: &desk.workspaces,
        switch_on: &switch_on,
        clipboard: &desk.clipboard,
        settings_now: &settings_now,
        journal: &desk.journal,
    };
    desk.reread();
    let running = ticket.clone();
    let asked = app.clone();
    // A change that had to be looked for first is not made once the request ended, or read-only mode was switched on.
    let result = stopping(
        move || running.ended(),
        || {
            holding(
                move || asked.state::<Shell>().read_only(),
                || answer(&machine),
            )
        },
    );
    // The answer saved what it says it saved; the clock looks at the new times.
    desk.wake_clock();
    // "focus for 25 minutes" shows its chip at once.
    focus_mode::changed(app);
    // The Workflows page shows a recording as it goes.
    if workflows_page::recording_changes(app) != recording {
        workflows_page::changed(app);
    }
    result
}

/// A live conversation's call (`actions::live_call`), which ends the request before it.
pub(crate) fn live_call(app: &AppHandle, input: &Value) -> Result<Value, String> {
    let _running = guardian_page::running(app);
    let ticket = app.state::<Desk>().stops.request();
    with_machine(app, &ticket, |machine| {
        actions::live_call(input, &app.state::<Shell>().settings(), machine)
    })
}

/// Gets what words still being said will need (`actions::prepare`), on a thread of its own: the listening goes on. Its
/// ticket ends with Esc, "stop" or the listening, and nothing that runs is ended for it.
pub fn prepare(app: &AppHandle, words: String, ticket: Ticket) {
    let app = app.clone();
    std::thread::spawn(move || {
        // Most words need nothing: the books are not read again for them while the last words are recognised.
        if actions::to_prepare(&words, Utc::now().timestamp_millis(), &Local).is_none() {
            return;
        }
        let settings = app.state::<Shell>().settings();
        with_machine(&app, &ticket, |machine| {
            actions::prepare(&words, &settings, machine);
        });
    });
}

fn submit(app: &AppHandle, input: &Value) -> Result<Value, String> {
    // A wake word's conversation hands a question to Gemini's live conversation, where there can be one.
    let mut input = input.clone();
    if input["live"] == true && crate::live::usable(app).is_err() {
        input["live"] = false.into();
    }
    let input = &input;
    // A newer request, Esc or "stop" ends this one.
    let mut ticket = app.state::<Desk>().stops.request();
    // A spoken request's answer reaches the bar as the model writes it, to be said at once.
    if input["source"] == "voice" {
        let bar = app.clone();
        ticket = ticket.followed(move |card, more| {
            let event = json!({ "cardId": card, "delta": more });
            shell::send(&bar, ASSISTANT, "assistant:stream", event);
        });
    }
    let saves = || {
        let desk = app.state::<Desk>();
        let memory = desk.memory.lock().unwrap_or_else(PoisonError::into_inner);
        memory.book.saves()
    };
    let before = saves();
    let answered = with_machine(app, &ticket, |machine| {
        actions::submit(input, &app.state::<Shell>().settings(), machine)
    });
    // What the request kept or forgot, the settings page shows.
    if saves() != before
        && let Ok(view) = memory(app, "memory:view", &Value::Null)
    {
        shell::send(app, preferences::SETTINGS, "memory:changed", view);
    }
    answered
}

/// Does what was agreed to when its countdown ends, unless it was cancelled meanwhile, and puts what came of it in the
/// countdown's place.
fn count_down(app: &AppHandle, id: String, card: &Value, ticket: Ticket) {
    let at = |name: &str| card[name].as_i64().unwrap_or_default();
    let wait = Duration::from_millis(at("endsAt").saturating_sub(at("startedAt")).max(0) as u64);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(wait);
        let replacement =
            with_machine(&app, &ticket, |machine| actions::counted_down(&id, machine));
        let update = json!({ "confirmId": id, "replacement": replacement });
        shell::send(&app, ASSISTANT, "assistant:cardUpdate", update);
    });
}

/// Opens an address that the app would open, in `browser` when one is named.
fn open(app: &AppHandle, url: Option<&str>, browser: Option<Browser>) -> bool {
    let platform = app.state::<SystemPlatform>();
    url.and_then(safe_url).is_some_and(|url| match browser {
        Some(browser) => platform.open_in(browser, &url),
        None => platform.open_url(&url),
    })
}

/// The settings page's memory (`memory:*`), and what changed is sent to it. The user there is not held by the switch
/// or read-only mode, as in the Electron app; a private session changes nothing.
fn memory(app: &AppHandle, channel: &str, input: &Value) -> Result<Value, String> {
    let shell = app.state::<Shell>();
    let enabled = shell.settings()["memory"]["enabled"] == true;
    let private = shell.private();
    let desk = app.state::<Desk>();
    let mut memory = desk.memory.lock().unwrap_or_else(PoisonError::into_inner);
    let book = &mut memory.book;
    if channel == "memory:view" {
        return Ok(book.view(enabled, private));
    }
    let invalid = || format!("Invalid input for {channel}");
    let id = || input["id"].as_str().ok_or_else(invalid);
    let version = || {
        let version = input["version"].as_u64().ok_or_else(invalid)?;
        u32::try_from(version).map_err(|_| invalid())
    };
    let confirmed = input["confirm"] == true;
    let result = match channel {
        "memory:edit" => {
            let text = input["text"]
                .as_str()
                .map(js_trim)
                .filter(|text| !text.is_empty() && text.chars().count() <= TEXT_CHARS)
                .ok_or_else(invalid)?;
            let now = Utc::now().timestamp_millis();
            book.edit(id()?, version()?, text, now, private, typed_of)
                .map(|item| json!({ "ok": true, "item": item }))
        }
        "memory:forget" => book
            .forget(id()?, version()?, private)
            .map(|()| json!({ "ok": true })),
        "memory:forgetAll" if confirmed => book
            .forget_all(input["snapshot"].as_str().ok_or_else(invalid)?, private)
            .map(|()| json!({ "ok": true })),
        "memory:startFresh" if confirmed => {
            book.start_fresh(private).map(|()| json!({ "ok": true }))
        }
        _ => return Err(invalid()),
    };
    let answer = result.unwrap_or_else(|why| json!({ "ok": false, "reason": why.reason() }));
    let view = book.view(enabled, private);
    drop(memory);
    shell::send(app, preferences::SETTINGS, "memory:changed", view);
    Ok(answer)
}

/// The channels of `ipc_slow`, already allowed for the window.
pub fn answer(app: &AppHandle, channel: &str, input: &Value) -> Result<Value, String> {
    Ok(match channel {
        "assistant:submit" => {
            let _running = guardian_page::heard(app, input);
            submit(app, input)?
        }
        channel if channel.starts_with("memory:") => memory(app, channel, input)?,
        "assistant:cancelTimer" => {
            let id = input["id"]
                .as_str()
                .ok_or("Invalid input for assistant:cancelTimer")?;
            let (cancelled, saved) = app.state::<Desk>().cancel(id);
            // The page shows it cancelled whatever this answers.
            if !saved {
                desk::notify(app, "Not saved yet", "I'll keep trying.");
            }
            json!(cancelled)
        }
        "assistant:confirm" => {
            let _running = guardian_page::running(app);
            let id = input["confirmId"]
                .as_str()
                .ok_or("Invalid input for assistant:confirm")?;
            // The yes to a question: only a stop ends it.
            let ticket = app.state::<Desk>().stops.confirmed();
            let answer = with_machine(app, &ticket, |machine| actions::confirm(id, machine));
            // One wait for each countdown, on the ticket of the yes that began it, which Cancel ends.
            if answer["status"] == "countdown"
                && let Some(counting) = app.state::<Desk>().claim_countdown(id)
            {
                count_down(app, id.to_string(), &answer["card"], counting);
            }
            answer
        }
        "assistant:cancelPending" => {
            let cancelled = app
                .state::<Desk>()
                .cancel_pending(input["confirmId"].as_str());
            json!({ "cancelled": cancelled })
        }
        // A result card of a request that named a browser opens again in that one.
        "app:openExternal" => {
            let browser = match &input["browser"] {
                Value::Null => None,
                name => Some(
                    name.as_str()
                        .and_then(Browser::named)
                        .ok_or("Invalid input for app:openExternal")?,
                ),
            };
            json!(open(app, input["url"].as_str(), browser))
        }
        // "command" buttons are submitted by the page; "path" ones open or show a picture that was taken.
        "assistant:cardAction" => {
            let action = &input["action"];
            json!(match action["type"].as_str() {
                Some("url") => open(app, action["url"].as_str(), None),
                Some("path") => action["path"].as_str().is_some_and(|path| {
                    app.state::<SystemPlatform>()
                        .show_picture(path, action["mode"] == "reveal")
                }),
                _ => false,
            })
        }
        "app:copyText" => {
            let text = input["text"]
                .as_str()
                .filter(|text| text.encode_utf16().count() <= 100_000)
                .ok_or("Invalid input for app:copyText")?;
            if !copy_text(text) {
                return Err("The text could not be copied".to_string());
            }
            Value::Null
        }
        _ => return Err(format!("Not in the Rust app yet: {channel}")),
    })
}
