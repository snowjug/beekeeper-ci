//! Beekeeper in Rust: the pages of the app in Tauri's webview, everything else here.

// No console window on Windows in a release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ask;
mod bridge;
mod circle;
mod clipboard_watch;
mod cloud;
mod desk;
mod dictation;
mod doctor;
mod escape;
mod focus_mode;
mod glow;
mod guardian_page;
mod latency;
mod listen;
mod live;
mod microphone;
mod models;
mod notch;
mod notch_agents_page;
#[cfg(windows)]
mod notch_extras;
// The glass panel's sampler, which `notch.rs` starts.
#[cfg(windows)]
mod notch_panel;
mod onboarding;
mod pins;
mod preferences;
mod shell;
mod speech;
mod studio;
mod updates;
mod voice;
mod wake;
mod watch;
mod webviews;
mod workflows_page;

use tauri::Manager;

/// The name of this app's start at sign-in: its own, so that the Electron app's is never overwritten.
const LOGIN_NAME: &str = "Beekeeper Rust";

fn main() {
    // An agent's hook (Settings > Notch) started this run: it has done its work, and no window opens.
    #[cfg(windows)]
    if beekeeper_platform::notch::agents::hook_asked() {
        return;
    }
    latency::launched();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            shell::on_main(app, |app| shell::show(app, "second-instance"));
        }))
        .plugin(shell::shortcuts())
        .plugin(tauri_plugin_notification::init())
        // "Save as"; the pages get no permission for it.
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name(LOGIN_NAME)
                .build(),
        )
        .manage(shell::Shell::new())
        .manage(live::Live::default())
        .invoke_handler(tauri::generate_handler![
            bridge::ipc,
            bridge::ipc_slow,
            bridge::speech_synthesize,
            bridge::speech_transcribe,
            bridge::dictation_submit,
            bridge::bridge_ready,
            bridge::page_usable
        ])
        .setup(|app| {
            shell::setup(app.handle())?;
            Ok(())
        })
        .on_window_event(shell::on_window_event)
        // Only the pins' menus: the tray has a handler of its own.
        .on_menu_event(pins::menu_event)
        .build(tauri::generate_context!())
        .expect("Beekeeper could not start")
        .run(|app, event| {
            // However the app ends, what is not on the disk yet is tried once more, and its model server ends.
            if let tauri::RunEvent::Exit = event {
                if let Some(desk) = app.try_state::<desk::Desk>() {
                    desk.save();
                }
                if let Some(models) = app.try_state::<models::Models>() {
                    models.stop();
                }
            }
        });
}
