//! Typing into a window on X11, as dictation does: an application that reads its keys late still reads the words, and
//! nothing is typed as a shortcut. Runs where there is a display (`xvfb-run cargo test`), and is skipped otherwise.
#![cfg(all(unix, not(target_os = "macos")))]

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use beekeeper_platform::SystemPlatform;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    ConnectionExt as _, CreateWindowAux, EventMask, InputFocus, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
    KeyButMask, ModMask, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

/// Waits until the server has done what was asked of it.
fn sync(connection: &impl Connection) {
    let focus = connection.get_input_focus().expect("sent");
    focus.reply().expect("synced");
}

/// The tests share one X server: one types at a time.
static TYPING: Mutex<()> = Mutex::new(());

/// A window with the keyboard, while no other test types; none where there is no display.
fn focused_window() -> Option<(MutexGuard<'static, ()>, RustConnection)> {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: there is no display");
        return None;
    }
    let one = TYPING.lock().unwrap_or_else(PoisonError::into_inner);
    // The server resets when the last test's window is gone: a connection made just then is refused.
    let (connection, screen) = (0..)
        .find_map(|tried| match x11rb::connect(None) {
            Ok(connected) => Some(connected),
            Err(error) => {
                assert!(tried < 50, "the display: {error}");
                thread::sleep(Duration::from_millis(20));
                None
            }
        })
        .expect("the display");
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
    Some((one, connection))
}

/// The keyboard mapping, from the first keycode, and how many symbols each key has.
fn mapping(connection: &RustConnection) -> (u8, usize, Vec<u32>) {
    let setup = connection.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let mapping = connection
        .get_keyboard_mapping(first, last - first + 1)
        .expect("sent")
        .reply()
        .expect("the mapping");
    (
        first,
        usize::from(mapping.keysyms_per_keycode),
        mapping.keysyms,
    )
}

/// The characters of the keys that arrived, read only now, as by an application that was busy: what they say must not
/// have changed since.
fn read_late(connection: &RustConnection) -> String {
    thread::sleep(Duration::from_millis(200));
    sync(connection);
    let (first, each, symbols) = mapping(connection);
    let mut read = String::new();
    while let Some(event) = connection.poll_for_event().expect("events") {
        if let Event::KeyPress(key) = event {
            assert!(!key.state.contains(KeyButMask::LOCK), "with Caps Lock on");
            let shifted = key.state.contains(KeyButMask::SHIFT);
            let symbol = symbols[usize::from(key.detail - first) * each + usize::from(shifted)];
            // Latin-1 symbols are their characters; Shift's own press is none.
            read.extend(char::from_u32(symbol).filter(|_| symbol < 0x100 && symbol > 0));
        }
    }
    read
}

#[test]
fn a_window_that_reads_its_keys_late_gets_every_character() {
    let Some((_one, connection)) = focused_window() else {
        return;
    };
    let mut typist = SystemPlatform::new(std::env::temp_dir(), None)
        .typing_system()
        .expect("a typist");
    let text = "Hello, World! Set a timer for 5 minutes (ok?)";
    assert_eq!(typist.type_text(text, &|| true), text.chars().count());
    assert_eq!(read_late(&connection), text);
}

/// Modifiers locked as Sticky Keys or Caps Lock locks them, until it is dropped.
struct Locked<'a>(&'a RustConnection, ModMask);

impl<'a> Locked<'a> {
    fn new(connection: &'a RustConnection, mods: ModMask) -> Self {
        let used = connection.xkb_use_extension(1, 0).expect("sent");
        assert!(used.reply().expect("XKB").supported);
        set_locked(connection, mods, mods);
        Locked(connection, mods)
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        set_locked(self.0, self.1, ModMask::default());
    }
}

fn set_locked(connection: &RustConnection, affect: ModMask, locked: ModMask) {
    let (device, group) = (u16::from(xkb::ID::USE_CORE_KBD), xkb::Group::M1);
    let none = ModMask::default();
    connection
        .xkb_latch_lock_state(device, affect, locked, false, group, none, false, 0)
        .expect("sent")
        .check()
        .expect("locked");
}

#[test]
fn locked_shift_and_caps_lock_change_nothing_and_stay_locked() {
    let Some((_one, connection)) = focused_window() else {
        return;
    };
    let mut typist = SystemPlatform::new(std::env::temp_dir(), None)
        .typing_system()
        .expect("a typist");
    let locks = ModMask::SHIFT | ModMask::LOCK;
    let _locked = Locked::new(&connection, locks);
    let text = "hello, World! (ok?)";
    assert_eq!(typist.type_text(text, &|| true), text.len());
    assert_eq!(read_late(&connection), text);
    let state = connection.xkb_get_state(u16::from(xkb::ID::USE_CORE_KBD));
    let state = state.expect("sent").reply().expect("the state");
    assert_eq!(
        u16::from(state.locked_mods) & u16::from(locks),
        u16::from(locks)
    );
}

#[test]
fn nothing_is_typed_while_sticky_keys_lock_control() {
    let Some((_one, connection)) = focused_window() else {
        return;
    };
    let mut typist = SystemPlatform::new(std::env::temp_dir(), None)
        .typing_system()
        .expect("a typist");
    let control = Locked::new(&connection, ModMask::CONTROL);
    assert_eq!(typist.type_text("hello", &|| true), 0);
    drop(control);
    sync(&connection);
    while let Some(event) = connection.poll_for_event().expect("events") {
        assert!(!matches!(event, Event::KeyPress(_)), "{event:?}");
    }
}

#[test]
fn nothing_more_is_typed_once_a_modifier_goes_down() {
    let Some((_one, connection)) = focused_window() else {
        return;
    };
    let (first, each, symbols) = mapping(&connection);
    let at = symbols
        .chunks(each)
        .position(|key| key.first() == Some(&0xffe3))
        .expect("a Control key");
    let control = first + u8::try_from(at).expect("a keycode");
    let press = |event| {
        connection
            .xtest_fake_input(event, control, 0, x11rb::NONE, 0, 0, 0)
            .expect("sent");
        sync(&connection);
    };
    let mut typist = SystemPlatform::new(std::env::temp_dir(), None)
        .typing_system()
        .expect("a typist");
    // Control goes down, as for a shortcut pressed while a phrase is typed.
    let asked = Cell::new(0);
    let go_on = || {
        asked.set(asked.get() + 1);
        if asked.get() == 4 {
            press(KEY_PRESS_EVENT);
        }
        true
    };
    let typed = typist.type_text("Hello, World!", &go_on);
    press(KEY_RELEASE_EVENT);
    assert!(typed < 4, "{typed} characters typed");
    thread::sleep(Duration::from_millis(200));
    sync(&connection);
    while let Some(event) = connection.poll_for_event().expect("events") {
        if let Event::KeyPress(key) = event {
            assert!(
                key.detail == control || !key.state.contains(KeyButMask::CONTROL),
                "a key was typed with Control down"
            );
        }
    }
}
