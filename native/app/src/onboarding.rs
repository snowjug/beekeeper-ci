//! The first-run screen, the Electron app's page: shown at the start until it has been finished or skipped.

use beekeeper_core::security::own_page;
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::{microphone, shell};

pub const ONBOARDING: &str = "onboarding";

pub fn open(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(ONBOARDING) {
        return window.set_focus();
    }
    // A window closed with its own button leaves its page marked as listening.
    shell::forget_page(app, ONBOARDING);
    let page = WebviewUrl::App("onboarding/index.html".into());
    let (width, height) = shell::fitted(app, 900.0, 660.0);
    let window = WebviewWindowBuilder::new(app, ONBOARDING, page)
        .title("Welcome to Beekeeper")
        .inner_size(width, height)
        .resizable(false)
        .maximizable(false)
        .center()
        .initialization_script(shell::init_script(ONBOARDING))
        .on_navigation(|url| own_page(url.scheme(), url.host_str(), cfg!(windows)))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_permission_request(|webview, kind| {
            microphone::permission(webview.app_handle(), webview.label(), kind)
        })
        .build()?;
    microphone::prepare(&window);
    Ok(())
}

/// Finished or skipped (`onboarding:finish`): the window goes and the bar opens.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(ONBOARDING) {
        if let Err(error) = window.close() {
            eprintln!("The first-run screen could not be closed: {error}");
        }
        shell::forget_page(app, ONBOARDING);
    }
    shell::show(app, "api");
}
