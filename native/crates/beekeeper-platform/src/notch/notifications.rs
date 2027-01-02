//! Windows' notifications for the notch (notifications.rs and avvisi.rs): reading them as they arrive, and opening what a
//! click on one asks for.
//!
//! Windows keeps every toast in `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db(-wal)`. A thread waits on
//! that folder's change notifications and looks every 80 ms at the WAL-index header, which SQLite rewrites at each
//! commit (the folder's notifications can come late). After a change it copies the database into %TEMP%, reads the copy
//! with Windows' own SQLite and removes the copy. Idle, that is a 48-byte read 12 times a second.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99)

use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::File;
use std::io::{ErrorKind, Read as _};
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

use beekeeper_core::notch::notifications::{
    Activation, Link, Toast, in_family, link, manifest_activator, parse_guid,
};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoTaskMemFree,
};
use windows::Win32::UI::Notifications::INotificationActivationCallback;
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::core::{GUID, HSTRING};
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use super::sqlite;
use crate::windows::{elevated, open_url};
use crate::windows_com::Com;

const DATABASE: &str = "wpndatabase.db";
const WAL: &str = "wpndatabase.db-wal";
const QUERY: &str = "select n.Id, n.ArrivalTime, ifnull(h.PrimaryId,''), cast(n.Payload as text) \
    from Notification n left join NotificationHandler h on h.RecordId = n.HandlerId \
    where n.Type = 'toast' order by n.ArrivalTime desc limit 50";
/// How often the WAL-index header is looked at, in ms (LiquidNotch's).
const LOOK_MS: u32 = 80;
/// Left to Windows after a change to finish writing, in ms (LiquidNotch batches for as long).
const SETTLE_MS: u32 = 15;
/// After this many failed reads in a row, the reason is told.
const TELL_AFTER: u32 = 3;
/// `System.AppUserModel.ToastActivatorCLSID`.
const ACTIVATOR: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
    pid: 26,
};

/// Reading Windows' notifications, until it is dropped.
pub struct Watcher {
    stop: Arc<OwnedHandle>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: the event lives while either holder of it does.
        unsafe { SetEvent(self.stop.as_raw_handle()) };
    }
}

/// Reads Windows' notifications on a thread of its own: `changed` is given all that Windows has, newest first, at the
/// start and after each change. Nothing of them is logged or stays on disk. `trouble` is told why they cannot be read,
/// once each time that goes on. None when the folder cannot be known or the thread cannot start.
pub fn watch(
    changed: impl FnMut(Vec<Toast>) + Send + 'static,
    trouble: impl FnMut(&str) + Send + 'static,
) -> Option<Watcher> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    watch_folder(
        local.join(r"Microsoft\Windows\Notifications"),
        changed,
        trouble,
    )
}

/// `watch`, of the database in `folder`.
pub fn watch_folder(
    folder: PathBuf,
    changed: impl FnMut(Vec<Toast>) + Send + 'static,
    trouble: impl FnMut(&str) + Send + 'static,
) -> Option<Watcher> {
    // SAFETY: an event of this process with no name; the pointers may be null.
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if event.is_null() {
        return None;
    }
    // SAFETY: the handle is new, and only this owns it.
    let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(event) });
    let until = Arc::clone(&stop);
    std::thread::Builder::new()
        .name("notifications".into())
        .spawn(move || {
            follow(&folder, &until, changed, trouble);
            forget_copies();
        })
        .ok()?;
    Some(Watcher { stop })
}

fn follow(
    folder: &Path,
    stop: &OwnedHandle,
    mut changed: impl FnMut(Vec<Toast>),
    mut trouble: impl FnMut(&str),
) {
    let changes = Changes::of(folder);
    let mut handles = vec![stop.as_raw_handle()];
    handles.extend(changes.as_ref().map(|changes| changes.0));
    let mut names = HashMap::new();
    let (mut read_at, mut wait, mut failures) = (None, 0, 0_u32);
    loop {
        let count = handles.len() as u32;
        // SAFETY: the handles stay open while `stop` and `changes` live.
        let woken = unsafe { WaitForMultipleObjects(count, handles.as_ptr(), 0, wait) };
        if woken == WAIT_OBJECT_0 + 1 {
            // SAFETY: as above. A folder that is gone is watched no longer.
            if unsafe { FindNextChangeNotification(handles[1]) } == 0 {
                handles.truncate(1);
            }
        } else if woken != WAIT_TIMEOUT {
            // Told to stop, or the wait failed.
            return;
        }
        wait = LOOK_MS;
        if read_at.as_ref() == Some(&stamp(folder)) {
            continue;
        }
        // Windows may still be writing.
        if stopped(stop, SETTLE_MS) {
            return;
        }
        let before = stamp(folder);
        match read(folder, &mut names) {
            Ok(toasts) if !stopped(stop, 0) => {
                changed(toasts);
                (read_at, failures) = (Some(before), 0);
            }
            Ok(_) => return,
            // Busy or gone: again later, less often while it goes on failing (32 s at most).
            Err(why) => {
                failures = (failures + 1).min(7);
                wait = 500 << (failures - 1);
                // Said once: a Windows whose database changed shape would else fail unnoticed.
                if failures == TELL_AFTER {
                    trouble(why);
                }
            }
        }
    }
}

/// Waits `ms` at most, and says whether it was told to stop meanwhile.
fn stopped(stop: &OwnedHandle, ms: u32) -> bool {
    // SAFETY: the event is open while `stop` lives.
    unsafe { WaitForSingleObject(stop.as_raw_handle(), ms) != WAIT_TIMEOUT }
}

/// The folder's change notification, closed when dropped.
struct Changes(HANDLE);

impl Changes {
    fn of(folder: &Path) -> Option<Self> {
        let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        let what =
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
        // SAFETY: the path ends with a zero and lives through the call.
        let changes = unsafe { FindFirstChangeNotificationW(path.as_ptr(), 0, what) };
        if changes == INVALID_HANDLE_VALUE {
            return None;
        }
        Some(Changes(changes))
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        // SAFETY: opened by `of`, and closed once.
        unsafe { FindCloseChangeNotification(self.0) };
    }
}

/// What changes when Windows writes: the WAL-index header, or the files' sizes and times where it cannot be read.
#[derive(PartialEq)]
enum Stamp {
    Index([u8; 48]),
    Files([Option<(u64, Option<SystemTime>)>; 2]),
}

fn stamp(folder: &Path) -> Stamp {
    let mut header = [0_u8; 48];
    let index = File::open(folder.join("wpndatabase.db-shm"))
        .and_then(|mut index| index.read_exact(&mut header));
    if index.is_ok() {
        return Stamp::Index(header);
    }
    Stamp::Files([DATABASE, WAL].map(|name| {
        std::fs::metadata(folder.join(name))
            .ok()
            .map(|file| (file.len(), file.modified().ok()))
    }))
}

/// All that Windows has, or why it cannot be read.
fn read(
    folder: &Path,
    names: &mut HashMap<String, Option<String>>,
) -> Result<Vec<Toast>, &'static str> {
    let copy = WorkingCopy::of(folder).ok_or("Windows' database could not be copied")?;
    let rows = sqlite::query(&copy.0.join(DATABASE), QUERY).ok_or(
        "Windows' database could not be read; Windows may keep notifications differently now",
    )?;
    let mut toasts: Vec<Toast> = rows.into_iter().filter_map(Toast::from_row).collect();
    // Asked at each read: Windows' switches may change meanwhile.
    let quiet = do_not_disturb() == Some(true);
    let mut silent = HashMap::new();
    for toast in &mut toasts {
        toast.app_name = names
            .entry(toast.app_id.clone())
            .or_insert_with(|| {
                display_name(&toast.app_id).or_else(|| registered_name(&toast.app_id))
            })
            .clone();
        toast.silent = quiet
            || *silent
                .entry(toast.app_id.clone())
                .or_insert_with(|| silenced(&toast.app_id));
    }
    Ok(toasts)
}

/// Windows' own switches in Settings > System > Notifications: all off, or this app's banners.
fn silenced(app_id: &str) -> bool {
    const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
    const PUSH: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";
    let app = format!(r"{SETTINGS}\{app_id}");
    registry_number(PUSH, "ToastEnabled") == Some(0)
        || registry_number(&app, "Enabled") == Some(0)
        || registry_number(&app, "ShowBanner") == Some(0)
}

/// Whether Windows' Do Not Disturb (Focus assist before Windows 11) is on, in any of its modes; None where that cannot
/// be told. Windows publishes it only as a WNF state, which no documented call reads.
pub fn do_not_disturb() -> Option<bool> {
    type Query = unsafe extern "system" fn(
        *const [u32; 2],
        *const c_void,
        *const c_void,
        *mut u32,
        *mut c_void,
        *mut u32,
    ) -> i32;
    // WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED: 0 off, 1 priority only, 2 alarms only.
    const QUIET_HOURS: [u32; 2] = [0xA3BF_1C75, 0x0D83_063E];
    static QUERY_STATE: OnceLock<Option<Query>> = OnceLock::new();
    let query = (*QUERY_STATE.get_or_init(|| {
        // SAFETY: ntdll is loaded in every process; the names end with a zero, and `Query` is the function's type.
        unsafe {
            let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
            let found = GetProcAddress(ntdll, c"NtQueryWnfStateData".as_ptr().cast())?;
            Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                Query,
            >(found))
        }
    }))?;
    let (mut changes, mut mode, mut size) = (0_u32, 0_u32, 4_u32);
    // SAFETY: `mode` holds the `size` bytes that may be written; the other pointers may be null.
    let status = unsafe {
        query(
            &QUIET_HOURS,
            std::ptr::null(),
            std::ptr::null(),
            &mut changes,
            (&raw mut mode).cast(),
            &mut size,
        )
    };
    // A state that was never set has no bytes: off.
    (status >= 0).then_some(size == 4 && mode != 0)
}

/// A DWORD of the current user's registry.
fn registry_number(key: &str, value: &str) -> Option<u32> {
    let (key, value) = (wide(key), wide(value));
    let mut number = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the names end with a zero; `number` holds the `size` bytes that may be written.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut number).cast(),
            &mut size,
        )
    };
    (read == 0).then_some(number)
}

const COPY: &str = "beekeeper-notifications";

/// Removes a copy that a crash left, also while notifications are off: no words of them stay on the disk.
pub fn forget_copies() {
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join(COPY));
}

/// A copy of the database in %TEMP%, removed when dropped, so the notifications' words do not stay there.
struct WorkingCopy(PathBuf);

impl WorkingCopy {
    fn of(folder: &Path) -> Option<Self> {
        let copy = WorkingCopy(std::env::temp_dir().join(COPY));
        // What a crash left. A folder that cannot be removed is not used: an old WAL in it would be read with the new
        // database.
        let _ = std::fs::remove_dir_all(&copy.0);
        std::fs::create_dir(&copy.0).ok()?;
        std::fs::copy(folder.join(DATABASE), copy.0.join(DATABASE)).ok()?;
        // A checkpointed database has no WAL. The -shm is not copied: SQLite builds its own from the WAL.
        match std::fs::copy(folder.join(WAL), copy.0.join(WAL)) {
            Err(error) if error.kind() != ErrorKind::NotFound => None,
            _ => Some(copy),
        }
    }
}

impl Drop for WorkingCopy {
    fn drop(&mut self) {
        // A scanner may hold a file for a moment: the words must not stay.
        for wait in [0, 50, 200] {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                break;
            }
        }
    }
}

/// The app's entry in the Start menu, by its AppUserModelId.
fn item(app_id: &str) -> Option<IShellItem2> {
    if app_id.is_empty() {
        return None;
    }
    let name = HSTRING::from(format!(r"shell:AppsFolder\{app_id}"));
    // SAFETY: the name lives through the call.
    unsafe { SHCreateItemFromParsingName(&name, None).ok() }
}

/// The app's name as the Start menu shows it.
fn display_name(app_id: &str) -> Option<String> {
    // For this look-up alone: a thread that waits on events must not keep an apartment that expects its messages pumped.
    let _com = Com::new(COINIT_APARTMENTTHREADED);
    let item = item(app_id)?;
    // SAFETY: the name that the shell allocates is copied, then freed once.
    let name = unsafe {
        let shown = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let name = shown.to_string();
        CoTaskMemFree(Some(shown.0 as *const c_void));
        name.ok()?
    };
    (!name.trim().is_empty()).then_some(name)
}

/// The name that an app without a Start menu entry registered for its toasts.
fn registered_name(app_id: &str) -> Option<String> {
    let key = format!(r"Software\Classes\AppUserModelId\{app_id}");
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .find_map(|hive| registry_string(hive, &key, "DisplayName"))
        // "@file,-123" names a resource; the id says more than that.
        .filter(|name| !name.starts_with('@') && !name.trim().is_empty())
}

/// Does what Windows does on a click, so that the message opens and not only the program: an address that only shows
/// something is opened, one of another kind only after `ask` says yes to it, never one that can run code; or the app's
/// notification activator is called with the toast's arguments; failing that, the app is opened. It blocks while the app
/// answers: call it off the notch's thread. False when nothing worked.
pub fn open(activation: &Activation, ask: &dyn Fn(&str) -> bool) -> bool {
    let _com = Com::new(COINIT_APARTMENTTHREADED);
    // SAFETY: no pointers. The click came to this process, which lets what it opens come to the front.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let done = if activation.protocol {
        match link(&activation.arguments) {
            Link::Open => open_url(&activation.arguments),
            // A no is an answer: nothing else is opened.
            Link::Ask => return !ask(&activation.arguments) || open_url(&activation.arguments),
            Link::Never => false,
        }
    } else {
        // Not while Beekeeper runs as administrator, as COM would then start the app so too: the app is opened as the
        // user instead.
        !elevated() && call_activator(&activation.app_id, &activation.arguments)
    };
    // At least the program, which comes to the front when it already runs.
    done || (item(&activation.app_id).is_some()
        && open_url(&format!(r"shell:AppsFolder\{}", activation.app_id)))
}

/// Calls the app's own notification activator with a toast's arguments, as Windows does on a click. False when the app
/// has none, or it did not take them.
pub fn call_activator(app_id: &str, arguments: &str) -> bool {
    let _com = Com::new(COINIT_APARTMENTTHREADED);
    let Some(class) = activator(app_id) else {
        return false;
    };
    let app = HSTRING::from(app_id);
    let arguments = HSTRING::from(arguments);
    // SAFETY: COM is on for this thread, and the strings live through the calls.
    unsafe {
        CoCreateInstance::<_, INotificationActivationCallback>(
            &GUID::from_u128(class),
            None,
            CLSCTX_LOCAL_SERVER,
        )
        .and_then(|callback| callback.Activate(&app, &arguments, &[]))
        .is_ok()
    }
}

/// The class of the app's notification activator: what it registered, what a Store app's manifest declares, or what its
/// Start menu entry carries.
fn activator(app_id: &str) -> Option<u128> {
    let registered = format!(r"Software\Classes\AppUserModelId\{app_id}");
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .find_map(|hive| parse_guid(&registry_string(hive, &registered, "CustomActivator")?))
        .or_else(|| declared(app_id))
        .or_else(|| {
            let item = item(app_id)?;
            // SAFETY: the key is read during the call only.
            let class = unsafe { item.GetCLSID(&ACTIVATOR) }.ok()?;
            Some(class.to_u128()).filter(|&class| class != 0)
        })
}

/// A Store app (WhatsApp, say) declares its activator in its package's manifest.
fn declared(app_id: &str) -> Option<u128> {
    const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    if !app_id.contains('!') {
        return None;
    }
    subkeys(HKEY_CURRENT_USER, PACKAGES)
        .iter()
        .filter(|package| in_family(app_id, package))
        .find_map(|package| {
            let key = format!(r"{PACKAGES}\{package}");
            let root = registry_string(HKEY_CURRENT_USER, &key, "PackageRootFolder")?;
            let manifest = std::fs::read_to_string(Path::new(&root).join("AppxManifest.xml"));
            manifest_activator(&manifest.ok()?)
        })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A text value of the registry, an expandable one expanded.
fn registry_string(hive: HKEY, key: &str, value: &str) -> Option<String> {
    let (key, value) = (wide(key), wide(value));
    let mut text = [0u16; 1024];
    let mut size = std::mem::size_of_val(&text) as u32;
    // SAFETY: the names end with a zero; `text` holds the `size` bytes that may be written.
    let read = unsafe {
        RegGetValueW(
            hive,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let end = text.iter().position(|&unit| unit == 0)?;
    (read == 0 && end > 0).then(|| String::from_utf16_lossy(&text[..end]))
}

/// The names of the keys under a key.
fn subkeys(hive: HKEY, key: &str) -> Vec<String> {
    let key = wide(key);
    let mut opened = std::ptr::null_mut();
    let mut names = Vec::new();
    // SAFETY: the key's name ends with a zero, and the key that is opened is closed below.
    if unsafe { RegOpenKeyExW(hive, key.as_ptr(), 0, KEY_READ, &mut opened) } != 0 {
        return names;
    }
    for index in 0.. {
        let mut name = [0u16; 256];
        let mut length = name.len() as u32;
        // SAFETY: `name` holds `length` characters; nothing else is asked for.
        let next = unsafe {
            RegEnumKeyExW(
                opened,
                index,
                name.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if next != 0 {
            break;
        }
        names.push(String::from_utf16_lossy(&name[..length as usize]));
    }
    // SAFETY: opened above.
    unsafe { RegCloseKey(opened) };
    names
}
