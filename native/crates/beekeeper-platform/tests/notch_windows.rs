//! The data side of the notch panel on a real Windows desktop (rows T1–T133 of `native/NOTCH-PARITY.md`): what the
//! platform's panel modules read of this PC, and what their actions do to it. What must be so on every Windows is
//! asserted; what a machine may lack (sound, a media session, the network) is only reported. The report goes to
//! `native-result/shots/notch-data.txt`, else `BEEKEEPER_NOTCH_PICTURES/notch-data.txt`, and to stdout.
//!
//! The programs that it closes, and the player that it reads, are copies of this test binary under names of their own.
#![cfg(windows)]

use std::ffi::{CStr, CString, c_void};
use std::fmt::Display;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use beekeeper_core::actions::Platform;
use beekeeper_core::file_search::Folder;
use beekeeper_core::panel::cards::{self, History};
use beekeeper_core::panel::limits::{self, Alerts};
use beekeeper_core::panel::weather::{self, PanelWeather};
use beekeeper_core::panel::{
    Action, CityProblem, Closing, Controls, Gpu, Media, Pick, Program, Sensors, log,
};
use beekeeper_platform::SystemPlatform;
use beekeeper_platform::panel::limits::{Places, Reader};
use beekeeper_platform::panel::mixer::Mixer;
use beekeeper_platform::panel::player::Player;
use beekeeper_platform::panel::programs::{self, Asked, Programs};
use beekeeper_platform::panel::sensors::Sampler;
use beekeeper_platform::panel::{ddc, quiet};
use chrono::{DateTime, Local, Utc};
use serde_json::{Value, json};
use sysinfo::{ProcessesToUpdate, System};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
    SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::{
    DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, factory};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM,
    LRESULT, WPARAM,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile,
};
use windows_sys::Win32::System::Power::{CallNtPowerInformation, SystemExecutionState};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, WM_CLOSE, WM_DESTROY, WM_QUIT,
    WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

/// Which part a copy of this binary plays.
const ROLE: &str = "BEEKEEPER_NOTCH_CHILD";
/// How long a copy lives at most, should its test not end it.
const CHILD_FOR: Duration = Duration::from_secs(45);
const SONG: &str = "Bohemian Rhapsody (Official Video)";
const ARTIST: &str = "Queen";
const ALBUM: &str = "A Night at the Opera";
/// The song's length in seconds, as lrclib.net has it.
const LENGTH: i64 = 355;

/// Adds a line to the report, which starts anew with each run.
// `println!` would be held back by the test harness unless the test failed.
#[allow(clippy::explicit_write)]
fn say(line: String) {
    static REPORT: OnceLock<Mutex<Option<File>>> = OnceLock::new();
    let line = line.replace(['\r', '\n'], " ");
    // Written to the stream itself, which the test harness does not hold back, on a line of its own: the Windows CI's
    // report gathers these from the log.
    let _ = writeln!(std::io::stdout(), "\n{line}");
    let report = REPORT.get_or_init(|| {
        let shots = std::env::var_os("GITHUB_WORKSPACE")
            .map(|workspace| PathBuf::from(workspace).join("native-result").join("shots"))
            .or_else(|| std::env::var_os("BEEKEEPER_NOTCH_PICTURES").map(PathBuf::from));
        Mutex::new(shots.and_then(|shots| {
            fs::create_dir_all(&shots).ok()?;
            File::create(shots.join("notch-data.txt")).ok()
        }))
    });
    let mut report = report.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(file) = report.as_mut() {
        let _ = writeln!(file, "{line}");
    }
}

fn seen(rows: &str, what: impl Display) {
    say(format!("notch seen {rows}: {what}"));
}

fn unseen(rows: &str, why: impl Display) {
    say(format!("notch unseen {rows}: {why}"));
}

/// Seen when `good`, for what a machine may not give.
fn check(rows: &str, good: bool, what: impl Display) {
    if good {
        seen(rows, what);
    } else {
        unseen(rows, what);
    }
}

/// A folder of this run's own in the build's temporary folder.
fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("notch-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a folder");
    folder
}

/// Where the panel's probes say why they could not read (`notch.log`), set once for the whole run.
fn notch_log() -> &'static Path {
    static LOG: OnceLock<PathBuf> = OnceLock::new();
    LOG.get_or_init(|| {
        let folder = folder("log");
        log::keep_in(&folder);
        folder.join("notch.log")
    })
}

/// What `look` finds within `limit`, looking every 100 ms.
fn within<T>(limit: Duration, mut look: impl FnMut() -> Option<T>) -> Option<T> {
    let until = Instant::now() + limit;
    loop {
        if let Some(found) = look() {
            return Some(found);
        }
        if Instant::now() >= until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A copy of this binary playing a part, ended when dropped.
struct Started {
    child: Child,
    /// The lines that it printed for the test, without their "bk:".
    lines: Receiver<String>,
}

impl Started {
    /// The next line that it prints within `limit`.
    fn says(&self, limit: Duration) -> Option<String> {
        self.lines.recv_timeout(limit).ok()
    }

    fn ready(&self) -> bool {
        self.says(Duration::from_secs(10)).as_deref() == Some("ready")
    }

    fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Whether it ends within a few seconds.
    fn ends(&mut self) -> bool {
        within(Duration::from_secs(10), || (!self.running()).then_some(())).is_some()
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts this binary as `name`.exe in `folder`, to play `role`.
fn start(folder: &Path, name: &str, role: &str) -> std::io::Result<Started> {
    fs::create_dir_all(folder)?;
    let (own, exe) = (std::env::current_exe()?, folder.join(format!("{name}.exe")));
    if !exe.exists() && fs::hard_link(&own, &exe).is_err() {
        fs::copy(&own, &exe)?;
    }
    let mut child = Command::new(exe)
        .args(["child", "--exact", "--nocapture", "--test-threads=1"])
        .env(ROLE, role)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let output = child.stdout.take();
    let (send, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let Some(output) = output else { return };
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            // The test harness writes its own words first, on the same line.
            if let Some((_, said)) = line.split_once("bk:") {
                let _ = send.send(said.to_string());
            }
        }
    });
    Ok(Started { child, lines })
}

/// Not a test: the part that a copy of this binary plays for a test.
#[test]
fn child() {
    match std::env::var(ROLE).as_deref() {
        Ok("window") => window_child(false),
        Ok("stubborn") => window_child(true),
        Ok("busy") => busy_child(),
        Ok("idle") => idle_child(),
        Ok("player") => {
            if let Err(error) = play() {
                println!("bk:failed: {}", error.message());
            }
        }
        _ => {}
    }
}

/// A program with a window, which closes when asked unless `stubborn`.
fn window_child(stubborn: bool) {
    STUBBORN.store(stubborn, Ordering::Relaxed);
    open_window("Beekeeper notch test", true);
    println!("bk:ready");
    pump(Instant::now() + CHILD_FOR);
}

/// A program without a window that uses the processor.
fn busy_child() {
    println!("bk:ready");
    let until = Instant::now() + CHILD_FOR;
    while Instant::now() < until {
        std::hint::spin_loop();
    }
}

/// A program without a window that waits.
fn idle_child() {
    println!("bk:ready");
    std::thread::sleep(CHILD_FOR);
}

static STUBBORN: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    match message {
        WM_CLOSE if STUBBORN.load(Ordering::Relaxed) => 0,
        WM_DESTROY => {
            // SAFETY: ends the message loop of this thread.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: what the window was sent.
        _ => unsafe { DefWindowProcW(window, message, word, long) },
    }
}

/// A window of this thread, titled `title`, on the screen when `shown`.
fn open_window(title: &str, shown: bool) -> HWND {
    let (class, title) = (wide("BeekeeperNotchTest"), wide(title));
    // SAFETY: this program's own module.
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    let definition = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: module,
        lpszClassName: class.as_ptr(),
        ..WNDCLASSW::default()
    };
    let style = WS_OVERLAPPEDWINDOW | if shown { WS_VISIBLE } else { 0 };
    // SAFETY: the strings end with a zero and live through the calls; a class that is there already is used.
    let window = unsafe {
        RegisterClassW(&definition);
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            style,
            40,
            40,
            320,
            200,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            module,
            std::ptr::null(),
        )
    };
    assert!(!window.is_null(), "no window");
    window
}

/// Hands out the messages of this thread's windows until one of them ends it, or `until`.
fn pump(until: Instant) {
    let mut message = MSG::default();
    while Instant::now() < until {
        // SAFETY: a place for a message.
        while unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if message.message == WM_QUIT {
                return;
            }
            // SAFETY: the message that was just read.
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A player as Windows lists one: a window named for its song, with a cover, times and buttons.
fn play() -> windows::core::Result<()> {
    // SAFETY: COM for this thread, for as long as the process runs.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let window = open_window(&format!("{SONG} - notch test"), true);
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    // SAFETY: a window of this thread.
    let controls: SystemMediaTransportControls =
        unsafe { interop.GetForWindow(windows::Win32::Foundation::HWND(window)) }?;
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    let display = controls.DisplayUpdater()?;
    display.SetType(MediaPlaybackType::Music)?;
    let music = display.MusicProperties()?;
    music.SetTitle(&HSTRING::from(SONG))?;
    music.SetArtist(&HSTRING::from(ARTIST))?;
    music.SetAlbumTitle(&HSTRING::from(ALBUM))?;
    display.SetThumbnail(&cover()?)?;
    display.Update()?;
    type Pressed = TypedEventHandler<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >;
    controls.ButtonPressed(&Pressed::new(|controls, pressed| {
        let button = pressed.ok()?.Button()?;
        println!("bk:button {}", button.0);
        let status = match button {
            SystemMediaTransportControlsButton::Play => MediaPlaybackStatus::Playing,
            SystemMediaTransportControlsButton::Pause => MediaPlaybackStatus::Paused,
            _ => return Ok(()),
        };
        controls.ok()?.SetPlaybackStatus(status)
    }))?;
    let time = |secs: i64| TimeSpan {
        Duration: secs * 10_000_000,
    };
    let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
    timeline.SetStartTime(time(0))?;
    timeline.SetMinSeekTime(time(0))?;
    timeline.SetPosition(time(30))?;
    timeline.SetMaxSeekTime(time(LENGTH))?;
    timeline.SetEndTime(time(LENGTH))?;
    controls.UpdateTimelineProperties(&timeline)?;
    type Sought =
        TypedEventHandler<SystemMediaTransportControls, PlaybackPositionChangeRequestedEventArgs>;
    controls.PlaybackPositionChangeRequested(&Sought::new(|_, sought| {
        let to = sought.ok()?.RequestedPlaybackPosition()?;
        println!("bk:seek {}", to.Duration / 10_000_000);
        Ok(())
    }))?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    println!("bk:ready");
    pump(Instant::now() + CHILD_FOR);
    Ok(())
}

/// A coral picture, wider than high, as a player's thumbnail.
fn cover() -> windows::core::Result<RandomAccessStreamReference> {
    let mut picture: Vec<u8> = Vec::new();
    let mut encoder = png::Encoder::new(&mut picture, 200, 120);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| {
            writer.write_image_data(&[230_u8, 40, 60].repeat(200 * 120))?;
            writer.finish()
        })
        .expect("a PNG");
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(&picture)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    RandomAccessStreamReference::CreateFromStream(&stream)
}

/// T95–T99: the list with Windows' own and this program marked, asking a window to close, ending what stays open, and
/// what is never closed.
#[test]
fn programs_are_listed_closed_and_ended() {
    let dir = folder("programs");
    let platform = SystemPlatform::new(dir.join("data"), None);
    let run = |folder: &Path, name: &str, role: &str| start(folder, name, role).expect("a copy");
    let mut window = run(&dir, "bk-notch-window", "window");
    let mut stubborn = run(&dir, "bk-notch-stubborn", "stubborn");
    let mut busy = run(&dir, "bk-notch-busy", "busy");
    let mut idle = [
        run(&dir, "bk-notch-idle", "idle"),
        run(&dir, "bk-notch-idle", "idle"),
    ];
    let mut pythons = [
        run(&dir.join("one"), "python", "idle"),
        run(&dir.join("two"), "python", "idle"),
    ];
    let all = [&window, &stubborn, &busy];
    for copy in all.into_iter().chain(&idle).chain(&pythons) {
        assert!(copy.ready(), "a copy did not start");
    }
    let exe = std::env::current_exe().expect("this program");
    let stem = exe.file_stem().expect("its name").to_string_lossy();
    // As the list names a program: its file's name, capitalised.
    let own = format!("{}{}", stem[..1].to_uppercase(), &stem[1..]);
    let first = format!("Python · {}", pythons[0].child.id());
    let second = format!("Python · {}", pythons[1].child.id());

    let probes = platform.panel_probes();
    probes.busiest(usize::MAX);
    std::thread::sleep(Duration::from_millis(800));
    let rows = probes.busiest(usize::MAX);
    let row = |rows: &[Program], name: &str| rows.iter().find(|row| row.name == name).cloned();
    let svchost = row(&rows, "Svchost").expect("svchost runs on every Windows");
    assert!(svchost.protected && !svchost.own, "{svchost:?}");
    let this = row(&rows, &own).expect("the test itself");
    assert!(this.own && this.protected, "{this:?}");
    for name in ["Bk-notch-window", "Bk-notch-stubborn"] {
        let found = row(&rows, name).expect("a copy with a window");
        assert!(found.window && !found.protected, "{found:?}");
        assert_eq!(found.closing, Closing::No);
    }
    let spinning = row(&rows, "Bk-notch-busy").expect("the busy copy");
    assert!(!spinning.window && spinning.cpu > 0.0, "{spinning:?}");
    let grouped = row(&rows, "Bk-notch-idle").expect("both idle copies in one row");
    assert!(
        idle.iter().any(|copy| copy.child.id() == grouped.pid),
        "{grouped:?}"
    );
    assert!(row(&rows, &first).is_some(), "no row of its own");
    assert!(row(&rows, &second).is_some(), "no row of its own");
    let heavy = Programs::new().heaviest(20);
    assert!(
        heavy
            .windows(2)
            .all(|pair| pair[0].memory >= pair[1].memory),
        "{heavy:?}"
    );
    let friendly: Vec<&str> = rows
        .iter()
        .map(|row| row.name.as_str())
        .filter(|name| {
            [
                "File Explorer",
                "Windows graphics",
                "Antivirus",
                "Edge WebView",
            ]
            .contains(name)
        })
        .collect();
    let top = rows.iter().find(|row| !row.protected).map(|row| {
        let (cpu, memory) = (cards::share_text(row.cpu), cards::memory_text(row.memory));
        format!("{} {cpu} {memory}", row.name)
    });
    seen(
        "T90 T94 T95 T99",
        format!(
            "{} programs, the busiest not protected {top:?}; Windows' friendly names {friendly:?}; two of one \
             program in one row, two pythons in a row each",
            rows.len()
        ),
    );

    for name in ["Svchost", "File Explorer", own.as_str()] {
        if row(&rows, name).is_some() {
            let asked = programs::close(&platform, name).expect("asked");
            assert_eq!(asked, Asked::Refused, "{name}");
            assert!(!programs::force(&platform, name).expect("forced"), "{name}");
        }
    }
    assert!(!programs::show(&platform, "Bk-notch-busy"), "no window");
    if programs::show(&platform, "Bk-notch-window") {
        seen(
            "T96",
            "a row's window brought forward; none for a row without",
        );
    } else {
        unseen(
            "T96",
            "Windows did not let a background test take the front",
        );
    }

    let forced = programs::force(&platform, "Bk-notch-window").expect("forced");
    assert!(!forced, "ended without being asked");
    let asked = programs::close(&platform, "Bk-notch-window").expect("asked");
    assert_eq!(asked, Asked::Closed);
    assert!(window.ends(), "its window closed and it stayed");
    for name in ["Bk-notch-busy", "Bk-notch-idle", &first] {
        let asked = programs::close(&platform, name).expect("asked");
        assert_eq!(asked, Asked::NoWindow, "{name}");
    }
    let asked = programs::close(&platform, "Bk-notch-stubborn").expect("asked");
    assert_eq!(asked, Asked::StillOpen);
    std::thread::sleep(Duration::from_millis(200));
    let rows = probes.busiest(usize::MAX);
    assert!(row(&rows, "Bk-notch-window").is_none(), "still listed");
    for name in [
        "Bk-notch-busy",
        "Bk-notch-idle",
        "Bk-notch-stubborn",
        &first,
    ] {
        let found = row(&rows, name).expect("asked, and running");
        assert_eq!(found.closing, Closing::Stuck, "{name}");
        assert!(programs::force(&platform, name).expect("forced"), "{name}");
    }
    assert!(busy.ends() && stubborn.ends(), "not ended");
    assert!(idle.iter_mut().all(Started::ends), "not the whole row");
    assert!(pythons[0].ends(), "not ended");
    assert!(pythons[1].running(), "closing one python ended another");
    seen(
        "T97 T98 T99",
        "a window closed when asked; one that ignored it showed stuck after 3 s and was ended; programs without a \
         window were ended once asked, the whole row but one python alone; Windows' own and this program refused",
    );
    drop((window, stubborn, busy, idle, pythons));
    let _ = fs::remove_dir_all(dir);
}

/// A stand-in for the memory that MSI Afterburner shares while it runs, there for as long as this lives.
struct StandIn(HANDLE);

impl StandIn {
    /// None where the real one is there.
    fn new(data: &[u8]) -> Option<StandIn> {
        let name = wide("MAHMSharedMemory");
        let size = u32::try_from(data.len()).ok()?;
        // SAFETY: a mapping of `size` bytes in the page file, under a name that ends with a zero.
        let mapping = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                size,
                name.as_ptr(),
            )
        };
        // SAFETY: asked right after the call that sets it.
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if mapping.is_null() {
            return None;
        }
        let stand_in = StandIn(mapping);
        if existed {
            return None;
        }
        // SAFETY: the whole mapping, `size` bytes long, written and let go.
        unsafe {
            let view = MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, 0);
            if view.Value.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), view.Value.cast(), data.len());
            UnmapViewOfFile(view);
        }
        Some(stand_in)
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        // SAFETY: made in `new`, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Afterburner's memory (version 2.0) written at `now`: the processor's temperature and an RTX 5070's readings.
fn afterburner_memory(now: u32) -> Vec<u8> {
    const ENTRY: usize = 1324;
    const CARD: usize = 1304;
    let entries: [(&str, &[u8], f32); 5] = [
        ("CPU temperature", b"\xB0C", 57.4),
        ("GPU temperature", b"\xB0C", 61.0),
        ("GPU usage", b"%", 33.0),
        ("Memory usage", b"MB", 2048.0),
        ("Power", b"W", 120.0),
    ];
    let card = 32 + entries.len() * ENTRY;
    let mut data = vec![0_u8; card + CARD];
    let mut put = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
    let count = entries.len() as u32;
    let header = [
        0x4D41_484D,
        0x0002_0000,
        32,
        count,
        ENTRY as u32,
        now,
        1,
        CARD as u32,
    ];
    for (index, word) in header.into_iter().enumerate() {
        put(4 * index, &u32::to_le_bytes(word));
    }
    for (index, (name, unit, value)) in entries.into_iter().enumerate() {
        let at = 32 + index * ENTRY;
        put(at, name.as_bytes());
        put(at + 260, unit);
        put(at + 1300, &value.to_le_bytes());
    }
    put(card + 520, b"NVIDIA GeForce RTX 5070");
    put(card + 1300, &(12_u32 << 20).to_le_bytes());
    data
}

/// T19–T22: processor and memory from two readings, the fixed disks, the network's counters, and the temperatures:
/// none without MSI Afterburner or an NVIDIA card, and a stand-in Afterburner's read.
#[test]
fn load_memory_disks_network_and_temperatures_are_read() {
    let log = notch_log();
    let nvidia = std::env::var_os("SystemRoot")
        .is_some_and(|root| Path::new(&root).join("System32").join("nvml.dll").exists());
    let platform = SystemPlatform::new(folder("sensors"), None);
    let mut sampler = Sampler::new();
    let first = sampler.sample();
    // Something to measure: a busy thread, and traffic on the network.
    let until = Instant::now() + Duration::from_millis(900);
    let busy = std::thread::spawn(move || {
        while Instant::now() < until {
            std::hint::spin_loop();
        }
    });
    let url = "https://geocoding-api.open-meteo.com/v1/search?name=Pune&count=1";
    let fetched = platform.get_json(url, 3000).is_ok();
    busy.join().expect("the busy thread");
    let second = sampler.sample();
    for sensors in [&first, &second] {
        assert!((0.0..=1.0).contains(&sensors.cpu_load), "{sensors:?}");
        assert!(sensors.ram_total >= 1 << 30, "{sensors:?}");
        assert!(sensors.ram_used > 0, "{sensors:?}");
        assert!(sensors.ram_used <= sensors.ram_total, "{sensors:?}");
    }
    assert!(second.cpu_load > 0.0, "no load while a thread was busy");
    let disks = sampler.disks();
    let c = disks.iter().find(|disk| disk.name == "C:").expect("C:");
    assert!(c.free > 0 && c.free <= c.total, "{c:?}");

    let mut history = History::default();
    history.push(&first);
    history.push(&second);
    let today = Local::now().date_naive();
    let draw = |picks: &[Pick], sensors: &Sensors| {
        cards::cards(
            picks,
            sensors,
            &history,
            cards::Weather::NoCity,
            today,
            false,
        )
    };
    let ram = draw(&[Pick::Ram], &second);
    seen(
        "T19 T29",
        format!(
            "CPU {:.0}% then {:.0}%, RAM {} ({})",
            first.cpu_load * 100.0,
            second.cpu_load * 100.0,
            ram[0].value,
            ram[0].detail
        ),
    );
    let free: Vec<String> = disks.iter().map(cards::drive_text).collect();
    seen("T22 T89", format!("free on the fixed disks: {free:?}"));
    if second.net_down > 0 {
        let down = cards::speed_text(second.net_down);
        let up = cards::speed_text(second.net_up);
        seen(
            "T22 T30",
            format!("network counters: ↓ {down} ↑ {up} a second"),
        );
    } else {
        unseen(
            "T22 T30",
            format!("no traffic on a hardware adapter (Open-Meteo answered: {fetched})"),
        );
    }
    match second.battery {
        Some((percent, charging)) => {
            seen(
                "T15 T36",
                format!("battery {percent}%, charging: {charging}"),
            );
        }
        None => unseen("T15 T36", "this machine has no battery"),
    }

    let written = fs::read_to_string(log).unwrap_or_default();
    if nvidia {
        match &second.gpu {
            Some(gpu) => seen("T20", format!("NVML: {gpu:?}")),
            None => unseen("T20", "nvml.dll is there, but no card answered"),
        }
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    match StandIn::new(&afterburner_memory(now as u32)) {
        None => seen(
            "T20 T21",
            format!(
                "MSI Afterburner runs: CPU {:?} °C, {:?}",
                second.cpu_temp_c, second.gpu
            ),
        ),
        Some(stand_in) => {
            assert_eq!(second.cpu_temp_c, None, "a temperature without Afterburner");
            if !nvidia {
                assert_eq!(second.gpu, None, "a card without NVIDIA or Afterburner");
                assert!(written.contains("gpu: no NVIDIA readings"), "{written:?}");
                let picks = [
                    Pick::Ram,
                    Pick::GpuTemp,
                    Pick::Vram,
                    Pick::GpuWatts,
                    Pick::CpuTemp,
                ];
                let drawn = draw(&picks, &second);
                let shown: Vec<Pick> = drawn.iter().map(|card| card.pick).collect();
                assert_eq!(shown, [Pick::Ram, Pick::CpuTemp], "a card of nothing");
                assert_eq!(drawn[1].detail, "CPU load");
                let [gpu, cpu] = cards::heat(&second, false);
                assert_eq!(gpu.value, "--");
                assert!(cpu.value.ends_with('%'), "{cpu:?}");
                seen(
                    "T11 T18 T28",
                    "without NVIDIA or a sensor: no GPU cards, the CPU's load in place of its temperature",
                );
            }
            let shared = sampler.sample();
            drop(stand_in);
            assert_eq!(shared.cpu_temp_c, Some(57.0), "the stand-in's processor");
            if !nvidia {
                let card = Gpu {
                    name: "RTX 5070".to_string(),
                    temp_c: 61.0,
                    load: 0.33,
                    watts: 120.0,
                    vram_used: 2 << 30,
                    vram_total: 12 << 30,
                };
                assert_eq!(shared.gpu, Some(card), "the stand-in's card");
                let [gpu, cpu] = cards::heat(&shared, true);
                assert_eq!([gpu.value.as_str(), cpu.value.as_str()], ["142°", "135°"]);
            }
            assert_eq!(sampler.sample().cpu_temp_c, None, "read once closed");
            seen(
                "T20 T21 T23",
                "MSI Afterburner's shared memory (a stand-in) read: CPU 57 °C (135 °F), RTX 5070 61 °C 33% 120 W \
                 2 of 12 GB; gone once it closed",
            );
        }
    }
}

/// T49, T50: the brightness over DDC/CI of the monitor that a window is on, and nothing written where none is told.
#[test]
fn brightness_is_read_only_from_a_monitor_that_tells_it() {
    let platform = SystemPlatform::new(folder("brightness"), None);
    let window = open_window("Beekeeper notch test (brightness)", false);
    assert_eq!(ddc::screen(0), 0);
    assert_ne!(ddc::screen(window as isize), 0, "no monitor of a window");
    match ddc::get(window as isize) {
        Ok(Some(percent)) => seen("T49 T50", format!("DDC/CI reads {percent}%")),
        Ok(None) => {
            // Only on CI: a monitor whose level was missed just now would be written.
            if std::env::var_os("CI").is_some() {
                let set = ddc::set(window as isize, 50);
                assert!(set.is_err(), "written to a monitor that tells no level");
            }
            let panel = platform.brightness().map_err(|error| error.message);
            unseen(
                "T49 T50",
                format!("no DDC/CI on this screen; Windows' panel brightness: {panel:?}"),
            );
        }
        Err(error) => unseen("T49 T50", error.message),
    }
    // SAFETY: a window of this thread.
    unsafe { DestroyWindow(window) };
}

const NIGHT_LIGHT: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";
/// LiquidNotch's sample of the value that Windows keeps while night light is off.
const NIGHT_LIGHT_OFF: &str =
    "434201000A0201002A06CA93E6D1062A2B0E1043420100C614BBD896BCB7CFC0EE0100000000";

fn reg(arguments: &[&str]) -> bool {
    Command::new("reg")
        .args(arguments)
        .output()
        .is_ok_and(|done| done.status.success())
}

/// Removes the night light key that the test made.
struct Made;

impl Drop for Made {
    fn drop(&mut self) {
        reg(&["delete", NIGHT_LIGHT, "/f"]);
    }
}

/// T60: night light read and switched in the registry.
#[test]
fn night_light_is_read_and_switched() {
    match quiet::night_light() {
        Some(on) => seen("T60", format!("night light reads on: {on}")),
        None if std::env::var_os("CI").is_some() && !reg(&["query", NIGHT_LIGHT]) => {
            let _made = Made;
            let add = [
                "add",
                NIGHT_LIGHT,
                "/v",
                "Data",
                "/t",
                "REG_BINARY",
                "/d",
                NIGHT_LIGHT_OFF,
                "/f",
            ];
            assert!(reg(&add), "the stand-in value was not written");
            assert_eq!(quiet::night_light(), Some(false));
            for on in [true, false] {
                quiet::set_night_light(on).expect("night light switched");
                assert_eq!(quiet::night_light(), Some(on));
            }
            seen(
                "T60",
                "no night light on this Windows: a stand-in CloudStore value read Off, switched On and Off",
            );
        }
        None => unseen("T60", "no night light value of a known shape"),
    }
}

/// T62: Stay awake on and off.
#[test]
fn stay_awake_is_set_and_let_go() {
    let switches = quiet::switches();
    switches.set_stay_awake(true).expect("kept awake");
    assert!(switches.stay_awake());
    let mut state = 0_u32;
    // SAFETY: a place for the system's execution state, of its size.
    let asked = unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            std::ptr::null(),
            0,
            (&raw mut state).cast(),
            4,
        )
    };
    switches.set_stay_awake(false).expect("let sleep");
    assert!(!switches.stay_awake());
    let state = (asked == 0).then(|| format!("{state:#x}"));
    seen(
        "T62",
        format!("Stay awake on and off; Windows' execution state while on: {state:?}"),
    );
}

/// T64: the Task Manager button, on a CI machine alone.
#[test]
fn task_manager_opens() {
    unseen(
        "T63 T116",
        "on CI the Snipping Tool would only show a 'no app' box, and no sound can be heard",
    );
    if std::env::var_os("CI").is_none() {
        return unseen("T64", "not a CI machine: Task Manager is left alone");
    }
    let running = || {
        let mut system = System::new();
        system.refresh_processes(ProcessesToUpdate::All, true);
        system
    };
    let managers = |system: &System| -> Vec<sysinfo::Pid> {
        system
            .processes()
            .iter()
            .filter(|(_, process)| process.name().eq_ignore_ascii_case("taskmgr.exe"))
            .map(|(&pid, _)| pid)
            .collect()
    };
    let before = managers(&running());
    if let Err(error) = quiet::task_manager() {
        return unseen("T64", error.message);
    }
    let closed = within(Duration::from_secs(8), || {
        let system = running();
        let new = managers(&system)
            .into_iter()
            .find(|pid| !before.contains(pid))?;
        system.process(new).map(|process| process.kill())
    });
    match closed {
        Some(_) => seen("T64", "Task Manager opened, and was closed again"),
        None => unseen("T64", "Windows took the request, but no Task Manager came"),
    }
}

/// T44–T59: the sound's controls, or a safe refusal that says why in `notch.log`.
#[test]
fn the_sound_is_read_or_refused_safely() {
    let log = notch_log();
    let mut mixer = Mixer::new();
    let mut controls = Controls::default();
    mixer.fill(&mut controls);
    let rows = "T44 T48 T51 T52 T54 T56 T59";
    let apps = mixer.app_sounds();
    if controls.outputs.is_empty() {
        assert!(apps.is_err(), "apps of no output: {apps:?}");
        let set = mixer.act(&Action::Volume(0.5));
        assert!(
            matches!(set, Some(Err(_))),
            "set without an output: {set:?}"
        );
        let written = fs::read_to_string(log).unwrap_or_default();
        let why: Vec<&str> = written
            .lines()
            .filter(|line| line.contains(" sound: "))
            .collect();
        assert!(!why.is_empty(), "notch.log does not say why: {written:?}");
        return unseen(
            rows,
            format!("no sound output: reading fails safely, and notch.log says {why:?}"),
        );
    }
    let apps: Vec<String> = apps
        .unwrap_or_default()
        .into_iter()
        .map(|app| app.name)
        .collect();
    let outputs: Vec<&str> = controls
        .outputs
        .iter()
        .map(|device| device.name.as_str())
        .collect();
    let mic = controls
        .mic
        .as_ref()
        .map(|mic| (&mic.name, mic.sound.muted));
    seen(
        rows,
        format!(
            "volume {:.0}%, muted: {}, outputs {outputs:?}, apps {apps:?}, microphone {mic:?}",
            controls.volume.level * 100.0,
            controls.volume.muted
        ),
    );
    // Choosing the current output again changes nothing, through the same call as switching.
    if std::env::var_os("CI").is_some()
        && let Some(current) = controls.outputs.iter().find(|device| device.current)
    {
        match mixer.set_output(&current.id) {
            Ok(()) => seen("T51 T54", "the current output made the default again"),
            Err(error) => unseen("T51 T54", error.message),
        }
    }
}

/// What browsers add to the name of a file that is still coming, with the name that it will have.
const PARTIALS: [(&str, &str); 8] = [
    ("x.bin.crdownload", "x.bin"),
    ("Unconfirmed 81223.crdownload", ""),
    ("game.part", "game"),
    ("b.partial", "b"),
    ("c.download", "c"),
    ("d.opdownload", "d"),
    ("e.aria2", "e"),
    ("f.!ut", "f"),
];

fn append(path: &Path, bytes: usize) {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(&vec![0; bytes]))
        .expect("a file that grows");
}

/// T118–T122: partial files followed while they grow and dropped once idle, and a finished file of the internet.
#[test]
fn downloads_are_followed_and_announced() {
    let downloads = folder("downloads");
    let platform =
        SystemPlatform::new(folder("downloads-data"), None).with_user_folders(vec![Folder {
            name: "Downloads".to_string(),
            path: downloads.clone(),
        }]);
    assert_eq!(platform.downloads_folder(), Some(downloads.as_path()));
    let probes = platform.panel_probes();
    let mark = |name: &str| {
        let stream = downloads.join(format!("{name}:Zone.Identifier"));
        fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n").expect("the mark of the internet");
    };
    fs::write(downloads.join("old.zip"), "old").expect("a file");
    mark("old.zip");
    assert!(probes.downloads(&downloads, false).is_empty());
    // Each grows by its own amount, x.bin the most.
    let grow = || {
        for (index, (name, _)) in PARTIALS.iter().enumerate() {
            let units = if index == 0 { 10 } else { index };
            append(&downloads.join(name), units * 8192);
        }
    };
    let mut coming = Vec::new();
    let mut x_bytes = Vec::new();
    grow();
    for _ in 0..6 {
        std::thread::sleep(Duration::from_millis(700));
        grow();
        coming = probes.downloads(&downloads, false);
        let x = coming.iter().find(|file| file.name == "x.bin");
        x_bytes.extend(x.map(|file| file.bytes));
    }
    let mut names: Vec<&str> = coming.iter().map(|file| file.name.as_str()).collect();
    names.sort_unstable();
    let mut expected = PARTIALS.map(|(_, name)| name);
    expected.sort_unstable();
    assert_eq!(names, expected, "{coming:?}");
    assert_eq!(coming[0].name, "x.bin", "the largest first");
    assert!(coming.iter().all(|file| file.speed > 0), "{coming:?}");
    assert!(x_bytes.len() >= 2, "{x_bytes:?}");
    assert!(
        x_bytes.windows(2).all(|pair| pair[0] < pair[1]),
        "{x_bytes:?}"
    );
    seen(
        "T118 T119 T120",
        format!(
            "{} partial files of every ending listed while growing; x.bin {} bytes at {} B/s",
            coming.len(),
            coming[0].bytes,
            coming[0].speed
        ),
    );

    fs::rename(downloads.join("x.bin.crdownload"), downloads.join("x.bin")).expect("renamed");
    mark("x.bin");
    fs::write(downloads.join("copy.bin"), vec![0; 4096]).expect("a copy");
    let coming = probes.downloads(&downloads, false);
    assert!(coming.iter().all(|file| file.name != "x.bin"), "{coming:?}");
    let arrived = probes.arrived();
    let names: Vec<&str> = arrived.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(names, ["x.bin"], "the file with the mark, and it alone");
    let size = fs::metadata(downloads.join("x.bin")).expect("x.bin").len();
    assert_eq!(arrived[0].bytes, size);
    let detail = arrived[0].detail();
    assert!(detail.starts_with("Downloaded · "), "{detail}");
    seen(
        "T122",
        format!("x.bin arrived, \"{detail}\"; the unmarked copy.bin and the old file did not"),
    );

    // Idle for 8 s, the partial files are dropped.
    std::thread::sleep(Duration::from_millis(8200));
    assert!(probes.downloads(&downloads, false).is_empty());
    assert!(probes.arrived().is_empty());
    seen("T118", "partial files gone after 8 s without growing");
    if std::env::var_os("CI").is_some() {
        shows_in_explorer(&platform, &downloads.join("x.bin"));
    }
    let _ = fs::remove_dir_all(downloads);
}

/// T121, T122: a click on a finished download shows it in Explorer, whose window is closed again.
fn shows_in_explorer(platform: &SystemPlatform, file: &Path) {
    let folder = file
        .parent()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !platform.reveal_found(file) {
        return unseen("T121 T122", "Windows did not open Explorer");
    }
    let explorer = within(Duration::from_secs(8), || {
        platform
            .app_windows()?
            .into_iter()
            .find(|window| window.class == "CabinetWClass" && window.title.contains(&folder))
    });
    match explorer {
        Some(window) => {
            // SAFETY: a message without pointers.
            unsafe { PostMessageW(window.id as usize as HWND, WM_CLOSE, 0, 0) };
            seen(
                "T121 T122",
                "Explorer opened on the download's folder (/select), which runs nothing",
            );
        }
        None => unseen("T121 T122", "no Explorer window of the folder within 8 s"),
    }
}

/// T3 Code's runs: Claude at work, Codex done a minute ago, and one done an hour ago.
const RUNS: &str = r#"
    create table orchestration_v2_projection_runs
        (provider_instance_id text, provider text, payload_json text, completed_at text, requested_at text);
    insert into orchestration_v2_projection_runs values
        ('claudeAgent', 'claude', '{"modelSelection":{"model":"claude-opus"}}', null,
            strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
        ('codex', 'codex', '{"modelSelection":{"model":"gpt-5"}}',
            strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-60 seconds'),
            strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-90 seconds')),
        ('antigravity', 'antigravity', '{}',
            strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 hour'),
            strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-2 hours'));
"#;

/// Writes a database with Windows' own SQLite, with which the panel reads T3 Code's.
fn database(path: &Path, sql: &str) {
    type Open = unsafe extern "system" fn(*const u8, *mut *mut c_void) -> i32;
    type Exec = unsafe extern "system" fn(
        *mut c_void,
        *const u8,
        *const c_void,
        *mut c_void,
        *mut c_void,
    ) -> i32;
    type Close = unsafe extern "system" fn(*mut c_void) -> i32;
    let name = wide("winsqlite3.dll");
    // SAFETY: a name that ends with a zero; the library stays loaded.
    let library = unsafe {
        LoadLibraryExW(
            name.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    assert!(!library.is_null(), "no winsqlite3.dll");
    let function = |name: &CStr| {
        // SAFETY: a loaded library and a name that ends with a zero.
        unsafe { GetProcAddress(library, name.as_ptr().cast()) }.expect("SQLite's function")
    };
    let path = CString::new(path.to_str().expect("a path in UTF-8")).expect("a path");
    let sql = CString::new(sql).expect("SQL");
    // SAFETY: each function as `sqlite3.h` declares it; the strings end with a zero.
    unsafe {
        let open = std::mem::transmute::<unsafe extern "system" fn() -> isize, Open>(function(
            c"sqlite3_open",
        ));
        let exec = std::mem::transmute::<unsafe extern "system" fn() -> isize, Exec>(function(
            c"sqlite3_exec",
        ));
        let close = std::mem::transmute::<unsafe extern "system" fn() -> isize, Close>(function(
            c"sqlite3_close",
        ));
        let mut database = std::ptr::null_mut();
        assert_eq!(open(path.as_ptr().cast(), &mut database), 0, "no database");
        let done = exec(
            database,
            sql.as_ptr().cast(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        close(database);
        assert_eq!(done, 0, "not written");
    }
}

/// T14, T128–T131: the agents' limits and who is at work, from files as T3 Code, Claude Code and Codex keep them.
#[test]
fn ai_limits_and_who_is_at_work_are_read() {
    let profile = folder("limits");
    let places = Places {
        t3: profile.join(".t3"),
        claude: profile.join(".claude.json"),
        codex: profile.join(".codex").join("sessions"),
    };
    let now = Utc::now().timestamp();
    let at = |after: i64| {
        let time = DateTime::from_timestamp(now + after, 0).expect("a time");
        time.to_rfc3339()
    };
    let write = |path: &Path, text: String| {
        fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        fs::write(path, text).expect("a file");
    };
    let window = |id: &str, label: &str, used: u8, minutes: u32| {
        json!({"id": id, "label": label, "usedPercent": used, "windowDurationMins": minutes,
            "resetsAt": at(3600)})
    };
    let cache = |name: &str, instance: &str, checked: i64, windows: Value| {
        let limits = json!({"checkedAt": at(checked), "windows": windows});
        json!({"displayName": name, "instanceId": instance, "usageLimits": limits}).to_string()
    };
    let caches = places.t3.join("caches");
    let groups = json!([
        window("gemini-5h", "Session", 12, 300),
        window("gemini-weekly", "Weekly", 30, 10080),
        window("claude-gpt-5h", "Claude and GPT session", 5, 300),
        window("claude-gpt-weekly", "Claude and GPT weekly", 8, 10080),
    ]);
    write(
        &caches.join("antigravity.json"),
        cache("Antigravity", "antigravity", -30, groups),
    );
    // Read eight days ago: of no agent in use.
    write(
        &caches.join("cursor.json"),
        cache(
            "Cursor",
            "cursor",
            -8 * 86400,
            json!([window("5h", "Session", 50, 300)]),
        ),
    );
    let claude = |five_hour: u8, resets: i64| {
        json!({"cachedUsageUtilization": {"fetchedAtMs": (now - 20) * 1000, "utilization": {
            "five_hour": {"utilization": five_hour, "resets_at": at(resets)},
            "seven_day": {"utilization": 20, "resets_at": at(2 * 86400)},
        }}})
        .to_string()
    };
    write(&places.claude, claude(91, -60));
    let session = json!({"timestamp": at(-40), "payload": {"rate_limits": {"limit_id": "codex",
        "primary": {"used_percent": 40, "window_minutes": 300, "resets_at": now + 3600},
        "secondary": {"used_percent": 99.8, "window_minutes": 10080, "resets_at": now + 4 * 86400},
    }}});
    let day = places.codex.join("2027").join("01").join("01");
    write(&day.join("rollout.jsonl"), format!("{session}\n"));

    let mut reader = Reader::new(Some(places.clone()));
    let agents = reader.agents(now);
    let names: Vec<(&str, &str)> = agents
        .iter()
        .map(|agent| (agent.name.as_str(), agent.group.as_str()))
        .collect();
    let expected = [
        ("Claude", ""),
        ("Codex", ""),
        ("Antigravity", "Claude + GPT"),
        ("Antigravity", "Gemini"),
    ];
    assert_eq!(names, expected);
    assert!(
        agents.iter().all(|agent| agent.windows.len() == 2),
        "{agents:?}"
    );
    let page = limits::page(&agents, &[], true, now);
    assert_eq!(page[0].windows[0].number, "100%", "past its reset, 0% used");
    assert_eq!(
        page[1].counting, 1,
        "a spent week takes the session's place"
    );
    let mut alerts = Alerts::default();
    assert_eq!(alerts.check(&agents, true, now), None, "said on first read");

    let userdata = places.t3.join("userdata");
    fs::create_dir_all(&userdata).expect("a folder");
    database(&userdata.join("statev2.sqlite"), RUNS);
    let runtime = userdata.join("server-runtime.json");
    write(&runtime, json!({"pid": std::process::id()}).to_string());
    let uses = reader.uses();
    let at_work: Vec<(&str, &str, bool)> = uses
        .iter()
        .map(|one| {
            let working = one.ended.is_none();
            (one.provider.as_str(), one.model.as_str(), working)
        })
        .collect();
    let working = [
        ("claudeAgent", "claude-opus", true),
        ("codex", "gpt-5", false),
    ];
    assert_eq!(at_work, working);
    let picked: Vec<&str> = limits::shown(&agents, "", &uses, now)
        .iter()
        .map(|agent| agent.name.as_str())
        .collect();
    assert_eq!(picked, ["Claude", "Codex"]);
    // Closed, T3 Code has nobody at work.
    write(&runtime, json!({"pid": u32::MAX - 3}).to_string());
    assert!(reader.uses().is_empty());

    std::thread::sleep(Duration::from_millis(100));
    write(&places.claude, claude(95, 7200));
    let alert = alerts.check(&reader.agents(now), true, now);
    let alert = alert.expect("an alert at 90% used");
    assert_eq!(alert.title, "Claude: 5% left");
    assert!(
        alert.detail.starts_with("5 hours · resets in "),
        "{}",
        alert.detail
    );
    seen(
        "T128 T129 T130",
        format!(
            "T3 Code's cache with Antigravity's two groups, Claude Code's and Codex's own files without T3, an \
             8-day-old reading dropped, 100% left past a reset, a spent week first: {names:?}"
        ),
    );
    seen(
        "T14 T131",
        format!(
            "T3 Code's database read with winsqlite3, at work {at_work:?}; alert \"{}\" ({})",
            alert.title, alert.detail
        ),
    );
    let _ = fs::remove_dir_all(profile);
}

/// T31, T91, T100–T105: the saved city's weather from Open-Meteo.
#[test]
fn the_weather_is_asked_of_open_meteo() {
    let platform = SystemPlatform::new(folder("weather"), None);
    let get = |url: &str| platform.get_json(url, 7000).ok();
    if let Err(problem) = weather::lookup("Pune", &get) {
        return unseen(
            "T31 T91 T100 T101 T102 T104 T105",
            format!("Open-Meteo did not find Pune: {problem:?}"),
        );
    }
    let now = Utc::now().timestamp_millis();
    let mut read = PanelWeather::default();
    read.refresh(Some("Pune"), now, &get);
    match read.forecast(false, now) {
        Some(forecast) => seen(
            "T31 T91 T100 T101 T102 T104",
            format!(
                "{} {}° {}, {}° to {}°; {} hours, {} days",
                forecast.city,
                forecast.temp,
                cards::sky(forecast.code),
                forecast.low,
                forecast.high,
                forecast.hours.len(),
                forecast.days.len()
            ),
        ),
        None => unseen("T104", "Open-Meteo found Pune but gave no forecast"),
    }
    match weather::lookup("Qqzzxxvvbb", &get) {
        Err(CityProblem::NotFound) => seen("T105", "Pune found, a made-up city not"),
        other => unseen("T105", format!("a made-up city: {other:?}")),
    }
}

/// Presses a button of the panel's Media page: what the test's player heard, or why not.
fn press(player: &mut Player, vlc: &Started, action: &Action) -> String {
    match player.act(action) {
        Some(Ok(())) => vlc
            .says(Duration::from_secs(3))
            .unwrap_or_else(|| "nothing".to_string()),
        Some(Err(error)) => error.message,
        None => "not a player's button".to_string(),
    }
}

/// T71–T81, T84–T86: a media session made as a player makes one, read and driven by the panel's player.
#[test]
fn a_media_session_is_read_and_driven() {
    let rows = "T71 T72 T73 T74 T78 T79 T80 T81 T84 T85 T86";
    let dir = folder("media");
    // Before the first look, so that why a cover does not come is kept.
    let _ = notch_log();
    let mut player = Player::new();
    match player.sample(false, false) {
        None => seen("T77", "no media session: nothing plays"),
        Some(media) => unseen("T77", format!("{} plays already", media.app)),
    }
    // Named as VLC, whose name the panel knows.
    let vlc = match start(&dir, "vlc", "player") {
        Ok(vlc) => vlc,
        Err(error) => return unseen(rows, format!("the player did not start: {error}")),
    };
    let said = vlc.says(Duration::from_secs(10));
    if said.as_deref() != Some("ready") {
        return unseen(
            rows,
            format!("no media session could be made here: {said:?}"),
        );
    }
    let Some(media) = within(Duration::from_secs(5), || {
        player
            .sample(false, false)
            .filter(|media| media.title == SONG)
    }) else {
        return unseen(rows, "Windows listed no session of the test's player");
    };
    check(
        "T71",
        media.playing && media.artist == ARTIST && media.album == ALBUM,
        format!(
            "{:?} by {:?} on {:?}, playing: {}",
            media.title, media.artist, media.album, media.playing
        ),
    );
    check(
        "T72",
        media.app == "VLC",
        format!("vlc.exe is named {:?}", media.app),
    );
    std::thread::sleep(Duration::from_millis(1200));
    let later = player
        .sample(false, false)
        .map_or(0.0, |media| media.position_secs);
    check(
        "T80",
        (0.5..3.0).contains(&(later - media.position_secs)),
        format!(
            "{:.1} of {:.0} s, then {later:.1} s 1.2 s later, counted between the player's reports",
            media.position_secs, media.duration_secs
        ),
    );
    match within(Duration::from_secs(4), || {
        player
            .sample(false, false)
            .filter(|media| media.art.is_some())
    }) {
        Some(Media {
            art: Some(art),
            accent,
            ..
        }) => {
            let (width, height) = (art.width, art.height);
            check(
                "T73",
                width == 160 && height == 160,
                format!("the thumbnail's middle square, {width}x{height}"),
            );
            let [red, green, blue] = accent;
            check(
                "T74",
                red > 150 && green < red && blue < red,
                format!("the coral cover's accent is {accent:?}"),
            );
        }
        _ => {
            let written = fs::read_to_string(notch_log()).unwrap_or_default();
            let why: Vec<&str> = written
                .lines()
                .filter(|line| line.contains(" cover: "))
                .collect();
            unseen(
                "T73 T74",
                format!("the thumbnail did not come; notch.log says {why:?}"),
            );
        }
    }
    match within(Duration::from_secs(8), || {
        player.sample(true, false)?.lyrics
    }) {
        Some(lines) => seen(
            "T84 T85 T86",
            format!(
                "{} synced lines of lrclib.net for the cleaned title, the first at {:.1} s",
                lines.len(),
                lines.first().map_or(0.0, |line| line.0)
            ),
        ),
        None => unseen("T84 T85 T86", "no synced lyrics from lrclib.net within 8 s"),
    }

    let heard = press(&mut player, &vlc, &Action::PlayPause);
    check(
        "T81",
        heard == "button 0" || heard == "button 1",
        format!("play/pause reached the player as {heard}"),
    );
    match within(Duration::from_secs(2), || {
        player.sample(false, false).filter(|media| !media.playing)
    }) {
        Some(paused) => {
            std::thread::sleep(Duration::from_millis(500));
            let held = player
                .sample(false, false)
                .map_or(0.0, |media| media.position_secs);
            check(
                "T80 T81",
                (held - paused.position_secs).abs() < 0.1,
                format!("paused, the position stays at {held:.1} s"),
            );
        }
        None => unseen("T81", "the player did not show as paused"),
    }
    for (rows, action, expected) in [
        ("T81", Action::PlayPause, "button 0"),
        ("T81", Action::Next, "button 6"),
        ("T81", Action::Previous, "button 7"),
        ("T79", Action::Seek(0.5), "seek 177"),
    ] {
        let heard = press(&mut player, &vlc, &action);
        check(
            rows,
            heard == expected,
            format!("{action:?} reached the player as {heard}"),
        );
    }
    match player.act(&Action::OpenPlayer) {
        Some(Ok(())) => seen("T78", "the window titled with the song brought forward"),
        Some(Err(error)) => unseen("T78", error.message),
        None => unseen("T78", "not a player's button"),
    }
    drop(vlc);
    let gone = within(Duration::from_secs(3), || {
        player.sample(false, false).is_none().then_some(())
    });
    check(
        "T77",
        gone.is_some(),
        "nothing plays once the player closed",
    );
    let _ = fs::remove_dir_all(dir);
}
