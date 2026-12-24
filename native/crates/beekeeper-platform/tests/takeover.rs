use std::fs;
use std::path::PathBuf;

use beekeeper_platform::takeover::{before_the_first_copy, is_electron_app};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bk-takeover-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("resources")).unwrap();
    dir
}

#[test]
fn the_electron_app_is_closed_once_before_its_books_are_first_copied() {
    let data = folder("copy").join("data");
    let mut closed = 0;
    for _ in 0..3 {
        before_the_first_copy(&data, || closed += 1).unwrap();
    }
    assert_eq!(closed, 1);
    fs::remove_dir_all(data.parent().unwrap()).unwrap();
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

/// A program that waits a minute, under the Electron app's name, is found and ended; nothing else is.
#[cfg(windows)]
#[test]
fn the_electron_app_is_ended() {
    let electron = folder("running");
    fs::write(electron.join("resources").join("app.asar"), "").unwrap();
    let exe = electron.join("Beekeeper.exe");
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    fs::copy(
        PathBuf::from(system).join("System32").join("PING.EXE"),
        &exe,
    )
    .unwrap();
    let mut child = std::process::Command::new(&exe)
        .args(["-n", "60", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let dir = electron.clone();
    let closed = beekeeper_platform::takeover::close(|path| {
        path.starts_with(&dir) && is_electron_app(path, std::path::Path::new(""))
    });
    assert_eq!(closed, 1);
    let started = std::time::Instant::now();
    child.wait().unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
    fs::remove_dir_all(electron).unwrap();
}
