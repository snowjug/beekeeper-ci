// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! Clicks that lead to a program (`finestre.rs`): the window of what plays, on the song's own browser tab where there is
//! one, or of a program in the mixer, is found and brought forward; a player with none left is started again. Only
//! after a click.

use std::time::{Duration, Instant};

use beekeeper_core::actions::{ErrorKind, SystemError};
use beekeeper_core::apps::{AppKind, InstalledApp};
use beekeeper_core::panel::playback::{names_song, owns_window, player_name};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationSelectionItemPattern,
    IUIAutomationTreeWalker, UIA_DocumentControlTypeId, UIA_SelectionItemPatternId,
    UIA_TabItemControlTypeId,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName};
use windows::core::HSTRING;
use windows_sys::Win32::Foundation::HWND as Window;
use windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW;

use crate::windows::{
    app_pid, bring_forward, class_name, launch, looks, process_path, window_text,
};
use crate::windows_scroll::top_windows;

/// The most elements of a browser's tabs that are looked at, and the longest that it may take.
const TAB_ELEMENTS: u32 = 900;
const TAB_TIME: Duration = Duration::from_millis(900);

struct Listed {
    window: Window,
    pid: u32,
    title: String,
    /// The app id that the window carries, as players set it on theirs.
    app_id: String,
    path: String,
}

/// The windows of programs, from the top: titled, owned by none, no tool window, and no suspended Store app.
fn listed() -> Vec<Listed> {
    top_windows()
        .into_iter()
        .filter_map(|window| {
            let seen = looks(window);
            let class = class_name(window);
            let shown =
                seen.visible && !seen.owned && seen.ex_style & WS_EX_TOOLWINDOW == 0 && seen.titled;
            // A suspended Store app keeps its frame, which the system hides.
            if !shown
                || class == "Progman"
                || (class == "ApplicationFrameWindow" && seen.cloaked != 0)
            {
                return None;
            }
            let pid = app_pid(window);
            (pid != std::process::id()).then(|| Listed {
                window,
                pid,
                title: window_text(window),
                app_id: app_id(window).unwrap_or_default(),
                path: process_path(pid).unwrap_or_default(),
            })
        })
        .collect()
}

fn app_id(window: Window) -> Option<String> {
    // SAFETY: a window handle, which may be gone; the store and the value are let go of as they drop.
    let id = unsafe {
        SHGetPropertyStoreForWindow::<IPropertyStore>(HWND(window))
            .and_then(|store| store.GetValue(&PKEY_AppUserModel_ID))
    };
    id.ok().map(|id| id.to_string())
}

/// The window of what plays (`id`, its app id; `title`, its song), brought forward.
pub(super) fn player(id: &str, title: &str) -> Result<(), SystemError> {
    if id.is_empty() {
        return Err(SystemError::new(ErrorKind::NotFound, "Nothing plays now."));
    }
    let mut theirs = listed();
    theirs.retain(|found| owns_window(id, &found.app_id, &found.path));
    let window = theirs
        .iter()
        .find(|found| names_song(&found.title, title))
        .map(|found| found.window)
        .or_else(|| song_tab(&theirs, title))
        .or_else(|| {
            theirs
                .iter()
                .find(|found| found.app_id.eq_ignore_ascii_case(id))
                .or(theirs.first())
                .map(|found| found.window)
        });
    match window {
        Some(window) => bring_forward(window),
        // Hidden next to the clock, say: starting it again shows it.
        None => relaunch(id).unwrap_or_else(|| Err(no_window(&player_name(id)))),
    }
}

/// The window of the program that sounds with `pid`, named `name`, brought forward.
pub(super) fn program(pid: u32, name: &str) -> Result<(), SystemError> {
    // A browser's sound comes from a process without windows, of the same program.
    let path = process_path(pid).unwrap_or_default();
    let windows = listed();
    windows
        .iter()
        .find(|found| found.pid == pid)
        .or_else(|| {
            windows
                .iter()
                .find(|found| !path.is_empty() && found.path.eq_ignore_ascii_case(&path))
        })
        .map_or_else(|| Err(no_window(name)), |found| bring_forward(found.window))
}

fn no_window(name: &str) -> SystemError {
    SystemError::new(ErrorKind::NotFound, format!("{name} has no open windows"))
}

/// Starts the player again where Windows knows it by its app id; None where it does not.
fn relaunch(id: &str) -> Option<Result<(), SystemError>> {
    let address = HSTRING::from(format!("shell:AppsFolder\\{id}"));
    // SAFETY: the address ends with a zero and lives through the call, which only reads it.
    unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&address, None) }.ok()?;
    Some(launch(&InstalledApp::new(
        player_name(id),
        AppKind::Packaged,
        id,
    )))
}

/// The window whose browser tab is named for the song, that tab selected: found through UI Automation, without reading
/// the pages (thousands of elements).
fn song_tab(windows: &[Listed], title: &str) -> Option<Window> {
    if title.trim().is_empty() {
        return None;
    }
    // SAFETY: COM is ready on this thread.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok()?;
    // SAFETY: as above.
    let walker = unsafe { automation.ControlViewWalker() }.ok()?;
    let mut search = Search {
        walker,
        title,
        left: TAB_ELEMENTS,
        until: Instant::now() + TAB_TIME,
    };
    let (window, tab) = windows.iter().find_map(|found| {
        // SAFETY: a window handle; a gone one is answered with an error.
        let root = unsafe { automation.ElementFromHandle(HWND(found.window)) }.ok()?;
        Some((found.window, search.descend(&root)?))
    })?;
    // SAFETY: a live element of this thread's automation.
    unsafe {
        tab.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
            .and_then(|tab| tab.Select())
    }
    .ok()?;
    Some(window)
}

struct Search<'a> {
    walker: IUIAutomationTreeWalker,
    title: &'a str,
    left: u32,
    until: Instant,
}

impl Search<'_> {
    fn descend(&mut self, element: &IUIAutomationElement) -> Option<IUIAutomationElement> {
        // SAFETY: elements of this thread's automation; a gone one is answered with an error.
        let mut child = unsafe { self.walker.GetFirstChildElement(element) }.ok();
        while let Some(at) = child {
            if self.left == 0 || Instant::now() > self.until {
                return None;
            }
            self.left -= 1;
            // SAFETY: as above.
            let kind = unsafe { at.CurrentControlType() }.unwrap_or_default();
            if kind == UIA_TabItemControlTypeId {
                // SAFETY: as above.
                let name = unsafe { at.CurrentName() };
                if name.is_ok_and(|name| names_song(&name.to_string(), self.title)) {
                    return Some(at);
                }
            } else if kind != UIA_DocumentControlTypeId
                && let Some(found) = self.descend(&at)
            {
                return Some(found);
            }
            // SAFETY: as above.
            child = unsafe { self.walker.GetNextSiblingElement(&at) }.ok();
        }
        None
    }
}
