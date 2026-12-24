//! Windows arranged as asked (`beekeeper_core::arrange`): the Alt+Tab windows and the monitors, moved with
//! `SetWindowPos`, and put back as `GetWindowPlacement` had them.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use beekeeper_core::actions::SystemError;
use beekeeper_core::arrange::{Desktop, Monitor, Move, State, Window};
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
    SetWindowPos, ShowWindow, WINDOWPLACEMENT, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_THICKFRAME,
};

use crate::placing::{self, Placing};
use crate::process::check_change;
use crate::windows::{app_pid, app_windows, class_name, owner_pid, process_name};

/// How long, and how many, arrangements can be put back.
const KEPT: Duration = Duration::from_secs(30 * 60);
const MOST_KEPT: usize = 10;
/// The desktop and the taskbar, which are never arranged.
const SHELL: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

/// Where a moved window was: its handle, process and placement.
type Was = (u64, u32, WINDOWPLACEMENT);

static ARRANGED: Mutex<Vec<(Instant, Vec<Was>)>> = Mutex::new(Vec::new());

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

/// Does each move, noting where the window was; how many took. An elevated program's window refuses.
pub(crate) fn arrange(moves: &[Move]) -> Result<usize, SystemError> {
    let mut was: Vec<Was> = Vec::new();
    let mut done = 0;
    let mut refused = Ok(());
    for &Move { id, target } in moves {
        let window = id as usize as HWND;
        let Some(before) = placement(window) else {
            continue;
        };
        let pid = owner_pid(window);
        match placing::apply(&Shown(window), target) {
            Ok(true) => {
                was.push((id, pid, before));
                done += 1;
            }
            Ok(false) => {}
            // Restored, perhaps, before the gate shut: it can still be put back.
            Err(error) => {
                was.push((id, pid, before));
                refused = Err(error);
                break;
            }
        }
    }
    if !was.is_empty() {
        let mut kept = ARRANGED.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|(at, _)| at.elapsed() < KEPT);
        kept.push((Instant::now(), was));
        let extra = kept.len().saturating_sub(MOST_KEPT);
        kept.drain(..extra);
    }
    refused.map(|()| done)
}

/// Focus mode's: minimized without taking the keyboard from anyone, and not noted to be put back.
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
        ShowWindow(
            window,
            if typed_in {
                SW_MINIMIZE
            } else {
                SW_SHOWMINNOACTIVE
            },
        );
        IsIconic(window) != 0
    }
}

struct Shown(HWND);

impl Placing for Shown {
    fn covered(&self) -> bool {
        // SAFETY: a handle that may be gone, which these answer.
        unsafe { IsIconic(self.0) != 0 || IsZoomed(self.0) != 0 }
    }

    fn restore(&self) -> bool {
        // SAFETY: as above.
        unsafe {
            ShowWindow(self.0, SW_RESTORE);
            IsIconic(self.0) == 0
        }
    }

    fn maximize(&self) -> bool {
        // SAFETY: as above.
        unsafe {
            ShowWindow(self.0, SW_MAXIMIZE);
            IsZoomed(self.0) != 0
        }
    }

    fn minimize(&self) -> bool {
        // SAFETY: as above.
        unsafe {
            ShowWindow(self.0, SW_MINIMIZE);
            IsIconic(self.0) != 0
        }
    }

    fn place(&self, to: Area) -> bool {
        let mut outer = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: a handle that may be gone, and a rectangle to write.
        if unsafe { GetWindowRect(self.0, &mut outer) } == 0 {
            return false;
        }
        // The window's own rectangle reaches past what is seen by its unseen borders.
        let seen = frame(self.0).unwrap_or_else(|| area(outer));
        let (left, top) = (seen.x - outer.left, seen.y - outer.top);
        let right = outer.right - (seen.x + seen.width);
        let bottom = outer.bottom - (seen.y + seen.height);
        // SAFETY: a handle that may be gone, which it answers.
        unsafe {
            SetWindowPos(
                self.0,
                std::ptr::null_mut(),
                to.x - left,
                to.y - top,
                to.width + left + right,
                to.height + top + bottom,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ) != 0
        }
    }
}

/// Puts back what the last arrangement moved, while each is still that window.
pub(crate) fn undo() -> Result<usize, SystemError> {
    let last = ARRANGED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pop();
    let Some((at, was)) = last else {
        return Ok(0);
    };
    if at.elapsed() >= KEPT {
        return Ok(0);
    }
    let mut back = 0;
    for (id, pid, before) in was {
        check_change()?;
        let window = id as usize as HWND;
        // SAFETY: a handle that may be gone, which these answer, and a placement that Windows gave.
        let done = unsafe {
            IsWindow(window) != 0
                && owner_pid(window) == pid
                && IsHungAppWindow(window) == 0
                && SetWindowPlacement(window, &before) != 0
        };
        back += usize::from(done);
    }
    Ok(back)
}
