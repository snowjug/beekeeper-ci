//! The events of Windows that the live alerts tell of, on one thread that sleeps until Windows says something changed:
//! devices and drives, the default audio output, the microphone's mute, the battery, the ConsentStore (microphone and
//! camera), the Downloads and screenshot folders, the clipboard and unlocking. A download that waits for its mark is
//! looked at again a second later, the drive letters once a second (a virtual drive sends no news), and Caps Lock 8
//! times a second while its alert is wanted, as LiquidNotch does.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99)

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use beekeeper_core::notch::alerts::{
    Alert, Arrivals, CapsLock, Controllers, Drives, InUse, Mute, Open, Output, Power, Privacy,
    Screenshots, Tracks, Wanted, controller_name, is_own, uses,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eCapture, eConsole,
    eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, STGM_READ};
use windows::core::PCWSTR;
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    GUID_DEVINTERFACE_HID, HidD_GetProductString,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT, WAIT_FAILED, WAIT_OBJECT_0,
    WPARAM,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ACTION_ADDED, FILE_ACTION_RENAMED_NEW_NAME, FILE_ACTION_RENAMED_OLD_NAME,
    FILE_ATTRIBUTE_NORMAL, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, OPEN_EXISTING,
    ReadDirectoryChangesW,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, IsClipboardFormatAvailable, RemoveClipboardFormatListener,
};
use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{
    GetSystemPowerStatus, HPOWERNOTIFY, RegisterPowerSettingNotification, SYSTEM_POWER_STATUS,
    UnregisterPowerSettingNotification,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET,
    REG_NOTIFY_CHANGE_NAME, RRF_RT_REG_QWORD, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW,
    RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows_sys::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::SystemServices::{
    GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL};
use windows_sys::Win32::UI::Input::{
    GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RID_DEVICE_INFO,
    RIDI_DEVICEINFO, RIDI_DEVICENAME, RIM_TYPEHID,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Screenshots, KF_FLAG_DONT_VERIFY,
    SHGetKnownFolderPath,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_DEVICEINTERFACE,
    DBT_DEVTYP_VOLUME, DEV_BROADCAST_DEVICEINTERFACE_W, DEV_BROADCAST_HDR, DEV_BROADCAST_VOLUME,
    DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow, DispatchMessageW, HDEVNOTIFY,
    IsIconic, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
    PostMessageW, QS_ALLINPUT, RegisterClassW, RegisterDeviceNotificationW, SW_RESTORE,
    SetForegroundWindow, ShowWindow, TranslateMessage, UnregisterDeviceNotification,
    WINDOW_EX_STYLE, WM_APP, WM_CLIPBOARDUPDATE, WM_DEVICECHANGE, WM_POWERBROADCAST,
    WM_WTSSESSION_CHANGE, WNDCLASSW, WNDPROC, WS_EX_TOOLWINDOW, WS_POPUP, WTS_SESSION_UNLOCK,
};
use windows_sys::core::GUID;

use crate::windows_com::Com;

const WM_ASK: u32 = WM_APP + 1;
const WM_OUTPUT: u32 = WM_APP + 2;
/// The default microphone's mute changed (the wparam).
const WM_MUTE: u32 = WM_APP + 3;
/// Another microphone is the default one.
const WM_MICROPHONE: u32 = WM_APP + 4;
/// How often Caps Lock is looked at while its alert is wanted.
const CAPS_EVERY: Duration = Duration::from_millis(125);
/// How often the drive letters are looked at, and the ConsentStore while its key cannot be watched.
const DRIVES_EVERY: Duration = Duration::from_secs(1);
const CONSENT_AGAIN: Duration = Duration::from_secs(2);
/// A picture in the clipboard.
const CF_DIB: u32 = 8;
const CONSENT: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

/// Where the watcher looks: Windows' own places, or a test's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// The current user's registry key of who uses the microphone and camera.
    pub consent: String,
    pub downloads: Option<PathBuf>,
    /// Where screenshots are saved; the pictures folder is watched for them until it is there.
    pub screenshots: Option<PathBuf>,
    pub pictures: Option<PathBuf>,
    /// The Snipping Tool's package, whose temporary copies are under its "TempState".
    pub snips: Option<PathBuf>,
}

impl Places {
    pub fn windows() -> Places {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        Places {
            consent: CONSENT.to_string(),
            downloads: known_folder(&FOLDERID_Downloads),
            screenshots: known_folder(&FOLDERID_Screenshots),
            pictures: known_folder(&FOLDERID_Pictures),
            snips: local.map(|local| local.join(r"Packages\Microsoft.ScreenSketch_8wekyb3d8bbwe")),
        }
    }
}

/// What the watcher tells, on its own thread.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    /// A new alert, of a kind that the settings want: for the queue.
    Alert(Alert),
    /// The pill's dots.
    InUse(InUse),
}

enum Ask {
    Media {
        playing: bool,
        title: String,
        artist: String,
        app: String,
    },
    Recording(bool),
    Stop,
}

/// The watching thread; dropping it ends it.
pub struct Watcher {
    asks: mpsc::Sender<Ask>,
    window: isize,
    wanted: Arc<Mutex<Wanted>>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    pub fn start(wanted: Wanted, tell: impl Fn(Told) + Send + 'static) -> io::Result<Watcher> {
        Watcher::start_at(Places::windows(), wanted, tell)
    }

    /// `start`, looking at `places`.
    pub fn start_at(
        places: Places,
        wanted: Wanted,
        tell: impl Fn(Told) + Send + 'static,
    ) -> io::Result<Watcher> {
        let (asks, asked) = mpsc::channel();
        let (ready, window) = mpsc::channel();
        let wanted = Arc::new(Mutex::new(wanted));
        let shared = wanted.clone();
        let thread = std::thread::Builder::new()
            .name("notch-alerts".into())
            .spawn(move || run(asked, ready, places, shared, Box::new(tell)))?;
        let window = window
            .recv()
            .map_err(|_| io::Error::other("The alerts' thread ended."))??;
        Ok(Watcher {
            asks,
            window,
            wanted,
            thread: Some(thread),
        })
    }

    pub fn set_wanted(&self, wanted: Wanted) {
        *self.wanted.lock().unwrap_or_else(PoisonError::into_inner) = wanted;
        // So that the thread starts or stops looking at Caps Lock.
        // SAFETY: our thread's window; a gone one is refused.
        unsafe { PostMessageW(self.window as HWND, WM_ASK, 0, 0) };
    }

    /// What plays now (`panel::Media`), for the new-track alert.
    pub fn media(&self, playing: bool, title: &str, artist: &str, app: &str) {
        self.ask(Ask::Media {
            playing,
            title: title.to_string(),
            artist: artist.to_string(),
            app: app.to_string(),
        });
    }

    /// Beekeeper's own pages record: their web view is not another program using the microphone.
    pub fn set_recording(&self, recording: bool) {
        self.ask(Ask::Recording(recording));
    }

    fn ask(&self, ask: Ask) {
        if self.asks.send(ask).is_ok() {
            // SAFETY: our thread's window; a gone one is refused.
            unsafe { PostMessageW(self.window as HWND, WM_ASK, 0, 0) };
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.ask(Ask::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What a click on an alert does, where Windows itself can: the others (`Player`, `Controls`, `System`, `Home`,
/// `Clipboard`, `Update`) are the app's.
pub fn open(target: &Open) -> bool {
    match target {
        Open::Folder(path) => crate::windows::open_file(path),
        Open::Reveal(path) => crate::windows::reveal(path),
        // Shown in its folder, as LiquidNotch does; a temporary one is saved first.
        Open::Picture(path) => crate::windows::reveal(&keep(path).unwrap_or_else(|| path.clone())),
        Open::Settings(page) => crate::windows::open_url(page),
        Open::Program { key, camera } => {
            let privacy = if *camera {
                "ms-settings:privacy-webcam"
            } else {
                "ms-settings:privacy-microphone"
            };
            // One with no window can at least be stopped there.
            to_program(key) || crate::windows::open_url(privacy)
        }
        Open::Player
        | Open::Controls
        | Open::System
        | Open::Home
        | Open::Clipboard
        | Open::Update
        | Open::ShelfBack
        | Open::NotificationsBack
        | Open::ClipboardBack => false,
    }
}

/// The Snipping Tool's temporary copy, kept in the screenshots folder before it is opened.
fn keep(path: &Path) -> Option<PathBuf> {
    let folder = known_folder(&FOLDERID_Screenshots).filter(|_| temporary(path))?;
    std::fs::create_dir_all(&folder).ok()?;
    let kept = folder.join(path.file_name()?);
    if !kept.exists() {
        std::fs::copy(path, &kept).ok()?;
    }
    Some(kept)
}

/// Whether the file is one of the Snipping Tool's temporary ones.
fn temporary(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case("TempState"))
}

/// A screenshot's miniature for its alert, twice LiquidNotch's 52 × 36 for sharpness: width, height and BGRA.
pub fn preview(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    /// No screenshot is this large; a file that is holds something else.
    const MOST: u64 = 64 << 20;
    // A new file may still be being written.
    for _ in 0..10 {
        if std::fs::metadata(path).ok()?.len() > MOST {
            return None;
        }
        if let Some(picture) = std::fs::read(path).ok().and_then(|png| miniature(&png)) {
            return Some(picture);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

fn miniature(png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let (width, height, rgba) = crate::screen::rgba(png)?;
    let scale = (width as f64 / 104.0).max(height as f64 / 72.0).max(1.0);
    let small = |side: usize| ((side as f64 / scale) as usize).max(1);
    let (across, down) = (small(width), small(height));
    let mut bgra = Vec::with_capacity(across * down * 4);
    for y in 0..down {
        let top = y * height / down;
        let bottom = ((y + 1) * height / down).max(top + 1);
        for x in 0..across {
            let left = x * width / across;
            let right = ((x + 1) * width / across).max(left + 1);
            // The average of the pixels that each one covers.
            let mut sum = [0u64; 3];
            for row in top..bottom {
                let line = rgba.get((row * width + left) * 4..(row * width + right) * 4)?;
                for pixel in line.as_chunks::<4>().0 {
                    for (total, &value) in sum.iter_mut().zip(pixel) {
                        *total += u64::from(value);
                    }
                }
            }
            let count = ((bottom - top) * (right - left)) as u64;
            let [red, green, blue] = sum.map(|total| (total / count) as u8);
            bgra.extend([blue, green, red, 255]);
        }
    }
    Some((across as u32, down as u32, bgra))
}

/// Brings forward a window of the program that a ConsentStore key names.
fn to_program(key: &str) -> bool {
    let window = crate::windows::app_windows().into_iter().find(|&window| {
        let pid = crate::windows::app_pid(window);
        pid != std::process::id() && image_path(pid).is_some_and(|path| uses(key, &path))
    });
    window.is_some_and(|window| {
        // SAFETY: a window handle, which these answer even once it is gone.
        unsafe {
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window) != 0
        }
    })
}

/// What reaches the window, kept for the loop.
enum Seen {
    Ask,
    Volumes { mask: u32, arrived: bool },
    Controllers,
    Power,
    Clipboard,
    Output,
    Mute(bool),
    Microphone,
    Unlock,
}

thread_local! {
    static INBOX: RefCell<Vec<Seen>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn notices(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let seen = match message {
        WM_ASK => Some(Seen::Ask),
        WM_OUTPUT => Some(Seen::Output),
        WM_MUTE => Some(Seen::Mute(wparam != 0)),
        WM_MICROPHONE => Some(Seen::Microphone),
        WM_WTSSESSION_CHANGE if wparam == WTS_SESSION_UNLOCK as WPARAM => Some(Seen::Unlock),
        WM_CLIPBOARDUPDATE => Some(Seen::Clipboard),
        WM_POWERBROADCAST => Some(Seen::Power),
        // SAFETY: Windows sends the data that the event says.
        WM_DEVICECHANGE => unsafe { device_change(wparam as u32, lparam) },
        _ => None,
    };
    if let Some(seen) = seen {
        INBOX.with_borrow_mut(|inbox| inbox.push(seen));
    }
    match message {
        WM_ASK | WM_OUTPUT | WM_MUTE | WM_MICROPHONE | WM_CLIPBOARDUPDATE => 0,
        WM_DEVICECHANGE | WM_POWERBROADCAST => 1,
        // SAFETY: passed on as it came.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

unsafe fn device_change(event: u32, data: LPARAM) -> Option<Seen> {
    if (event != DBT_DEVICEARRIVAL && event != DBT_DEVICEREMOVECOMPLETE) || data == 0 {
        return None;
    }
    // SAFETY: for these events, `data` is a header followed by what its type says.
    unsafe {
        match (*(data as *const DEV_BROADCAST_HDR)).dbch_devicetype {
            DBT_DEVTYP_VOLUME => Some(Seen::Volumes {
                mask: (*(data as *const DEV_BROADCAST_VOLUME)).dbcv_unitmask,
                arrived: event == DBT_DEVICEARRIVAL,
            }),
            DBT_DEVTYP_DEVICEINTERFACE => Some(Seen::Controllers),
            _ => None,
        }
    }
}

/// A hidden top-level window: unlike a message-only one, it gets the broadcasts (a new volume, the battery).
pub(super) fn hidden_window(
    class: &str,
    proc: WNDPROC,
    style: WINDOW_EX_STYLE,
) -> io::Result<HWND> {
    let class = wide(class);
    // SAFETY: the handle of this program.
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut described: WNDCLASSW = unsafe { std::mem::zeroed() };
    described.lpfnWndProc = proc;
    described.hInstance = instance;
    described.lpszClassName = class.as_ptr();
    // SAFETY: the name lives through the call. A class registered before is refused, which is fine.
    unsafe { RegisterClassW(&described) };
    // SAFETY: nul-terminated strings; this thread destroys the window.
    let window = unsafe {
        CreateWindowExW(
            style,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if window.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(window)
    }
}

/// Hands every message waiting for this thread to its window.
pub(super) fn pump() {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: this thread's own messages.
    unsafe {
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// Sleeps until one of `handles` is set (its index), a message arrives or `due`.
pub(super) fn sleep(handles: &[HANDLE], due: Option<Instant>) -> Option<usize> {
    let wait = due.map_or(INFINITE, |due| {
        let left = due.saturating_duration_since(Instant::now());
        // Rounded up, so that it does not wake just before.
        u32::try_from(left.as_micros().div_ceil(1000)).unwrap_or(INFINITE - 1)
    });
    let count = handles.len() as u32;
    // SAFETY: as many live handles as the count says. Messages already queued wake it too.
    let woke = unsafe {
        MsgWaitForMultipleObjectsEx(
            count,
            handles.as_ptr(),
            wait,
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        )
    };
    if woke == WAIT_FAILED {
        std::thread::sleep(Duration::from_secs(1));
    }
    let index = woke.wrapping_sub(WAIT_OBJECT_0) as usize;
    (index < handles.len()).then_some(index)
}

pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(super) fn until_nul(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// The full path of a process's program.
pub(super) fn image_path(pid: u32) -> Option<String> {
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
    (read != 0).then(|| String::from_utf16_lossy(&path[..(length as usize).min(path.len())]))
}

fn open_key(path: &str, access: u32) -> Option<HKEY> {
    let path = wide(path);
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: a nul-terminated path and a place for the handle.
    let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut key) };
    (opened == 0).then_some(key)
}

/// The names of the keys below one of the current user.
pub(super) fn subkeys(path: &str) -> Vec<String> {
    let Some(key) = open_key(path, KEY_READ) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for index in 0.. {
        let mut name = [0u16; 512];
        let mut length = name.len() as u32;
        // SAFETY: an open key and a buffer of the length given; nothing else is asked for.
        let read = unsafe {
            RegEnumKeyExW(
                key,
                index,
                name.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if read != 0 {
            break;
        }
        found.push(until_nul(&name));
    }
    // SAFETY: opened above, closed once.
    unsafe { RegCloseKey(key) };
    found
}

/// A text of the current user's registry.
pub(super) fn text_value(key: &str, value: &str) -> Option<String> {
    let (key, value) = (wide(key), wide(value));
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: nul-terminated names and a buffer of the size given.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (read == 0)
        .then(|| until_nul(&text))
        .filter(|text| !text.is_empty())
}

fn number_value(key: &str, value: &str) -> Option<u64> {
    let (key, value) = (wide(key), wide(value));
    let mut number = 0u64;
    let mut size = size_of::<u64>() as u32;
    // SAFETY: nul-terminated names and room for a QWORD.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_QWORD,
            std::ptr::null_mut(),
            (&raw mut number).cast(),
            &mut size,
        )
    };
    (read == 0).then_some(number)
}

/// The program that uses the microphone or webcam now, as the ConsentStore names it. Entries older than the PC's start
/// are left by a crash or a power cut.
fn user_of(
    consent: &str,
    resource: &str,
    since: u64,
    own: &str,
    recording: bool,
) -> Option<String> {
    let store = format!(r"{consent}\{resource}");
    for branch in [store.clone(), format!(r"{store}\NonPackaged")] {
        for app in subkeys(&branch) {
            let key = format!(r"{branch}\{app}");
            if number_value(&key, "LastUsedTimeStop") == Some(0)
                && number_value(&key, "LastUsedTimeStart").is_some_and(|start| start > since)
                && !is_own(&app, own, recording)
            {
                return Some(app);
            }
        }
    }
    None
}

/// When the PC started, as a FILETIME (100 ns since 1601).
fn started() -> u64 {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    // SAFETY: no arguments.
    let up = unsafe { GetTickCount64() };
    (now + 11_644_473_600_000).saturating_sub(up) * 10_000
}

/// A key whose changes, also below it, set an event.
struct KeyWatch {
    key: HKEY,
    event: HANDLE,
}

impl KeyWatch {
    fn new(path: &str) -> Option<KeyWatch> {
        let key = open_key(path, KEY_NOTIFY)?;
        // SAFETY: an unnamed event that resets itself.
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        let watch = KeyWatch { key, event };
        (!event.is_null() && watch.arm()).then_some(watch)
    }

    fn arm(&self) -> bool {
        let filter = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
        // SAFETY: an open key and a live event, both closed only after the thread stops waiting.
        unsafe { RegNotifyChangeKeyValue(self.key, 1, filter, self.event, 1) == 0 }
    }
}

impl Drop for KeyWatch {
    fn drop(&mut self) {
        // SAFETY: both opened in `new`.
        unsafe {
            RegCloseKey(self.key);
            CloseHandle(self.event);
        }
    }
}

/// A folder whose new and renamed files set an event (`ReadDirectoryChangesW`, overlapped).
struct FolderWatch {
    path: PathBuf,
    folder: HANDLE,
    subtree: bool,
    pending: bool,
    /// Windows writes into these while a read is pending: boxed, they do not move.
    read: Box<OVERLAPPED>,
    buffer: Box<[u32; 4096]>,
}

impl FolderWatch {
    fn new(path: PathBuf, subtree: bool) -> Option<FolderWatch> {
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a nul-terminated path; the handle is closed on drop.
        let folder = unsafe {
            CreateFileW(
                name.as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            )
        };
        if folder == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: a plain struct, for which all zeros is a value.
        let mut read: Box<OVERLAPPED> = Box::new(unsafe { std::mem::zeroed() });
        // SAFETY: an unnamed event that is reset by hand, and by each read that starts.
        read.hEvent = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        let mut watch = FolderWatch {
            path,
            folder,
            subtree,
            pending: false,
            read,
            buffer: Box::new([0; 4096]),
        };
        watch.arm().then_some(watch)
    }

    fn arm(&mut self) -> bool {
        // SAFETY: the buffer and the OVERLAPPED stay in place until the read ends or is canceled on drop.
        self.pending = unsafe {
            ReadDirectoryChangesW(
                self.folder,
                self.buffer.as_mut_ptr().cast(),
                size_of_val(&*self.buffer) as u32,
                i32::from(self.subtree),
                FILE_NOTIFY_CHANGE_FILE_NAME,
                std::ptr::null_mut(),
                &mut *self.read,
                None,
            )
        } != 0;
        self.pending
    }

    /// The files added or renamed since the last read, with the name before a rename, relative to the folder.
    fn changed(&mut self) -> Vec<(PathBuf, Option<PathBuf>)> {
        let mut bytes = 0;
        // SAFETY: the read that `arm` started, which its event says has ended.
        let done = unsafe { GetOverlappedResult(self.folder, &*self.read, &mut bytes, 0) } != 0;
        self.pending = false;
        // No bytes is more changes than fit: they are let go.
        let found = if done && bytes > 0 {
            additions(&self.buffer[..])
        } else {
            Vec::new()
        };
        self.arm();
        found
    }
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        // SAFETY: a pending read is canceled and waited for before its buffer is freed; the handles are ours.
        unsafe {
            if self.pending {
                CancelIoEx(self.folder, &*self.read);
                let mut bytes = 0;
                GetOverlappedResult(self.folder, &*self.read, &mut bytes, 1);
            }
            CloseHandle(self.folder);
            CloseHandle(self.read.hEvent);
        }
    }
}

/// Reads the `FILE_NOTIFY_INFORMATION` entries that Windows wrote.
fn additions(buffer: &[u32]) -> Vec<(PathBuf, Option<PathBuf>)> {
    let start = buffer.as_ptr().cast::<u8>();
    let (mut found, mut before, mut at) = (Vec::new(), None, 0);
    loop {
        // SAFETY: an entry that Windows wrote, 4-byte aligned, reached by the offset of the one before it.
        let (action, next, name) = unsafe {
            let entry = start.add(at).cast::<FILE_NOTIFY_INFORMATION>();
            let name = std::slice::from_raw_parts(
                (&raw const (*entry).FileName).cast::<u16>(),
                (*entry).FileNameLength as usize / 2,
            );
            ((*entry).Action, (*entry).NextEntryOffset, name)
        };
        let name = PathBuf::from(OsString::from_wide(name));
        match action {
            FILE_ACTION_ADDED => found.push((name, None)),
            FILE_ACTION_RENAMED_OLD_NAME => before = Some(name),
            FILE_ACTION_RENAMED_NEW_NAME => found.push((name, before.take())),
            _ => {}
        }
        if next == 0 {
            return found;
        }
        at += next as usize;
    }
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let mut path: *mut u16 = std::ptr::null_mut();
    // SAFETY: a known folder's id and a place for its path, freed below.
    let found = unsafe {
        SHGetKnownFolderPath(
            id,
            KF_FLAG_DONT_VERIFY as u32,
            std::ptr::null_mut(),
            &mut path,
        )
    };
    let folder = (found >= 0 && !path.is_null()).then(|| {
        // SAFETY: a nul-terminated path.
        let name = unsafe {
            let length = (0..).take_while(|&i| *path.add(i) != 0).count();
            std::slice::from_raw_parts(path, length)
        };
        PathBuf::from(OsString::from_wide(name))
    });
    // SAFETY: allocated by the call above; null is allowed.
    unsafe { CoTaskMemFree(path.cast()) };
    folder
}

#[windows::core::implement(IMMNotificationClient)]
struct Listener {
    window: isize,
}

impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        // Asked about on our thread, not in the callback.
        let message = match (flow, role) {
            (flow, role) if flow == eRender && role == eMultimedia => Some(WM_OUTPUT),
            (flow, role) if flow == eCapture && role == eConsole => Some(WM_MICROPHONE),
            _ => None,
        };
        if let Some(message) = message {
            // SAFETY: our window; a gone one is refused.
            unsafe { PostMessageW(self.window as HWND, message, 0, 0) };
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Mutes or unmutes the default microphone; whether it is muted now, or None without one.
pub fn toggle_microphone() -> Option<bool> {
    let _com = Com::new(COINIT_MULTITHREADED);
    // SAFETY: COM is ready on this thread, and the interfaces are dropped before it ends.
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = devices.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?;
        let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        let muted = !endpoint.GetMute().ok()?.as_bool();
        endpoint.SetMute(muted, std::ptr::null()).ok()?;
        Some(muted)
    }
}

/// Hears the default microphone's mute.
#[windows::core::implement(IAudioEndpointVolumeCallback)]
struct MuteListener {
    window: isize,
}

impl IAudioEndpointVolumeCallback_Impl for MuteListener_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        // SAFETY: Windows gives the data for the length of the call.
        if let Some(data) = unsafe { data.as_ref() } {
            let muted = usize::from(data.bMuted.as_bool());
            // SAFETY: our window; a gone one is refused.
            unsafe { PostMessageW(self.window as HWND, WM_MUTE, muted, 0) };
        }
        Ok(())
    }
}

/// The default microphone, listened to until it is dropped.
struct Mic {
    endpoint: IAudioEndpointVolume,
    listener: IAudioEndpointVolumeCallback,
}

impl Mic {
    fn muted(&self) -> Option<bool> {
        // SAFETY: a live endpoint.
        unsafe { self.endpoint.GetMute() }
            .ok()
            .map(|muted| muted.as_bool())
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        // SAFETY: registered when made.
        let _ = unsafe { self.endpoint.UnregisterControlChangeNotify(&self.listener) };
    }
}

/// The default audio output, for the length of the thread.
struct Sound {
    devices: IMMDeviceEnumerator,
    listener: IMMNotificationClient,
}

impl Sound {
    fn new(window: HWND) -> Option<Sound> {
        // SAFETY: COM is initialized on this thread.
        let devices: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
        let listener: IMMNotificationClient = Listener {
            window: window as isize,
        }
        .into();
        // SAFETY: a live listener, unregistered on drop.
        unsafe { devices.RegisterEndpointNotificationCallback(&listener) }.ok()?;
        Some(Sound { devices, listener })
    }

    fn microphone(&self, window: HWND) -> Option<Mic> {
        let listener: IAudioEndpointVolumeCallback = MuteListener {
            window: window as isize,
        }
        .into();
        // SAFETY: live interfaces; the listener is unregistered when the Mic is dropped.
        unsafe {
            let device = self
                .devices
                .GetDefaultAudioEndpoint(eCapture, eConsole)
                .ok()?;
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            endpoint.RegisterControlChangeNotify(&listener).ok()?;
            Some(Mic { endpoint, listener })
        }
    }

    fn output(&self) -> Option<String> {
        // SAFETY: live interfaces, each used only once it is there.
        let name = unsafe {
            let device = self
                .devices
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()?;
            let store = device.OpenPropertyStore(STGM_READ).ok()?;
            store.GetValue(&PKEY_Device_FriendlyName).ok()?.to_string()
        };
        (!name.is_empty()).then_some(name)
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        // SAFETY: registered in `new`.
        let _ = unsafe {
            self.devices
                .UnregisterEndpointNotificationCallback(&self.listener)
        };
    }
}

/// Percent and whether plugged in, as the panel's sensors have it; None on a desktop.
fn power() -> Option<(u8, bool)> {
    // SAFETY: a plain struct, for which all zeros is a value.
    let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    // SAFETY: writes into the struct given.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }
    let battery = crate::parse::windows_battery(
        status.BatteryFlag,
        status.ACLineStatus,
        status.BatteryLifePercent,
        status.BatteryLifeTime,
    )?;
    Some((battery.percent?, status.ACLineStatus == 1))
}

/// The joysticks and gamepads plugged in, by device path, with their names.
fn controllers(known: &HashMap<String, String>) -> Option<HashMap<String, String>> {
    let size = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    // SAFETY: asks how many there are.
    unsafe { GetRawInputDeviceList(std::ptr::null_mut(), &mut count, size) };
    // Room for a few that come in between.
    let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize + 4];
    count = list.len() as u32;
    // SAFETY: room for `count` entries.
    let read = unsafe { GetRawInputDeviceList(list.as_mut_ptr(), &mut count, size) };
    if read == u32::MAX {
        return None;
    }
    let mut found = HashMap::new();
    for device in list.iter().take(read as usize) {
        if device.dwType != RIM_TYPEHID {
            continue;
        }
        // SAFETY: a plain struct, for which all zeros is a value.
        let mut info: RID_DEVICE_INFO = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<RID_DEVICE_INFO>() as u32;
        let mut length = info.cbSize;
        // SAFETY: a struct of the size given.
        let told = unsafe {
            GetRawInputDeviceInfoW(
                device.hDevice,
                RIDI_DEVICEINFO,
                (&raw mut info).cast(),
                &mut length,
            )
        };
        if told as i32 <= 0 {
            continue;
        }
        // SAFETY: a HID device's information is its `hid`.
        let hid = unsafe { info.Anonymous.hid };
        // Generic desktop: joystick (4) and gamepad (5).
        if hid.usUsagePage != 1 || !matches!(hid.usUsage, 4 | 5) {
            continue;
        }
        let mut path = [0u16; 512];
        let mut length = path.len() as u32;
        // SAFETY: a buffer of the length given, in characters.
        let told = unsafe {
            GetRawInputDeviceInfoW(
                device.hDevice,
                RIDI_DEVICENAME,
                path.as_mut_ptr().cast(),
                &mut length,
            )
        };
        if told as i32 <= 0 {
            continue;
        }
        let path = until_nul(&path);
        let name = known.get(&path).cloned().unwrap_or_else(|| {
            controller_name(hid.dwVendorId, hid.dwProductId)
                .map_or_else(|| product_name(&path), str::to_string)
        });
        found.insert(path, name);
    }
    Some(found)
}

/// A controller's name as it tells it.
fn product_name(path: &str) -> String {
    let path = wide(path);
    // SAFETY: a device path, opened for no access, which HID allows.
    let device = unsafe {
        CreateFileW(
            path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if device == INVALID_HANDLE_VALUE {
        return "Controller".into();
    }
    let mut name = [0u16; 126];
    // SAFETY: a buffer of the size given, in bytes.
    let told = unsafe {
        HidD_GetProductString(device, name.as_mut_ptr().cast(), size_of_val(&name) as u32)
    };
    // SAFETY: opened above.
    unsafe { CloseHandle(device) };
    let name = until_nul(&name);
    if told && !name.is_empty() {
        name
    } else {
        "Controller".into()
    }
}

/// The drive letters of a mask such as `GetLogicalDrives` gives.
fn letters(mask: u32) -> impl Iterator<Item = char> {
    ('A'..='Z')
        .enumerate()
        .filter(move |&(bit, _)| mask & (1 << bit) != 0)
        .map(|(_, letter)| letter)
}

/// The label of a drive worth telling of: removable, or a disk (an external one).
fn drive_label(letter: char) -> Option<String> {
    let root = wide(&format!("{letter}:\\"));
    // SAFETY: a nul-terminated root.
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    // DRIVE_REMOVABLE or DRIVE_FIXED: not a network share or a disc.
    if !matches!(kind, 2 | 3) {
        return None;
    }
    let mut label = [0u16; 64];
    // SAFETY: a buffer of the length given; nothing else is asked for.
    let read = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            label.as_mut_ptr(),
            label.len() as u32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    (read != 0).then(|| until_nul(&label))
}

/// A file's size and whether it has the mark of the web.
fn downloaded(path: &Path) -> Option<(u64, bool)> {
    let file = std::fs::metadata(path).ok().filter(|meta| meta.is_file())?;
    let mut mark = path.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    Some((file.len(), std::fs::metadata(mark).is_ok()))
}

#[derive(Clone, Copy)]
enum Folder {
    Downloads,
    /// The screenshots folder, or Pictures until there is one.
    Pictures,
    /// The Snipping Tool's temporary files.
    Snips,
}

fn folders(places: &Places) -> Vec<(Folder, FolderWatch)> {
    let watch = |path: Option<&PathBuf>, subtree| {
        path.and_then(|path| FolderWatch::new(path.clone(), subtree))
    };
    let downloads = watch(places.downloads.as_ref(), false);
    let screenshots = places.screenshots.as_ref().filter(|path| path.is_dir());
    let pictures = watch(screenshots.or(places.pictures.as_ref()), true);
    let snips = watch(places.snips.as_ref(), true);
    [
        downloads.map(|watch| (Folder::Downloads, watch)),
        pictures.map(|watch| (Folder::Pictures, watch)),
        snips.map(|watch| (Folder::Snips, watch)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn run(
    asked: mpsc::Receiver<Ask>,
    ready: mpsc::Sender<io::Result<isize>>,
    places: Places,
    wanted: Arc<Mutex<Wanted>>,
    tell: Box<dyn Fn(Told) + Send>,
) {
    let _com = Com::new(COINIT_MULTITHREADED);
    // An empty card reader is no reason for a window of Windows.
    // SAFETY: this thread's error mode; the old one is not asked for.
    unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, std::ptr::null_mut()) };
    let window = match hidden_window("BeekeeperNotchAlerts", Some(notices), WS_EX_TOOLWINDOW) {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut watching = Watching::new(window, places, wanted, tell);
    let _ = ready.send(Ok(window as isize));
    // Only now may the app be called back: it is no longer waiting for the start.
    watching.first_look();
    watching.run(&asked);
}

struct Watching {
    window: HWND,
    wanted: Arc<Mutex<Wanted>>,
    tell: Box<dyn Fn(Told) + Send>,
    devices: HDEVNOTIFY,
    power_notes: [HPOWERNOTIFY; 2],
    sound: Option<Sound>,
    mic: Option<Mic>,
    mute: Mute,
    caps: CapsLock,
    caps_due: Option<Instant>,
    keys: Option<KeyWatch>,
    keys_due: Option<Instant>,
    folders: Vec<(Folder, FolderWatch)>,
    places: Places,
    /// This program's path, and the PC's start, for the ConsentStore.
    own: String,
    since: u64,
    recording: bool,
    media: (bool, String, String, String),
    tracks: Tracks,
    output: Output,
    power: Power,
    pads: Controllers,
    pad_names: HashMap<String, String>,
    drives: Drives,
    /// The drive letters as last looked at (`GetLogicalDrives`).
    mounted: u32,
    drives_due: Option<Instant>,
    privacy: Privacy,
    arrivals: Arrivals,
    screenshots: Screenshots,
    pads_due: Option<Instant>,
    arrivals_due: Option<Instant>,
}

impl Watching {
    fn new(
        window: HWND,
        places: Places,
        wanted: Arc<Mutex<Wanted>>,
        tell: Box<dyn Fn(Told) + Send>,
    ) -> Watching {
        // SAFETY: a plain struct, for which all zeros is a value.
        let mut filter: DEV_BROADCAST_DEVICEINTERFACE_W = unsafe { std::mem::zeroed() };
        filter.dbcc_size = size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
        filter.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
        filter.dbcc_classguid = GUID_DEVINTERFACE_HID;
        // Controllers are asked for; new volumes are broadcast to every window.
        // SAFETY: our window and a filter of its size.
        let devices = unsafe {
            RegisterDeviceNotificationW(
                window,
                (&raw const filter).cast(),
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        };
        let power_notes =
            [GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING].map(|setting| {
                // SAFETY: our window and a setting's id.
                unsafe {
                    RegisterPowerSettingNotification(window, &setting, DEVICE_NOTIFY_WINDOW_HANDLE)
                }
            });
        // SAFETY: our window.
        unsafe { AddClipboardFormatListener(window) };
        // Unlocking is told of to this window.
        // SAFETY: our window, for this session.
        unsafe { WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) };
        let folders = folders(&places);
        let sound = Sound::new(window);
        let mic = sound.as_ref().and_then(|sound| sound.microphone(window));
        Watching {
            window,
            wanted,
            tell,
            devices,
            power_notes,
            sound,
            mic,
            mute: Mute::default(),
            caps: CapsLock::default(),
            caps_due: None,
            keys: KeyWatch::new(&places.consent),
            keys_due: None,
            folders,
            places,
            own: std::env::current_exe()
                .map(|exe| exe.to_string_lossy().into_owned())
                .unwrap_or_default(),
            since: started(),
            recording: false,
            media: Default::default(),
            tracks: Tracks::default(),
            output: Output::default(),
            power: Power::default(),
            pads: Controllers::default(),
            pad_names: HashMap::new(),
            drives: Drives::default(),
            mounted: 0,
            drives_due: None,
            privacy: Privacy::default(),
            arrivals: Arrivals::default(),
            screenshots: Screenshots::default(),
            pads_due: None,
            arrivals_due: None,
        }
    }

    /// What is there at the start is no news, except who uses the microphone or camera.
    fn first_look(&mut self) {
        self.look_for_controllers();
        self.seen(Seen::Output);
        self.seen(Seen::Power);
        self.look_for_users();
        let now = Instant::now();
        self.keys_due = self.keys.is_none().then(|| now + CONSENT_AGAIN);
        let muted = self.mic.as_ref().and_then(Mic::muted);
        self.mute.observe(muted);
        self.look_at_caps(now);
        // SAFETY: no arguments.
        self.mounted = unsafe { GetLogicalDrives() };
        for letter in letters(self.mounted) {
            if let Some(label) = drive_label(letter) {
                self.drives.there(letter, &label);
            }
        }
        self.drives_due = Some(now + DRIVES_EVERY);
    }

    /// The drives that came or went without Windows telling, as a virtual one does.
    fn look_at_drives(&mut self, now: Instant) {
        if self.drives_due.is_some_and(|due| now < due) {
            return;
        }
        self.drives_due = Some(now + DRIVES_EVERY);
        // SAFETY: no arguments.
        let mounted = unsafe { GetLogicalDrives() };
        let before = std::mem::replace(&mut self.mounted, mounted);
        self.drives_came(mounted & !before);
        self.drives_went(before & !mounted);
    }

    fn drives_came(&mut self, mask: u32) {
        for letter in letters(mask) {
            if !self.drives.has(letter)
                && let Some(label) = drive_label(letter)
            {
                let alert = self.drives.arrived(letter, &label);
                self.say(alert);
            }
        }
    }

    fn drives_went(&mut self, mask: u32) {
        for letter in letters(mask) {
            if let Some(alert) = self.drives.removed(letter) {
                self.say(alert);
            }
        }
    }

    /// Caps Lock, looked at only while its alert is wanted.
    fn look_at_caps(&mut self, now: Instant) {
        let wanted = *self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        if !(wanted.alerts && wanted.keys) {
            // Forgotten, so that a change made meanwhile is no news later.
            (self.caps, self.caps_due) = (CapsLock::default(), None);
            return;
        }
        if self.caps_due.is_some_and(|due| now < due) {
            return;
        }
        self.caps_due = Some(now + CAPS_EVERY);
        // SAFETY: a key's number.
        let on = unsafe { GetKeyState(i32::from(VK_CAPITAL)) } & 1 != 0;
        if let Some(alert) = self.caps.observe(on) {
            self.say(alert);
        }
    }

    fn run(&mut self, asked: &mpsc::Receiver<Ask>) {
        loop {
            let handles: Vec<HANDLE> = self
                .keys
                .iter()
                .map(|keys| keys.event)
                .chain(self.folders.iter().map(|(_, watch)| watch.read.hEvent))
                .collect();
            let due = [
                self.pads_due,
                self.arrivals_due,
                self.screenshots.due(),
                self.tracks.due(),
                self.caps_due,
                self.keys_due,
                self.drives_due,
            ];
            if let Some(index) = sleep(&handles, due.into_iter().flatten().min()) {
                self.signaled(index);
            }
            pump();
            for seen in INBOX.take() {
                if let Seen::Ask = seen {
                    while let Ok(ask) = asked.try_recv() {
                        match ask {
                            Ask::Media {
                                playing,
                                title,
                                artist,
                                app,
                            } => {
                                self.media = (playing, title, artist, app);
                                self.listen();
                            }
                            Ask::Recording(recording) => {
                                self.recording = recording;
                                self.look_for_users();
                            }
                            Ask::Stop => return,
                        }
                    }
                } else {
                    self.seen(seen);
                }
            }
            self.on_time(Instant::now());
        }
    }

    fn say(&self, mut alert: Alert) {
        let wanted = *self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        if wanted.allows(alert.kind) {
            alert.seconds *= wanted.length.factor();
            (self.tell)(Told::Alert(alert));
        }
    }

    fn signaled(&mut self, index: usize) {
        let keys = usize::from(self.keys.is_some());
        if index < keys {
            // A key that cannot be watched again (it was deleted) is looked for every few seconds.
            if let Some(watch) = &self.keys
                && !watch.arm()
            {
                (self.keys, self.keys_due) = (None, Some(Instant::now() + CONSENT_AGAIN));
            }
            self.look_for_users();
            return;
        }
        let Some((kind, watch)) = self.folders.get_mut(index - keys) else {
            return;
        };
        let (kind, folder) = (*kind, watch.path.clone());
        let changes = watch.changed();
        // A folder that is gone is watched no more: its event would stay set.
        if !watch.pending {
            self.folders.remove(index - keys);
        }
        let now = Instant::now();
        for (name, before) in changes {
            let path = folder.join(name);
            match kind {
                Folder::Downloads => {
                    let before = before
                        .as_deref()
                        .and_then(Path::file_name)
                        .map(|name| name.to_string_lossy());
                    self.arrivals.appeared(path, before.as_deref(), now);
                    self.arrivals_due = Some(now);
                }
                Folder::Pictures => {
                    let saved = self.places.screenshots.as_ref().is_some_and(|folder| {
                        path.parent().is_some_and(|parent| {
                            parent.as_os_str().eq_ignore_ascii_case(folder.as_os_str())
                        })
                    });
                    if saved {
                        self.screenshots.appeared(path, true, now);
                    }
                }
                Folder::Snips => {
                    if temporary(&path) {
                        self.screenshots.appeared(path, false, now);
                    }
                }
            }
        }
    }

    fn seen(&mut self, seen: Seen) {
        let alert = match seen {
            Seen::Volumes { mask, arrived } => {
                if arrived {
                    self.drives_came(mask);
                } else {
                    self.drives_went(mask);
                }
                None
            }
            Seen::Controllers => {
                // A controller shows up as several devices at once.
                self.pads_due = Some(Instant::now() + Duration::from_millis(500));
                None
            }
            Seen::Power => self.power.observe(power()),
            Seen::Output => self
                .sound
                .as_ref()
                .and_then(Sound::output)
                .and_then(|name| self.output.observe(&name)),
            Seen::Clipboard => {
                // SAFETY: a format's number.
                if unsafe { IsClipboardFormatAvailable(CF_DIB) } != 0 {
                    self.screenshots.copied(Instant::now());
                }
                None
            }
            Seen::Mute(muted) => self.mute.observe(Some(muted)),
            Seen::Microphone => {
                self.mic = self
                    .sound
                    .as_ref()
                    .and_then(|sound| sound.microphone(self.window));
                let muted = self.mic.as_ref().and_then(Mic::muted);
                self.mute.observe(muted)
            }
            Seen::Unlock => {
                let hour12 = self
                    .wanted
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .hour12;
                Some(Alert::welcome_back(hour12))
            }
            Seen::Ask => None,
        };
        if let Some(alert) = alert {
            self.say(alert);
        }
    }

    fn listen(&mut self) {
        let (playing, title, artist, app) = &self.media;
        let alert = self
            .tracks
            .observe(*playing, title, artist, app, Instant::now());
        if let Some(alert) = alert {
            self.say(alert);
        }
    }

    fn look_for_controllers(&mut self) {
        if let Some(found) = controllers(&self.pad_names) {
            self.pad_names = found.clone();
            if let Some(alert) = self.pads.observe(found) {
                self.say(alert);
            }
        }
    }

    fn look_for_users(&mut self) {
        let user = |resource| {
            let consent = &self.places.consent;
            user_of(consent, resource, self.since, &self.own, self.recording)
        };
        let (microphone, camera) = (user("microphone"), user("webcam"));
        if let Some((dots, alerts)) = self
            .privacy
            .observe(microphone.as_deref(), camera.as_deref())
        {
            (self.tell)(Told::InUse(dots));
            alerts.into_iter().for_each(|alert| self.say(alert));
        }
    }

    fn on_time(&mut self, now: Instant) {
        if self.pads_due.is_some_and(|due| now >= due) {
            self.pads_due = None;
            self.look_for_controllers();
        }
        if self.arrivals_due.is_some_and(|due| now >= due) {
            let alerts = self.arrivals.check(now, downloaded);
            self.arrivals_due = self
                .arrivals
                .waiting()
                .then(|| now + Duration::from_secs(1));
            alerts.into_iter().for_each(|alert| self.say(alert));
        }
        if let Some(alert) = self.screenshots.take(now) {
            self.say(alert);
        }
        if self.tracks.due().is_some_and(|due| now >= due) {
            self.listen();
        }
        if self.keys_due.is_some_and(|due| now >= due) {
            self.keys = KeyWatch::new(&self.places.consent);
            self.keys_due = self.keys.is_none().then(|| now + CONSENT_AGAIN);
            self.look_for_users();
        }
        self.look_at_drives(now);
        self.look_at_caps(now);
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        // SAFETY: registered in `new` on this thread; the window is ours.
        unsafe {
            RemoveClipboardFormatListener(self.window);
            WTSUnRegisterSessionNotification(self.window);
            if !self.devices.is_null() {
                UnregisterDeviceNotification(self.devices);
            }
            for note in self.power_notes {
                if note != 0 {
                    UnregisterPowerSettingNotification(note);
                }
            }
            DestroyWindow(self.window);
        }
    }
}
