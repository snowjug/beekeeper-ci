use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use beekeeper_core::actions::{
    Battery, ErrorKind, MediaAction, MediaOutcome, Picture, PowerAction, SettingsPage, SystemError,
    Volume,
};
use beekeeper_core::apps::{AppKind, InstalledApp, windows_builtins};
use beekeeper_core::processes::RunningProcess;
use beekeeper_core::scroll::engine::Area;
use beekeeper_core::scroll::service::ScrollSystem;
use serde_json::Value;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, GetLastError, HANDLE, HWND, LPARAM, LUID, POINT,
};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DwmFlush, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, GetTokenInformation, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW,
    SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION,
    TOKEN_PRIVILEGES, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::System::Power::{
    GetSystemPowerStatus, SYSTEM_POWER_STATUS, SetSuspendState,
};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_SWITCHDESKTOP, OpenInputDesktop,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput,
    VK_MEDIA_NEXT_TRACK, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP,
};
use windows_sys::Win32::UI::Shell::{
    SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHQUERYRBINFO,
    SHQueryRecycleBinW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GUITHREADINFO, GW_OWNER, GWL_EXSTYLE, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindow, GetWindowLongW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IDOK, IsIconic, IsWindow,
    IsWindowVisible, MB_DEFBUTTON2, MB_ICONQUESTION, MB_OKCANCEL, MB_SETFOREGROUND, MB_TOPMOST,
    MessageBoxW, PostMessageW, SC_CLOSE, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow, SystemParametersInfoW, WM_CLOSE,
    WM_SYSCOMMAND,
};

use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

use crate::process::{after_looking, check_change, empty_counted, may_change, run, spawn, stopped};
use crate::sound::Change;
use crate::typing::TypingSystem;
use crate::windows_audio;
use crate::windows_com::Com;
use crate::{
    Front, SystemPlatform, apps, parse, screen, shortcut, windows_brightness, windows_media,
    windows_scroll, windows_shell, windows_theme, windows_typing, windows_unelevated,
};

const TIMEOUT: Duration = Duration::from_secs(15);
/// How long a window that is asked to close is waited for.
const CLOSE_WAIT: Duration = Duration::from_secs(3);

/// Waits until Windows has composed the screen anew, twice, so that a window that was just left out of captures is out
/// of the next one: a few frames, not a fixed wait.
pub fn composed() {
    // SAFETY: the calls take nothing.
    unsafe {
        DwmFlush();
        DwmFlush();
    }
}

/// Whether the screen is locked: the desktop that takes input is then Windows' own, which this app may not open.
pub fn screen_locked() -> bool {
    // SAFETY: a handle of the input desktop is opened, and closed at once.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if desktop.is_null() {
            return true;
        }
        CloseDesktop(desktop);
    }
    false
}

/// Windows 11 rounds a see-through window's corners and draws the accent colour around it, which shows as a box around
/// the bar (the Electron app turns both off too). Older Windows has neither and refuses the calls. `window` is its HWND.
pub fn borderless(window: isize) {
    let window = window as *mut core::ffi::c_void;
    let corners = DWMWCP_DONOTROUND;
    let border = DWMWA_COLOR_NONE;
    // SAFETY: each value is read as the four bytes that the attribute takes; a handle that is no window is refused.
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const corners).cast(),
            4,
        );
        DwmSetWindowAttribute(
            window,
            DWMWA_BORDER_COLOR as u32,
            (&raw const border).cast(),
            4,
        );
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A question of Windows with OK and Cancel, over every window, which no page can press: Enter, Esc and closing it say
/// Cancel. True only for OK.
pub fn ask_ok_cancel(title: &str, text: &str) -> bool {
    let (title, text) = (wide(title), wide(text));
    let flags = MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND;
    // SAFETY: both strings end with a nul and live until the call returns.
    let pressed =
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), flags) };
    pressed == IDOK
}

pub(crate) fn set_wallpaper(path: &Path) -> Result<(), SystemError> {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the path ends with a zero and lives through the call, which reads it only.
    let done = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            file.as_ptr().cast_mut().cast(),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    if done == 0 {
        return Err(failed(
            "Windows did not let Beekeeper change the wallpaper.",
        ));
    }
    Ok(())
}

pub(crate) fn scroll_system() -> Result<Box<dyn ScrollSystem>, SystemError> {
    Ok(Box::new(windows_scroll::Desktop::new()))
}

pub(crate) fn typing_system() -> Option<Box<dyn TypingSystem>> {
    Some(Box::new(windows_typing::WindowsTyping))
}

pub(crate) fn open_url(url: &str) -> bool {
    shell_open(url, None)
}

/// Opens a file with its own app.
pub(crate) fn open_file(path: &Path) -> bool {
    path.to_str().is_some_and(|file| shell_open(file, None))
}

/// Windows' "How do you want to open this file?": `OpenAs_RunDLL` takes the rest of its command line as the path. Not
/// while Beekeeper runs as administrator, as what opens would too.
pub(crate) fn open_with(path: &Path) -> bool {
    let Some(rundll32) = locate("rundll32.exe") else {
        return false;
    };
    !elevated()
        && may_change()
        && Command::new(rundll32)
            .arg("shell32.dll,OpenAs_RunDLL")
            .raw_arg(path)
            .spawn()
            .is_ok()
}

pub(crate) fn reveal(path: &Path) -> bool {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let explorer = PathBuf::from(root).join("explorer.exe");
    // Explorer reads "/select," and the quoted path as they are written.
    let select = format!("/select,\"{}\"", path.display());
    if elevated() {
        return may_change() && open_as_user(&explorer.to_string_lossy(), &select, None);
    }
    may_change() && Command::new(explorer).raw_arg(select).spawn().is_ok()
}

/// Opens `target` as a double-click does, a program in `directory` when one is given; false when Windows refused, for a
/// stopped request and in read-only mode. While Beekeeper runs as administrator, the desktop's Explorer is asked to
/// instead, so that what opens does not.
fn shell_open(target: &str, directory: Option<&str>) -> bool {
    if !may_change() {
        return false;
    }
    if elevated() {
        return open_as_user(target, "", directory);
    }
    // Some shell extensions need COM on the thread that opens.
    let _com = Com::new(COINIT_APARTMENTTHREADED);
    let (verb, file) = (wide("open"), wide(target));
    let directory = directory.map(wide);
    // SAFETY: the strings end with a zero and live through the call; the other arguments may be null.
    let shown = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            directory.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    shown as usize > 32
}

/// The screen under the pointer.
pub(crate) fn capture() -> Result<Picture, SystemError> {
    // SAFETY: the pointers are to locals, and the handles made here are let go before it returns.
    let (screen, pixels) = unsafe { screen_pixels() }.ok_or_else(screen::not_captured)?;
    screen::of_screen(screen, &pixels)
}

/// The screen under the pointer and its pixels, four bytes each, blue first, the top row first.
unsafe fn screen_pixels() -> Option<(Area, Vec<u8>)> {
    unsafe {
        let mut at = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut at) == 0 {
            return None;
        }
        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut monitor) == 0 {
            return None;
        }
        let area = monitor.rcMonitor;
        let width = u32::try_from(area.right - area.left).ok()?;
        let height = u32::try_from(area.bottom - area.top).ok()?;
        let pixels = pixels_of(area.left, area.top, width, height)?;
        let screen = Area {
            x: area.left,
            y: area.top,
            width: i32::try_from(width).ok()?,
            height: i32::try_from(height).ok()?,
        };
        Some((screen, pixels))
    }
}

/// The pixels of a part of the screen, four bytes each, blue first, the top row first.
pub(crate) fn pixels_of(left: i32, top: i32, width: u32, height: u32) -> Option<Vec<u8>> {
    let mut pixels = vec![0u8; usize::try_from(width.checked_mul(height)?).ok()? * 4];
    let (across, down) = (width as i32, height as i32);
    // SAFETY: the pointers are to locals, and the handles made here are let go before it returns.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, across, down);
        let mut read = false;
        if !screen.is_null() && !memory.is_null() && !bitmap.is_null() {
            let before = SelectObject(memory, bitmap);
            let copied = BitBlt(
                memory,
                0,
                0,
                across,
                down,
                screen,
                left,
                top,
                SRCCOPY | CAPTUREBLT,
            ) != 0;
            // The bitmap's bits are read while no context holds it.
            SelectObject(memory, before);
            let mut layout: BITMAPINFO = std::mem::zeroed();
            layout.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            layout.bmiHeader.biWidth = across;
            // Negative: the top row first.
            layout.bmiHeader.biHeight = -down;
            layout.bmiHeader.biPlanes = 1;
            layout.bmiHeader.biBitCount = 32;
            layout.bmiHeader.biCompression = BI_RGB;
            let rows = pixels.as_mut_ptr().cast();
            read = copied
                && GetDIBits(screen, bitmap, 0, height, rows, &mut layout, DIB_RGB_COLORS) == down;
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !memory.is_null() {
            DeleteDC(memory);
        }
        if !screen.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
        }
        read.then_some(pixels)
    }
}

/// The packaged (Store) apps that Windows lists.
pub fn packaged_apps() -> Result<Vec<InstalledApp>, SystemError> {
    let listed = windows_shell::start_apps().map_err(|error| {
        SystemError::new(
            ErrorKind::Failed,
            format!("Windows refused: {}", error.message()),
        )
    })?;
    Ok(apps::packaged(&listed))
}

/// Where Windows keeps a program of its own, named without a path (the current folder is never looked in).
fn locate(program: &str) -> Option<PathBuf> {
    let root =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()));
    let aliases = std::env::var_os("LOCALAPPDATA")
        .filter(|folder| !folder.is_empty())
        .map(|folder| PathBuf::from(folder).join("Microsoft\\WindowsApps"));
    [
        root.join("System32"),
        root.clone(),
        root.join("System32\\WindowsPowerShell\\v1.0"),
    ]
    .into_iter()
    .chain(aliases)
    .map(|folder| folder.join(program))
    .find(|path| path.exists())
}

/// The built-ins and the Start menu's shortcuts, and apart from them the packaged apps, which may fail to list.
pub(crate) fn installed_apps(
    _data_dir: &Path,
) -> (Vec<InstalledApp>, Result<Vec<InstalledApp>, SystemError>) {
    let builtins = windows_builtins()
        .into_iter()
        .filter(|builtin| !builtin.removable || locate(&builtin.target).is_some())
        .map(|builtin| InstalledApp::new(builtin.name, AppKind::Builtin, builtin.target));
    let roots: Vec<PathBuf> = ["APPDATA", "ProgramData"]
        .iter()
        .filter_map(|name| std::env::var_os(name).filter(|folder| !folder.is_empty()))
        .map(|folder| PathBuf::from(folder).join("Microsoft\\Windows\\Start Menu\\Programs"))
        .collect();
    let packaged = packaged_apps();
    let others = builtins.chain(apps::shortcuts(&roots)).collect();
    (others, packaged)
}

/// Whether Beekeeper runs as administrator: what it opens would then run so too, but for Explorer's help.
pub fn elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(|| {
        let mut token = std::ptr::null_mut();
        // SAFETY: this process's token is opened, read into a value of its size, and closed.
        unsafe {
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut size = 0;
            let read = GetTokenInformation(
                token,
                TokenElevation,
                (&raw mut elevation).cast(),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut size,
            );
            CloseHandle(token);
            read != 0 && elevation.TokenIsElevated != 0
        }
    })
}

/// Opens an app as a double click does; while Beekeeper runs as administrator, as `shell_open` says.
pub(crate) fn launch(app: &InstalledApp) -> Result<(), SystemError> {
    let refused = || {
        SystemError::new(
            ErrorKind::Failed,
            format!("Windows could not start {}.", app.name),
        )
    };
    let mut directory = None;
    let file = match app.kind {
        AppKind::Shortcut => {
            shortcut::checked(app)?;
            app.target.clone()
        }
        AppKind::Packaged => format!("shell:AppsFolder\\{}", app.target),
        // "ms-settings:" and "shell:Downloads" are addresses; a program is opened by its whole path.
        AppKind::Builtin if app.target.contains(':') => app.target.clone(),
        AppKind::Builtin => {
            // In the user's folder, as from the Start menu: a shell would otherwise start in Beekeeper's.
            directory = std::env::var("USERPROFILE").ok();
            locate(&app.target)
                .ok_or_else(|| {
                    SystemError::new(
                        ErrorKind::NotFound,
                        format!("{} is not where Windows keeps it.", app.name),
                    )
                })?
                .to_string_lossy()
                .into_owned()
        }
    };
    // Reading the shortcut and finding the program take a while.
    check_change()?;
    if shell_open(&file, directory.as_deref()) {
        Ok(())
    } else {
        Err(refused())
    }
}

/// While Beekeeper runs as administrator, the desktop's Explorer, which runs as the user, opens `target`; where it
/// cannot be asked, nothing is opened, since anything that Beekeeper started itself would run as administrator too.
fn open_as_user(target: &str, arguments: &str, directory: Option<&str>) -> bool {
    windows_unelevated::execute(target, arguments, directory.unwrap_or_default()).is_ok()
}

/// Starts a program with one argument, as the user even while Beekeeper runs as administrator.
pub(crate) fn run_program(program: &Path, argument: &str) -> bool {
    let program = program.to_string_lossy();
    if elevated() {
        may_change() && open_as_user(&program, &format!("\"{argument}\""), None)
    } else {
        spawn(&program, &[argument])
    }
}

/// Play and pause ask the media session, as their key only toggles; stop, next and previous are the media keys, which go
/// to the player that has the session.
pub(crate) fn control_media(
    _: &SystemPlatform,
    action: MediaAction,
) -> Result<MediaOutcome, SystemError> {
    let key = match action {
        MediaAction::Play | MediaAction::Pause => {
            return windows_media::play_or_pause(action == MediaAction::Play);
        }
        MediaAction::Stop => VK_MEDIA_STOP,
        MediaAction::Next => VK_MEDIA_NEXT_TRACK,
        MediaAction::Previous => VK_MEDIA_PREV_TRACK,
    };
    check_change()?;
    let event = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let events = [
        event(KEYEVENTF_EXTENDEDKEY),
        event(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ];
    let size = size_of::<INPUT>() as i32;
    // SAFETY: two events of this size.
    let sent = unsafe { SendInput(2, events.as_ptr(), size) };
    if sent == 2 {
        return Ok(MediaOutcome::Done);
    }
    // A key that went down is let go of, so that no key is left pressed.
    if sent == 1 {
        // SAFETY: one event of this size.
        unsafe { SendInput(1, &events[1], size) };
    }
    Err(SystemError::new(
        ErrorKind::Failed,
        "Windows did not take the key.",
    ))
}

pub(crate) fn owner_pid(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: a window handle (a gone one gives 0) and a place for the id.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

/// The name of a process's program, without ".exe".
pub(crate) fn process_name(pid: u32) -> Option<String> {
    Some(
        Path::new(&process_path(pid)?)
            .file_stem()?
            .to_string_lossy()
            .into_owned(),
    )
}

/// The whole path of a process's program.
pub(crate) fn process_path(pid: u32) -> Option<String> {
    // SAFETY: asks only for what any user may know of a process.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the buffer and its length; the handle is open.
    let read = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) };
    // SAFETY: opened above, closed once.
    unsafe { CloseHandle(process) };
    if read == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(path.get(..length as usize)?))
}

/// The window that has the keys, unless it is ours, the desktop or the taskbar.
pub(crate) fn front_window() -> Option<Front> {
    // SAFETY: no arguments.
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return None;
    }
    let pid = owner_pid(window);
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let mut class = [0u16; 64];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    let class = String::from_utf16_lossy(class.get(..usize::try_from(length).ok()?)?);
    if [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
    ]
    .contains(&class.as_str())
    {
        return None;
    }
    Some(Front {
        id: window as u64,
        pid,
        name: process_name(pid).unwrap_or_else(|| "it".to_string()),
        focus: focused(window) as u64,
    })
}

/// The window that has the keys in the thread of `window` (an edit box, say), or `window` itself.
fn focused(window: HWND) -> HWND {
    // SAFETY: a window that may be gone, for which this gives 0.
    let thread = unsafe { GetWindowThreadProcessId(window, std::ptr::null_mut()) };
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut info: GUITHREADINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<GUITHREADINFO>() as u32;
    // SAFETY: the struct with its size set.
    let told = unsafe { GetGUIThreadInfo(thread, &mut info) } != 0;
    if told && !info.hwndFocus.is_null() {
        info.hwndFocus
    } else {
        window
    }
}

pub(crate) use crate::windows_selection::selected_text;

/// Posts the window what its close button posts.
pub(crate) fn close_front(front: &Front) -> Result<(), SystemError> {
    let window = front.id as usize as HWND;
    // SAFETY: a handle that may be gone, which these answer.
    if unsafe { IsWindow(window) } == 0 || owner_pid(window) != front.pid {
        return Err(SystemError::new(
            ErrorKind::NotFound,
            "That window is gone.",
        ));
    }
    check_change()?;
    // SAFETY: a message without pointers.
    if unsafe { PostMessageW(window, WM_SYSCOMMAND, SC_CLOSE as usize, 0) } == 0 {
        return Err(SystemError::new(
            ErrorKind::Failed,
            "Windows did not allow it.",
        ));
    }
    Ok(())
}

struct WindowOf {
    pid: u32,
    window: HWND,
}

pub(crate) fn class_name(window: HWND) -> String {
    let mut class = [0u16; 64];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0).min(class.len())])
}

pub(crate) fn window_text(window: HWND) -> String {
    let mut text = [0u16; 512];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0).min(text.len())])
}

/// A window's title as the rules for apps read it, and whether it may not have been read in full: one that fills the
/// buffer, or is not well-formed.
pub(crate) fn window_title(window: HWND) -> (String, bool) {
    let mut text = vec![0u16; 4096];
    // SAFETY: the buffer and its length.
    let length = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    let length = usize::try_from(length).unwrap_or(0).min(text.len());
    let title = String::from_utf16_lossy(&text[..length]);
    let cut = length + 1 >= text.len() || title.contains('\u{FFFD}');
    (title, cut)
}

/// The window of a UWP app inside its frame, or a top-level one of the frame's title while it is minimized.
struct CoreOf {
    frame_pid: u32,
    title: Option<String>,
    pid: u32,
}

unsafe extern "system" fn core_of(window: HWND, search: LPARAM) -> i32 {
    // SAFETY: `search` is the `CoreOf` that `app_pid` passes, which outlives the enumeration.
    let search = unsafe { &mut *(search as *mut CoreOf) };
    if class_name(window) == "Windows.UI.Core.CoreWindow"
        && search
            .title
            .as_ref()
            .is_none_or(|title| *title == window_text(window))
    {
        let pid = owner_pid(window);
        if pid != search.frame_pid {
            search.pid = pid;
            return 0;
        }
    }
    1
}

/// The program of a window as the list of windows names it (`ProcessIdOf` in `_windows.ps1`): the frame of a UWP app
/// belongs to ApplicationFrameHost, and the window inside it to the app.
pub(crate) fn app_pid(window: HWND) -> u32 {
    let frame_pid = owner_pid(window);
    if class_name(window) != "ApplicationFrameWindow" {
        return frame_pid;
    }
    let mut core = CoreOf {
        frame_pid,
        title: None,
        pid: frame_pid,
    };
    // SAFETY: the callback reads and writes `core` only during this call.
    unsafe { EnumChildWindows(window, Some(core_of), &mut core as *mut CoreOf as LPARAM) };
    if core.pid == frame_pid {
        core.title = Some(window_text(window));
        // SAFETY: as above.
        unsafe { EnumWindows(Some(core_of), &mut core as *mut CoreOf as LPARAM) };
    }
    core.pid
}

/// What `parse::is_app_window` reads of a window.
pub(crate) fn looks(window: HWND) -> parse::WindowLooks {
    let mut cloaked = 0u32;
    // SAFETY: the handle may be gone, which these answer; the value is written into the four bytes given.
    unsafe {
        let asked =
            DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
        parse::WindowLooks {
            visible: IsWindowVisible(window) != 0,
            owned: !GetWindow(window, GW_OWNER).is_null(),
            ex_style: GetWindowLongW(window, GWL_EXSTYLE) as u32,
            cloaked: if asked >= 0 { cloaked } else { 0 },
            titled: GetWindowTextLengthW(window) > 0,
        }
    }
}

/// Stops at the first window of the program that a user sees (a minimized one too), as the list of windows has them.
unsafe extern "system" fn window_of(window: HWND, search: LPARAM) -> i32 {
    // SAFETY: `search` is the `WindowOf` that `activate` passes, which outlives the enumeration.
    let search = unsafe { &mut *(search as *mut WindowOf) };
    if parse::is_app_window(looks(window)) && app_pid(window) == search.pid {
        search.window = window;
        return 0;
    }
    1
}

pub(crate) fn activate(_: &SystemPlatform, program: &RunningProcess) -> Result<(), SystemError> {
    let mut search = WindowOf {
        pid: program.pid,
        window: std::ptr::null_mut(),
    };
    // SAFETY: the callback reads and writes `search` only during this call.
    unsafe { EnumWindows(Some(window_of), &mut search as *mut WindowOf as LPARAM) };
    if search.window.is_null() {
        return Err(SystemError::new(
            ErrorKind::NotFound,
            "That window is gone.",
        ));
    }
    bring_forward(search.window)
}

/// Restores a window that is minimized and brings it to the front. Called once the bar or the notch was clicked or typed
/// in: Beekeeper has the keys then, so it may give them away.
pub(crate) fn bring_forward(window: HWND) -> Result<(), SystemError> {
    check_change()?;
    // SAFETY: a window handle, which these answer even when it is gone.
    let front = unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        check_change()?;
        SetForegroundWindow(window)
    };
    if front == 0 {
        return Err(SystemError::new(
            ErrorKind::Failed,
            "Windows did not allow it.",
        ));
    }
    Ok(())
}

/// The windows that a user can close, by their program (`windows.ps1`, with no PowerShell to start).
pub(crate) fn open_windows(_: &SystemPlatform) -> Result<Vec<RunningProcess>, SystemError> {
    let listed: Vec<Value> = app_windows()
        .into_iter()
        .filter_map(|window| {
            let pid = app_pid(window);
            let name = process_name(pid)?;
            Some(serde_json::json!({ "pid": pid, "name": name, "title": window_text(window) }))
        })
        .collect();
    Ok(apps::windows_list(&Value::Array(listed)))
}

unsafe extern "system" fn each_app_window(window: HWND, list: LPARAM) -> i32 {
    // SAFETY: `list` is the vector that `app_windows` passes, which outlives the enumeration.
    let list = unsafe { &mut *(list as *mut Vec<HWND>) };
    if parse::is_app_window(looks(window)) {
        list.push(window);
    }
    1
}

/// The windows that a user sees in Alt+Tab.
pub(crate) fn app_windows() -> Vec<HWND> {
    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: the callback writes into `found` only during this call.
    unsafe {
        EnumWindows(
            Some(each_app_window),
            &mut found as *mut Vec<HWND> as LPARAM,
        )
    };
    found
}

/// Posts each window what its close button posts, and waits (`close-windows.ps1`, with no PowerShell to start): the
/// pids of the programs that still show windows.
pub(crate) fn close_windows(
    _: &SystemPlatform,
    programs: &[RunningProcess],
) -> Result<Vec<u32>, SystemError> {
    // A pid is used again once its program ends: only the program that was checked is asked.
    let checked: Vec<u32> = programs
        .iter()
        .filter(|program| {
            process_name(program.pid).is_some_and(|name| name.eq_ignore_ascii_case(&program.name))
        })
        .map(|program| program.pid)
        .collect();
    let windows = app_windows();
    for window in windows {
        if checked.contains(&app_pid(window)) {
            check_change()?;
            // SAFETY: a message without pointers. A window of an elevated program refuses it, and stays.
            unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
        }
    }
    let deadline = Instant::now() + CLOSE_WAIT;
    loop {
        let open: Vec<u32> = app_windows().into_iter().map(app_pid).collect();
        let remaining: Vec<u32> = checked
            .iter()
            .copied()
            .filter(|pid| open.contains(pid))
            .collect();
        if remaining.is_empty() || Instant::now() >= deadline || stopped() {
            return Ok(remaining);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Ends the process if it is still the program that was checked (pids are used again); one that is gone is done.
pub(crate) fn end_process(program: &RunningProcess) -> Result<(), SystemError> {
    check_change()?;
    let refused = || {
        SystemError::new(
            ErrorKind::Failed,
            format!("Windows would not end {}.", program.name),
        )
    };
    let same =
        || process_name(program.pid).is_some_and(|name| name.eq_ignore_ascii_case(&program.name));
    // SAFETY: the process is opened, ended while it is the one that was checked, and closed.
    unsafe {
        let process = OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            program.pid,
        );
        if process.is_null() {
            return if same() { Err(refused()) } else { Ok(()) };
        }
        // Telling which program it is takes a moment: the gate is asked again right before it is ended.
        let ended = after_looking(
            || Ok(same()),
            |same| {
                if !same || TerminateProcess(process, 1) != 0 {
                    Ok(())
                } else {
                    Err(refused())
                }
            },
        );
        CloseHandle(process);
        ended
    }
}

pub(crate) fn volume(_: &SystemPlatform) -> Result<Volume, SystemError> {
    windows_audio::audio(Change::None)
}

pub(crate) fn set_volume(_: &SystemPlatform, percent: u8) -> Result<Volume, SystemError> {
    windows_audio::audio(Change::Set(percent))
}

pub(crate) fn adjust_volume(_: &SystemPlatform, delta: i16) -> Result<Volume, SystemError> {
    windows_audio::audio(Change::Adjust(delta))
}

pub(crate) fn set_muted(_: &SystemPlatform, muted: bool) -> Result<Volume, SystemError> {
    windows_audio::audio(Change::Mute(muted))
}

pub(crate) fn set_dark_mode(_: &SystemPlatform, dark: Option<bool>) -> Result<bool, SystemError> {
    windows_theme::set(dark)
}

pub(crate) fn brightness(_: &SystemPlatform) -> Result<Option<u8>, SystemError> {
    windows_brightness::get()
}

pub(crate) fn set_brightness(_: &SystemPlatform, percent: u8) -> Result<u8, SystemError> {
    windows_brightness::set(percent)
}

pub(crate) fn battery(_: &SystemPlatform) -> Result<Battery, SystemError> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the call writes into the structure that it is given.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return Err(SystemError::new(
            ErrorKind::Failed,
            "Windows did not say how the battery is.",
        ));
    }
    parse::windows_battery(
        status.BatteryFlag,
        status.ACLineStatus,
        status.BatteryLifePercent,
        status.BatteryLifeTime,
    )
    .ok_or_else(|| SystemError::new(ErrorKind::Failed, "Windows did not say how the battery is."))
}

pub(crate) fn lock() -> Result<(), SystemError> {
    check_change()?;
    // SAFETY: the call takes no arguments.
    if unsafe { LockWorkStation() } == 0 {
        return Err(SystemError::new(
            ErrorKind::Failed,
            "Windows did not lock the screen.",
        ));
    }
    Ok(())
}

fn failed(message: &str) -> SystemError {
    SystemError::new(ErrorKind::Failed, message)
}

pub(crate) fn empty_bin(go_on: &dyn Fn() -> bool) -> Result<(), SystemError> {
    empty_counted(
        || {
            // SAFETY: the structure says its size, and is written by the call.
            unsafe {
                let mut info: SHQUERYRBINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
                let asked = SHQueryRecycleBinW(std::ptr::null(), &mut info);
                (asked >= 0).then_some(info.i64NumItems)
            }
        },
        go_on,
        || {
            let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
            // SAFETY: no window and no drive: every bin of the user.
            unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), flags) >= 0 }
        },
    )
}

/// Runs `act` with the shutdown privilege switched on: the account holds it, but a program starts with it off and
/// `SetSuspendState` needs it on. Restored afterwards. None when it cannot be switched on.
fn with_shutdown_privilege<T>(act: impl FnOnce() -> T) -> Option<T> {
    let mut token = std::ptr::null_mut();
    let access = TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY;
    // SAFETY: the pseudo handle of this process and a place for its token.
    if unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut token) } == 0 {
        return None;
    }
    let done = switched_on(token, act);
    // SAFETY: the token opened above, closed once.
    unsafe { CloseHandle(token) };
    done
}

fn switched_on<T>(token: HANDLE, act: impl FnOnce() -> T) -> Option<T> {
    let mut wanted = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: LUID {
                LowPart: 0,
                HighPart: 0,
            },
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    let luid = &mut wanted.Privileges[0].Luid;
    // SAFETY: a constant name and a place for its id.
    if unsafe { LookupPrivilegeValueW(std::ptr::null(), SE_SHUTDOWN_NAME, luid) } == 0 {
        return None;
    }
    let mut before = wanted;
    let mut length = 0;
    let size = size_of::<TOKEN_PRIVILEGES>() as u32;
    // SAFETY: one privilege in, and room for one as it was. It succeeds also when the token lacks it, which
    // `GetLastError` tells.
    let adjusted = unsafe {
        AdjustTokenPrivileges(token, 0, &wanted, size, &mut before, &mut length) != 0
            && GetLastError() == ERROR_SUCCESS
    };
    if !adjusted {
        return None;
    }
    let done = act();
    // SAFETY: puts back what was there; nothing when nothing changed.
    unsafe {
        AdjustTokenPrivileges(
            token,
            0,
            &before,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    Some(done)
}

pub(crate) fn power(action: PowerAction) -> Result<(), SystemError> {
    let switch = match action {
        PowerAction::Shutdown => "/s",
        PowerAction::Restart => "/r",
        PowerAction::Sleep => {
            check_change()?;
            // Returns once the PC woke up again. SAFETY: no pointers.
            let slept = with_shutdown_privilege(|| unsafe { SetSuspendState(false, false, false) });
            return if slept == Some(true) {
                Ok(())
            } else {
                Err(failed("Windows did not go to sleep."))
            };
        }
    };
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let shutdown = PathBuf::from(root).join("System32\\shutdown.exe");
    check_change()?;
    let ran = run(&shutdown.to_string_lossy(), &[switch, "/t", "0"], TIMEOUT)?;
    if ran.success {
        Ok(())
    } else {
        Err(failed("Windows refused."))
    }
}

pub(crate) fn open_settings_page(page: SettingsPage) -> Result<(), SystemError> {
    let address = match page {
        SettingsPage::Wifi => "ms-settings:network-wifi",
        SettingsPage::Bluetooth => "ms-settings:bluetooth",
        SettingsPage::Display => "ms-settings:display",
        SettingsPage::Sound => "ms-settings:sound",
    };
    launch(&InstalledApp::new("Settings", AppKind::Builtin, address))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shutdown_privilege_that_sleep_needs_can_be_switched_on() {
        assert_eq!(super::with_shutdown_privilege(|| true), Some(true));
    }
}
