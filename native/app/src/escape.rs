//! Esc, registered for the whole system only while something can be cancelled with it: a dictation, a capture whose
//! preview is not on screen yet (which has no window of its own to hear the key), or a panel of the notch that a shortcut
//! opened.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use beekeeper_core::dictation::controller::Cancel;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::dictation;
use crate::guardian_page;
use crate::notch;
use crate::shell;

const ESCAPE: &str = "Escape";

#[derive(Default)]
pub struct Escape {
    dictating: AtomicBool,
    captures: AtomicU32,
    notch: AtomicBool,
    registered: AtomicBool,
}

pub fn is_escape(pressed: &Shortcut) -> bool {
    ESCAPE
        .parse::<Shortcut>()
        .is_ok_and(|escape| escape == *pressed)
}

/// Esc was pressed while it was registered: it is the user's "stop" for what runs.
pub fn pressed(app: &AppHandle) {
    let escape = app.state::<Escape>();
    if escape.captures.load(Ordering::SeqCst) > 0 {
        guardian_page::stop(app, "esc");
    }
    if escape.dictating.load(Ordering::SeqCst) {
        dictation::cancel(app, Cancel::Escape);
    }
    if escape.notch.load(Ordering::SeqCst) {
        notch::escape();
    }
}

/// Esc closes the notch's panel, or no longer does.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn panel(app: &AppHandle, armed: bool) {
    if app.state::<Escape>().notch.swap(armed, Ordering::SeqCst) != armed {
        shell::on_main(app, register);
    }
}

/// Esc can cancel a dictation, or no longer can.
pub fn dictating(app: &AppHandle, armed: bool) {
    app.state::<Escape>()
        .dictating
        .store(armed, Ordering::SeqCst);
    shell::on_main(app, register);
}

/// Esc cancels captures while this lives.
pub struct Capture(AppHandle);

impl Capture {
    pub fn arm(app: &AppHandle) -> Self {
        app.state::<Escape>()
            .captures
            .fetch_add(1, Ordering::SeqCst);
        shell::on_main(app, register);
        Capture(app.clone())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.0
            .state::<Escape>()
            .captures
            .fetch_sub(1, Ordering::SeqCst);
        shell::on_main(&self.0, register);
    }
}

/// Runs on the main thread only, so that registering and letting go never cross, and no lock is held meanwhile.
fn register(app: &AppHandle) {
    let escape = app.state::<Escape>();
    let wanted = escape.dictating.load(Ordering::SeqCst)
        || escape.captures.load(Ordering::SeqCst) > 0
        || escape.notch.load(Ordering::SeqCst);
    if escape.registered.swap(wanted, Ordering::SeqCst) == wanted {
        return;
    }
    let shortcuts = app.global_shortcut();
    let done = if wanted {
        shortcuts.register(ESCAPE)
    } else {
        let done = shortcuts.unregister(ESCAPE);
        // On X11 the hotkey library sends a release only with its next request (a second release is one): without
        // it Esc stays taken from every program.
        if cfg!(target_os = "linux") && done.is_ok() {
            let _ = shortcuts.unregister(ESCAPE);
        }
        done
    };
    if let Err(error) = done {
        // Another program's Esc: it is asked for again next time.
        escape.registered.store(false, Ordering::SeqCst);
        eprintln!("Esc is not Beekeeper's: {error}");
    }
}
