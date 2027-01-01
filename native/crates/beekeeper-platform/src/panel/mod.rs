//! The Windows probes and controls behind the notch panel (`beekeeper_core::panel`).

pub mod limits;
pub mod lyrics;
pub mod mixer;
#[cfg(windows)]
mod nvml;
#[cfg(windows)]
mod open;
pub mod player;
pub mod probes;
pub mod programs;
pub mod quiet;
pub mod sensors;

use beekeeper_core::panel::Page;

/// What voice asks of the glass itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelUi {
    Show(Page),
    Close,
    Pin(bool),
    Lyrics(bool),
}
