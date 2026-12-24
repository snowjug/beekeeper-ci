//! The default playback device through Core Audio (`audio.ps1`, with no PowerShell to start).

use beekeeper_core::actions::{ErrorKind, SystemError, Volume};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance};
use windows::core::HRESULT;

use crate::windows_com::Com;

pub(crate) enum Change {
    None,
    Set(u8),
    /// Raising the level also unmutes, as the volume keys do.
    Adjust(i16),
    Mute(bool),
}

/// Makes the change, if any, and says how the device is then.
pub(crate) fn audio(change: Change) -> Result<Volume, SystemError> {
    let _com = Com::new(COINIT_MULTITHREADED);
    apply(change).map_err(|error| {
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
    })
}

fn apply(change: Change) -> windows::core::Result<Volume> {
    // SAFETY: COM is initialized on this thread, and every out value is read only after its call succeeded.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        let read = || -> windows::core::Result<Volume> {
            let percent = (endpoint.GetMasterVolumeLevelScalar()? * 100.0).round();
            Ok(Volume {
                percent: percent.clamp(0.0, 100.0) as u8,
                muted: endpoint.GetMute()?.as_bool(),
            })
        };
        let now = read()?;
        let (level, unmute) = match change {
            Change::Set(percent) => (Some(percent.min(100)), now.muted && percent > 0),
            Change::Adjust(delta) => {
                let (level, unmute) = crate::step(now, delta);
                (Some(level), unmute)
            }
            Change::Mute(muted) => {
                endpoint.SetMute(muted, std::ptr::null())?;
                (None, false)
            }
            Change::None => (None, false),
        };
        if let Some(level) = level {
            endpoint.SetMasterVolumeLevelScalar(f32::from(level) / 100.0, std::ptr::null())?;
        }
        if unmute {
            endpoint.SetMute(false, std::ptr::null())?;
        }
        read()
    }
}
