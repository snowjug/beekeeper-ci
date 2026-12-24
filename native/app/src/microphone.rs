//! The pages' microphone (GU-01), as `src/main/security.ts` of the Electron app: sound for the app's own pages while the
//! microphone is allowed and the user sees them listen, never a camera or the screen.

use beekeeper_core::security::may_record;
use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::dictation;
use crate::shell::{self, Shell};

/// What the page of the window `role` asks for is given or not.
pub fn permission(app: &AppHandle, role: &str, kind: PermissionKind) -> PermissionResponse {
    let allowed = || {
        app.state::<Shell>().settings()["voice"]["microphoneAllowed"] != false
            && may_record(
                role,
                shell::visible(app),
                app.state::<dictation::State>().recording(),
            )
    };
    match kind {
        PermissionKind::Microphone if allowed() => {
            if role == shell::ASSISTANT {
                app.state::<Shell>().gave_microphone();
            }
            PermissionResponse::Allow
        }
        PermissionKind::Microphone | PermissionKind::Camera | PermissionKind::DisplayCapture => {
            PermissionResponse::Deny
        }
        _ => PermissionResponse::Default,
    }
}

/// Lets a page record at all: WebKitGTK gives no media stream unless it is turned on, and WebView2 would keep a refusal
/// in its profile for good, also once the microphone is allowed again.
pub fn prepare(window: &WebviewWindow) {
    #[cfg(not(any(windows, target_os = "macos")))]
    let done = window.with_webview(|webview| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        if let Some(settings) = WebViewExt::settings(&webview.inner()) {
            settings.set_enable_media_stream(true);
        }
    });
    #[cfg(windows)]
    let done = window.with_webview(|webview| {
        if let Err(error) = keep_no_answer(&webview) {
            eprintln!("A refused microphone may stay refused: {error}");
        }
    });
    #[cfg(target_os = "macos")]
    let done: tauri::Result<()> = {
        let _ = window;
        Ok(())
    };
    if let Err(error) = done {
        eprintln!("The bar cannot listen: {error}");
    }
}

#[cfg(windows)]
fn keep_no_answer(webview: &tauri::webview::PlatformWebview) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2PermissionRequestedEventArgs3;
    use webview2_com::PermissionRequestedEventHandler;
    use windows_core::Interface;

    let handler = PermissionRequestedEventHandler::create(Box::new(|_, args| {
        if let Some(args) = args {
            let args = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?;
            // SAFETY: the arguments of the request that is being answered.
            unsafe { args.SetSavesInProfile(false)? };
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: the window's own WebView2, on its thread, which `with_webview` runs this on.
    unsafe {
        webview
            .controller()
            .CoreWebView2()?
            .add_PermissionRequested(&handler, &mut token)
    }
}
