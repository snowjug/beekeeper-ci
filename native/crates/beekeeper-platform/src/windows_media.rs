//! Play and pause by the media session of Windows (`media-session.ps1`, with no PowerShell to start): the media key only
//! toggles, so "pause" could start what was paused.

use std::sync::mpsc;
use std::time::Duration;

use beekeeper_core::actions::{ErrorKind, MediaOutcome, SystemError};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::System::Com::COINIT_MULTITHREADED;

use crate::windows_com::Com;

/// The longest that Windows may take to answer.
const TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) fn play_or_pause(play: bool) -> Result<MediaOutcome, SystemError> {
    let failed = |message: String| SystemError::new(ErrorKind::Failed, message);
    let (reply, answer) = mpsc::channel();
    // On a thread of its own, so that a session that does not answer can be given up on.
    std::thread::spawn(move || {
        let _com = Com::new(COINIT_MULTITHREADED);
        let _ = reply.send(ask(play).map_err(|error| error.message()));
    });
    match answer.recv_timeout(TIMEOUT) {
        Ok(outcome) => outcome.map_err(|message| failed(format!("Windows refused: {message}"))),
        Err(_) => Err(SystemError::new(
            ErrorKind::Timeout,
            "Windows did not answer in time.",
        )),
    }
}

fn ask(play: bool) -> windows::core::Result<MediaOutcome> {
    let sessions = Sessions::RequestAsync()?.join()?;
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
    if session.GetPlaybackInfo()?.PlaybackStatus()? == wanted {
        return Ok(MediaOutcome::Done);
    }
    let done = if play {
        session.TryPlayAsync()?
    } else {
        session.TryPauseAsync()?
    };
    Ok(if done.join()? {
        MediaOutcome::Done
    } else {
        MediaOutcome::Refused
    })
}
