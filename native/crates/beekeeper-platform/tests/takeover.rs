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
    let mut asked = 0;
    // One that does not close keeps its books, and is asked again at the next start.
    assert!(
        !before_the_first_copy(&data, || {
            asked += 1;
            false
        })
        .unwrap()
    );
    for _ in 0..3 {
        assert!(
            before_the_first_copy(&data, || {
                asked += 1;
                true
            })
            .unwrap()
        );
    }
    assert_eq!(asked, 2);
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
    assert_eq!(closed, Some(1));
    let started = std::time::Instant::now();
    child.wait().unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
    fs::remove_dir_all(electron).unwrap();
}

/// A program is only ended once its windows have answered: one that hangs has not saved, and is left running.
#[cfg(windows)]
#[test]
fn a_program_that_does_not_answer_in_time_has_not_saved() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    };

    let hangs = Arc::new(AtomicBool::new(false));
    let (ready, created) = std::sync::mpsc::channel();
    let flag = hangs.clone();
    let window = std::thread::spawn(move || {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a hidden window of this thread, which answers what is sent while it looks, and ends it here.
        unsafe {
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!window.is_null());
            ready.send(()).unwrap();
            let mut message: MSG = std::mem::zeroed();
            while !flag.load(Ordering::SeqCst) {
                while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&message);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_secs(8));
            DestroyWindow(window);
        }
    });
    created.recv().unwrap();
    let own = [std::process::id()];
    assert!(beekeeper_platform::takeover::asked_to_save(&own));
    hangs.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(100));
    assert!(!beekeeper_platform::takeover::asked_to_save(&own));
    window.join().unwrap();
}
