//! Typing into the window that has the keyboard, for dictation.

use beekeeper_core::dictation::controller::Target;

/// The system as dictation types with it.
pub trait TypingSystem: Send {
    /// The window that has the keyboard.
    fn front(&mut self) -> Option<Target>;
    /// Whether it takes no input from here (an elevated app on Windows).
    fn blocks_input(&mut self, target: &Target) -> bool;
    /// Types `text` while `go_on` says so; how many of its characters were typed. Nothing is typed while Shift, Ctrl,
    /// Alt or Super stay down: they would make shortcuts of it.
    fn type_text(&mut self, text: &str, go_on: &dyn Fn() -> bool) -> usize;
    /// Presses Ctrl+V, which pastes the clipboard, once no key is held and `go_on` still says so; whether it did.
    fn paste(&mut self, go_on: &dyn Fn() -> bool) -> bool;
}

/// What is still to be sent when only the first `taken` events of `batch` were: the releases of the keys that those left
/// down. `key` tells which key an event is of, and whether it releases it.
pub fn releases<E: Copy, K: PartialEq>(
    batch: &[E],
    taken: usize,
    key: impl Fn(&E) -> (K, bool),
) -> Vec<E> {
    let (sent, unsent) = batch.split_at(taken.min(batch.len()));
    let mut down = Vec::new();
    for event in sent {
        match key(event) {
            (pressed, false) => down.push(pressed),
            (released, true) => down.retain(|held| *held != released),
        }
    }
    down.iter()
        .filter_map(|held| {
            unsent.iter().copied().find(|event| {
                let (of, up) = key(event);
                up && of == *held
            })
        })
        .collect()
}

/// Presses the keys of a batch one at a time (`press` gets a key's place in it), asking `go_on` before each: none once
/// it says no or a press fails. The characters that were dealt with are added to `typed`.
pub fn press_each<K>(
    batch: &[(Option<K>, usize)],
    go_on: &dyn Fn() -> bool,
    mut press: impl FnMut(usize) -> Option<()>,
    typed: &mut usize,
) -> Option<()> {
    for (at, (key, characters)) in batch.iter().enumerate() {
        if key.is_some() {
            if !go_on() {
                return None;
            }
            press(at)?;
        }
        *typed += characters;
    }
    Some(())
}

/// Whether nothing is typed into a window whose program runs elevated as `target` says, Beekeeper's own being `own` (none
/// where that cannot be asked): Windows drops the keys of a program that is not elevated for an elevated one. Run as
/// administrator, Beekeeper types into it as any program run so does.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn kept_out(target: Option<bool>, own: Option<bool>) -> bool {
    target == Some(true) && own != Some(true)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn an_elevated_window_is_kept_from_an_unelevated_beekeeper_only() {
        assert!(kept_out(Some(true), Some(false)));
        assert!(kept_out(Some(true), None));
        assert!(!kept_out(Some(true), Some(true)));
        assert!(!kept_out(Some(false), Some(false)));
    }

    #[test]
    fn nothing_more_of_a_batch_is_pressed_once_told_to_stop() {
        let batch = [(Some('a'), 1), (None, 1), (Some('b'), 1), (Some('c'), 1)];
        // The window changes after the first key.
        let asked = Cell::new(0);
        let go_on = || asked.replace(asked.get() + 1) == 0;
        let (mut pressed, mut typed) = (Vec::new(), 0);
        let done = press_each(
            &batch,
            &go_on,
            |at| {
                pressed.push(at);
                Some(())
            },
            &mut typed,
        );
        assert_eq!((done, pressed, typed), (None, vec![0], 2));
    }

    #[test]
    fn a_batch_taken_in_part_leaves_no_key_down() {
        // Enter, Tab and the two halves of a character outside the BMP, each pressed and then released.
        let batch = ["Enter", "Tab", "\\ud83d", "\\ude00"].map(|key| [(key, false), (key, true)]);
        let batch = batch.concat();
        let left = |taken| releases(&batch, taken, |&event| event);
        for (taken, released) in [(1, "Enter"), (3, "Tab"), (5, "\\ud83d"), (7, "\\ude00")] {
            assert_eq!(left(taken), [(released, true)], "{taken} taken");
        }
        for taken in [0, 2, 8] {
            assert_eq!(left(taken), [], "{taken} taken");
        }
    }
}
