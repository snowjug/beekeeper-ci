//! The selected text of another program's window, read by UI Automation: nothing is copied, the clipboard stays as it is.

use std::ffi::c_void;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    TreeScope_Subtree, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_TextPatternId,
};

use crate::windows_com::Com;

/// The longest that a program may take to answer: a request never waits for a hung one.
const PATIENCE: Duration = Duration::from_millis(500);
const LIMIT: i32 = 4000;

/// The text selected in `focus` (the window that had the keys) or else in the page of `window`.
pub(crate) fn selected_text(window: u64, focus: u64) -> Option<String> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let _com = Com::new(COINIT_MULTITHREADED);
        let _ = send.send(read(window, focus));
    });
    receive.recv_timeout(PATIENCE).ok().flatten()
}

fn handle(window: u64) -> HWND {
    HWND(window as usize as *mut c_void)
}

fn read(window: u64, focus: u64) -> Option<String> {
    // SAFETY: COM is ready on this thread. A handle whose window is gone is answered with an error.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok()?;
    // SAFETY: as above.
    let focused = unsafe { automation.ElementFromHandle(handle(focus)) };
    if let Some(text) = focused.ok().and_then(|element| selection(&element)) {
        return Some(text);
    }
    // A browser or an Electron app keeps the keys in its outer window: its page is a document inside it.
    let document = VARIANT::from(UIA_DocumentControlTypeId.0);
    // SAFETY: as above.
    let page = unsafe {
        let document = automation
            .CreatePropertyCondition(UIA_ControlTypePropertyId, &document)
            .ok()?;
        automation
            .ElementFromHandle(handle(window))
            .ok()?
            .FindFirst(TreeScope_Subtree, &document)
            .ok()?
    };
    selection(&page)
}

/// None for a password field, for an element without text, and for nothing selected.
fn selection(element: &IUIAutomationElement) -> Option<String> {
    // SAFETY: COM calls on an element of this thread's automation; a gone element answers with an error.
    let text = unsafe {
        if element.CurrentIsPassword().ok()?.as_bool() {
            return None;
        }
        let ranges = element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .ok()?
            .GetSelection()
            .ok()?;
        let mut text = String::new();
        for at in 0..ranges.Length().ok()?.min(8) {
            let range = ranges.GetElement(at).ok()?;
            text.push_str(&range.GetText(LIMIT).ok()?.to_string());
        }
        text
    };
    (!text.trim().is_empty()).then_some(text)
}
