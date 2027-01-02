//! The Windows side of the notch's features: what is read of the system for them. Each is used through the types of
//! `beekeeper_core::notch`; the panel's AI limits read with Windows' own SQLite too.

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
/// On every system, so that its rules are tested on all.
pub mod usage;

/// Whether Windows' "Animation effects" (Settings > Accessibility > Visual effects) are on.
#[cfg(windows)]
pub fn animations() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut on = 1i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL into `on`.
    let done =
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    done == 0 || on != 0
}
