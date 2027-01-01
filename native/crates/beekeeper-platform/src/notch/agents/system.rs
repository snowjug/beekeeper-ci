//! Processes, windows, console titles and Windows Terminal's tabs, for the agents.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use windows::Win32::Foundation::HWND as ComWindow;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationSelectionItemPattern,
    TreeScope_Descendants, UIA_ControlTypePropertyId, UIA_SelectionItemPatternId,
    UIA_TabItemControlTypeId,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType};
use windows_sys::Win32::System::Console::{
    AttachConsole, FreeConsole, GetConsoleTitleW, GetStdHandle, STD_INPUT_HANDLE,
    SetConsoleCtrlHandler, SetConsoleTitleW,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetProcessTimes, OpenMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, EnumWindows, GW_OWNER, GetClassNameW, GetForegroundWindow, GetWindow,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SW_RESTORE, SetForegroundWindow, ShowWindow,
};

use crate::windows_com::Com;

/// The class of Windows Terminal's windows.
const TERMINAL: &str = "CASCADIA_HOSTING_WINDOW_CLASS";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Every process: its parent and its program's name, in small letters.
pub struct Processes(HashMap<u32, (u32, String)>);

impl Processes {
    pub fn now() -> Self {
        let mut processes = HashMap::new();
        // SAFETY: the entry has its size set, as the calls ask; the snapshot is closed once.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot != INVALID_HANDLE_VALUE {
                let mut entry = PROCESSENTRY32W {
                    dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                    ..Default::default()
                };
                let mut more = Process32FirstW(snapshot, &mut entry) != 0;
                while more {
                    let name = &entry.szExeFile;
                    let length = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                    let name = String::from_utf16_lossy(&name[..length]).to_lowercase();
                    processes.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
                    more = Process32NextW(snapshot, &mut entry) != 0;
                }
                CloseHandle(snapshot);
            }
        }
        Self(processes)
    }

    pub fn name(&self, pid: u32) -> Option<&str> {
        self.0.get(&pid).map(|p| p.1.as_str())
    }

    pub fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = u32> + 'a {
        self.0
            .iter()
            .filter(move |(_, (_, program))| program == name)
            .map(|(&pid, _)| pid)
    }

    /// Who started whom, the nearest first. A parent born after its child is another process with the same number.
    pub fn ancestors(&self, pid: u32) -> Vec<u32> {
        let (mut found, mut at) = (Vec::new(), pid);
        while let Some(&(parent, _)) = self.0.get(&at) {
            let younger = matches!((born(parent), born(at)), (Some(a), Some(b)) if a > b);
            if parent == 0 || found.contains(&parent) || !self.0.contains_key(&parent) || younger {
                break;
            }
            found.push(parent);
            at = parent;
        }
        found
    }

    pub fn children(&self, pid: u32) -> impl Iterator<Item = u32> + '_ {
        self.0
            .iter()
            .filter(move |(_, (parent, name))| *parent == pid && name != "conhost.exe")
            .map(|(&child, _)| child)
    }
}

pub fn is_shell(name: &str) -> bool {
    [
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "bash.exe",
        "sh.exe",
        "conhost.exe",
    ]
    .contains(&name)
}

/// When a process that still runs started.
pub fn born(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    // SAFETY: asks only what any user may know of a process; the times go into four FILETIMEs.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        let read = GetProcessTimes(process, created, exited, kernel, user) != 0;
        CloseHandle(process);
        let [created, exited, ..] = times;
        // One that ended but is not forgotten yet has a time of exit.
        (read && exited.dwHighDateTime == 0)
            .then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }
}

/// Windows' time (tenths of a microsecond since 1601) in milliseconds since 1970.
pub fn unix_ms(time: u64) -> u64 {
    (time / 10_000).saturating_sub(11_644_473_600_000)
}

fn is_terminal(window: HWND) -> bool {
    let mut class = [0u16; 64];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    let length = usize::try_from(length).unwrap_or(0).min(class.len());
    String::from_utf16_lossy(&class[..length]) == TERMINAL
}

fn title(window: HWND) -> String {
    let mut title = [0u16; 512];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
    let length = usize::try_from(length).unwrap_or(0).min(title.len());
    String::from_utf16_lossy(&title[..length])
}

/// A window that a person sees.
struct Top {
    window: HWND,
    pid: u32,
    terminal: bool,
}

unsafe extern "system" fn add_top(window: HWND, list: LPARAM) -> i32 {
    // SAFETY: `list` is the Vec that `top_windows` passes, which outlives the enumeration.
    let list = unsafe { &mut *(list as *mut Vec<Top>) };
    // SAFETY: a window of the enumeration.
    unsafe {
        if IsWindowVisible(window) != 0
            && GetWindow(window, GW_OWNER).is_null()
            && GetWindowTextLengthW(window) > 0
        {
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            list.push(Top {
                window,
                pid,
                terminal: is_terminal(window),
            });
        }
    }
    1
}

fn top_windows() -> Vec<Top> {
    let mut list: Vec<Top> = Vec::new();
    // SAFETY: the callback writes `list` only during this call.
    unsafe { EnumWindows(Some(add_top), &mut list as *mut Vec<Top> as LPARAM) };
    list
}

/// The window of a process, or of the nearest one that started it; else one of Windows Terminal when `or_terminal`.
pub fn window_of(processes: &Processes, pid: u32, or_terminal: bool) -> Option<HWND> {
    if pid == 0 {
        return None;
    }
    let tops = top_windows();
    std::iter::once(pid)
        .chain(processes.ancestors(pid))
        // The desktop started everything, but is no one's.
        .take_while(|&p| processes.name(p) != Some("explorer.exe"))
        .find_map(|p| tops.iter().find(|w| w.pid == p))
        .or_else(|| tops.iter().find(|w| or_terminal && w.terminal))
        .map(|w| w.window)
}

/// The path of an open process's program, in small letters.
pub fn image(process: HANDLE) -> Option<String> {
    let mut path = vec![0u16; 32_768];
    let mut length = path.len() as u32;
    // SAFETY: the buffer and its length, and an open process.
    if unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(path.get(..length as usize)?).to_lowercase())
}

/// The path of the program that shows `window`, in small letters.
pub fn window_program(window: HWND) -> Option<String> {
    let mut pid = 0;
    // SAFETY: a window handle, which is answered even once it is gone.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    // SAFETY: asks only what any user may know of a process, closed at once.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let path = image(process);
        CloseHandle(process);
        path
    }
}

/// A window of the program at `path` (in small letters), if it shows one.
pub fn window_of_program(path: &str) -> Option<HWND> {
    top_windows()
        .into_iter()
        .map(|top| top.window)
        .find(|&window| window_program(window).is_some_and(|p| p == path))
}

/// T3 Code's program as its links are registered for this user, in small letters.
pub fn t3_program() -> Option<String> {
    let key = wide(r"Software\Classes\t3code\shell\open\command");
    let mut text = [0u16; 1024];
    let mut size = std::mem::size_of_val(&text) as u32;
    // SAFETY: the key ends with a zero, no name asks for its own value, and `text` holds `size` bytes.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            std::ptr::null(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if read != 0 {
        return None;
    }
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    let command = String::from_utf16_lossy(&text[..end]);
    let path = command.trim_start_matches('"').split('"').next()?;
    std::path::Path::new(path)
        .is_file()
        .then(|| path.to_lowercase())
}

pub fn foreground() -> HWND {
    // SAFETY: no arguments.
    unsafe { GetForegroundWindow() }
}

/// Whether the person looks at that very agent. Windows Terminal may show another tab: in doubt, no, as one alert more
/// is better than one lost.
pub fn in_front(processes: &Processes, pid: u32) -> bool {
    window_of(processes, pid, true).is_some_and(|window| {
        window == foreground()
            && (!is_terminal(window) || console_title(pid).is_some_and(|t| t == title(window)))
    })
}

pub fn bring_forward(window: HWND) {
    // SAFETY: a window handle, which these answer even once it is gone.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
}

/// Lets the program that a link opens come forward: only the one that was clicked may say so.
pub fn let_others_forward() {
    // SAFETY: any process (ASFW_ANY); no pointers.
    unsafe { AllowSetForegroundWindow(u32::MAX) };
}

/// Brings the agent's window forward, on its tab in Windows Terminal.
pub fn show(processes: &Processes, pid: u32) {
    let Some(window) = window_of(processes, pid, true) else {
        return;
    };
    bring_forward(window);
    if is_terminal(window) {
        // Finding the tab may take a moment: the window is there meanwhile.
        let shown = window as usize;
        std::thread::spawn(move || {
            if let Some(other) = select_tab(pid).filter(|&w| w != shown) {
                bring_forward(other as HWND);
            }
        });
    }
}

pub fn stdin_is_pipe() -> bool {
    // SAFETY: a missing or bad handle is answered, not used.
    unsafe {
        let handle = GetStdHandle(STD_INPUT_HANDLE);
        !handle.is_null() && handle != INVALID_HANDLE_VALUE && GetFileType(handle) == FILE_TYPE_PIPE
    }
}

/// A named mutex held while agents are looked at, which their hooks see.
pub struct Listening(HANDLE);

// SAFETY: the mutex is never owned, and a handle may be closed from any thread.
unsafe impl Send for Listening {}

impl Drop for Listening {
    fn drop(&mut self) {
        // SAFETY: created by `listen`, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

pub fn listen(name: &str) -> Option<Listening> {
    let name = wide(name);
    // SAFETY: the name ends with a zero and lives through the call.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    (!handle.is_null()).then(|| Listening(handle))
}

pub fn listening(name: &str) -> bool {
    let name = wide(name);
    // SAFETY: as above; what is opened is closed at once.
    unsafe {
        let handle = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        if handle.is_null() {
            return false;
        }
        CloseHandle(handle);
        true
    }
}

/// One console at a time is attached to.
static CONSOLE: Mutex<()> = Mutex::new(());

fn in_console<T>(pid: u32, act: impl FnOnce() -> T) -> Option<T> {
    let _one = CONSOLE.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: attaches to the console of `pid` and leaves it before anything else attaches.
    unsafe {
        if AttachConsole(pid) == 0 {
            return None;
        }
        // A Ctrl+C typed there just now must not end Beekeeper.
        SetConsoleCtrlHandler(None, 1);
        let done = act();
        FreeConsole();
        SetConsoleCtrlHandler(None, 0);
        Some(done)
    }
}

fn read_title() -> String {
    let mut title = [0u16; 512];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetConsoleTitleW(title.as_mut_ptr(), title.len() as u32) } as usize;
    String::from_utf16_lossy(&title[..length.min(title.len())])
}

fn set_title(title: &str) {
    let title = wide(title);
    // SAFETY: the title ends with a zero.
    unsafe { SetConsoleTitleW(title.as_ptr()) };
}

/// What the console of `pid` is titled, if it has one.
pub fn console_title(pid: u32) -> Option<String> {
    in_console(pid, read_title).filter(|t| !t.is_empty())
}

/// The tabs of Windows Terminal: their window, title and element.
fn tabs(automation: &IUIAutomation) -> Vec<(usize, String, IUIAutomationElement)> {
    let mut found = Vec::new();
    let kind = VARIANT::from(UIA_TabItemControlTypeId.0);
    // SAFETY: COM calls on this thread's automation; a gone window or element answers with an error.
    unsafe {
        let Ok(is_tab) = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)
        else {
            return found;
        };
        for top in top_windows().into_iter().filter(|t| t.terminal) {
            let element = automation.ElementFromHandle(ComWindow(top.window));
            let Ok(list) = element.and_then(|e| e.FindAll(TreeScope_Descendants, &is_tab)) else {
                continue;
            };
            for i in 0..list.Length().unwrap_or(0) {
                if let Ok(tab) = list.GetElement(i) {
                    let name = tab.CurrentName().map(|n| n.to_string()).unwrap_or_default();
                    found.push((top.window as usize, name, tab));
                }
            }
        }
    }
    found
}

/// Shows the tab that `pid` runs in, and says its window. Windows Terminal does not say which program is in which tab:
/// each console has its title, and its tab shows it.
fn select_tab(pid: u32) -> Option<usize> {
    let _com = Com::new(COINIT_MULTITHREADED);
    // SAFETY: COM is ready on this thread.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let title = console_title(pid)?;
    let mut found: Vec<_> = tabs(&automation)
        .into_iter()
        .filter(|t| t.1 == title)
        .collect();
    if found.len() != 1 {
        // Two tabs of one title, or one that turns: for a moment it gets one of its own.
        let mark = format!("{title} · {pid}");
        found = in_console(pid, || {
            set_title(&mark);
            let mut found = Vec::new();
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(50));
                found = tabs(&automation)
                    .into_iter()
                    .filter(|t| t.1 == mark)
                    .collect();
                if !found.is_empty() {
                    break;
                }
            }
            // If the agent wrote a title of its own meanwhile, that one stays.
            if read_title() == mark {
                set_title(&title);
            }
            found
        })?;
    }
    let (window, _, tab) = found.into_iter().next()?;
    // SAFETY: as above.
    unsafe {
        tab.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
            .ok()?
            .Select()
            .ok()?;
    }
    Some(window)
}
