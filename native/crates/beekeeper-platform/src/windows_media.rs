//! Play and pause by the media session of Windows (`media-session.ps1`, with no PowerShell to start): the media key only
//! toggles, so "pause" could start what was paused. The notch's player (`panel::player`) shares its waiting.

use std::time::{Duration, Instant};

use beekeeper_core::actions::{ErrorKind, MediaOutcome, SystemError};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::System::Com::COINIT_MULTITHREADED;

use crate::process::check_change_by;
use crate::windows_com::Com;

/// The longest that Windows may take to answer.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Waits on this thread for a WinRT operation's answer until the deadline or a stop; one that is not waited out is
/// cancelled.
macro_rules! answer {
    ($operation:expr, $deadline:expr) => {
        $operation
            .map_err(crate::windows_media::refused)
            .and_then(|operation| {
                // `AsyncStatus::Started` is 0; the windows crate does not re-export the type.
                crate::process::wait_for($deadline, || {
                    !operation.Status().is_ok_and(|status| status.0 == 0)
                })
                .inspect_err(|_| {
                    let _ = operation.Cancel();
                })?;
                operation
                    .GetResults()
                    .map_err(crate::windows_media::refused)
            })
    };
}
pub(crate) use answer;

pub(crate) fn refused(error: windows::core::Error) -> SystemError {
    SystemError::new(
        ErrorKind::Failed,
        format!("Windows refused: {}", error.message()),
    )
}

/// Each answer is waited for on this thread: nothing is played or paused once the request was stopped, read-only mode
/// was switched on or the time ran out.
pub(crate) fn play_or_pause(play: bool) -> Result<MediaOutcome, SystemError> {
    let _com = Com::new(COINIT_MULTITHREADED);
    let deadline = Instant::now() + TIMEOUT;
    let sessions = answer!(Sessions::RequestAsync(), deadline)?;
    // No session: the call gives none, which the binding reads as an error.
    let Ok(session) = sessions.GetCurrentSession() else {
        return Ok(MediaOutcome::Nothing);
    };
    let wanted = if play {
        Status::Playing
    } else {
        Status::Paused
    };
    // A player that is playing already, or paused already, is what was asked for.
    let now = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .map_err(refused)?;
    if now == wanted {
        return Ok(MediaOutcome::Done);
    }
    // Still in time: nothing is asked of the player once the request was given up.
    check_change_by(deadline)?;
    let done = if play {
        session.TryPlayAsync()
    } else {
        session.TryPauseAsync()
    };
    // The player was asked: its answer has a time of its own.
    let answered = Instant::now() + TIMEOUT;
    let taken = answer!(done, answered)?;
    Ok(if taken {
        MediaOutcome::Done
    } else {
        MediaOutcome::Refused
    })
}
