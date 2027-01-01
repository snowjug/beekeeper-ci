//! The Windows probes and controls behind the notch panel (`beekeeper_core::panel`).

pub mod limits;
pub mod lyrics;
pub mod mixer;
#[cfg(windows)]
mod nvml;
#[cfg(windows)]
mod open;
pub mod player;
pub mod programs;
pub mod quiet;
pub mod sensors;
