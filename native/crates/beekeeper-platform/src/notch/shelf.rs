//! Dragging files off the notch, and opening or showing what is on its shelf.
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use beekeeper_core::notch::shelf::{Shelf, may_open};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE, OleInitialize,
    OleUninitialize,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, ILFree, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName,
};
use windows::core::HSTRING;

/// Opens a folder, or a file of a kind that runs nothing, as a double-click does; anything else is shown in its folder.
pub fn open(path: &Path) -> bool {
    if may_open(path, path.is_dir()) {
        crate::windows::open_file(path)
    } else {
        reveal(path)
    }
}

/// Shows it in its folder.
pub fn reveal(path: &Path) -> bool {
    crate::windows::reveal(path)
}

/// Drags the items `ids` off the shelf from the notch's window, on the thread that made it, until the button is let go.
/// What another program takes leaves the shelf; what Explorer moves goes once it is gone.
pub fn drag_out(window: isize, shelf: &Arc<Shelf>, ids: &[u64]) {
    let paths = shelf.dragging(ids);
    let taken = drag(HWND(window as *mut _), &paths);
    shelf.dragged(ids, taken);
    if !taken {
        // Explorer, moving, answers "nothing" and moves on its own: looked at a few times after.
        let shelf = shelf.clone();
        thread::spawn(move || {
            for wait in [150, 1200, 5000, 20_000] {
                thread::sleep(Duration::from_millis(wait));
                shelf.prune();
            }
        });
    }
}

/// Whether another program took what was dragged.
fn drag(window: HWND, paths: &[PathBuf]) -> bool {
    if paths.is_empty() {
        return false;
    }
    // Drag and drop is OLE's: the thread needs it (it may have it already).
    // SAFETY: balanced by OleUninitialize below when it succeeds.
    let ole = unsafe { OleInitialize(None) }.is_ok();
    let allowed = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
    let taken = data_object(paths).is_some_and(|data| {
        // SAFETY: the window is the notch's own, and `data` lives through the drag.
        let effect = unsafe { SHDoDragDrop(Some(window), &data, None, allowed) };
        effect.is_ok_and(|effect| effect != DROPEFFECT_NONE)
    });
    if ole {
        // SAFETY: pairs with the OleInitialize above.
        unsafe { OleUninitialize() };
    }
    taken
}

/// The object that Explorer would drag, so that every program takes it.
fn data_object(paths: &[PathBuf]) -> Option<IDataObject> {
    let mut lists: Vec<*const ITEMIDLIST> = Vec::new();
    for path in paths {
        let name = HSTRING::from(path.as_os_str());
        let mut list: *mut ITEMIDLIST = std::ptr::null_mut();
        // SAFETY: the name lives through the call, and `list` is freed below.
        let parsed = unsafe { SHParseDisplayName(&name, None, &mut list, 0, None) };
        if parsed.is_ok() && !list.is_null() {
            lists.push(list);
        }
    }
    let object = (!lists.is_empty())
        .then(|| {
            // SAFETY: the lists are whole and live until they are freed below.
            unsafe {
                SHCreateShellItemArrayFromIDLists(&lists)
                    .and_then(|items| items.BindToHandler::<_, IDataObject>(None, &BHID_DataObject))
            }
            .ok()
        })
        .flatten();
    for list in lists {
        // SAFETY: made by SHParseDisplayName, and freed once.
        unsafe { ILFree(Some(list)) };
    }
    object
}
