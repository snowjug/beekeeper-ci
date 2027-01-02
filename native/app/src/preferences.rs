//! The settings window: the Electron app's page, showing what this app has.

use beekeeper_core::security::own_page;
use serde_json::json;
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::{microphone, shell};

pub const SETTINGS: &str = "settings";

/// The pages of Settings that this app shows (src/renderer/settings/lib/nav.ts).
const SECTIONS: &[&str] = &[
    "dashboard",
    "general",
    "appearance",
    #[cfg(windows)]
    "notch",
    "voice",
    "hotkeys",
    "circle",
    "capture",
    "dictation",
    "tools",
    "ai",
    "memory",
    "workflows",
    "privacy",
    "doctor",
    "guardian",
    "updates",
    "about",
];

/// Opens it, or brings it forward, at `section` when that is one of its pages.
pub fn open(app: &AppHandle, section: Option<&str>) -> tauri::Result<()> {
    // Its switch says what Windows will do, also when the start was switched off there meanwhile.
    shell::sync_login(app);
    let section = section.filter(|section| SECTIONS.contains(section));
    let shown = app.get_webview_window(SETTINGS);
    let window = match &shown {
        Some(window) => window.clone(),
        None => {
            // A window closed with its own button leaves its page marked as listening.
            shell::forget_page(app, SETTINGS);
            build(app)?
        }
    };
    // Kept for a page that is not there yet.
    if let Some(section) = section {
        shell::send(
            app,
            SETTINGS,
            "settings:navigate",
            json!({ "section": section }),
        );
    }
    if shown.is_some() {
        window.unminimize()?;
    }
    // A new window too: asked by voice, the tray or the notch, it would open behind the window in use.
    window.show()?;
    window.set_focus()
}

fn build(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let page = WebviewUrl::App("settings/index.html".into());
    let (width, height) = shell::fitted(app, 1020.0, 720.0);
    let window = WebviewWindowBuilder::new(app, SETTINGS, page)
        .title("Beekeeper Settings")
        .inner_size(width, height)
        .min_inner_size(width.min(780.0), height.min(560.0))
        .center()
        .initialization_script(shell::init_script(SETTINGS))
        .on_navigation(|url| own_page(url.scheme(), url.host_str(), cfg!(windows)))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_permission_request(|webview, kind| {
            microphone::permission(webview.app_handle(), webview.label(), kind)
        })
        .build()?;
    microphone::prepare(&window);
    Ok(window)
}
