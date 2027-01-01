//! Left alone, the notch costs next to nothing: nothing is drawn while nothing moves. In a process of its own, so that
//! the other tests' work is not counted.
#![cfg(windows)]

use std::sync::Arc;
use std::time::Duration;

use beekeeper_core::panel::{Action, Page, Panel};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

struct Still;

impl Panel for Still {
    fn act(&self, _: Action) {}
    fn showing(&self, _: Option<Page>) {}
}

/// The processor time that this process has used, in all its threads.
fn processor_time() -> Duration {
    let mut times = [FILETIME::default(); 4];
    let [created, ended, kernel, user] = &mut times;
    unsafe { GetProcessTimes(GetCurrentProcess(), created, ended, kernel, user) }
        .expect("process times");
    let ticks = |t: &FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    // Ticks of 100 ns
    Duration::from_nanos((ticks(&times[2]) + ticks(&times[3])) * 100)
}

#[test]
fn idle_the_glass_costs_next_to_nothing() {
    let notch = beekeeper_notch::start(Arc::new(Still), Arc::new(|_| {})).expect("the notch");
    // The first frames, and the glass settling into place
    std::thread::sleep(Duration::from_secs(3));
    let before = processor_time();
    std::thread::sleep(Duration::from_secs(4));
    let used = processor_time() - before;
    notch.quit();
    let (build, file) = if cfg!(debug_assertions) {
        ("debug", "notch-idle.txt")
    } else {
        ("release", "notch-idle-release.txt")
    };
    let line = format!("notch idle: {used:?} of processor time in 4 s ({build})");
    println!("{line}");
    // For the CI's report
    if let Some(repo) = std::env::var_os("GITHUB_WORKSPACE") {
        let dir = std::path::PathBuf::from(repo).join("native-result");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(file), &line);
    }
    // Far above what it should use, and far below what a loop that keeps drawing would.
    assert!(
        used < Duration::from_secs(1),
        "idle, the notch used {used:?} in 4 s"
    );
}
