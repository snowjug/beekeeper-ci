//! The Windows probes and controls behind the notch panel (`beekeeper_core::panel`).

pub mod ddc;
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

use beekeeper_core::panel::{Page, Pick};

/// What voice asks of the glass and its settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelUi {
    Show(Page),
    Close,
    Pin(bool),
    Lyrics(bool),
    /// A pick put in the pill or taken out.
    Pick(Pick, bool),
    /// The AI agent to pin in the AI pick, "" none.
    PinAgent(String),
    /// Open Settings > Notch.
    Settings,
    /// The city that the weather is for, already looked up.
    City(String),
}
