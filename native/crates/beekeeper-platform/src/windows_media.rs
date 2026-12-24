//! Play and pause by the media session of Windows (`media-session.ps1`, with no PowerShell to start): the media key only
//! toggles, so "pause" could start what was paused.

use std::time::{Duration, Instant};

use beekeeper_core::actions::{ErrorKind, MediaOutcome, SystemError};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::System::Com::COINIT_MULTITHREADED;

use crate::process::{check_change_by, wait_for};
use crate::windows_com::Com;

/// The longest that Windows may take to answer.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Each answer is waited for on this thread: nothing is played or paused once the request was stopped, read-only mode
/// was switched on or the time ran out.
pub(crate) fn play_or_pause(play: bool) -> Result<MediaOutcome, SystemError> {
    let _com = Com::new(COINIT_MULTITHREADED);
    let deadline = Instant::now() + TIMEOUT;
    let refused = |error: windows::core::Error| {
        SystemError::new(
            ErrorKind::Failed,
            format!("Windows refused: {}", error.message()),
        )
    };
    let request = Sessions::RequestAsync().map_err(refused)?;
    // `AsyncStatus::Started` is 0; the windows crate does not re-export the type.
    wait_for(deadline, || {
        !request.Status().is_ok_and(|status| status.0 == 0)
    })
    .inspect_err(|_| {
        let _ = request.Cancel();
    })?;
    let sessions = request.GetResults().map_err(refused)?;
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
    }
    .map_err(refused)?;
    // The player was asked: its answer has a time of its own.
    let answered = Instant::now() + TIMEOUT;
    wait_for(answered, || {
        !done.Status().is_ok_and(|status| status.0 == 0)
    })
    .inspect_err(|_| {
        let _ = done.Cancel();
    })?;
    Ok(if done.GetResults().map_err(refused)? {
        MediaOutcome::Done
    } else {
        MediaOutcome::Refused
    })
}
