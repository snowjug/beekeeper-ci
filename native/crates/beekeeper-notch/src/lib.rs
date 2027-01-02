//! Beekeeper's face on Windows: a liquid glass notch at the top of the screen that glows and ripples with the voice,
//! shows the words and the answer, and opens into a panel. Ported from LiquidNotch
//! (<https://github.com/heska99999-ai/LiquidNotch>), MIT, Copyright (c) 2026 Heska99: see `LICENSE-LiquidNotch`.
//!
//! The app tells it what to show (`view`, `beekeeper_core::panel::Snapshot`) and it tells back what was done
//! (`view::Event`, `beekeeper_core::panel::Panel`). The data types build on every system; the window and drawing are
//! Windows only.
// The drawing functions are ported with the original's parameters.
#![allow(clippy::too_many_arguments)]

pub mod view;

#[cfg(windows)]
mod agenti;
#[cfg(windows)]
mod aggiorna;
#[cfg(windows)]
mod animation;
#[cfg(windows)]
mod appunti;
#[cfg(windows)]
mod attese;
#[cfg(windows)]
mod backdrop;
#[cfg(all(test, windows))]
mod banco;
#[cfg(windows)]
mod batteria;
#[cfg(windows)]
mod caratteri;
#[cfg(windows)]
mod casa;
#[cfg(windows)]
mod eventi;
#[cfg(windows)]
mod feed;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod iconapp;
#[cfg(windows)]
mod icone;
#[cfg(windows)]
mod lingua;
#[cfg(windows)]
mod loghi;
#[cfg(windows)]
mod monitors;
#[cfg(windows)]
mod pannelli;
#[cfg(windows)]
mod parole;
#[cfg(windows)]
mod pile;
#[cfg(windows)]
mod processi;
#[cfg(windows)]
mod renderer;
#[cfg(windows)]
mod richiesta;
#[cfg(windows)]
mod rim;
#[cfg(windows)]
mod ripiano;
#[cfg(windows)]
mod schermi;
#[cfg(windows)]
mod state;
#[cfg(windows)]
mod t3;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod timer;
#[cfg(windows)]
mod voci;
#[cfg(windows)]
mod voice;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub(crate) use window::sveglia;
#[cfg(windows)]
pub use window::{Notch, start};

/// The screens the notch can live on, for the settings' list: the main one first, then left to right, each as the
/// `monitor` setting takes it (its stable id) and its model's name.
#[cfg(windows)]
pub fn screens() -> Vec<(String, String)> {
    schermi::tutti()
        .into_iter()
        .map(|s| (s.id, s.nome))
        .collect()
}

/// Saving work comes before smoothness (a laptop on battery, or the settings).
#[cfg(windows)]
pub(crate) static RISPARMIA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// The settings' `view::Performance`.
#[cfg(windows)]
pub(crate) static PRESTAZIONI: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The picture tests share the processor; the test on the real desktop measures times, so it runs alone.
#[cfg(all(test, windows))]
pub(crate) static ALONE: std::sync::RwLock<()> = std::sync::RwLock::new(());

/// A moment `quanto` ago; right after the PC starts, the clock has no past to take it from.
#[cfg(windows)]
pub(crate) fn fa(quanto: std::time::Duration) -> std::time::Instant {
    let ora = std::time::Instant::now();
    ora.checked_sub(quanto).unwrap_or(ora)
}
