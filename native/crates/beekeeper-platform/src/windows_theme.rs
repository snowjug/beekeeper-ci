//! Dark or light colours (`theme.ps1`, with no PowerShell to start): two values of the registry, then running apps are
//! told.

use beekeeper_core::actions::{ErrorKind, SystemError};
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};

use crate::process::check_change;

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Sets dark (`Some(true)`) or light colours, or toggles; true when they are dark now.
pub(crate) fn set(dark: Option<bool>) -> Result<bool, SystemError> {
    let dark = dark.unwrap_or_else(|| read("AppsUseLightTheme") != Some(0));
    for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        check_change()?;
        write(name, u32::from(!dark))?;
    }
    // Told on a thread of its own: a window that does not answer would hold the request up.
    std::thread::spawn(tell);
    Ok(dark)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn read(name: &str) -> Option<u32> {
    let (key, name) = (wide(PERSONALIZE), wide(name));
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the names end with a zero; the value and its size are the call's to write.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (status == 0).then_some(value)
}

fn write(name: &str, value: u32) -> Result<(), SystemError> {
    let (key, name) = (wide(PERSONALIZE), wide(name));
    // SAFETY: the names end with a zero, and the value has the size that is given; the key is made where it is not.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_DWORD,
            (&raw const value).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if status != 0 {
        return Err(SystemError::new(
            ErrorKind::Failed,
            "Windows did not change the theme.",
        ));
    }
    Ok(())
}

/// Running apps notice a change only when they are told of it.
fn tell() {
    let area = wide("ImmersiveColorSet");
    let mut result = 0;
    // SAFETY: the message's text ends with a zero and lives through the call, which waits for each window.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            area.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            250,
            &mut result,
        );
    }
}
