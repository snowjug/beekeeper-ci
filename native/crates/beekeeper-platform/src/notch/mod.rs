//! The Windows side of the notch's features: what is read of the system for them. Each is used through the types of
//! `beekeeper_core::notch`.

#[cfg(windows)]
pub mod agents;
#[cfg(windows)]
pub mod alerts;
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod games;
#[cfg(windows)]
pub mod notifications;
#[cfg(windows)]
pub mod shelf;
#[cfg(windows)]
pub mod sqlite;
