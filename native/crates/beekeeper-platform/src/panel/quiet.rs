// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The Controls page's switches that are neither sound nor screen: night light, do not disturb and stay awake; and the
//! Snipping Tool and Task Manager. Nothing is polled: a state is read when it is asked for.
//!
//! Windows has no API for night light: its state is an undocumented CloudStore value in the registry, which is written
//! only once all of it has been read (`blob`). Do not disturb is LiquidNotch's, which changes nothing of Windows.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use beekeeper_core::actions::SystemError;

/// Whether Windows' night light is on: one read of the registry. None where it cannot be told.
pub fn night_light() -> Option<bool> {
    os::night_light()
}

/// Turns night light on or off. A value of an unknown shape is left alone: the night light page of Settings opens
/// instead, and this is an error.
pub fn set_night_light(on: bool) -> Result<(), SystemError> {
    os::set_night_light(on)
}

/// The Snipping Tool, for a rectangle of the screen (`ms-screenclip:`).
pub fn snip() -> Result<(), SystemError> {
    os::snip()
}

pub fn task_manager() -> Result<(), SystemError> {
    os::task_manager()
}

/// Windows' sound for an exclamation, once.
pub fn beep() {
    os::beep();
}

/// "Quiet" (do not disturb) and stay awake. Both are off when the app starts and end with it.
#[derive(Debug, Default)]
pub struct Switches {
    do_not_disturb: AtomicBool,
    awake: os::Awake,
}

/// The app's switches, which the panel, the voice and the notifications share.
pub fn switches() -> &'static Switches {
    static SWITCHES: LazyLock<Switches> = LazyLock::new(Switches::default);
    &SWITCHES
}

impl Switches {
    /// LiquidNotch's "quiet": the notch holds back its notification banners, the waiting glow and live alerts, but
    /// not the temperature, microphone and Caps Lock ones.
    pub fn do_not_disturb(&self) -> bool {
        self.do_not_disturb.load(Ordering::Relaxed)
    }

    /// Only a flag that the notch reads: the Do Not Disturb of Windows stays as the person set it, so there is nothing
    /// of theirs to put back.
    pub fn set_do_not_disturb(&self, on: bool) {
        self.do_not_disturb.store(on, Ordering::Relaxed);
    }

    pub fn stay_awake(&self) -> bool {
        self.awake.on()
    }

    /// Keeps the PC and its screen from sleeping, until switched off or until the app ends.
    pub fn set_stay_awake(&self, on: bool) -> Result<(), SystemError> {
        self.awake.set(on)
    }
}

#[cfg(windows)]
mod os {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
    use std::sync::{Mutex, PoisonError};
    use std::time::{SystemTime, UNIX_EPOCH};

    use beekeeper_core::actions::{ErrorKind, SystemError};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Power::{
        ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_BINARY, RRF_RT_REG_BINARY, RegGetValueW, RegSetKeyValueW,
    };

    use super::blob;
    use crate::process::check_change;
    use crate::windows::{open_file, open_url};
    use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;

    const NIGHT_LIGHT: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";

    /// On or off, and where the thread says whether Windows agreed.
    type Ask = (bool, SyncSender<bool>);

    #[derive(Debug, Default)]
    pub(super) struct Awake {
        on: AtomicBool,
        /// The thread that holds the request, which Windows drops when that thread ends.
        thread: Mutex<Option<Sender<Ask>>>,
    }

    impl Awake {
        pub(super) fn on(&self) -> bool {
            self.on.load(Ordering::Acquire)
        }

        pub(super) fn set(&self, on: bool) -> Result<(), SystemError> {
            if on {
                check_change()?;
            }
            let mut thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
            let ask = match thread.take() {
                Some(ask) => ask,
                // Never asked: nothing is held.
                None if !on => return Ok(()),
                None => start()?,
            };
            let (answer, answered) = mpsc::sync_channel(1);
            let done = ask.send((on, answer)).is_ok() && answered.recv() == Ok(true);
            self.on.store(on && done, Ordering::Release);
            if !done {
                // Dropping the channel ends the thread, and its request with it.
                return Err(failed(
                    "Windows did not change whether this PC stays awake.",
                ));
            }
            *thread = Some(ask);
            Ok(())
        }
    }

    fn start() -> Result<Sender<Ask>, SystemError> {
        let (ask, asked) = mpsc::channel();
        std::thread::Builder::new()
            .name("stay-awake".into())
            .spawn(move || hold(asked))
            .map_err(|_| failed("This PC cannot be kept awake now."))?;
        Ok(ask)
    }

    /// Runs until the app lets the channel go.
    fn hold(asked: Receiver<Ask>) {
        for (on, answer) in asked {
            let state = if on {
                ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
            } else {
                ES_CONTINUOUS
            };
            // SAFETY: the call takes flags only, and gives the earlier ones, or 0 when it fails.
            let done = unsafe { SetThreadExecutionState(state) } != 0;
            let _ = answer.send(done);
        }
    }

    pub(super) fn night_light() -> Option<bool> {
        blob::is_on(&read()?)
    }

    pub(super) fn set_night_light(on: bool) -> Result<(), SystemError> {
        let value = read().unwrap_or_default();
        match blob::switch(&value, on, unix_now()) {
            Some(blob::Switch::Done) => Ok(()),
            Some(blob::Switch::Write(new)) => {
                check_change()?;
                write(&new)
            }
            Some(blob::Switch::Settings) => {
                open_url("ms-settings:nightlight");
                Err(SystemError::new(
                    ErrorKind::Unsupported,
                    "Beekeeper cannot read night light here: switch it in Settings.",
                ))
            }
            None => Err(failed("Night light could not be switched.")),
        }
    }

    pub(super) fn snip() -> Result<(), SystemError> {
        check_change()?;
        if open_url("ms-screenclip:") {
            Ok(())
        } else {
            Err(failed("Windows could not open the Snipping Tool."))
        }
    }

    pub(super) fn task_manager() -> Result<(), SystemError> {
        check_change()?;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        if open_file(&PathBuf::from(root).join("System32").join("Taskmgr.exe")) {
            Ok(())
        } else {
            Err(failed("Windows could not open Task Manager."))
        }
    }

    pub(super) fn beep() {
        // SAFETY: a sound of the system, which Windows plays without waiting.
        unsafe { MessageBeep(MB_ICONEXCLAMATION) };
    }

    fn read() -> Option<Vec<u8>> {
        let (key, name) = (wide(NIGHT_LIGHT), wide("Data"));
        // The value is some forty bytes: one that does not fit is not of the known shape.
        let mut value = vec![0u8; 256];
        let mut size = value.len() as u32;
        // SAFETY: the names end with a zero; the buffer has `size` bytes, and the call writes no more.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_BINARY,
                std::ptr::null_mut(),
                value.as_mut_ptr().cast(),
                &mut size,
            )
        };
        (status == ERROR_SUCCESS).then(|| {
            value.truncate(size as usize);
            value
        })
    }

    fn write(value: &[u8]) -> Result<(), SystemError> {
        let (key, name) = (wide(NIGHT_LIGHT), wide("Data"));
        // SAFETY: the names end with a zero, and the value has the length that is given.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_BINARY,
                value.as_ptr().cast(),
                value.len() as u32,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(failed("Windows did not switch night light."));
        }
        Ok(())
    }

    fn unix_now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn failed(why: &str) -> SystemError {
        SystemError::new(ErrorKind::Failed, why)
    }
}

#[cfg(not(windows))]
mod os {
    use beekeeper_core::actions::{ErrorKind, SystemError};

    #[derive(Debug, Default)]
    pub(super) struct Awake;

    impl Awake {
        pub(super) fn on(&self) -> bool {
            false
        }

        pub(super) fn set(&self, _: bool) -> Result<(), SystemError> {
            Err(unsupported())
        }
    }

    pub(super) fn night_light() -> Option<bool> {
        None
    }

    pub(super) fn set_night_light(_: bool) -> Result<(), SystemError> {
        Err(unsupported())
    }

    pub(super) fn snip() -> Result<(), SystemError> {
        Err(unsupported())
    }

    pub(super) fn task_manager() -> Result<(), SystemError> {
        Err(unsupported())
    }

    pub(super) fn beep() {}

    fn unsupported() -> SystemError {
        SystemError::new(
            ErrorKind::Unsupported,
            "The notch's switches work on Windows only.",
        )
    }
}

/// Night light's state as CloudStore keeps it: a Bond CompactBinary (version 1) struct with the time of the write, and
/// in it a list of bytes that holds the state's own struct, whose field 0 is there while night light is on.
#[cfg(any(windows, test))]
mod blob {
    const HEADER: [u8; 4] = [0x43, 0x42, 1, 0];
    /// The header, the metadata, and the start of the struct that holds the time of the write.
    const START: [u8; 10] = [0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 6];
    /// Field 0 of the state, an int32 of 0: night light runs.
    const ON: [u8; 2] = [0x10, 0];

    struct State {
        on: bool,
        /// Unix seconds of the write.
        written: u64,
    }

    fn state(value: &[u8]) -> Option<State> {
        let (time, rest) = value.strip_prefix(&START)?.split_at_checked(5)?;
        let (written, used) = varint(time)?;
        if used != 5 {
            return None;
        }
        let (&length, rest) = rest.strip_prefix(&[0x2a, 0x2b, 0x0e])?.split_first()?;
        // A length of one byte; the list is followed by the ends of three structs.
        let (inner, ends) = rest.split_at_checked(usize::from(length))?;
        if length >= 0x80 || ends != [0, 0, 0] {
            return None;
        }
        let on = fields(inner.strip_prefix(&HEADER)?)?;
        Some(State { on, written })
    }

    /// Walks the state's struct to its end, which is the list's: whether field 0 says that night light is on. None for
    /// anything that cannot be read whole.
    fn fields(mut rest: &[u8]) -> Option<bool> {
        let mut on = false;
        let mut last: Option<u16> = None;
        loop {
            let (&head, tail) = rest.split_first()?;
            if head == 0 {
                return tail.is_empty().then_some(on);
            }
            // Three bits of the field's id and five of its type; an id over 5 follows, in one byte or two.
            let (id, tail) = match head >> 5 {
                id @ 0..=5 => (u16::from(id), tail),
                6 => {
                    let (&id, tail) = tail.split_first()?;
                    (u16::from(id), tail)
                }
                _ => {
                    let (id, tail) = tail.split_first_chunk()?;
                    (u16::from_le_bytes(*id), tail)
                }
            };
            if last.is_some_and(|last| id <= last) {
                return None;
            }
            last = Some(id);
            let size = match head & 0x1f {
                // bool, uint8 and int8
                2 | 3 | 14 => 1,
                // uint16 to uint64 and int16 to int64: varints
                4..=6 | 15..=17 => varint(tail)?.1,
                _ => return None,
            };
            let (value, tail) = tail.split_at_checked(size)?;
            if id == 0 {
                if [head, value[0]] != ON {
                    return None;
                }
                on = true;
            }
            rest = tail;
        }
    }

    /// A Bond varint: its value and its length; None when it does not end within ten bytes.
    fn varint(bytes: &[u8]) -> Option<(u64, usize)> {
        let mut value = 0;
        for (at, &byte) in bytes.iter().take(10).enumerate() {
            value |= u64::from(byte & 0x7f) << (7 * at);
            if byte & 0x80 == 0 {
                return Some((value, at + 1));
            }
        }
        None
    }

    /// Whether night light is on; None for a value of another shape, which is then never written.
    pub(super) fn is_on(value: &[u8]) -> Option<bool> {
        Some(state(value)?.on)
    }

    /// What switching night light takes.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Switch {
        /// It is so already.
        Done,
        Write(Vec<u8>),
        /// The value cannot be read, so the person switches it in Settings.
        Settings,
    }

    /// None where a value that reads cannot be switched.
    pub(super) fn switch(value: &[u8], on: bool, now: u64) -> Option<Switch> {
        match is_on(value) {
            Some(is) if is == on => Some(Switch::Done),
            Some(_) => switched(value, on, now).map(Switch::Write),
            None => Some(Switch::Settings),
        }
    }

    /// The value with night light switched, written at `now` (Unix seconds); None when there is nothing to switch or
    /// the value cannot be read.
    pub(super) fn switched(value: &[u8], on: bool, now: u64) -> Option<Vec<u8>> {
        let before = state(value)?;
        if before.on == on {
            return None;
        }
        // The state's fields start at 23, after the list's length and the header of the struct in it.
        let mut new = if on {
            [&value[..23], &ON, &value[23..]].concat()
        } else {
            [&value[..23], &value[25..]].concat()
        };
        new[18] = if on {
            value[18].checked_add(2)?
        } else {
            value[18].checked_sub(2)?
        };
        // At least two seconds after the last write, as Windows stamps it, or the older one may be kept.
        let mut time = now.max(before.written + 2);
        for (at, byte) in new[10..15].iter_mut().enumerate() {
            *byte = (time & 0x7f) as u8 | if at < 4 { 0x80 } else { 0 };
            time >>= 7;
        }
        // Nothing is written that does not read back as meant.
        (is_on(&new) == Some(on)).then_some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::blob::{Switch, is_on, switch, switched};

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }

    /// Off, as Windows keeps it after a switch by hand: its cause and the time of the change.
    const OFF: [u8; 14] = [
        0xd0, 0x0a, 0x02, 0xc6, 0x14, 0xb0, 0x9f, 0xd1, 0xe6, 0xf8, 0x9f, 0xaf, 0xee, 0x01,
    ];

    /// A value written at 1,700,000,000 with these fields of the state's struct.
    fn written(fields: &[u8]) -> Vec<u8> {
        let mut inner = vec![0x43, 0x42, 1, 0];
        inner.extend_from_slice(fields);
        inner.push(0);
        let mut value = vec![0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 6];
        value.extend_from_slice(&[0x80, 0xe2, 0xcf, 0xaa, 0x06, 0x2a, 0x2b, 0x0e]);
        value.push(inner.len() as u8);
        value.extend_from_slice(&inner);
        value.extend_from_slice(&[0, 0, 0]);
        value
    }

    /// LiquidNotch's sample of the value that Windows keeps while night light is off.
    const SAMPLE: [u8; 38] = [
        0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 6, 0xca, 0x93, 0xe6, 0xd1, 6, 0x2a, 0x2b, 0x0e,
        0x10, 0x43, 0x42, 1, 0, 0xc6, 0x14, 0xbb, 0xd8, 0x96, 0xbc, 0xb7, 0xcf, 0xc0, 0xee, 1, 0,
        0, 0, 0,
    ];

    #[test]
    fn reads_the_value_that_liquidnotch_was_written_for() {
        assert_eq!(is_on(&SAMPLE), Some(false));
        let on = switched(&SAMPLE, true, 1_782_000_000).unwrap();
        assert_eq!((is_on(&on), on.len(), on[18]), (Some(true), 40, 0x12));
        let mut off = switched(&on, false, 1_782_000_000).unwrap();
        off[10..15].copy_from_slice(&SAMPLE[10..15]);
        assert_eq!(off, SAMPLE);
    }

    #[test]
    fn switches_night_light_on_and_off_again() {
        let off = written(&OFF);
        assert_eq!(is_on(&off), Some(false));
        assert_eq!(switched(&off, false, 1_800_000_000), None);
        let on = switched(&off, true, 1_800_000_000).unwrap();
        assert_eq!(is_on(&on), Some(true));
        let mut expected = written(&[&[0x10, 0][..], &OFF].concat());
        expected[10..15].copy_from_slice(&[0x80, 0xa4, 0xa7, 0xda, 0x06]);
        assert_eq!(on, expected);
        // With the clock behind the last write, it is still stamped two seconds later.
        let mut expected = off;
        expected[10..15].copy_from_slice(&[0x82, 0xa4, 0xa7, 0xda, 0x06]);
        assert_eq!(switched(&on, false, 0), Some(expected));
        // One that was never switched has no field yet.
        let never = switched(&written(&[]), true, 1_800_000_000).unwrap();
        assert_eq!(is_on(&never), Some(true));
    }

    #[test]
    fn a_value_that_cannot_be_read_whole_is_left_alone() {
        let off = written(&OFF);
        let mut other_list = off.clone();
        other_list[17] = 0x0f;
        let longer = [off.as_slice(), &[0]].concat();
        let string_field = written(&[0xc9, 0x28, 0x00]);
        let other_state = written(&[0x10, 0x02]);
        let out_of_order = written(&[0xc6, 0x14, 0x01, 0x10, 0x00]);
        for value in [
            &off[..20],
            &other_list,
            &longer,
            &string_field,
            &other_state,
            &out_of_order,
            &[],
        ] {
            assert_eq!(is_on(value), None, "{value:?}");
            assert_eq!(switched(value, true, 1_800_000_000), None);
        }
    }

    #[test]
    fn night_light_that_cannot_be_read_is_switched_in_settings() {
        let off = written(&OFF);
        assert_eq!(switch(&off, false, 1_800_000_000), Some(Switch::Done));
        let on = switch(&off, true, 1_800_000_000);
        assert!(
            matches!(&on, Some(Switch::Write(value)) if is_on(value) == Some(true)),
            "{on:?}"
        );
        for value in [&[][..], b"another shape"] {
            assert_eq!(switch(value, true, 0), Some(Switch::Settings));
        }
        proven(
            "T60",
            "night light written at once, and the Settings app where its value cannot be read",
        );
    }
}
