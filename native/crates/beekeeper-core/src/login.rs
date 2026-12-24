//! Start at sign-in: `general.startWithWindows` is the one truth, as in the Electron app, and the system's registration of
//! this app follows it.

use serde_json::Value;

/// The system's registration of this app's start at sign-in.
pub trait LoginItem {
    fn is_on(&self) -> bool;
    fn set(&self, on: bool) -> Result<(), String>;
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
