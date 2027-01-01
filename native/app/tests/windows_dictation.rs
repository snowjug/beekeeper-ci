//! Dictation in the built app on real Windows, end to end: the Windows voice says a sentence into a recording that takes
//! the microphone's place (BEEKEEPER_MIC_WAV), Alt+Shift+D dictates it, and the words must arrive once in a text box of
//! this test. Only on a CI machine with sherpa-onnx (`GITHUB_ACTIONS`, BEEKEEPER_SHERPA_LIB): it presses global
//! shortcuts, and the app downloads its listening model, which is removed again. A picture of the pill, the app's log and
//! how far the test got go to `native-result/shots/`, the two logs named as pictures, as CI keeps only pictures there.
#![cfg(windows)]

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::Platform;
use beekeeper_core::speech::{LISTENING_PACK, listening_catalog};
use beekeeper_platform::SystemPlatform;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    KEYEVENTF_KEYUP, SetFocus, VK_MENU, VK_SHIFT, keybd_event,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, FindWindowW, GetForegroundWindow,
    GetWindowTextLengthW, GetWindowTextW, MSG, PM_REMOVE, PeekMessageW, SetForegroundWindow,
    TranslateMessage, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

/// `ES_MULTILINE | ES_AUTOVSCROLL` of an edit control.
const MULTILINE: u32 = 0x0004 | 0x0040;
const SAID: &str = "Please send the report to the team tomorrow morning.";
/// A test stuck in a call that never returns ends itself, rather than let CI cut the whole test step off.
const STUCK: Duration = Duration::from_secs(420);

/// The app, ended with its child processes, which would keep the test's output open.
struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        end(self.0.id());
        let _ = self.0.wait();
    }
}

fn end(process: u32) {
    let _ = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &process.to_string()])
        .stdout(Stdio::null())
        .status();
}

/// Says how far the test is, as it goes: a step that CI cuts off keeps this file and the last lines of the output.
#[derive(Clone)]
struct Steps {
    started: Instant,
    file: PathBuf,
}

impl Steps {
    fn note(&self, step: &str) {
        let line = format!("dictation test, {:?}: {step}", self.started.elapsed());
        // Not captured by the test harness.
        let _ = writeln!(std::io::stdout(), "{line}");
        let appending = File::options().append(true).create(true).open(&self.file);
        if let Ok(mut file) = appending {
            let _ = writeln!(file, "{line}");
        }
    }
}

struct Edit(HWND);

impl Drop for Edit {
    fn drop(&mut self) {
        // SAFETY: the window that was made here.
        unsafe { DestroyWindow(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// An unassigned key: pressed while Alt is held, its release opens no window's menu.
const MASK_KEY: u8 = 0xE8;

/// A text box in front, with the keyboard.
fn edit() -> Edit {
    let (class, title) = (wide("EDIT"), wide(""));
    // SAFETY: a system class and strings that end in a nul.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | MULTILINE,
            40,
            40,
            640,
            400,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        )
    };
    assert!(!window.is_null(), "no window");
    // Only the process that had the last input takes the foreground: a press of Alt makes that this one. Alt alone would
    // open this window's menu, whose own loop never returns to the test.
    press(&[VK_MENU as u8, MASK_KEY]);
    // SAFETY: the window made above.
    unsafe {
        SetForegroundWindow(window);
        SetFocus(window);
    }
    Edit(window)
}

fn press(keys: &[u8]) {
    // SAFETY: keys pressed, and let go in the reverse order.
    unsafe {
        for &key in keys {
            keybd_event(key, 0, 0, 0);
        }
        for &key in keys.iter().rev() {
            keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

fn pump() {
    // SAFETY: a zeroed MSG is a valid place for a message.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: the messages of this thread's windows.
    unsafe {
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// The text box is answered meanwhile: what is typed into it arrives as its messages.
fn pump_for(time: Duration) {
    let started = Instant::now();
    while started.elapsed() < time {
        pump();
        thread::sleep(Duration::from_millis(5));
    }
}

/// Fails, with the end of the app's log, when `done` does not come within `limit`.
fn wait(what: &str, limit: Duration, log: &Path, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        if started.elapsed() >= limit {
            let log = fs::read_to_string(log).unwrap_or_default();
            let lines: Vec<&str> = log.lines().collect();
            let end = lines[lines.len().saturating_sub(20)..].join("\n");
            panic!("{what} within {limit:?}\n{end}");
        }
        pump_for(Duration::from_millis(20));
    }
}

fn text_of(window: &Edit) -> String {
    // SAFETY: the window made above, and a buffer of the length given.
    unsafe {
        let length = GetWindowTextLengthW(window.0);
        let mut buffer = vec![0u16; usize::try_from(length).unwrap_or(0) + 1];
        let got = GetWindowTextW(window.0, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..usize::try_from(got).unwrap_or(0)])
    }
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The Windows voice says `text` into a 16 kHz mono recording, after a short silence.
fn say(text: &str, to: &Path) {
    let script = format!(
        "Add-Type -AssemblyName System.Speech; \
         $format = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, 'Sixteen', 'Mono'); \
         $prompt = New-Object System.Speech.Synthesis.PromptBuilder; \
         $prompt.AppendBreak([TimeSpan]::FromMilliseconds(500)); $prompt.AppendText('{text}'); \
         $voice = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
         $voice.SetOutputToWaveFile('{}', $format); $voice.Speak($prompt); $voice.Dispose()",
        to.display()
    );
    let done = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .expect("PowerShell runs");
    assert!(
        done.success() && to.is_file(),
        "the Windows voice said nothing"
    );
}

#[test]
fn what_is_said_is_typed_once_into_the_window_with_the_keyboard() {
    if std::env::var_os("GITHUB_ACTIONS").is_none()
        || std::env::var_os("BEEKEEPER_SHERPA_LIB").is_none()
    {
        eprintln!("Only on a CI machine with sherpa-onnx: it presses global shortcuts.");
        return;
    }
    let folder = std::env::temp_dir().join(format!("bk-dictation-{}", std::process::id()));
    let shots = std::env::var_os("GITHUB_WORKSPACE").map_or_else(
        || folder.clone(),
        |workspace| PathBuf::from(workspace).join("native-result").join("shots"),
    );
    let data = folder.join("Beekeeper");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&shots).unwrap();
    // English: the app hears it all itself, and Whisper reads nothing again.
    fs::write(
        data.join("settings.json"),
        r#"{"onboarding":{"completed":true},"dictation":{"language":"en"}}"#,
    )
    .unwrap();
    let steps = Steps {
        started: Instant::now(),
        file: shots.join("rust-dictation-steps.txt.png"),
    };
    let wav = folder.join("said.wav");
    say(SAID, &wav);
    steps.note("the sentence recorded");
    let recording =
        Duration::from_millis(fs::metadata(&wav).unwrap().len().saturating_sub(46) / 32);
    // The app keeps its models in its own folder of the roaming profile.
    let pack = &listening_catalog()[LISTENING_PACK];
    let model = PathBuf::from(std::env::var_os("APPDATA").expect("APPDATA"))
        .join("com.atharv.beekeeper.native/models/speech")
        .join(LISTENING_PACK);
    let had_model = pack.installed_in(&model);

    let log_path = shots.join("rust-dictation-log.txt.png");
    let log = File::create(&log_path).unwrap();
    let app = App(Command::new(env!("CARGO_BIN_EXE_beekeeper"))
        .env("BEEKEEPER_USER_DATA", &data)
        .env("BEEKEEPER_MIC_WAV", &wav)
        .env("BEEKEEPER_LATENCY", "1")
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("the app starts"));
    let (process, stuck) = (app.0.id(), steps.clone());
    thread::spawn(move || {
        thread::sleep(STUCK);
        stuck.note("stuck: ending the app and the test");
        end(process);
        std::process::exit(101);
    });
    steps.note("the app started");
    let pill = wide("Beekeeper Dictation");
    wait(
        "the dictation pill",
        Duration::from_secs(60),
        &log_path,
        || {
            // SAFETY: the title ends with a zero and lives through the call.
            !unsafe { FindWindowW(null(), pill.as_ptr()) }.is_null()
        },
    );
    steps.note("the dictation pill made");
    wait(
        "the listening model",
        Duration::from_secs(240),
        &log_path,
        || pack.installed_in(&model),
    );
    steps.note("the listening model there");
    // The app loads it as soon as it is there, and the pill's page takes a moment more.
    thread::sleep(Duration::from_secs(5));

    let window = edit();
    steps.note("the text box made");
    pump();
    // SAFETY: no arguments.
    if unsafe { GetForegroundWindow() } != window.0 {
        steps.note("skipped: the test window could not take the keyboard");
        return;
    }
    let expected = ["please", "send", "report", "team", "tomorrow", "morning"];
    let times = |text: &str, word: &str| words(text).iter().filter(|heard| *heard == word).count();
    // One word of the voice may be heard wrong.
    let heard = |text: &str| {
        let found = expected.iter().filter(|word| times(text, word) > 0).count();
        found >= expected.len() - 1
    };
    let pressed = Instant::now();
    press(&[VK_MENU as u8, VK_SHIFT as u8, b'D']);
    steps.note("the dictation shortcut pressed");
    pump_for(Duration::from_millis(1500));
    let platform = SystemPlatform::new(folder.join("platform"), None);
    let picture = platform.capture_screen().expect("a screenshot");
    fs::write(shots.join("rust-dictation.png"), picture.png).unwrap();
    steps.note("the screen photographed");
    wait("the words", Duration::from_secs(40), &log_path, || {
        heard(&text_of(&window))
    });
    let typed = pressed.elapsed();
    press(&[VK_MENU as u8, VK_SHIFT as u8, b'D']);
    // What is still to come once it ends would come now.
    pump_for(Duration::from_secs(3));
    let text = text_of(&window);
    let line = format!("dictated after {typed:?} (a recording of {recording:?}): {text:?}");
    steps.note(&line);
    drop(app);
    let mut log = File::options().append(true).open(&log_path).unwrap();
    writeln!(log, "{line}").unwrap();

    let once = expected.iter().all(|word| times(&text, word) <= 1);
    assert!(heard(&text) && once, "said once: {text:?}");
    if !had_model {
        let _ = fs::remove_dir_all(&model);
    }
    let _ = fs::remove_dir_all(&folder);
}
