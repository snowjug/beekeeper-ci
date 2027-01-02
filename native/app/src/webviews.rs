//! The web views of the capture overlays while they are hidden. WebView2 draws the page of a hidden window as if it
//! showed, unless it is told otherwise, and an overlay that was hidden mid-animation would go on being drawn. So Capture
//! Studio's and Circle to Search's rest while hidden. They wake as they are given a picture, long before they show, and
//! again at every show: one shown while it rests would be blank. Scripts run on either way. The bar, the dictation pill
//! and the glow are left as they are: voice goes through them.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::AppHandle;
#[cfg(windows)]
use tauri::Manager;

/// The overlays that are in use, by label.
static IN_USE: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn in_use() -> MutexGuard<'static, BTreeSet<String>> {
    IN_USE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Before the window `label` is given a picture, or is shown; also before it is made.
pub fn wake(app: &AppHandle, label: &str) {
    in_use().insert(label.to_string());
    follow(app, label);
}

/// Once the window is hidden.
pub fn rest(app: &AppHandle, label: &str) {
    in_use().remove(label);
    follow(app, label);
}

/// The web view of `label` rests unless its window is in use, as when its page has just loaded: nothing is drawn, and
/// it keeps little memory.
#[cfg(windows)]
pub fn follow(app: &AppHandle, label: &str) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    use windows_core::Interface as _;

    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let label = label.to_string();
    let done = window.with_webview(move |webview| {
        // Read here, on the web view's thread: a window woken meanwhile from another does not rest.
        let drawn = in_use().contains(&label);
        let level = if drawn {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        };
        // SAFETY: the window's own WebView2, on its thread, which `with_webview` runs this on.
        unsafe {
            let controller = webview.controller();
            if let Err(error) = controller.SetIsVisible(drawn) {
                eprintln!("A hidden page may go on drawing: {error}");
            }
            // Runtimes too old to keep less leave the page as it was.
            if let Ok(page) = controller
                .CoreWebView2()
                .and_then(|view| view.cast::<ICoreWebView2_19>())
            {
                let _ = page.SetMemoryUsageTargetLevel(level);
            }
        }
    });
    if let Err(error) = done {
        eprintln!("A hidden page may go on drawing: {error}");
    }
}

#[cfg(not(windows))]
pub fn follow(_: &AppHandle, _: &str) {}
