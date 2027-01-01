//! Typing into the window that has the keyboard on X11, through XTest: with the layout's own keys where it gives a
//! character, and with that character put on an unused key where it does not.

use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use beekeeper_core::dictation::controller::Target;
use beekeeper_core::dictation::{Key, keys, privileged};
use x11rb::connection::Connection;
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, Keycode, ModMask,
    Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use crate::typing::{TypingSystem, press_each};

const XK_RETURN: u32 = 0xff0d;
const XK_TAB: u32 = 0xff09;
const XK_CONTROL_L: u32 = 0xffe3;
const XK_V: u32 = 0x76;
/// How long the keys of the shortcut may stay down before the typing is given up.
const HELD_MS: u64 = 1500;
const HELD_LOOK_MS: u64 = 25;
/// Time for the window to take a new keyboard mapping, and between two keys.
const MAPPED: Duration = Duration::from_millis(12);
const BETWEEN: Duration = Duration::from_millis(2);
/// Time for the window to read the keys of a mapping before it changes.
const READ: Duration = Duration::from_millis(60);

pub(crate) struct X11Typing {
    connection: RustConnection,
    root: Window,
    active: Atom,
    pid: Atom,
    /// Whether the server tells a client's process (XRes 1.2).
    client_ids: bool,
    /// Whether the server tells the layout in use (XKB).
    xkb: bool,
    shift: Option<Keycode>,
    /// Shift, Control, Mod1, Mod4 and Mod5: what would change what is typed, or turn it into shortcuts.
    modifiers: Vec<Keycode>,
}

impl X11Typing {
    pub(crate) fn new() -> Option<X11Typing> {
        if std::env::var_os("XDG_SESSION_TYPE").is_some_and(|kind| kind == "wayland") {
            return None;
        }
        let (connection, number) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(number)?.root;
        let atom = |name: &str| {
            let reply = connection.intern_atom(false, name.as_bytes()).ok()?.reply();
            reply.ok().map(|reply| reply.atom)
        };
        let (active, pid) = (atom("_NET_ACTIVE_WINDOW")?, atom("_NET_WM_PID")?);
        let client_ids = connection
            .res_query_version(1, 2)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|version| (version.server_major, version.server_minor) >= (1, 2));
        let xkb = connection
            .xkb_use_extension(1, 0)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|reply| reply.supported);
        let mapping = connection.get_modifier_mapping().ok()?.reply().ok()?;
        let each = usize::from(mapping.keycodes_per_modifier());
        let shift = mapping
            .keycodes
            .iter()
            .take(each)
            .copied()
            .find(|&code| code != 0);
        // Of the eight modifiers: Shift (0), Control (2), Mod1 (3, Alt), Mod4 (6, Super) and Mod5 (7, AltGr).
        let modifiers = [0, 2, 3, 6, 7]
            .iter()
            .flat_map(|&m| mapping.keycodes.iter().skip(m * each).take(each))
            .copied()
            .filter(|&code| code != 0)
            .collect();
        Some(X11Typing {
            connection,
            root,
            active,
            pid,
            client_ids,
            xkb,
            shift,
            modifiers,
        })
    }

    fn window_of(&self, window: Window, property: Atom) -> Option<u32> {
        self.connection
            .get_property(false, window, property, AtomEnum::ANY, 0, 1)
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .next()
    }

    /// The process of the window or of the nearest window around it that says one.
    fn process(&self, mut window: Window) -> u32 {
        while window != 0 && window != self.root {
            if let Some(pid) = self.window_of(window, self.pid) {
                return pid;
            }
            window = match self
                .connection
                .query_tree(window)
                .ok()
                .and_then(|c| c.reply().ok())
            {
                Some(tree) => tree.parent,
                None => break,
            };
        }
        0
    }

    /// The process of the client that made the window, as the server knows it from the connection (XRes).
    fn client_process(&self, window: Window) -> Option<u32> {
        let spec = ClientIdSpec {
            client: window,
            mask: ClientIdMask::LOCAL_CLIENT_PID,
        };
        let reply = self
            .connection
            .res_query_client_ids(&[spec])
            .ok()?
            .reply()
            .ok()?;
        reply
            .ids
            .iter()
            .find(|id| id.spec.mask == ClientIdMask::LOCAL_CLIENT_PID)
            .and_then(|id| id.value.first().copied())
    }

    /// Whether no words may go to the window (`privileged`): so too when its program cannot be told.
    fn keeps_out(&self, window: Window) -> bool {
        // The server's word for the process where it has one: a window's own can be wrong or missing.
        let pid = if self.client_ids {
            self.client_process(window)
        } else {
            Some(self.process(window))
        };
        let Some(pid) = pid.filter(|&pid| pid > 0) else {
            return true;
        };
        let file = |name| std::fs::read(format!("/proc/{pid}/{name}")).unwrap_or_default();
        let own = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        privileged(
            &own,
            &String::from_utf8_lossy(&file("status")),
            &file("cmdline"),
        )
    }

    /// The layout in use and the modifiers in effect, latched and locked ones too (Sticky Keys); none where XKB does
    /// not tell.
    fn state(&self) -> Option<xkb::GetStateReply> {
        if !self.xkb {
            return None;
        }
        self.connection
            .xkb_get_state(u16::from(xkb::ID::USE_CORE_KBD))
            .ok()?
            .reply()
            .ok()
    }

    /// Whether Shift, Control, Alt, Super or AltGr is down, or Control, Alt or Super is latched or locked: what is typed
    /// would be a shortcut or something else. None where that cannot be read.
    fn held(&self) -> Option<bool> {
        let keymap = self.connection.query_keymap().ok()?.reply().ok()?;
        let down = self
            .modifiers
            .iter()
            .any(|&code| keymap.keys[usize::from(code / 8)] & (1 << (code % 8)) != 0);
        let stuck = self
            .state()
            .is_some_and(|state| any_of(state.mods, ModMask::CONTROL | ModMask::M1 | ModMask::M4));
        Some(down || stuck)
    }

    /// The keys that have no symbol, and how many symbols each may have.
    fn spare(&self) -> Option<(Vec<Keycode>, u8)> {
        let setup = self.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let mapping = self
            .connection
            .get_keyboard_mapping(first, last - first + 1)
            .ok()?
            .reply()
            .ok()?;
        let each = usize::from(mapping.keysyms_per_keycode);
        let spare = mapping
            .keysyms
            .chunks(each.max(1))
            .enumerate()
            .filter(|(_, symbols)| symbols.iter().all(|&s| s == 0))
            .filter_map(|(n, _)| u8::try_from(n).ok().and_then(|n| first.checked_add(n)))
            .collect::<Vec<_>>();
        (!spare.is_empty()).then_some((spare, mapping.keysyms_per_keycode))
    }

    /// Gives the key the symbol (0 takes it away), in every level, so that no modifier changes it.
    fn map(&self, code: Keycode, symbol: u32, each: u8) -> Option<()> {
        let symbols = vec![symbol; usize::from(each)];
        self.connection
            .change_keyboard_mapping(1, code, each, &symbols)
            .ok()?;
        Some(())
    }

    /// Waits until the server has done what was asked.
    fn synced(&self) -> Option<()> {
        self.connection.get_input_focus().ok()?.reply().ok()?;
        Some(())
    }

    /// Waits for the keys of the shortcut to be let go; false when they stay down.
    fn released(&self) -> bool {
        for waited in (0..).step_by(HELD_LOOK_MS as usize) {
            if self.held() != Some(true) {
                break;
            }
            if waited >= HELD_MS {
                return false;
            }
            thread::sleep(Duration::from_millis(HELD_LOOK_MS));
        }
        true
    }

    /// The key that gives the symbol unshifted.
    fn keycode_of(&self, symbol: u32) -> Option<Keycode> {
        let setup = self.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let mapping = self
            .connection
            .get_keyboard_mapping(first, last - first + 1)
            .ok()?
            .reply()
            .ok()?;
        let each = usize::from(mapping.keysyms_per_keycode).max(1);
        (first..=last)
            .zip(mapping.keysyms.chunks(each))
            .find(|(_, symbols)| symbols.first() == Some(&symbol))
            .map(|(code, _)| code)
    }

    fn press(&self, code: Keycode, shift: Option<Keycode>) -> Option<()> {
        let down = shift.map(|shift| (KEY_PRESS_EVENT, shift));
        let up = shift.map(|shift| (KEY_RELEASE_EVENT, shift));
        let keys = [(KEY_PRESS_EVENT, code), (KEY_RELEASE_EVENT, code)];
        for (event, code) in down.into_iter().chain(keys).chain(up) {
            self.connection
                .xtest_fake_input(event, code, 0, x11rb::NONE, 0, 0, 0)
                .ok()?;
        }
        self.connection.flush().ok()
    }

    /// Locks `locked` of the modifiers in `affect` and unlocks the others of them, and lets go of those latched.
    fn lock_mods(&self, affect: ModMask, locked: ModMask) -> Option<()> {
        let (device, group) = (u16::from(xkb::ID::USE_CORE_KBD), xkb::Group::M1);
        self.connection
            .xkb_latch_lock_state(device, affect, locked, false, group, affect, false, 0)
            .ok()?
            .check()
            .ok()
    }

    /// Lets go of a Shift, AltGr or Caps Lock that Sticky Keys or the user left latched or locked, which would change
    /// what the layout's keys give. Gives back what was locked, to be locked again once the words are typed; none where
    /// it cannot be let go of.
    fn unlock(&self) -> Option<ModMask> {
        let Some(state) = self.state() else {
            return Some(ModMask::default());
        };
        let shifting = u16::from(ModMask::SHIFT | ModMask::LOCK | ModMask::M5);
        let locked = u16::from(state.locked_mods) & shifting;
        let let_go = locked | (u16::from(state.latched_mods) & shifting);
        if let_go != 0 {
            self.lock_mods(let_go.into(), ModMask::default())?;
        }
        Some(locked.into())
    }

    /// Whether the first layout is the one in use and its keys give their own symbols: no Shift, AltGr or Caps Lock in
    /// effect. False where that cannot be asked.
    fn plain(&self) -> bool {
        self.state().is_some_and(|state| {
            state.group == xkb::Group::M1
                && !any_of(state.mods, ModMask::SHIFT | ModMask::LOCK | ModMask::M5)
        })
    }

    /// The keys of the layout that give their symbol with no new mapping, unshifted or shifted, so that a window that
    /// reads its keys late reads them right. Empty where that cannot be told.
    fn layout(&self) -> HashMap<u32, (Keycode, bool)> {
        let mut keys = HashMap::new();
        if !self.plain() {
            return keys;
        }
        let setup = self.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let Some(mapping) = self
            .connection
            .get_keyboard_mapping(first, last - first + 1)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return keys;
        };
        let each = usize::from(mapping.keysyms_per_keycode).max(1);
        // Unshifted first, so that nothing takes Shift where a key gives it without.
        for level in 0..each.min(2) {
            for (code, symbols) in (first..=last).zip(mapping.keysyms.chunks(each)) {
                if let Some(&symbol) = symbols.get(level)
                    && symbol != 0
                {
                    keys.entry(symbol).or_insert((code, level == 1));
                }
            }
        }
        keys
    }
}

fn any_of(mods: ModMask, of: ModMask) -> bool {
    u16::from(mods) & u16::from(of) != 0
}

fn symbol(key: Key) -> u32 {
    match key {
        Key::Enter => XK_RETURN,
        Key::Tab => XK_TAB,
        // Latin-1 is its own symbol; the rest of Unicode is marked as such.
        Key::Char(c @ (' '..='~' | '\u{a0}'..='\u{ff}')) => u32::from(c),
        Key::Char(c) => 0x0100_0000 | u32::from(c),
    }
}

impl TypingSystem for X11Typing {
    fn front(&mut self) -> Option<Target> {
        let window = self
            .window_of(self.root, self.active)
            .filter(|&w| w != 0)
            .or_else(|| {
                // No window manager says which: the one that has the keyboard.
                let focus = self.connection.get_input_focus().ok()?.reply().ok()?.focus;
                (focus > 1 && focus != self.root).then_some(focus)
            })?;
        Some(Target {
            id: u64::from(window),
            pid: self.process(window),
        })
    }

    fn blocks_input(&mut self, target: &Target) -> bool {
        // The keys go where the keyboard is: the active window, and whichever has the focus.
        let focus = self
            .connection
            .get_input_focus()
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|reply| reply.focus)
            .filter(|&focus| focus > 1 && focus != self.root);
        let active = u32::try_from(target.id).ok();
        active
            .into_iter()
            .chain(focus)
            .any(|window| self.keeps_out(window))
    }

    fn paste(&mut self, go_on: &dyn Fn() -> bool) -> bool {
        if !self.released() || !go_on() {
            return false;
        }
        let (Some(control), Some(v)) = (self.keycode_of(XK_CONTROL_L), self.keycode_of(XK_V))
        else {
            return false;
        };
        self.press(v, Some(control))
            .and_then(|()| self.synced())
            .is_some()
    }

    fn type_text(&mut self, text: &str, go_on: &dyn Fn() -> bool) -> usize {
        if !self.released() {
            return 0;
        }
        let Some((spare, each)) = self.spare() else {
            return 0;
        };
        // Through spare keys, a window that reads late loses what was typed: locked keys are let go of instead.
        let Some(locked) = self.unlock() else {
            return 0;
        };
        // The layout's own keys only where a modifier that goes down can be seen.
        let layout = match (self.shift, self.held()) {
            (Some(_), Some(_)) => self.layout(),
            _ => HashMap::new(),
        };
        let keys = keys(text);
        let (mut typed, mut at, mut used) = (0, 0, 0);
        while at < keys.len() && go_on() {
            let (length, needed) = batch(&keys[at..], &layout, spare.len());
            let batch = &keys[at..at + length];
            at += length;
            if !needed.is_empty() {
                // The window reads the keys of the last mapping before their symbols change.
                if used > 0 {
                    thread::sleep(READ);
                }
                used = used.max(needed.len());
                let mapped = needed
                    .iter()
                    .zip(&spare)
                    .try_for_each(|(&symbol, &code)| self.map(code, symbol, each));
                if mapped.and_then(|()| self.synced()).is_none() {
                    break;
                }
                thread::sleep(MAPPED);
            }
            // The window or the microphone may change within a batch: asked again before every key.
            let pressed = press_each(
                batch,
                go_on,
                |n| {
                    let symbol = symbol(batch[n].0?);
                    // Nothing more once a modifier is down: it would make shortcuts of what is typed. A layout's key
                    // gives its symbol only while nothing is latched or locked.
                    let held = self.held();
                    let own = layout.get(&symbol).copied();
                    if held == Some(true) || (own.is_some() && (held.is_none() || !self.plain())) {
                        return None;
                    }
                    let (code, shifted) = own.or_else(|| {
                        let spare_at = needed.iter().position(|&s| s == symbol)?;
                        Some((spare[spare_at], false))
                    })?;
                    self.press(code, self.shift.filter(|_| shifted))?;
                    thread::sleep(BETWEEN);
                    Some(())
                },
                &mut typed,
            );
            if pressed.is_none() {
                break;
            }
        }
        if used > 0 {
            thread::sleep(READ);
            for &code in spare.iter().take(used) {
                let _ = self.map(code, 0, each);
            }
        }
        if u16::from(locked) != 0 {
            let _ = self.lock_mods(locked, locked);
        }
        let _ = self.connection.flush();
        typed
    }
}

/// How many of the first `keys` are typed with at most `room` new mappings of spare keys, and the symbols that need one.
fn batch(
    keys: &[(Option<Key>, usize)],
    layout: &HashMap<u32, (Keycode, bool)>,
    room: usize,
) -> (usize, Vec<u32>) {
    let mut needed = Vec::new();
    for (at, (key, _)) in keys.iter().enumerate() {
        let Some(symbol) = key.map(symbol) else {
            continue;
        };
        if layout.contains_key(&symbol) || needed.contains(&symbol) {
            continue;
        }
        if needed.len() == room {
            return (at, needed);
        }
        needed.push(symbol);
    }
    (keys.len(), needed)
}
