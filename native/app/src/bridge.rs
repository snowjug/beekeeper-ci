//! The one command that the pages call: the channels of the app, each allowed only to the windows that may use it.

use std::sync::PoisonError;

use beekeeper_core::actions::Platform as _;
use beekeeper_core::bar::HideReason;
use beekeeper_core::commands::awaits_answer;
use beekeeper_core::dictation::controller::Cancel;
use beekeeper_core::failure::{failure_from_window, log_scope};
use beekeeper_core::speech::{language, open_mic_settings, recording, speak_request};
use beekeeper_core::{ipc as contract, settings};
use beekeeper_platform::SystemPlatform;
use serde_json::{Value, json};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, State, WebviewWindow};

use crate::ask;
use crate::circle;
use crate::clipboard_watch;
use crate::cloud;
use crate::desk::{self, Desk};
use crate::dictation;
use crate::doctor;
use crate::focus_mode;
use crate::glow;
use crate::guardian_page;
use crate::latency;
use crate::listen;
use crate::live;
use crate::models::Models;
use crate::notch;
use crate::notch_agents_page;
use crate::onboarding;
use crate::pins;
use crate::preferences::{self, SETTINGS};
use crate::shell::{self, Shell};
use crate::speech::{self, Speech};
use crate::studio;
use crate::updates;
use crate::voice;
use crate::wake::Wake;
use crate::workflows_page;

#[tauri::command]
pub fn bridge_ready(app: AppHandle, window: WebviewWindow) {
    shell::page_ready(&app, window.label());
}

/// The page is drawn and its start is done: the bar can be used.
#[tauri::command]
pub fn page_usable(app: AppHandle, window: WebviewWindow) {
    shell::page_usable(&app, window.label());
}

fn app_info(window: &WebviewWindow) -> Value {
    let role = contract::role_of(window.label());
    let look = shell::appearance(window.app_handle());
    let platform = match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        other => other,
    };
    json!({
        "name": "Beekeeper",
        "version": window.app_handle().package_info().version.to_string(),
        "platform": platform,
        "electron": "",
        "chrome": "",
        "isPackaged": !cfg!(debug_assertions),
        "isDev": cfg!(debug_assertions),
        "portable": false,
        "material": "none",
        "theme": look["theme"],
        "accent": look["accent"],
        "appearanceSeq": look["seq"],
        "role": role,
        "osBuild": 0,
        // Only the settings show where the data is (About).
        "userDataPath": if role == SETTINGS { shell::data_folder(window.app_handle()) } else { String::new() },
    })
}

/// A page's `app:log`, with the channel's own bounds. Only a line made of words the app lists is written (PRIVACY.md: a
/// window never sends a message or a stack).
fn log_from_page(role: &str, input: &Value) -> Result<(), String> {
    let fits = |text: &&str, max: usize| text.encode_utf16().count() <= max;
    let level = input["level"]
        .as_str()
        .filter(|level| ["debug", "info", "warn", "error"].contains(level));
    let scope = input["scope"].as_str().filter(|scope| fits(scope, 40));
    let message = input["message"].as_str().filter(|text| fits(text, 4000));
    let (Some(level), Some(scope), Some(message)) = (level, scope, message) else {
        return Err("Invalid input for app:log".to_string());
    };
    let line = failure_from_window(message)
        .unwrap_or_else(|| "a message of the page, not written".to_string());
    eprintln!("[{role}:{}] {level}: {line}", log_scope(scope));
    Ok(())
}

/// The channels that can take a while (a PowerShell helper, the browser starting, a download ending): off the main
/// thread.
#[tauri::command]
pub async fn ipc_slow(
    app: AppHandle,
    window: WebviewWindow,
    channel: String,
    input: Option<Value>,
) -> Result<Value, String> {
    allow(contract::role_of(window.label()), &channel)?;
    // Taken as the request arrives, before it waits for a worker: a "stop" from here on ends what it asks, and what the
    // overlay asks is about the one that is open now, never a later one.
    let pressed = app.state::<Desk>().stops.confirmed();
    let overlay = circle::open_id(&app);
    let admitted = (channel == "capture:start").then(|| studio::admit(&app, pressed.clone()));
    let translation = (channel == "circle:translate").then(|| circle::admit_translation(&app));
    tauri::async_runtime::spawn_blocking(move || {
        let input = input.unwrap_or(Value::Null);
        match channel.as_str() {
            "speech:removePack" => {
                let state = app.state::<Speech>().remove_pack(window.label(), &input)?;
                // The live listening's fetch that came with it goes too.
                listen::paused(&app, &input);
                Ok(state)
            }
            "voice:modelRemove" => app.state::<Wake>().remove_model(&app),
            "settings:update" => {
                let refused = settings::refused_fields(window.label(), &input);
                if !refused.is_empty() {
                    eprintln!(
                        "Refused to let {} change {}",
                        window.label(),
                        refused.join(", ")
                    );
                    return Err("Forbidden".to_string());
                }
                shell::change_settings(&app, window.label(), &input)
            }
            "hotkeys:set" => {
                let (id, accelerator) = input["id"]
                    .as_str()
                    .zip(input["accelerator"].as_str())
                    .filter(|(_, accelerator)| accelerator.encode_utf16().count() <= 60)
                    .ok_or("Invalid input for hotkeys:set")?;
                shell::set_shortcut(&app, id, accelerator)
            }
            "privacy:clearNotes" => app.state::<Desk>().clear_notes().map(|count| json!(count)),
            "ai:setKey" => {
                cloud::set_key(&app, &input)?;
                Ok(shell::keys_changed(&app, window.label()))
            }
            "ai:clearKey" => {
                cloud::clear_key(&app, &input)?;
                Ok(shell::keys_changed(&app, window.label()))
            }
            "ai:test" => cloud::test(&app, &input),
            "focus:programs" => Ok(focus_mode::programs(&app)),
            "clipboard:status" => Ok(clipboard_watch::status(&app)),
            "clipboard:clear" => clipboard_watch::clear(&app, &input),
            "window:openSettings" => preferences::open(&app, input["section"].as_str())
                .map(|()| Value::Null)
                .map_err(|error| error.to_string()),
            "window:openOnboarding" => onboarding::open(&app)
                .map(|()| Value::Null)
                .map_err(|error| error.to_string()),
            "onboarding:finish" => {
                let done = json!({ "onboarding": { "completed": true } });
                shell::change_settings(&app, window.label(), &done)?;
                shell::on_main(&app, onboarding::close);
                Ok(Value::Null)
            }
            "llm:status" => Ok(app.state::<Models>().look(&app.state::<Shell>().settings())),
            "llm:use" => app.state::<Models>().use_choice(&app, &input),
            "llm:act" => app.state::<Models>().act(&app, &input),
            "live:start" => Ok(live::start(&app, &input)),
            "llm:cancel" => Ok(app
                .state::<Models>()
                .cancel(&app.state::<Shell>().settings())),
            "updates:check" => Ok(updates::check(&app)),
            "updates:install" => {
                updates::install(&app);
                Ok(Value::Null)
            }
            "assistant:submit" => {
                latency::reached("asked");
                let shell = app.state::<Shell>();
                let mut replying = shell.replying();
                let answered = ask::answer(&app, &channel, &input);
                // Only an answer with something to say lets the page claim to say it.
                if answered.as_ref().is_ok_and(|result| {
                    result["speech"]
                        .as_str()
                        .is_some_and(|s| !s.trim().is_empty())
                }) {
                    replying.made();
                }
                latency::reached("acted");
                answered
            }
            // What the overlay copies and opens is held back as its other actions are.
            "app:copyText" | "app:openExternal" if window.label() == circle::CIRCLE => {
                circle::answer(&app, &channel, &input, overlay.as_deref())
            }
            "circle:translate" => match translation {
                Some(translation) => {
                    circle::translate(&app, overlay.as_deref(), &input, translation)
                }
                None => Ok(Value::Null),
            },
            name if name.starts_with("circle:") => {
                circle::answer(&app, &channel, &input, overlay.as_deref())
            }
            "capture:start" => match admitted {
                Some(admitted) => studio::take(&app, admitted).map(|()| Value::Null),
                None => Ok(Value::Null),
            },
            "pin:action" => pins::act(&app, window.label(), &input, &pressed),
            name if name.starts_with("studio:") => studio::answer(&app, &channel, &input, pressed),
            name if name.starts_with("doctor:") => doctor::answer(&app, &channel, &input),
            "notch:usage" => Ok(notch::usage()),
            "notch:status" => Ok(notch::status(&app)),
            name if name.starts_with("notch:") => notch_agents_page::answer(&app, &channel, &input),
            "guardian:audit" | "guardian:verifyAudit" | "guardian:clearAudit" | "guardian:stop" => {
                guardian_page::answer(&app, &channel, &input)
            }
            name if name.starts_with("workflows:") => {
                workflows_page::answer(&app, &channel, &input)
            }
            _ => ask::answer(&app, &channel, &input),
        }
    })
    .await
    .map_err(|_| "The request did not finish".to_string())?
}

/// `speech:synthesize`: the voice's audio goes to the page as bytes, not as JSON.
#[tauri::command]
pub async fn speech_synthesize(
    app: AppHandle,
    window: WebviewWindow,
    input: Value,
) -> Result<Response, String> {
    allow(window.label(), "speech:synthesize")?;
    let request = speak_request(&input).ok_or("Invalid input for speech:synthesize")?;
    // Only the bar's own reply keeps its hidden page: not a voice sample of the settings, nor the studio reading aloud.
    let bar = window.label() == shell::ASSISTANT;
    let audio = tauri::async_runtime::spawn_blocking(move || {
        let shell = app.state::<Shell>();
        // A voice asked for grants nothing by itself, as any text can be asked for: only the audio of an answer's voice
        // does, once it is made.
        let mut voicing = bar.then(|| shell.voicing());
        let spoken = speech::synthesize(&app, &request, bar);
        if let (Some(voicing), Ok((_, true))) = (voicing.as_mut(), &spoken) {
            voicing.made();
        }
        spoken.map(|(answer, _)| answer)
    })
    .await
    .map_err(|_| "The request did not finish".to_string())??;
    Ok(Response::new(audio))
}

/// The recording of a page: its bytes, or, where the webview cannot send them, a list of them.
fn samples_of(body: &InvokeBody) -> Option<Vec<f32>> {
    match body {
        InvokeBody::Raw(bytes) => recording(bytes),
        InvokeBody::Json(Value::Array(list)) => list
            .iter()
            .map(|byte| byte.as_u64().and_then(|b| u8::try_from(b).ok()))
            .collect::<Option<Vec<u8>>>()
            .and_then(|bytes| recording(&bytes)),
        InvokeBody::Json(_) => None,
    }
}

/// `dictation:submit`: what the pill recorded, heard and typed.
#[tauri::command]
pub async fn dictation_submit(
    app: AppHandle,
    window: WebviewWindow,
    request: Request<'_>,
) -> Result<Value, String> {
    allow(window.label(), "dictation:submit")?;
    let samples = samples_of(request.body()).ok_or("Invalid input for dictation:submit")?;
    tauri::async_runtime::spawn_blocking(move || dictation::submit(&app, &samples))
        .await
        .map_err(|_| "The request did not finish".to_string())
}

/// `speech:transcribe`: the recording comes as bytes (or, where the webview cannot send them, as a list of them), its
/// language in a header.
#[tauri::command]
pub async fn speech_transcribe(
    app: AppHandle,
    window: WebviewWindow,
    request: Request<'_>,
) -> Result<Value, String> {
    allow(window.label(), "speech:transcribe")?;
    let invalid = || "Invalid input for speech:transcribe".to_string();
    let samples = samples_of(request.body()).ok_or_else(invalid)?;
    let language = match request.headers().get("language") {
        None => None,
        Some(header) => Some(
            header
                .to_str()
                .ok()
                .and_then(|name| language(Some(&name.into())))
                .ok_or_else(invalid)?,
        ),
    };
    latency::reached("heard");
    // Only the bar's recording may go to Azure Speech, as in the Electron app.
    let bar = window.label() == shell::ASSISTANT;
    tauri::async_runtime::spawn_blocking(move || {
        let text = if bar {
            speech::transcribe_bar(&app, &samples, language)
        } else {
            speech::transcribe(&app, &samples, language)
        };
        latency::reached("recognized");
        text
    })
    .await
    .map_err(|_| "The request did not finish".to_string())?
}

fn allow(role: &str, channel: &str) -> Result<(), String> {
    if contract::can_invoke(role, channel) {
        Ok(())
    } else {
        Err(format!("IPC channel not permitted for {role}: {channel}"))
    }
}

#[tauri::command]
pub fn ipc(
    app: AppHandle,
    window: WebviewWindow,
    shell: State<'_, Shell>,
    channel: String,
    input: Option<Value>,
) -> Result<Value, String> {
    let role = contract::role_of(window.label());
    allow(role, &channel)?;
    let input = input.unwrap_or(Value::Null);
    Ok(match channel.as_str() {
        "app:info" => app_info(&window),
        // In the order the bar says them: the glass shows the words as they come.
        "notch:voice" => {
            notch::voice(&input)?;
            Value::Null
        }
        "notch:screens" => notch::screens(),
        "pin:getInfo" => pins::info(&app, window.label()),
        // Answered here, in the order that they came: see bridge.js. Its copy and save go to `ipc_slow`.
        "pin:action" => pins::act(
            &app,
            window.label(),
            &input,
            &app.state::<Desk>().stops.confirmed(),
        )?,
        "updates:state" => app.state::<updates::Updates>().state(),
        "app:log" => {
            log_from_page(role, &input)?;
            Value::Null
        }
        "settings:get" => shell::view_of(&app, role, &shell.settings()),
        "guardian:status" => json!({ "privateSession": shell.private() }),
        "guardian:setPrivate" => {
            let on = input["on"]
                .as_bool()
                .ok_or("Invalid input for guardian:setPrivate")?;
            // What was said in a private session is forgotten as it ends; what the memory showed, at each change.
            let was = shell.set_private(on);
            // Nothing copied in a private session is ever kept: the history is told at once.
            clipboard_watch::follow(&app);
            if was && !on {
                app.state::<Desk>().end_private_session();
                app.state::<SystemPlatform>().forget_arrangements();
            }
            if was != on {
                app.state::<Desk>().forget_shown_memories();
                app.state::<Desk>().halt_workspaces();
                doctor::private_changed(&app);
                guardian_page::private_changed(&app, on);
                workflows_page::changed(&app);
                // The notch's clipboard history is not shown while it is not kept.
                if let Some(clips) = app.state::<SystemPlatform>().clipboard_history() {
                    clips.refresh();
                }
            }
            // The bar's lock and the settings' switch agree.
            let state = json!({ "privateSession": on });
            for page in [shell::ASSISTANT, SETTINGS] {
                shell::send(&app, page, "guardian:state", state.clone());
            }
            state
        }
        "focus:status" => focus_mode::status(&app),
        "focus:end" => focus_mode::end(&app),
        "speech:status" => app.state::<Speech>().status_for(role),
        "speech:ensurePack" => {
            let state = app.state::<Speech>().ensure_pack(role, &input)?;
            listen::asked(&app, &input);
            state
        }
        "speech:cancelPack" => {
            let state = app.state::<Speech>().cancel_pack(role, &input)?;
            listen::paused(&app, &input);
            state
        }
        "os:openMicSettings" => {
            let app = app.clone();
            // Off the main thread: opening them can take a few seconds.
            tauri::async_runtime::spawn_blocking(move || {
                let platform = app.state::<SystemPlatform>();
                if let Err(why) = open_mic_settings(platform.inner(), std::env::consts::OS) {
                    desk::notify(&app, "Microphone", &why);
                }
            });
            Value::Bool(true)
        }
        "speech:preload" => {
            app.state::<Speech>()
                .preload(&app, &input, &shell.settings());
            Value::Null
        }
        // Asked right before the page picks what hears: a bar that stayed open hears of new packs too.
        "voice:modelStatus" => {
            if let Some(state) = app.state::<Speech>().news_for(role) {
                shell::send(&app, role, "speech:state", state);
            }
            app.state::<Wake>().model_status()
        }
        "voice:modelEnsure" => app.state::<Wake>().ensure_model(&app),
        "voice:modelCancel" => app.state::<Wake>().cancel_model(),
        "hive:tasks" => json!([]),
        "hotkeys:status" => shell::hotkey_status(&app),
        "assistant:awaitsAnswer" => {
            let desk = app.state::<Desk>();
            let turns = desk.turns.lock().unwrap_or_else(PoisonError::into_inner);
            Value::Bool(awaits_answer(&turns, chrono::Utc::now().timestamp_millis()))
        }
        "assistant:timers" => app.state::<Desk>().running(),
        "assistant:history" => app.state::<Desk>().history_list(&input),
        "assistant:recall" => app.state::<Desk>().recall(&input),
        "assistant:clearHistory" => {
            let cleared = app.state::<Desk>().clear_history();
            // A pinned History shows what is left, also when the old app's copy stayed (c-wire 061331 F2).
            shell::send(
                &app,
                shell::ASSISTANT,
                "assistant:historyChanged",
                Value::Null,
            );
            json!(cleared?)
        }
        "assistant:deleteHistory" => {
            let answer = app.state::<Desk>().delete_history(&input)?;
            shell::send(
                &app,
                shell::ASSISTANT,
                "assistant:historyChanged",
                Value::Null,
            );
            answer
        }
        "suggestions:next" => Value::Null,
        "assistant:setPinned" => {
            shell.set_pinned(input["pinned"].as_bool().unwrap_or(false));
            Value::Null
        }
        "assistant:setSpeaking" => {
            shell.set_speaking(input["speaking"] == true);
            Value::Null
        }
        "voice:listen" => {
            let mode = input["mode"].as_str().unwrap_or_default();
            voice::listen(&app, mode, &input["audio"])?
        }
        "voice:feed" => {
            let session = input["session"].as_u64().unwrap_or_default();
            voice::feed(&app, session, &input["audio"]);
            Value::Null
        }
        "voice:endListen" => {
            let session = input["session"].as_u64().unwrap_or_default();
            voice::end_listen(&app, session, input["submit"] == true);
            Value::Null
        }
        "voice:micActive" => {
            notch::records(notch::Recorder::Page, input["active"] == true);
            if input["active"] == true {
                latency::reached("listening");
            }
            Value::Null
        }
        "live:status" => live::status(&app),
        "live:audio" => live::audio(&app, &input)?,
        "live:speech" => live::speech(&app, &input),
        // Gemini cuts what it was saying by itself.
        "live:played" => Value::Null,
        "live:stop" => live::stop(&app, &input),
        "glow:set" => {
            glow::set(app.app_handle(), input["active"] == true);
            Value::Null
        }
        "assistant:close" => {
            let reason = match input["reason"].as_str() {
                Some("escape") => HideReason::Escape,
                Some("blur") => HideReason::Blur,
                _ => HideReason::Api,
            };
            // Esc is the user's "stop": it ends whatever still runs for them.
            if reason == HideReason::Escape {
                guardian_page::stop(&app, "esc");
            }
            shell::hide(app.app_handle(), reason);
            Value::Null
        }
        "studio:getSession" | "studio:ready" | "studio:activity" | "studio:close" => {
            studio::quick(app.app_handle(), &channel, &input).unwrap_or(Value::Null)
        }
        "circle:getSession"
        | "circle:ready"
        | "circle:closing"
        | "circle:close"
        | "circle:stopAi"
        | "circle:stopTranslate" => {
            circle::quick(app.app_handle(), &channel, &input).unwrap_or(Value::Null)
        }
        // Here, so that its turn is taken in the order it came: a stop or a later question ends it.
        "circle:askAi" => circle::ask_ai(app.app_handle(), &input)?,
        "dictation:ready" => {
            dictation::ready(app.app_handle());
            Value::Null
        }
        "dictation:cancel" => {
            dictation::cancel(app.app_handle(), Cancel::User);
            Value::Null
        }
        "dictation:finish" => {
            dictation::finish(app.app_handle());
            Value::Null
        }
        "dictation:abort" => {
            let reason = input["reason"].as_str().unwrap_or_default().to_string();
            dictation::abort(app.app_handle(), reason);
            Value::Null
        }
        "assistant:hidden" => {
            shell::finish_hide(app.app_handle());
            Value::Null
        }
        "window:closeSelf" => {
            window.close().map_err(|error| error.to_string())?;
            Value::Null
        }
        _ => {
            eprintln!("Not in the Rust app yet: {channel}");
            return Err(format!("Not in the Rust app yet: {channel}"));
        }
    })
}

#[cfg(test)]
mod tests {
    /// A channel that `ipc_slow` answers by name, but that bridge.js sends to `ipc`, is never answered.
    #[test]
    fn what_ipc_slow_answers_the_page_sends_to_it() {
        let page = include_str!("../../ui/bridge.js");
        let slow = page
            .split_once("const slow = new Set([")
            .and_then(|(_, rest)| rest.split_once("]);"))
            .expect("the slow channels")
            .0;
        let answered = include_str!("bridge.rs")
            .split_once("pub async fn ipc_slow(")
            .and_then(|(_, rest)| rest.split_once("\n}"))
            .expect("ipc_slow")
            .0;
        let arms = answered
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('"'))
            .filter_map(|line| line.split_once(" => "));
        let mut checked = 0;
        for channel in arms
            .flat_map(|(arm, _)| arm.split('|'))
            .filter_map(|part| part.trim().strip_prefix('"')?.split_once('"'))
            .map(|(channel, _)| channel)
            // Sent by what it does: see bridge.js.
            .filter(|channel| *channel != "pin:action")
        {
            assert!(slow.contains(&format!("'{channel}'")), "{channel}");
            checked += 1;
        }
        assert!(checked > 20, "only {checked} channels of ipc_slow seen");
    }
}
