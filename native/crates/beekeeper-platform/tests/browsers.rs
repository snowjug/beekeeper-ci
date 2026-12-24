//! A browser that is named is really started with the address. It opens a window, so it runs on the CI runner only.

#![cfg(windows)]

use std::time::{Duration, Instant};

use beekeeper_core::actions::{Browser, Platform};
use beekeeper_platform::SystemPlatform;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// The processes of `image` that were given the address.
fn given(system: &mut System, image: &str, url: &str) -> Vec<Pid> {
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    system
        .processes()
        .iter()
        .filter(|(_, process)| {
            process.name().eq_ignore_ascii_case(image)
                && process.cmd().iter().any(|arg| arg.to_string_lossy() == url)
        })
        .map(|(pid, _)| *pid)
        .collect()
}

/// Starts the address in the browser, finds the process of `image` that was given it, and ends that.
fn start_and_find(browser: Browser, image: &str) {
    let platform = SystemPlatform::new(std::env::temp_dir(), None);
    let url = format!(
        "https://example.com/?beekeeper={}-{image}",
        std::process::id()
    );
    let start = Instant::now();
    assert!(platform.open_in(browser, &url), "{image} did not start");
    println!("{image} was started in {:?}", start.elapsed());
    let mut system = System::new();
    let found = loop {
        let found = given(&mut system, image, &url);
        if !found.is_empty() || start.elapsed() > Duration::from_secs(30) {
            break found;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    for pid in &found {
        if let Some(process) = system.process(*pid) {
            process.kill();
        }
    }
    assert!(!found.is_empty(), "no {image} was given {url}");
}

#[test]
fn edge_is_started_with_the_address() {
    if std::env::var_os("CI").is_some() {
        start_and_find(Browser::Edge, "msedge.exe");
    }
}

/// The CI runner has Chrome and Firefox too.
#[test]
fn chrome_and_firefox_are_started_with_the_address() {
    if std::env::var_os("CI").is_some() {
        start_and_find(Browser::Chrome, "chrome.exe");
        start_and_find(Browser::Firefox, "firefox.exe");
    }
}
