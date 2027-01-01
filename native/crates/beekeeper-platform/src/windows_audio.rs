//! The default playback device through Core Audio (`audio.ps1`, with no PowerShell to start). The notch's mixer
//! (`panel::mixer`) shares its parts.

use beekeeper_core::actions::{ErrorKind, SystemError, Volume};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance};
use windows::core::HRESULT;

use crate::sound::{self, Change, Device};
use crate::windows_com::Com;

/// Makes the change, if any, and says how the device is then.
pub(crate) fn audio(change: Change) -> Result<Volume, SystemError> {
    let _com = Com::new(COINIT_MULTITHREADED);
    let device = Endpoint(endpoint().map_err(failed)?);
    sound::change(&device, change)
}

pub(crate) fn failed(error: windows::core::Error) -> SystemError {
    if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) {
        SystemError::new(
            ErrorKind::Unsupported,
            "No audio output device is available.",
        )
    } else {
        SystemError::new(
            ErrorKind::Failed,
            format!("Windows refused: {}", error.message()),
        )
    }
}

/// The list of audio devices; COM must be initialized on the thread.
pub(crate) fn devices() -> windows::core::Result<IMMDeviceEnumerator> {
    // SAFETY: no outer object; without COM the call fails.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    // SAFETY: COM is initialized on this thread, and every out value is read only after its call succeeded.
    unsafe {
        let device = devices()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        device.Activate(CLSCTX_ALL, None)
    }
}

pub(crate) struct Endpoint(pub(crate) IAudioEndpointVolume);

impl Device for Endpoint {
    fn volume(&self) -> Result<Volume, SystemError> {
        // SAFETY: a live endpoint.
        let level = unsafe { self.0.GetMasterVolumeLevelScalar() }.map_err(failed)?;
        // SAFETY: a live endpoint.
        let muted = unsafe { self.0.GetMute() }.map_err(failed)?;
        Ok(Volume {
            percent: (level * 100.0).round().clamp(0.0, 100.0) as u8,
            muted: muted.as_bool(),
        })
    }

    fn set_level(&self, percent: u8) -> Result<(), SystemError> {
        let level = f32::from(percent) / 100.0;
        // SAFETY: a live endpoint, and no event context.
        unsafe { self.0.SetMasterVolumeLevelScalar(level, std::ptr::null()) }.map_err(failed)
    }

    fn set_muted(&self, muted: bool) -> Result<(), SystemError> {
        // SAFETY: a live endpoint, and no event context.
        unsafe { self.0.SetMute(muted, std::ptr::null()) }.map_err(failed)
    }
}
