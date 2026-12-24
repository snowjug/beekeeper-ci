//! Typing into a window on X11, as dictation does: an application that reads its keys late still reads the words. Runs
//! where there is a display (`xvfb-run cargo test`), and is skipped otherwise.
#![cfg(all(unix, not(target_os = "macos")))]

use std::thread;
use std::time::Duration;

use beekeeper_platform::SystemPlatform;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    ConnectionExt as _, CreateWindowAux, EventMask, InputFocus, KeyButMask, WindowClass,
};

/// Waits until the server has done what was asked of it.
fn sync(connection: &impl Connection) {
    let focus = connection.get_input_focus().expect("sent");
    focus.reply().expect("synced");
}

#[test]
fn a_window_that_reads_its_keys_late_gets_every_character() {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: there is no display");
        return;
    }
    let (connection, screen) = x11rb::connect(None).expect("the display");
    let root = connection.setup().roots[screen].root;
    let window = connection.generate_id().expect("an id");
    let events = CreateWindowAux::new().event_mask(EventMask::KEY_PRESS);
    connection
        .create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            200,
            100,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &events,
        )
        .expect("a window");
    connection.map_window(window).expect("mapped");
    connection
        .set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)
        .expect("focus");
    sync(&connection);

    let mut typist = SystemPlatform::new(std::env::temp_dir(), None)
        .typing_system()
        .expect("a typist");
    let text = "Hello, World! Set a timer for 5 minutes (ok?)";
    assert_eq!(typist.type_text(text, &|| true), text.chars().count());

    // Only now are the keys read, as by an application that was busy: what they say must not have changed since.
    thread::sleep(Duration::from_millis(200));
    sync(&connection);
    let setup = connection.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let mapping = connection
        .get_keyboard_mapping(first, last - first + 1)
        .expect("sent")
        .reply()
        .expect("the mapping");
    let each = usize::from(mapping.keysyms_per_keycode);
    let mut read = String::new();
    while let Some(event) = connection.poll_for_event().expect("events") {
        if let Event::KeyPress(key) = event {
            let shifted = key.state.contains(KeyButMask::SHIFT);
            let symbol =
                mapping.keysyms[usize::from(key.detail - first) * each + usize::from(shifted)];
            // Latin-1 symbols are their characters; Shift's own press is none.
            read.extend(char::from_u32(symbol).filter(|_| symbol < 0x100 && symbol > 0));
        }
    }
    assert_eq!(read, text);
}
