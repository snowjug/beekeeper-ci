use std::fs;
use std::path::PathBuf;

use beekeeper_platform::takeover::{is_electron_app, mark_taken_over, taken_over};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bk-takeover-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("resources")).unwrap();
    dir
}

#[test]
fn the_electron_apps_books_are_marked_copied_only_once_each_one_is() {
    let dir = folder("copy");
    let (electron, data) = (dir.join("electron"), dir.join("data"));
    fs::create_dir_all(&electron).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(electron.join("notes.json"), "[]").unwrap();
    let books = ["timers.json", "notes.json"];
    mark_taken_over(&data, Some(&electron), &books).unwrap();
    assert!(!taken_over(&data));
    fs::write(data.join("notes.json"), "[]").unwrap();
    // The Electron app has no timers, so there are none to copy.
    mark_taken_over(&data, Some(&electron), &books).unwrap();
    assert!(taken_over(&data));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_the_electron_apps_beekeeper_is_taken_over() {
    let electron = folder("electron");
    fs::write(electron.join("resources").join("app.asar"), "").unwrap();
    let ours = folder("native");
    let own = ours.join("beekeeper.exe");
    assert!(is_electron_app(&electron.join("Beekeeper.exe"), &own));
    // Ourselves, a Beekeeper without the app's code, and another program of the same maker are left alone.
    assert!(!is_electron_app(&own, &own));
    assert!(!is_electron_app(
        &ours.join("Beekeeper.exe"),
        &electron.join("x.exe")
    ));
    assert!(!is_electron_app(
        &electron.join("Beekeeper Studio.exe"),
        &own
    ));
    fs::remove_dir_all(electron).unwrap();
    fs::remove_dir_all(ours).unwrap();
}

/// The Electron app, here a program that waits a minute under its name, is seen while it runs, and not once it is gone.
#[cfg(windows)]
#[test]
fn the_electron_app_is_seen_while_it_runs() {
    let electron = folder("running");
    fs::write(electron.join("resources").join("app.asar"), "").unwrap();
    let exe = electron.join("Beekeeper.exe");
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    fs::copy(
        PathBuf::from(system).join("System32").join("PING.EXE"),
        &exe,
    )
    .unwrap();
    let dir = electron.clone();
    let runs = || {
        beekeeper_platform::takeover::running(|path| {
            path.starts_with(&dir) && is_electron_app(path, std::path::Path::new(""))
        })
    };
    assert!(!runs());
    let mut child = std::process::Command::new(&exe)
        .args(["-n", "60", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    assert!(runs());
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!runs());
    fs::remove_dir_all(electron).unwrap();
}
