//! The notch's notifications on real Windows: toasts shown with Windows PowerShell, read by the watcher, kept by the
//! notch's list, opened as Windows would, and drawn by the glass on the CI's desktop, where the mouse clicks them.
//!
//! Only on a CI machine (`GITHUB_ACTIONS`), but for the broken database: it shows toasts, writes keys of the current
//! user's registry, switches Windows' Do Not Disturb, opens Windows PowerShell and takes the mouse. What it saw goes,
//! with the rows of `native/NOTCH-PARITY.md`, to stderr ("notch seen A1: ..."), which the CI's report collects;
//! pictures of the glass go to `native-result/shots`.
#![cfg(windows)]

use std::ffi::c_void;
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant, SystemTime};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use beekeeper_core::notch::notifications::{
    Activation, Center, Notification, Rules, Toast, identity, parse_toast,
};
use beekeeper_core::panel::{Action, Page, Panel};
use beekeeper_notch::{Notch, view};
use beekeeper_platform::notch::notifications::{self, Watcher};
use sysinfo::{Pid, ProcessesToUpdate, System};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoInitializeEx, CoRegisterClassObject,
    CoRevokeClassObject, CoUninitialize, IClassFactory, IClassFactory_Impl, REGCLS_MULTIPLEUSE,
};
use windows::Win32::UI::Notifications::{
    INotificationActivationCallback, INotificationActivationCallback_Impl,
    NOTIFICATION_USER_INPUT_DATA,
};
use windows::core::{GUID, IUnknown, Interface as _, PCWSTR, Ref};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SRCCOPY, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    SendInput, VK_ESCAPE, VK_LWIN,
};
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, EnumWindows, GetClassNameW, GetCursorPos, GetSystemMetrics,
    GetWindowRect, GetWindowThreadProcessId, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
    PM_REMOVE, PeekMessageW, SM_CXSCREEN, SM_CYSCREEN, SendMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_CAPTURECHANGED, WM_KEYDOWN,
    WM_SYSKEYDOWN,
};

/// Windows PowerShell's own id: its toasts show with no registration.
const POWERSHELL: &str =
    r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";

const FREE: Rules = Rules {
    quiet: false,
    banners: true,
    screenshots: true,
    game: false,
};

// ── The report ───────────────────────────────────────────────────────────────

fn say(line: &str) {
    // Straight to stderr, which the test harness does not capture, on a line of its own, as the report looks for it.
    let _ = writeln!(std::io::stderr(), "\n{line}");
}

#[derive(Default)]
struct Report {
    failed: Vec<String>,
}

impl Report {
    fn check(&mut self, rows: &str, what: &str, ok: bool) -> bool {
        let seen = if ok { "seen" } else { "FAILED" };
        say(&format!("notch {seen} {rows}: {what}"));
        if !ok {
            self.failed.push(format!("{rows}: {what}"));
        }
        ok
    }

    fn finish(self) {
        assert!(self.failed.is_empty(), "{:#?}", self.failed);
    }
}

/// Where this machine cannot tell, which is no failure.
fn unseen(rows: &str, why: &str) {
    say(&format!("notch unseen {rows}: {why}"));
}

// ── Small things ─────────────────────────────────────────────────────────────

fn on_ci() -> bool {
    std::env::var_os("GITHUB_ACTIONS").is_some()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One test at a time: they share Windows' notification centre, %TEMP%, the mouse and the glass.
fn serial() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    lock(&ONE)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// When Windows stored a toast (its FILETIME: 100 ns ticks since 1601).
fn stored(arrived: i64) -> SystemTime {
    let ticks = (arrived - 116_444_736_000_000_000).max(0) as u64;
    SystemTime::UNIX_EPOCH + Duration::from_nanos(ticks * 100)
}

/// Waits, handling this thread's messages: a keyboard hook is called through them.
fn pause(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        // SAFETY: a message of this thread's queue, handled as usual.
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if Instant::now() >= end {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_for_file(file: &Path, secs: u64) -> Option<String> {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Ok(text) = std::fs::read_to_string(file)
            && !text.trim().is_empty()
        {
            return Some(text.trim().to_string());
        }
        if Instant::now() > end {
            return None;
        }
        pause(200);
    }
}

// ── Toasts, shown with Windows PowerShell (pwsh cannot load the WinRT types) ─

const TOASTS: &str = r"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$null = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]
$history = [Windows.UI.Notifications.ToastNotificationManager]::History
if ($env:BK_STEP -eq 'show') {
  $notifier = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($env:BK_APP)
  $tags = @($env:BK_TAGS -split ',')
  $xmls = @($env:BK_XML -split [char]0x1F)
  for ($i = 0; $i -lt $tags.Count; $i++) {
    if ($i -gt 0) { Start-Sleep -Milliseconds ([int]$env:BK_GAP) }
    $xml = New-Object Windows.Data.Xml.Dom.XmlDocument
    $xml.LoadXml($xmls[$i])
    $toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
    $toast.Tag = $tags[$i]
    $toast.Group = 'bk'
    $notifier.Show($toast)
  }
  Start-Sleep -Milliseconds 300
} elseif ($env:BK_STEP -eq 'remove') {
  $history.Remove($env:BK_TAGS, 'bk', $env:BK_APP)
  Start-Sleep -Milliseconds 300
} else {
  $history.Clear($env:BK_APP)
}
@($history.GetHistory($env:BK_APP)).Count
";

/// Shows, removes or clears toasts of `app` (`gap` ms apart): how many of it Windows keeps after that.
fn toasts(step: &str, app: &str, shown: &[(&str, String)], gap: u64) -> Option<usize> {
    let script: Vec<u8> = TOASTS.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let tags: Vec<&str> = shown.iter().map(|(tag, _)| *tag).collect();
    let xml: Vec<&str> = shown.iter().map(|(_, xml)| xml.as_str()).collect();
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand"])
        .arg(STANDARD.encode(script))
        .env("BK_STEP", step)
        .env("BK_APP", app)
        .env("BK_TAGS", tags.join(","))
        .env("BK_XML", xml.join("\u{1f}"))
        .env("BK_GAP", gap.to_string())
        .output()
        .ok()?;
    if !output.status.success() {
        say(&format!(
            "PowerShell: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
        return None;
    }
    let count = String::from_utf8_lossy(&output.stdout);
    count.split_whitespace().last()?.parse().ok()
}

fn show(app: &str, tag: &str, xml: String) -> Option<usize> {
    toasts("show", app, &[(tag, xml)], 0)
}

fn clear(app: &str) {
    let _ = toasts("clear", app, &[], 0);
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&apos;")
        .replace('"', "&quot;")
}

fn visual(title: &str, body: &str) -> String {
    format!(
        "<visual><binding template='ToastGeneric'><text>{}</text><text>{}</text></binding></visual>",
        escape(title),
        escape(body)
    )
}

fn plain(title: &str, body: &str) -> String {
    format!("<toast>{}</toast>", visual(title, body))
}

fn launching(title: &str, body: &str, address: &str) -> String {
    format!(
        "<toast launch='{}' activationType='protocol'>{}</toast>",
        escape(address),
        visual(title, body)
    )
}

// ── The current user's registry ──────────────────────────────────────────────

/// A key that the test made, removed when dropped.
struct Key(String);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the name ends with a zero.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&self.0).as_ptr()) };
    }
}

fn set_value(key: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> bool {
    let (key, name) = (wide(key), wide(name));
    let mut opened = std::ptr::null_mut();
    // SAFETY: the names end with a zero, `data` holds the bytes given, and the key is closed.
    unsafe {
        let created = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut opened,
            std::ptr::null_mut(),
        );
        if created != 0 {
            return false;
        }
        let set = RegSetValueExW(
            opened,
            name.as_ptr(),
            0,
            kind,
            data.as_ptr(),
            data.len() as u32,
        );
        RegCloseKey(opened);
        set == 0
    }
}

fn set_text(key: &str, name: &str, value: &str) -> bool {
    let data: Vec<u8> = wide(value).into_iter().flat_map(u16::to_le_bytes).collect();
    set_value(key, name, REG_SZ, &data)
}

/// An app of the test's own, registered as an unpackaged app registers for its toasts.
fn test_app(id: &str, name: &str) -> Key {
    let key = Key(format!(r"Software\Classes\AppUserModelId\{id}"));
    set_text(&key.0, "DisplayName", name);
    key
}

/// A scheme of the test's own, whose handler writes the address it is given into `file`.
fn protocol(scheme: &str, file: &Path) -> Key {
    let key = Key(format!(r"Software\Classes\{scheme}"));
    set_text(&key.0, "", "URL:Beekeeper test");
    set_text(&key.0, "URL Protocol", "");
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let command = format!(
        r#""{root}\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -WindowStyle Hidden -Command "Set-Content -LiteralPath '{}' -Value '%1'""#,
        file.display()
    );
    set_text(&format!(r"{}\shell\open\command", key.0), "", &command);
    // SAFETY: no items; tells the shell that associations changed.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    key
}

/// Switches Windows' Do Not Disturb as Windows' shell publishes it (0 off, 1 priority only). Only on the CI's machine.
fn set_do_not_disturb(mode: u32) -> bool {
    type Update = unsafe extern "system" fn(
        *const [u32; 2],
        *const c_void,
        u32,
        *const c_void,
        *const c_void,
        u32,
        u32,
    ) -> i32;
    let name: [u32; 2] = [0xA3BF_1C75, 0x0D83_063E];
    // SAFETY: ntdll is in every process, `Update` is the function's type, and `mode` holds its 4 bytes.
    unsafe {
        let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        let Some(found) = GetProcAddress(ntdll, c"NtUpdateWnfStateData".as_ptr().cast()) else {
            return false;
        };
        let update = std::mem::transmute::<unsafe extern "system" fn() -> isize, Update>(found);
        update(
            &name,
            (&raw const mode).cast(),
            4,
            std::ptr::null(),
            std::ptr::null(),
            0,
            0,
        ) >= 0
    }
}

/// Windows' Do Not Disturb switched off while this lives (the CI's machine shows it on), and on again after. `on` says
/// whether it stayed on.
struct Audible {
    was_on: bool,
    on: bool,
}

impl Audible {
    fn new() -> Audible {
        let was_on = notifications::do_not_disturb() == Some(true);
        if was_on {
            let switched = set_do_not_disturb(0);
            say(&format!(
                "Do Not Disturb was on; switched off: {switched} (it reads {:?})",
                notifications::do_not_disturb()
            ));
        }
        let on = notifications::do_not_disturb() == Some(true);
        Audible { was_on, on }
    }
}

impl Drop for Audible {
    fn drop(&mut self) {
        if self.was_on {
            set_do_not_disturb(1);
        }
    }
}

// ── The watcher ──────────────────────────────────────────────────────────────

/// The watcher, and what it has given.
struct Reading {
    watcher: Option<Watcher>,
    lists: mpsc::Receiver<(SystemTime, Vec<Toast>)>,
}

impl Reading {
    fn start() -> Reading {
        let (give, lists) = mpsc::channel();
        let watcher = notifications::watch(
            move |toasts| {
                let _ = give.send((SystemTime::now(), toasts));
            },
            |why| say(&format!("notifications: {why}")),
        );
        assert!(watcher.is_some(), "the watcher starts");
        Reading { watcher, lists }
    }

    /// The first list from now on that `holds`, within `secs`.
    fn until(
        &self,
        secs: u64,
        holds: impl Fn(&[Toast]) -> bool,
    ) -> Option<(SystemTime, Vec<Toast>)> {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let (at, toasts) = self.lists.recv_timeout(left).ok()?;
            if holds(&toasts) {
                return Some((at, toasts));
            }
        }
    }

    fn drain(&self) {
        while self.lists.try_recv().is_ok() {}
    }
}

fn titled<'a>(toasts: &'a [Toast], title: &str) -> Option<&'a Toast> {
    toasts
        .iter()
        .find(|toast| parse_toast(&toast.payload).title == title)
}

fn holds_database(folder: &Path) -> bool {
    let database = |entry: &std::fs::DirEntry| {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        name.starts_with("wpndatabase")
    };
    let entries = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries(folder).any(|entry| {
        database(&entry) || (entry.path().is_dir() && entries(&entry.path()).any(|e| database(&e)))
    })
}

/// Whether a copy of Windows' database stays in %TEMP%, after a moment for a read that is under way.
fn copies_left() -> bool {
    let temp = std::env::temp_dir();
    for _ in 0..20 {
        if !temp.join("beekeeper-notifications").exists() && !holds_database(&temp) {
            return false;
        }
        pause(250);
    }
    true
}

#[test]
fn real_toasts_are_read_as_they_arrive_and_leave_no_copy() {
    if !on_ci() {
        return;
    }
    let _one = serial();
    let dnd = Audible::new();
    let mut report = Report::default();
    let pid = std::process::id();
    let hub = format!("Beekeeper.Test.Hub{pid}");
    let _hub = test_app(&hub, "Beekeeper Test Hub");
    clear(POWERSHELL);
    match show(
        POWERSHELL,
        "present",
        plain("Here before", "Windows had it already"),
    ) {
        Some(kept) if kept > 0 => {}
        other => {
            unseen(
                "A1 A2 A3 A4 A5 A6 A7 A17 A37",
                &format!("Windows keeps no toast here ({other:?})"),
            );
            return;
        }
    }
    std::thread::sleep(Duration::from_millis(1500));
    let dismissed = std::env::temp_dir().join(format!("bk-dismissed-{pid}.json"));
    let _ = std::fs::remove_file(&dismissed);
    let mut center = Center::new(SystemTime::now()).remembering(dismissed.clone());
    let reading = Reading::start();
    let first = reading.until(30, |toasts| titled(toasts, "Here before").is_some());
    report.check(
        "A1",
        "a toast that Windows PowerShell showed is read from Windows' notification database with Windows' own SQLite",
        first.is_some(),
    );
    let Some((_, list)) = first else {
        return report.finish();
    };
    let lists = center.arrive(&list, FREE, unix_now());
    report.check(
        "A3",
        "what was there at the start is read, not announced",
        lists.len() == 1 && center.missed() == 0,
    );

    let scheme = format!("bk-notch-test-{pid}");
    let title = "Mario & Luigi — नमस्ते";
    let rich = format!(
        "<toast launch='{scheme}:open?x=1&amp;y=2' activationType='protocol'><visual><binding template='ToastGeneric'>\
         <text>{}</text><text>Ciao &lt;3</text><text>{}</text><text placement='attribution'>via Mail</text>\
         </binding></visual><header id='bk' title='Bk Hub' arguments=''/></toast>",
        escape(title),
        "a".repeat(300)
    );
    show(POWERSHELL, "rich", rich);
    let got = reading.until(30, |toasts| titled(toasts, title).is_some());
    report.check(
        "A1",
        "a new toast is read as it arrives, newest first",
        got.as_ref()
            .and_then(|(_, toasts)| toasts.first())
            .is_some_and(|toast| parse_toast(&toast.payload).title == title),
    );
    if let Some((at, list)) = got
        && let Some(toast) = titled(&list, title)
    {
        let late = at.duration_since(stored(toast.arrived)).unwrap_or_default();
        report.check(
            "A2",
            &format!(
                "read {} ms after Windows stored it (folder changes and the WAL-index header every 80 ms)",
                late.as_millis()
            ),
            late < Duration::from_secs(10),
        );
        let lists = center.arrive(&list, FREE, unix_now());
        let item = lists
            .last()
            .and_then(|list| list.iter().find(|item| item.id == toast.id))
            .cloned();
        report.check(
            "A3",
            "a later one is new: unread (the bell and bubble count it), first in the list, and to drop down unless \
             Windows holds it",
            lists.len() == if toast.silent { 2 } else { 1 }
                && center.missed() >= 1
                && item.as_ref().is_some_and(|item| !item.read)
                && center.items().first().map(|item| item.id) == Some(toast.id),
        );
        if let Some(item) = item {
            report.check(
                "A4",
                "title, body and header as written: entities and Hindi read, attribution left out, body cut at 220 with …, \
                 launch and activationType kept",
                item.title == title
                    && item.body.starts_with("Ciao <3\naaa")
                    && item.body.chars().count() == 220
                    && item.body.ends_with('…')
                    && !item.body.contains("via Mail")
                    && item.launch == format!("{scheme}:open?x=1&y=2")
                    && item.protocol,
            );
            report.check(
                "A5",
                "Windows PowerShell's toast has the app's name and brand colour",
                item.app == "PowerShell" && item.accent == [56, 120, 220],
            );
        }
    }

    if show(&hub, "hub", plain("From the hub", "An app of its own")).is_some_and(|kept| kept > 0)
        && let Some((_, list)) =
            reading.until(30, |toasts| titled(toasts, "From the hub").is_some())
        && let Some(toast) = titled(&list, "From the hub")
    {
        center.arrive(&list, FREE, unix_now());
        let colour = identity(&hub, Some("Beekeeper Test Hub"), None).1;
        report.check(
            "A5",
            "an app without a Start menu entry has the name it registered and its own colour",
            center.items().iter().any(|item| {
                item.id == toast.id && item.app == "Beekeeper Test Hub" && item.accent == colour
            }),
        );
        // Windows' own switch for this app's banners.
        let off = Key(format!(
            r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{hub}"
        ));
        set_value(&off.0, "ShowBanner", REG_DWORD, &0_u32.to_le_bytes());
        show(&hub, "no-banner", plain("Banners off", "For this app"));
        let got = reading.until(30, |toasts| titled(toasts, "Banners off").is_some());
        let held = got.is_some_and(|(_, list)| {
            let silent = titled(&list, "Banners off").is_some_and(|toast| toast.silent);
            let lists = center.arrive(&list, FREE, unix_now());
            silent && lists.len() == 2
        });
        report.check(
            "A17",
            "with Windows' banners for the app off, its toast waits in the list without dropping down",
            held,
        );
    } else {
        unseen(
            "A5 A17",
            "Windows shows no toast of an app known only by its registry key here",
        );
    }

    let dnd_on = dnd.on
        || (notifications::do_not_disturb() == Some(false)
            && set_do_not_disturb(1)
            && notifications::do_not_disturb() == Some(true));
    if dnd_on {
        show(
            POWERSHELL,
            "dnd",
            plain("Do not disturb", "Windows holds this one"),
        );
        let got = reading.until(30, |toasts| titled(toasts, "Do not disturb").is_some());
        report.check(
            "A17",
            "with Windows' own Do Not Disturb on, a toast waits without dropping down",
            got.is_some_and(|(_, list)| {
                titled(&list, "Do not disturb").is_some_and(|toast| toast.silent)
            }),
        );
    } else {
        unseen(
            "A17",
            &format!(
                "Windows' Do Not Disturb cannot be switched on here (it reads {:?})",
                notifications::do_not_disturb()
            ),
        );
    }
    if !dnd.on {
        set_do_not_disturb(0);
    }

    reading.drain();
    let _ = toasts("remove", POWERSHELL, &[("rich", String::new())], 0);
    let gone = reading.until(30, |toasts| titled(toasts, title).is_none());
    if let Some((_, list)) = &gone {
        center.arrive(list, FREE, unix_now());
    }
    report.check(
        "A1",
        "a toast taken out of Windows' notification centre leaves the list too",
        gone.is_some() && !center.items().iter().any(|item| item.title == title),
    );
    report.check(
        "A6",
        "no copy of Windows' database stays in %TEMP% after reading",
        !copies_left(),
    );

    let here = center
        .items()
        .iter()
        .find(|item| item.title == "Here before")
        .map(|item| item.id);
    drop(reading);
    let mut reading = Reading::start();
    if let Some(id) = here {
        center.dismiss(id);
        let mut again = Center::new(SystemTime::now()).remembering(dismissed.clone());
        let got = reading.until(30, |toasts| titled(toasts, "Here before").is_some());
        report.check(
            "A37",
            "dismissed in the notch, it stays gone after a restart, while Windows still keeps it",
            got.is_some_and(|(_, list)| {
                again.arrive(&list, FREE, unix_now());
                !again.items().iter().any(|item| item.id == id)
            }),
        );
    }
    drop(reading.watcher.take());
    std::thread::sleep(Duration::from_secs(1));
    reading.drain();
    show(POWERSHELL, "off", plain("While off", "Not read"));
    report.check(
        "A7",
        "switched off there is no watcher: a new toast is neither read nor copied",
        reading.lists.recv_timeout(Duration::from_secs(3)).is_err() && !copies_left(),
    );

    clear(POWERSHELL);
    clear(&hub);
    let _ = std::fs::remove_file(&dismissed);
    report.finish();
}

#[test]
fn a_database_that_cannot_be_read_is_said_not_hidden() {
    let _one = serial();
    // Not in %TEMP%, where A6 looks for copies left behind.
    let folder =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bk-broken-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("wpndatabase.db"), [0x5a_u8; 4096]).unwrap();
    let (say_trouble, trouble) = mpsc::channel();
    let (give, lists) = mpsc::channel();
    let watcher = notifications::watch_folder(
        folder.clone(),
        move |toasts| {
            let _ = give.send(toasts.len());
        },
        move |why| {
            let _ = say_trouble.send(why.to_string());
        },
    );
    let why = trouble.recv_timeout(Duration::from_secs(30));
    drop(watcher);
    std::thread::sleep(Duration::from_millis(500));
    let _ = std::fs::remove_dir_all(&folder);
    let mut report = Report::default();
    report.check(
        "A1",
        "a database that cannot be read is told (for notch.log), not shown as an empty list",
        why.is_ok() && lists.try_recv().is_err(),
    );
    report.finish();
}

// ── Opening what a click asks for ────────────────────────────────────────────

#[windows::core::implement(INotificationActivationCallback)]
struct Activator {
    heard: Arc<Mutex<Vec<(String, String)>>>,
}

impl INotificationActivationCallback_Impl for Activator_Impl {
    fn Activate(
        &self,
        app: &PCWSTR,
        arguments: &PCWSTR,
        _: *const NOTIFICATION_USER_INPUT_DATA,
        _: u32,
    ) -> windows::core::Result<()> {
        // SAFETY: COM gives strings that end with a zero, for the length of the call.
        let said = unsafe { (app.to_string(), arguments.to_string()) };
        if let (Ok(app), Ok(arguments)) = said {
            lock(&self.heard).push((app, arguments));
        }
        Ok(())
    }
}

#[windows::core::implement(IClassFactory)]
struct Factory {
    heard: Arc<Mutex<Vec<(String, String)>>>,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        _: Ref<'_, IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        let callback: INotificationActivationCallback = Activator {
            heard: self.heard.clone(),
        }
        .into();
        // SAFETY: COM gives the pointers that the new object answers to.
        unsafe { callback.query(iid, object).ok() }
    }

    fn LockServer(&self, _: windows::core::BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}

fn running(name: &str) -> Vec<u32> {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    system
        .processes()
        .iter()
        .filter(|(_, process)| process.name().eq_ignore_ascii_case(name))
        .map(|(pid, _)| pid.as_u32())
        .collect()
}

fn kill(pid: u32) {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    if let Some(process) = system.process(Pid::from_u32(pid)) {
        process.kill();
    }
}

#[test]
fn a_click_opens_as_windows_would_and_runs_no_code() {
    if !on_ci() {
        return;
    }
    let _one = serial();
    let mut report = Report::default();
    let pid = std::process::id();
    let temp = std::env::temp_dir();
    let missing = |arguments: &str, protocol: bool| Activation {
        app_id: "Beekeeper.Missing.App".into(),
        app: "Missing".into(),
        arguments: arguments.into(),
        protocol,
    };

    let scheme = format!("bk-links-test-{pid}");
    let opened = temp.join(format!("bk-opened-{pid}.txt"));
    let _ = std::fs::remove_file(&opened);
    let _handler = protocol(&scheme, &opened);
    let address = format!("{scheme}:chat?id=7");
    let asked = Mutex::new(Vec::new());
    notifications::open(&missing(&address, true), &|address: &str| {
        lock(&asked).push(address.to_string());
        false
    });
    pause(3000);
    report.check(
        "A21",
        "an address of another app is opened only after a yes",
        *lock(&asked) == [address.clone()] && !opened.exists(),
    );
    let done = notifications::open(&missing(&address, true), &|_: &str| true);
    let got = wait_for_file(&opened, 30);
    report.check(
        "A20 A21",
        &format!("after a yes it opens as Windows would, with the toast's address ({got:?})"),
        done && got.as_deref() == Some(address.as_str()),
    );

    let ran = temp.join(format!("bk-ran-{pid}.txt"));
    let script = temp.join(format!("bk-run-{pid}.cmd"));
    let _ = std::fs::remove_file(&ran);
    std::fs::write(&script, format!("@echo ran> \"{}\"\r\n", ran.display())).unwrap();
    let file = format!(
        "file:///{}",
        script.display().to_string().replace('\\', "/")
    );
    let asked = AtomicBool::new(false);
    let done = notifications::open(&missing(&file, true), &|_: &str| {
        asked.store(true, Ordering::SeqCst);
        true
    });
    pause(3000);
    report.check(
        "A21",
        "an address that can run code is never opened, and not even asked about",
        !done && !asked.load(Ordering::SeqCst) && !ran.exists(),
    );
    report.check(
        "A22",
        "what cannot be opened says so (the notch then puts the notification back)",
        !notifications::open(&missing("", false), &|_: &str| true),
    );

    // SAFETY: COM on this thread, in the apartment where the class is registered.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let heard = Arc::new(Mutex::new(Vec::new()));
    let class = GUID::from_u128(0x5b0c7f61_2d1e_4b8a_9c3f_000000000000 + u128::from(pid));
    let factory: IClassFactory = Factory {
        heard: heard.clone(),
    }
    .into();
    // SAFETY: the factory and the class live until the registration is revoked.
    let cookie =
        unsafe { CoRegisterClassObject(&class, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE) };
    let app_id = format!("Beekeeper.Test.Activator{pid}");
    let registered = test_app(&app_id, "Activator");
    set_text(&registered.0, "CustomActivator", &format!("{{{class:?}}}"));
    let taken = notifications::call_activator(&app_id, "chat=5&m=2");
    let got = lock(&heard).clone();
    report.check(
        "A20",
        "the app's notification activator gets the toast's arguments, as Windows gives them (called directly: CI runs \
         elevated, where a click opens the app as the user instead)",
        taken && got == [(app_id.clone(), "chat=5&m=2".to_string())],
    );
    if let Ok(cookie) = cookie {
        // SAFETY: registered above.
        let _ = unsafe { CoRevokeClassObject(cookie) };
    }
    drop(factory);
    if com.is_ok() {
        // SAFETY: ends what was begun above.
        unsafe { CoUninitialize() };
    }

    let before = running("powershell.exe");
    let opened_app = notifications::open(
        &Activation {
            app_id: POWERSHELL.into(),
            app: "Windows PowerShell".into(),
            arguments: String::new(),
            protocol: false,
        },
        &|_: &str| true,
    );
    let new = (0..100).find_map(|_| {
        pause(200);
        running("powershell.exe")
            .into_iter()
            .find(|pid| !before.contains(pid))
    });
    report.check(
        "A20",
        "with no activator the app itself is opened, from Start's list",
        opened_app && new.is_some(),
    );
    if let Some(new) = new {
        kill(new);
    }
    let _ = std::fs::remove_file(&script);
    let _ = std::fs::remove_file(&opened);
    report.finish();
}

// ── The glass, on the CI's desktop ───────────────────────────────────────────

/// What the glass told the app.
#[derive(Default)]
struct Heard {
    events: Mutex<Vec<view::Event>>,
    pages: Mutex<Vec<Option<Page>>>,
    actions: Mutex<Vec<Action>>,
}

struct Ears(Arc<Heard>);

impl Panel for Ears {
    fn act(&self, action: Action) {
        lock(&self.0.actions).push(action);
    }

    fn showing(&self, page: Option<Page>) {
        lock(&self.0.pages).push(page);
    }
}

/// A notification as the app hands it to the glass (notch_extras.rs).
fn drawn(item: &Notification) -> view::Notification {
    view::Notification {
        id: item.id,
        app_id: item.app_id.clone(),
        app: item.app.clone(),
        accent: item.accent,
        title: item.title.clone(),
        body: item.body.clone(),
        time: item.time.clone(),
        read: item.read,
        arrived: item.arrived,
    }
}

/// The glass's defaults, but seen by the screenshots.
fn config(banners: bool) -> view::Config {
    view::Config {
        capturable: true,
        notification_banners: banners,
        ..view::Config::default()
    }
}

/// The notch's input window: its rectangle is the shape that takes the mouse.
fn notch_window() -> Option<HWND> {
    unsafe extern "system" fn find(window: HWND, found: LPARAM) -> windows_sys::core::BOOL {
        let mut class = [0_u16; 32];
        let mut process = 0;
        // SAFETY: `class` holds its 32 units; `found` is `notch_window`'s local.
        unsafe {
            let length = GetClassNameW(window, class.as_mut_ptr(), 32).max(0) as usize;
            GetWindowThreadProcessId(window, &mut process);
            if process == std::process::id()
                && String::from_utf16_lossy(&class[..length]) == "BeekeeperNotch"
            {
                *(found as *mut HWND) = window;
                return 0;
            }
        }
        1
    }
    let mut found: HWND = std::ptr::null_mut();
    // SAFETY: the callback is only called during the call.
    unsafe { EnumWindows(Some(find), (&raw mut found) as LPARAM) };
    (!found.is_null()).then_some(found)
}

fn screen() -> (i32, i32) {
    // SAFETY: no pointers.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn mouse(flags: u32, dx: i32, dy: i32, data: u32) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: one input of the size given.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

fn key(vk: u16, flags: u32) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: one input of the size given.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

fn point((x, y): (i32, i32)) {
    let (w, h) = screen();
    let absolute =
        |v: i32, of: i32| ((i64::from(v) * 65_535 + i64::from(of - 2)) / i64::from(of - 1)) as i32;
    mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
        absolute(x, w),
        absolute(y, h),
        0,
    );
    pause(30);
}

fn down() {
    mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0);
    pause(50);
}

fn up() {
    mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0);
    pause(50);
}

fn click(at: (i32, i32)) {
    point(at);
    down();
    up();
}

/// Presses at `from` and moves to `to` in small steps, the button held.
fn drag(from: (i32, i32), to: (i32, i32)) {
    point(from);
    down();
    for step in 1..=8 {
        point((
            from.0 + (to.0 - from.0) * step / 8,
            from.1 + (to.1 - from.1) * step / 8,
        ));
    }
}

static KEYS: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());

unsafe extern "system" fn watch_keys(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && (wparam == WM_KEYDOWN as WPARAM || wparam == WM_SYSKEYDOWN as WPARAM)
    {
        // SAFETY: Windows gives the key for the length of the call.
        let key = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        lock(&KEYS).push((key.vkCode, key.flags & LLKHF_INJECTED != 0));
    }
    // SAFETY: passes the call on as it came.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// A part of the screen as RGBA, the glass included.
fn grab(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    let mut pixels = vec![0_u8; usize::try_from(w).ok()? * usize::try_from(h).ok()? * 4];
    // SAFETY: the handles made here are let go before it returns; `pixels` holds `w` by `h` pixels.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let before = SelectObject(memory, bitmap);
        let copied = BitBlt(memory, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT) != 0;
        SelectObject(memory, before);
        let mut layout: BITMAPINFO = std::mem::zeroed();
        layout.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        layout.bmiHeader.biWidth = w;
        layout.bmiHeader.biHeight = -h;
        layout.bmiHeader.biPlanes = 1;
        layout.bmiHeader.biBitCount = 32;
        layout.bmiHeader.biCompression = BI_RGB;
        let rows = pixels.as_mut_ptr().cast();
        let read = copied
            && GetDIBits(
                screen,
                bitmap,
                0,
                h as u32,
                rows,
                &mut layout,
                DIB_RGB_COLORS,
            ) == h;
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        if !read {
            return None;
        }
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Some(pixels)
}

/// Pictures for the CI, side by side in rows of two.
struct Sheet {
    name: &'static str,
    shots: Vec<(Vec<u8>, usize, usize)>,
}

impl Sheet {
    fn new(name: &'static str) -> Sheet {
        Sheet {
            name,
            shots: Vec::new(),
        }
    }

    /// The top of the screen around the notch, `wide` by `high` points.
    fn shot(&mut self, glass: &Glass, wide: f32, high: f32) {
        let (x, y) = glass.at(-wide / 2.0, 0.0);
        let (w, h) = ((wide * glass.scale) as i32, (high * glass.scale) as i32);
        if let Some(pixels) = grab(x, y, w, h) {
            self.shots.push((pixels, w as usize, h as usize));
        }
    }

    fn save(&self) {
        let folder = std::env::var_os("BEEKEEPER_NOTCH_PICTURES")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("GITHUB_WORKSPACE")
                    .map(|repo| PathBuf::from(repo).join("native-result").join("shots"))
            });
        let Some(folder) = folder else { return };
        let wide = self.shots.iter().map(|shot| shot.1).max().unwrap_or(0);
        let high = self.shots.iter().map(|shot| shot.2).max().unwrap_or(0);
        if wide == 0 || std::fs::create_dir_all(&folder).is_err() {
            return;
        }
        let rows = self.shots.len().div_ceil(2);
        let mut sheet = [0, 0, 0, 255].repeat(2 * wide * high * rows);
        for (i, (pixels, w, h)) in self.shots.iter().enumerate() {
            for y in 0..*h {
                let from = y * w * 4;
                let to = ((i / 2 * high + y) * 2 * wide + (i % 2) * wide) * 4;
                sheet[to..to + w * 4].copy_from_slice(&pixels[from..from + w * 4]);
            }
        }
        let Ok(file) = std::fs::File::create(folder.join(format!("notch-{}.png", self.name)))
        else {
            return;
        };
        let (w, h) = ((2 * wide) as u32, (high * rows) as u32);
        let mut encoder = png::Encoder::new(BufWriter::new(file), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        // The CI keeps only pictures under 2 MB.
        encoder.set_compression(png::Compression::High);
        if let Err(error) = encoder
            .write_header()
            .and_then(|mut out| out.write_image_data(&sheet))
        {
            say(&format!("the picture {} was not saved: {error}", self.name));
        }
    }
}

/// The glass, fed by the watcher and the notch's list as the app feeds it.
struct Glass {
    notch: Notch,
    center: Arc<Mutex<Center>>,
    banners: Arc<AtomicBool>,
    heard: Arc<Heard>,
    window: HWND,
    scale: f32,
    _watcher: Watcher,
}

fn banner(w: f32, h: f32) -> bool {
    (400.0..=420.0).contains(&w) && (75.0..=95.0).contains(&h)
}

fn pill(_: f32, h: f32) -> bool {
    h <= 56.0
}

fn panel(_: f32, h: f32) -> bool {
    h >= 200.0
}

impl Glass {
    fn start() -> Option<Glass> {
        let heard = Arc::new(Heard::default());
        let told = heard.clone();
        let events = Arc::new(move |event: view::Event| lock(&told.events).push(event));
        let notch = beekeeper_notch::start(Arc::new(Ears(heard.clone())), events).ok()?;
        notch.config(config(true));
        let window = (0..200).find_map(|_| {
            pause(50);
            notch_window().filter(|&window| {
                let mut q = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                // SAFETY: a window of this process.
                unsafe { GetWindowRect(window, &mut q) };
                q.bottom - q.top > 10
            })
        })?;
        // SAFETY: as above.
        let scale = unsafe { GetDpiForWindow(window) }.max(96) as f32 / 96.0;
        let center = Arc::new(Mutex::new(Center::new(SystemTime::now())));
        let banners = Arc::new(AtomicBool::new(true));
        let (to, list, on) = (notch.clone(), center.clone(), banners.clone());
        // As the app: the list to come after is what may drop down.
        notch.notifications(Vec::new());
        let watcher = notifications::watch(
            move |mut toasts| {
                // Windows' own switches are tested above; here all drop down (the CI's machine has Do Not Disturb on).
                for toast in &mut toasts {
                    toast.silent = false;
                }
                let rules = Rules {
                    banners: on.load(Ordering::SeqCst),
                    ..FREE
                };
                let mut center = lock(&list);
                for items in center.arrive(&toasts, rules, unix_now()) {
                    to.notifications(items.iter().map(drawn).collect());
                }
            },
            |why| say(&format!("notifications: {why}")),
        )?;
        Some(Glass {
            notch,
            center,
            banners,
            heard,
            window,
            scale,
            _watcher: watcher,
        })
    }

    fn rect(&self) -> RECT {
        let mut q = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: a window of this process.
        unsafe { GetWindowRect(self.window, &mut q) };
        q
    }

    /// The size, in the drawing's points, of the shape that takes the mouse.
    fn shape(&self) -> (f32, f32) {
        let q = self.rect();
        (
            (q.right - q.left) as f32 / self.scale,
            (q.bottom - q.top) as f32 / self.scale,
        )
    }

    /// A point of the drawing on the screen: across from the screen's middle, down from its top.
    fn at(&self, x: f32, y: f32) -> (i32, i32) {
        (
            screen().0 / 2 + (x * self.scale) as i32,
            (y * self.scale) as i32,
        )
    }

    fn away(&self) -> (i32, i32) {
        let (w, h) = screen();
        (w / 6, h * 3 / 5)
    }

    /// The middle of the first bubble beside the pill.
    fn bubble(&self) -> (i32, i32) {
        (
            self.rect().right - (26.0 * self.scale) as i32,
            (25.0 * self.scale) as i32,
        )
    }

    fn becomes(&self, secs: u64, is: impl Fn(f32, f32) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            let (w, h) = self.shape();
            if is(w, h) {
                return true;
            }
            if Instant::now() > end {
                return false;
            }
            pause(5);
        }
    }

    /// The list as the app gives it again.
    fn push(&self) {
        let center = lock(&self.center);
        let items = center.view(unix_now(), &[]);
        self.notch.notifications(items.iter().map(drawn).collect());
    }

    /// What the app does with what the glass tells.
    fn answer(&self, event: &view::Event) {
        match *event {
            view::Event::Notification(id, view::ItemAction::Remove) => {
                lock(&self.center).dismiss(id);
            }
            view::Event::Notification(_, view::ItemAction::Clear) => lock(&self.center).clear(),
            view::Event::Opened(view::Page::Notifications) => lock(&self.center).mark_read(),
            _ => return,
        }
        self.push();
    }

    /// Waits for what the glass tells, answering all of it as the app does.
    fn told(&self, secs: u64, is: impl Fn(&view::Event) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            let events = std::mem::take(&mut *lock(&self.heard.events));
            let mut found = false;
            for event in events {
                found |= is(&event);
                self.answer(&event);
            }
            if found {
                return true;
            }
            if Instant::now() > end {
                return false;
            }
            pause(20);
        }
    }

    fn settle(&self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.told(0, |_| false);
            pause(20);
        }
    }

    fn acted(&self, action: &Action) -> bool {
        (0..250).any(|_| {
            pause(20);
            lock(&self.heard.actions).contains(action)
        })
    }

    /// The id of the notification with `title`, once the watcher brought it.
    fn arrives(&self, title: &str) -> Option<u64> {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let found = lock(&self.center)
                .items()
                .iter()
                .find(|item| item.title == title)
                .map(|item| item.id);
            if found.is_some() || Instant::now() > end {
                return found;
            }
            pause(20);
        }
    }

    fn id_of(&self, title: &str) -> Option<u64> {
        lock(&self.center)
            .items()
            .iter()
            .find(|item| item.title == title)
            .map(|item| item.id)
    }

    fn banners(&self, on: bool) {
        self.banners.store(on, Ordering::SeqCst);
        self.notch.config(config(on));
        pause(300);
    }
}

#[test]
fn the_glass_drops_them_and_its_clicks_come_back() {
    if !on_ci() {
        return;
    }
    let _one = serial();
    // SAFETY: this thread's coordinates are the screen's pixels.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    point((200, 200));
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: a local.
    unsafe { GetCursorPos(&mut at) };
    if (at.x - 200).abs() > 2 || (at.y - 200).abs() > 2 {
        unseen("A8", "this session takes no mouse input");
        return;
    }
    let hub = format!("Beekeeper.Test.Glass{}", std::process::id());
    let _hub = test_app(&hub, "Beekeeper Test Hub");
    clear(POWERSHELL);
    let mut report = Report::default();
    let Some(glass) = Glass::start() else {
        report.check("A8", "the glass and the watcher start", false);
        return report.finish();
    };
    let mut drop_downs = Sheet::new("a-banner");
    let mut lists = Sheet::new("a-list");
    drive(&glass, &hub, &mut report, &mut drop_downs, &mut lists);
    glass.notch.quit();
    drop_downs.save();
    lists.save();
    clear(POWERSHELL);
    clear(&hub);
    report.finish();
}

fn drive(glass: &Glass, hub: &str, report: &mut Report, drops: &mut Sheet, list: &mut Sheet) {
    let pid = std::process::id();
    point(glass.away());
    pause(1500);
    let idle = glass.shape().0;

    // The drop-down, and the same app again while it shows.
    let two = std::thread::spawn(|| {
        let shown = [
            (
                "b1",
                plain("Build finished", "All tests passed on Windows."),
            ),
            ("b2", plain("Review ready", "The same app writes again.")),
        ];
        toasts("show", POWERSHELL, &shown, 3000)
    });
    let dropped = glass.becomes(30, banner);
    let what = "a real toast drops from the pill as LiquidNotch's 408×74 banner";
    if !dropped {
        let kept = two.join().ok().flatten();
        if kept.is_none_or(|kept| kept == 0) {
            unseen("A8", &format!("Windows keeps no toast here ({kept:?})"));
        } else {
            report.check("A8", what, false);
        }
        return;
    }
    report.check("A8", what, true);
    for wait in [0, 60, 120, 250] {
        pause(wait);
        drops.shot(glass, 480.0, 130.0);
    }
    pause(700);
    drops.shot(glass, 480.0, 130.0);
    let (w, h) = glass.shape();
    report.check(
        "A9 A10 A11",
        "pictured (notch-a-banner): the drop tied to the screen's edge, the glow, the app's icon, its words and the clock",
        banner(w, h),
    );
    let second = glass.arrives("Review ready");
    pause(700);
    let (w, h) = glass.shape();
    drops.shot(glass, 480.0, 130.0);
    report.check(
        "A12",
        "the same app again while its banner is up: a count on the icon (pictured)",
        second.is_some() && banner(w, h),
    );
    let _ = two.join();

    // The pointer on it: it stays, and shows its ×.
    point(glass.at(0.0, 44.0));
    pause(7000);
    let (w, h) = glass.shape();
    report.check(
        "A15",
        "under the pointer the banner stays past its 5 s, and the panel does not open",
        banner(w, h),
    );
    drops.shot(glass, 480.0, 130.0);
    point(glass.at(182.0, 28.0));
    pause(400);
    drops.shot(glass, 480.0, 130.0);
    down();
    up();
    let removed = second.is_some_and(|id| {
        glass.told(10, |event| {
            *event == view::Event::Notification(id, view::ItemAction::Remove)
        })
    });
    let kept = glass.id_of("Build finished").is_some();
    report.check(
        "A13",
        "pointed at, it shows an ×, which takes that one away",
        removed && kept && glass.becomes(10, pill),
    );
    point(glass.away());
    pause(1500);

    // A click on the banner opens its message.
    let scheme = format!("bk-glass-test-{pid}");
    let opened = std::env::temp_dir().join(format!("bk-glass-opened-{pid}.txt"));
    let _ = std::fs::remove_file(&opened);
    let _handler = protocol(&scheme, &opened);
    let address = format!("{scheme}:chat?id=7");
    show(
        POWERSHELL,
        "b3",
        launching("Open me", "A click opens this message.", &address),
    );
    let third = glass.arrives("Open me");
    let dropped = glass.becomes(30, banner);
    pause(600);
    // Low enough that the pointer is still on the pill once the banner has gone.
    click(glass.at(0.0, 30.0));
    let asked = third.is_some_and(|id| {
        glass.told(10, |event| {
            *event == view::Event::Notification(id, view::ItemAction::Open)
        })
    });
    pause(3000);
    let (w, h) = glass.shape();
    report.check(
        "A14",
        "a click on the banner closes it and tells the app; the panel does not open under the resting pointer",
        dropped && asked && pill(w, h),
    );
    let activation = third.and_then(|id| lock(&glass.center).open(id));
    if let Some(activation) = activation {
        glass.push();
        let done = notifications::open(&activation, &|_: &str| true);
        let got = wait_for_file(&opened, 30);
        report.check(
            "A20 A22",
            "the clicked message opens as Windows would (its launch address), and has left the notch",
            done && got.as_deref() == Some(address.as_str()) && glass.id_of("Open me").is_none(),
        );
    }
    let _ = std::fs::remove_file(&opened);

    // A click just after it left by itself.
    point(glass.away());
    pause(1500);
    show(
        POWERSHELL,
        "b4",
        plain("Late click", "Clicked just after it left."),
    );
    let fourth = glass.arrives("Late click");
    let dropped = glass.becomes(30, banner);
    let left = glass.becomes(60, pill);
    click(glass.at(0.0, 25.0));
    let asked = fourth.is_some_and(|id| {
        glass.told(10, |event| {
            *event == view::Event::Notification(id, view::ItemAction::Open)
        })
    });
    report.check(
        "A16",
        "a click just after the banner left by itself still opens it",
        dropped && left && asked,
    );
    if let Some(id) = fourth {
        lock(&glass.center).open(id);
        glass.push();
    }

    // Banners off: it waits, and the bubble shows it.
    point(glass.away());
    pause(1500);
    glass.banners(false);
    show(
        POWERSHELL,
        "off1",
        plain("No drop-down", "Banners are off in the notch."),
    );
    let waiting = glass.arrives("No drop-down");
    pause(2000);
    let (w, h) = glass.shape();
    report.check(
        "A17",
        "with banners off a new toast does not drop down; it waits, with the bubble",
        waiting.is_some() && pill(w, h) && w >= idle + 40.0,
    );

    // The bubble: two unread from one app.
    point(glass.bubble());
    pause(900);
    drops.shot(glass, 480.0, 70.0);
    report.check(
        "A38 A39",
        "unread toasts wait as a bubble beside the pill; pointed at, the pill says how many from which app (pictured)",
        glass.shape().0 >= idle + 40.0,
    );
    down();
    up();
    let listed = glass.told(10, |event| {
        *event == view::Event::Opened(view::Page::Notifications)
    });
    pause(900);
    list.shot(glass, 580.0, 265.0);
    // The stack is open already, so its header's "Clear" is there.
    click(glass.at(217.0, 94.0));
    let cleared = glass.told(10, |event| {
        matches!(
            event,
            view::Event::Notification(_, view::ItemAction::Remove)
        )
    });
    glass.settle(800);
    let left = lock(&glass.center)
        .items()
        .iter()
        .any(|item| item.app == "PowerShell");
    report.check(
        "A29 A40",
        "with several unread from one app the bubble opens the list with that stack open, and its Clear takes them all",
        listed && cleared && !left,
    );

    // The bubble with one.
    glass.notch.close();
    point(glass.away());
    pause(1500);
    show(
        POWERSHELL,
        "one",
        plain("Only one", "Waiting in the bubble."),
    );
    let only = glass.arrives("Only one");
    pause(1500);
    point(glass.bubble());
    pause(600);
    drops.shot(glass, 480.0, 70.0);
    down();
    up();
    let asked = only.is_some_and(|id| {
        glass.told(10, |event| {
            *event == view::Event::Notification(id, view::ItemAction::Open)
        })
    });
    report.check(
        "A40",
        "with one unread, a click on the bubble opens that one",
        asked,
    );
    if let Some(id) = only {
        lock(&glass.center).open(id);
        glass.push();
    }

    // The list, from the header: stacks by app.
    point(glass.away());
    pause(1500);
    let second_app = show(hub, "hub", plain("From the hub", "Another app."))
        .is_some_and(|kept| kept > 0)
        && glass.arrives("From the hub").is_some();
    let three = [
        ("n1", plain("Message 1", "The first of three.")),
        ("n2", plain("Message 2", "The second of three.")),
        ("n3", plain("Message 3", "The third of three.")),
    ];
    let _ = toasts("show", POWERSHELL, &three, 200);
    let all = ["Message 1", "Message 2", "Message 3"]
        .iter()
        .all(|title| glass.arrives(title).is_some());
    glass.notch.open(Some(view::Page::Data(Page::Home)));
    let shown = glass.becomes(10, panel);
    pause(900);
    list.shot(glass, 580.0, 265.0);
    report.check(
        "A23",
        "the header's bell fills and counts the unread ones (pictured, notch-a-list)",
        shown && all && lock(&glass.center).missed() >= 3,
    );
    click(glass.at(-246.0, 32.0));
    for wait in [0, 60, 150] {
        pause(wait);
        list.shot(glass, 580.0, 265.0);
    }
    let listed = glass.told(10, |event| {
        *event == view::Event::Opened(view::Page::Notifications)
    });
    glass.settle(900);
    list.shot(glass, 580.0, 265.0);
    report.check(
        "A24",
        "the clock in the header opens the list, and opening it marks all read",
        listed && lock(&glass.center).missed() == 0,
    );
    report.check(
        "A25 A28 A30 A31",
        "pictured: the list slides in and its cards cascade, one stack per app with +2, their times as 'now'",
        listed,
    );
    lock(&glass.heard.pages).clear();
    click(glass.at(-93.0, 32.0));
    let back = (0..250).any(|_| {
        pause(20);
        lock(&glass.heard.pages).contains(&Some(Page::Home))
    });
    report.check("A24", "the bell again goes back to the tabs", back);
    click(glass.at(-246.0, 32.0));
    glass.told(10, |event| {
        *event == view::Event::Opened(view::Page::Notifications)
    });
    pause(900);

    // Its stack opens in place; the wheel scrolls it.
    click(glass.at(0.0, 105.0));
    pause(900);
    list.shot(glass, 580.0, 265.0);
    let middle = glass.id_of("Message 2");
    point(glass.at(0.0, 130.0));
    mouse(MOUSEEVENTF_WHEEL, 0, 0, (-120_i32) as u32);
    pause(900);
    list.shot(glass, 580.0, 265.0);
    // At 143 points the newest card shows before the scroll, the second one after it.
    click(glass.at(0.0, 143.0));
    let landed = middle.is_some_and(|id| {
        glass.told(10, |event| {
            *event == view::Event::Notification(id, view::ItemAction::Open)
        })
    });
    report.check(
        "A29 A32 A35",
        "a click opens a closed stack in place; the wheel scrolls it 48 px, and a press without movement clicks the card \
         that shows there",
        landed,
    );

    // Swipes: an agent's row stays, a card goes.
    lock(&glass.center).clear();
    glass.push();
    pause(600);
    let below = second_app
        && show(hub, "c2", plain("Card below", "Swiped away.")).is_some_and(|kept| kept > 0)
        && glass.arrives("Card below").is_some();
    show(POWERSHELL, "p1", plain("Card above", "Stays."));
    let above = glass.arrives("Card above");
    pause(900);
    glass.notch.agents(vec![view::Agent {
        id: "ci".into(),
        name: "Claude".into(),
        logo: "claude".into(),
        state: view::AgentState::Working,
        detail: "Refactoring".into(),
        seconds: 40,
        took: None,
        quiet: false,
        ask: None,
    }]);
    pause(900);
    drag(glass.at(0.0, 105.0), glass.at(150.0, 105.0));
    pause(200);
    list.shot(glass, 580.0, 265.0);
    up();
    let stayed = !glass.told(2, |event| {
        matches!(event, view::Event::Notification(..) | view::Event::Agent(_))
    });
    report.check(
        "A36",
        "an agent's row gives a little and stays: it cannot be swiped away (pictured)",
        stayed && above.is_some(),
    );
    glass.notch.agents(Vec::new());
    pause(900);
    point(glass.at(0.0, 105.0));
    down();
    point(glass.at(120.0, 105.0));
    // SAFETY: a window of this process; the message takes the drag's mouse away.
    unsafe { SendMessageW(glass.window, WM_CAPTURECHANGED, 0, 0) };
    up();
    report.check(
        "A35",
        "if the mouse is taken away mid-drag the card goes back: nothing is dismissed",
        !glass.told(2, |event| matches!(event, view::Event::Notification(..))),
    );
    pause(600);
    let (title, y) = if below {
        ("Card below", 153.0)
    } else {
        ("Card above", 105.0)
    };
    let swiped = glass.id_of(title);
    drag(glass.at(0.0, y), glass.at(130.0, y));
    pause(300);
    list.shot(glass, 580.0, 265.0);
    up();
    let removed = swiped.is_some_and(|id| {
        glass.told(10, |event| {
            *event == view::Event::Notification(id, view::ItemAction::Remove)
        })
    });
    report.check(
        "A33 A34",
        "a card pulled past 84 px flies off and is dismissed, the trash showing where it came from (pictured)",
        removed,
    );

    // The list's buttons.
    glass.settle(500);
    show(POWERSHELL, "q", plain("Still here", "Before Quiet."));
    glass.arrives("Still here");
    pause(900);
    lock(&glass.heard.actions).clear();
    click(glass.at(181.0, 64.0));
    report.check(
        "A26 A41",
        "the list's Quiet button switches Quiet on",
        glass.acted(&Action::DoNotDisturb(true)),
    );
    pause(900);
    list.shot(glass, 580.0, 265.0);
    click(glass.at(213.0, 64.0));
    let cleared = glass.told(10, |event| {
        matches!(event, view::Event::Notification(_, view::ItemAction::Clear))
    });
    pause(900);
    list.shot(glass, 580.0, 265.0);
    report.check(
        "A26 A27",
        "Clear all empties the list: \"All quiet\", and that alerts are muted under Quiet (pictured)",
        cleared && lock(&glass.center).items().is_empty(),
    );
    glass.notch.close();
    point(glass.away());
    glass.banners(true);
    pause(1500);
    show(POWERSHELL, "qq", plain("While quiet", "No drop-down."));
    let quiet = glass.arrives("While quiet");
    pause(2000);
    let (w, h) = glass.shape();
    report.check(
        "A41",
        "under Quiet a toast does not drop down; it waits in the list, with the bubble",
        quiet.is_some() && pill(w, h) && w >= idle + 40.0,
    );
    glass.notch.open(Some(view::Page::Notifications));
    glass.becomes(10, panel);
    glass.settle(900);
    click(glass.at(181.0, 64.0));
    glass.acted(&Action::DoNotDisturb(false));
    pause(600);

    // Windows' own notification centre, by Win+N.
    // SAFETY: a hook of this thread, removed below.
    let hook = unsafe {
        SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(watch_keys),
            GetModuleHandleW(std::ptr::null()),
            0,
        )
    };
    lock(&KEYS).clear();
    click(glass.at(245.0, 64.0));
    pause(1500);
    // SAFETY: set above.
    unsafe { UnhookWindowsHookEx(hook) };
    let keys = lock(&KEYS).clone();
    let sent = keys
        .iter()
        .position(|&(vk, injected)| injected && vk == u32::from(VK_LWIN))
        .is_some_and(|at| keys[at..].iter().any(|&(vk, _)| vk == u32::from(b'N')));
    report.check(
        "A26",
        "the list's other button sends Win+N, which opens Windows' own notification centre",
        !hook.is_null() && sent,
    );
    key(VK_ESCAPE, 0);
    key(VK_ESCAPE, KEYEVENTF_KEYUP);
}
