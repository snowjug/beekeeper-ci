//! The actions that Windows takes itself, with no program to start, as the CI runner has them (no sound device, no
//! panel, nothing playing). Each prints how long it took.

#![cfg(windows)]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use beekeeper_core::actions::{ErrorKind, MediaAction, MediaOutcome, Platform};
use beekeeper_core::apps::{AppKind, InstalledApp};
use beekeeper_core::processes::RunningProcess;
use beekeeper_platform::SystemPlatform;
use sysinfo::{Pid, ProcessesToUpdate, System};

fn platform() -> SystemPlatform {
    SystemPlatform::new(std::env::temp_dir(), None)
}

fn timed<T>(name: &str, act: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let result = act();
    println!("{name}: {:?}", started.elapsed());
    result
}

#[test]
fn the_volume_is_read_and_set_where_there_is_a_device() {
    let platform = platform();
    match timed("volume", || platform.volume()) {
        Ok(volume) => {
            let set = timed("set volume", || platform.set_volume(volume.percent)).unwrap();
            assert_eq!(set.percent, volume.percent);
        }
        Err(error) => assert_eq!(error.kind, ErrorKind::Unsupported, "{}", error.message),
    }
}

#[test]
fn the_brightness_is_read_where_a_panel_has_one() {
    let level = timed("brightness", || platform().brightness()).unwrap();
    assert!(level.is_none_or(|level| level <= 100));
}

#[test]
fn dark_mode_is_toggled_and_put_back() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let platform = platform();
    let now = timed("toggle", || platform.set_dark_mode(None)).unwrap();
    assert_eq!(platform.set_dark_mode(None).unwrap(), !now);
}

#[test]
fn pause_asks_the_media_session() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let outcome = timed("pause", || platform().control_media(MediaAction::Pause));
    assert_eq!(outcome.unwrap(), MediaOutcome::Nothing);
}

/// The CI runner is elevated: what Beekeeper opens then is started by the desktop's Explorer, not by Beekeeper.
#[test]
fn an_elevated_beekeeper_does_not_start_programs_itself() {
    if !beekeeper_platform::elevated() || std::env::var_os("CI").is_none() {
        return;
    }
    let listed = || {
        let mut system = System::new();
        system.refresh_processes(ProcessesToUpdate::All, true);
        system
    };
    let prompts = |system: &System| -> Vec<Pid> {
        system
            .processes()
            .iter()
            .filter(|(_, process)| process.name().eq_ignore_ascii_case("cmd.exe"))
            .map(|(&pid, _)| pid)
            .collect()
    };
    let before = prompts(&listed());
    let prompt = InstalledApp::new("Command Prompt", AppKind::Builtin, "cmd.exe");
    if let Err(error) = timed("launch", || platform().launch_app(&prompt)) {
        // No desktop to ask: nothing is started, by Beekeeper or by an Explorer of its own.
        println!("refused: {}", error.message);
        std::thread::sleep(Duration::from_secs(2));
        let started = prompts(&listed());
        assert!(
            started.iter().all(|pid| before.contains(pid)),
            "started anyway"
        );
        return;
    }
    let asked = Instant::now();
    loop {
        let now = listed();
        let new: Vec<Pid> = prompts(&now)
            .into_iter()
            .filter(|pid| !before.contains(pid))
            .collect();
        if !new.is_empty() {
            for pid in new {
                let process = now.process(pid).unwrap();
                let parent = process.parent().map(Pid::as_u32);
                process.kill();
                assert_ne!(parent, Some(std::process::id()), "Beekeeper started it");
            }
            return;
        }
        assert!(
            asked.elapsed() < Duration::from_secs(10),
            "no Command Prompt"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_program_is_ended_only_while_it_is_the_one_that_was_checked() {
    let mut child = Command::new("ping.exe")
        .args(["-n", "60", "127.0.0.1"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let program = RunningProcess {
        pid: child.id(),
        name: "ping".into(),
        title: String::new(),
    };
    let other = RunningProcess {
        name: "notepad".into(),
        ..program.clone()
    };
    let platform = platform();
    platform.end_process(&other).unwrap();
    assert!(
        child.try_wait().unwrap().is_none(),
        "another program's id ended it"
    );
    timed("end", || platform.end_process(&program)).unwrap();
    let asked = Instant::now();
    while child.try_wait().unwrap().is_none() && asked.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let ended = child.try_wait().unwrap().is_some();
    let _ = child.kill();
    assert!(ended, "it was not ended");
}
