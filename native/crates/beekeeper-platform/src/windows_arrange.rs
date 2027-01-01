//! Windows arranged as asked (`beekeeper_core::arrange`): the Alt+Tab windows and the monitors, moved with
//! `SetWindowPos`, and put back as `GetWindowPlacement` had them.

use std::sync::{Mutex, PoisonError};

use beekeeper_core::actions::SystemError;
use beekeeper_core::arrange::{Arranged, Desktop, Monitor, Move, State, Window};
use beekeeper_core::scroll::engine::Area;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOTOWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetForegroundWindow, GetWindowLongW,
    GetWindowPlacement, GetWindowRect, IsHungAppWindow, IsIconic, IsWindow, IsZoomed, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOWMINNOACTIVE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPlacement,
    SetWindowPos, ShowWindow, ShowWindowAsync, WINDOWPLACEMENT, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_THICKFRAME,
};

use crate::placing::{self, Arrangements, Placing, Spot};
use crate::process::check_change;
use crate::windows::{app_pid, app_windows, class_name, owner_pid, process_name};

/// The desktop and the taskbar, which are never arranged.
const SHELL: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

/// Where a moved window was: its handle, process and placement, and where it was left.
type Was = (u64, u32, WINDOWPLACEMENT, Spot);

static ARRANGED: Mutex<Arrangements<Was>> = Mutex::new(Arrangements::new());

fn arranged() -> std::sync::MutexGuard<'static, Arrangements<Was>> {
    ARRANGED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A private session ended or arranging was switched off: nothing before is put back.
pub(crate) fn forget() {
    arranged().forget();
}

/// What can be arranged, the window on top first; `noted` is the one in front when the bar was opened.
pub(crate) fn desktop(noted: Option<u64>) -> Desktop {
    let own = std::process::id();
    Desktop {
        windows: app_windows()
            .into_iter()
            .filter(|&window| owner_pid(window) != own)
            .filter_map(read)
            .collect(),
        monitors: monitors(),
        noted,
    }
}

fn read(window: HWND) -> Option<Window> {
    if SHELL.contains(&class_name(window).as_str()) {
        return None;
    }
    let pid = app_pid(window);
    let app = process_name(pid)?;
    // SAFETY: a handle that may be gone, which these answer.
    let (iconic, zoomed, style) = unsafe {
        (
            IsIconic(window) != 0,
            IsZoomed(window) != 0,
            GetWindowLongW(window, GWL_STYLE) as u32,
        )
    };
    let frame = frame(window)?;
    let state = match (iconic, zoomed) {
        (true, _) => State::Minimized,
        (false, true) => State::Maximized,
        (false, false) => State::Normal,
    };
    // Too small to be a window that a user arranges.
    if state != State::Minimized && (frame.width < 100 || frame.height < 50) {
        return None;
    }
    Some(Window {
        id: window as u64,
        pid,
        app,
        frame,
        state,
        resizable: style & WS_THICKFRAME != 0,
    })
}

/// The frame that is seen, without the unseen borders that Windows keeps around a window.
fn frame(window: HWND) -> Option<Area> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: a rectangle of the size asked for; a gone window is refused.
    let told = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        ) >= 0
            || GetWindowRect(window, &mut rect) != 0
    };
    told.then(|| area(rect))
}

fn area(rect: RECT) -> Area {
    Area {
        x: rect.left,
        y: rect.top,
        width: rect.right - rect.left,
        height: rect.bottom - rect.top,
    }
}

unsafe extern "system" fn each_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    list: LPARAM,
) -> i32 {
    // SAFETY: `list` is the vector that `monitors` passes, which outlives the enumeration.
    let list = unsafe { &mut *(list as *mut Vec<Monitor>) };
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: the struct with its size set.
    if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
        let (mut dpi, mut down) = (96, 96);
        // SAFETY: places for the two values, which stay 96 when it fails.
        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut down) };
        list.push(Monitor {
            bounds: area(info.rcMonitor),
            work: area(info.rcWork),
            dpi,
        });
    }
    1
}

fn monitors() -> Vec<Monitor> {
    let mut found: Vec<Monitor> = Vec::new();
    // SAFETY: the callback writes into `found` only during this call.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(each_monitor),
            &mut found as *mut Vec<Monitor> as LPARAM,
        )
    };
    found
}

/// The placement of a window that answers.
fn placement(window: HWND) -> Option<WINDOWPLACEMENT> {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut placement: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
    placement.length = size_of::<WINDOWPLACEMENT>() as u32;
    // SAFETY: a handle that may be gone, and the struct with its length set.
    let told =
        unsafe { IsHungAppWindow(window) == 0 && GetWindowPlacement(window, &mut placement) != 0 };
    told.then_some(placement)
}

/// Does each move, noting where the window was. An elevated program's window refuses. Moves of one `group` are put
/// back together.
pub(crate) fn arrange(moves: &[Move], group: Option<u64>) -> Result<Arranged, SystemError> {
    let began = arranged().begin();
    let mut was: Vec<Was> = Vec::new();
    let mut fit = 0;
    let mut refused = Ok(());
    for &Move { id, target } in moves {
        let window = id as usize as HWND;
        let (Some(before), Some(started)) = (placement(window), spot(window)) else {
            continue;
        };
        let pid = owner_pid(window);
        let shown = Shown { window, before };
        let result = placing::apply(&shown, target);
        // Whatever moved it, fully or in part, can be put back.
        if let Some(left) = spot(window).filter(|left| *left != started) {
            was.push((id, pid, before, left));
        }
        match result {
            Ok(true) => fit += 1,
            Ok(false) => {}
            Err(error) => {
                refused = Err(error);
                break;
            }
        }
    }
    let changed = was.len();
    arranged().keep_in(began, was, group);
    refused.map(|()| Arranged { fit, changed })
}

/// Focus mode's: minimized without taking the keyboard from anyone, and not noted to be put back. Asked without
/// waiting for the program, so that one that stops answering holds nothing up; false when it was left.
pub(crate) fn keep_minimized((id, pid): (u64, u32)) -> bool {
    let window = id as usize as HWND;
    // SAFETY: a handle that may be gone, which these answer.
    unsafe {
        if IsWindow(window) == 0 || app_pid(window) != pid || IsHungAppWindow(window) != 0 {
            return false;
        }
        // One kept on top, or that clicks go through, is not one to put away.
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        if style & (WS_EX_TOPMOST | WS_EX_TRANSPARENT) != 0 {
            return false;
        }
        // The one being typed in passes the keyboard on as it goes, else the keys would go on into it.
        let front = GetForegroundWindow();
        let typed_in =
            !front.is_null() && (front == window || GetAncestor(front, GA_ROOTOWNER) == window);
        ShowWindowAsync(
            window,
            if typed_in {
                SW_MINIMIZE
            } else {
                SW_SHOWMINNOACTIVE
            },
        ) != 0
    }
}

fn spot(window: HWND) -> Option<Spot> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: a handle that may be gone, which these answer, and a rectangle to write.
    unsafe {
        (GetWindowRect(window, &mut rect) != 0).then(|| Spot {
            minimized: IsIconic(window) != 0,
            maximized: IsZoomed(window) != 0,
            rect: area(rect),
        })
    }
}

struct Shown {
    window: HWND,
    before: WINDOWPLACEMENT,
}

impl Placing for Shown {
    fn covered(&self) -> bool {
        // SAFETY: a handle that may be gone, which these answer.
        unsafe { IsIconic(self.window) != 0 || IsZoomed(self.window) != 0 }
    }

    fn restore(&self) -> bool {
        // SAFETY: as above.
        unsafe {
            ShowWindow(self.window, SW_RESTORE);
            IsIconic(self.window) == 0
        }
    }

    fn maximize(&self) -> bool {
        // SAFETY: as above.
        unsafe {
            ShowWindow(self.window, SW_MAXIMIZE);
            IsZoomed(self.window) != 0
        }
    }

    fn minimize(&self) -> bool {
        // SAFETY: as above.
        unsafe {
            ShowWindow(self.window, SW_MINIMIZE);
            IsIconic(self.window) != 0
        }
    }

    fn revert(&self) {
        // SAFETY: a placement that Windows gave for this window.
        unsafe { SetWindowPlacement(self.window, &self.before) };
    }

    fn aim(&self, to: Area) -> Option<Area> {
        let outer = spot(self.window)?.rect;
        // The window's own rectangle reaches past what is seen by its unseen borders.
        let seen = frame(self.window).unwrap_or(outer);
        let (left, top) = (seen.x - outer.x, seen.y - outer.y);
        Some(Area {
            x: to.x - left,
            y: to.y - top,
            width: to.width + outer.width - seen.width,
            height: to.height + outer.height - seen.height,
        })
    }

    fn seen(&self) -> Option<Area> {
        frame(self.window).or_else(|| spot(self.window).map(|spot| spot.rect))
    }

    fn place(&self, at: Area) -> bool {
        // SAFETY: a handle that may be gone, which it answers.
        let set = unsafe {
            SetWindowPos(
                self.window,
                std::ptr::null_mut(),
                at.x,
                at.y,
                at.width,
                at.height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ) != 0
        };
        // A window can hold to a size of its own: where it ended is read back.
        set && spot(self.window).is_some_and(|now| placing::near(now.rect, at))
    }
}

/// Puts back what the last arrangement moved, while each is still that window, where it was left.
pub(crate) fn undo() -> Result<usize, SystemError> {
    let last = arranged().take();
    let Some(mut taken) = last else {
        return Ok(0);
    };
    let mut back = 0;
    while let Some(&(id, pid, before, left)) = taken.was.first() {
        let window = id as usize as HWND;
        // SAFETY: a handle that may be gone, which these answer.
        let theirs = unsafe { IsWindow(window) != 0 && IsHungAppWindow(window) == 0 }
            && owner_pid(window) == pid
            && placing::untouched(left, spot(window));
        if theirs {
            if let Err(shut) = check_change() {
                // What was not tried can still be put back later.
                arranged().put_back(taken);
                return Err(shut);
            }
            // SAFETY: a placement that Windows gave for this window.
            back += usize::from(unsafe { SetWindowPlacement(window, &before) } != 0);
        }
        taken.was.remove(0);
    }
    Ok(back)
}
