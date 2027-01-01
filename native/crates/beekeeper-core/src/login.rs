//! Start at sign-in: `general.startWithWindows` is the one truth, as in the Electron app, and the system's registration of
//! this app follows it.

use serde_json::Value;

/// The system's registration of this app's start at sign-in.
pub trait LoginItem {
    fn is_on(&self) -> bool;
    fn set(&self, on: bool) -> Result<(), String>;
    /// Registered, but switched off in Windows' own list of startup apps (Task Manager, Settings).
    fn turned_off_in_windows(&self) -> bool {
        false
    }
}

/// Whether the setting says to start at sign-in while Windows was told not to: then the setting follows Windows, so that
/// the switch says what will happen (looked at as the app starts and as Settings opens).
pub fn turned_off(settings: &Value, item: &impl LoginItem) -> bool {
    settings["general"]["startWithWindows"] == true && item.turned_off_in_windows()
}

/// Registers the start at sign-in, or takes it away, to match the settings.
pub fn follow(settings: &Value, item: &impl LoginItem) -> Result<(), String> {
    let on = settings["general"]["startWithWindows"] == true;
    if item.is_on() == on {
        Ok(())
    } else {
        item.set(on)
    }
}
