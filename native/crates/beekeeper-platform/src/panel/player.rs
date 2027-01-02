// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The Windows media session for the panel: what plays with its position, cover, accent and lyrics, the player's
//! buttons, and bringing the player forward. One query of Windows on each call, on the thread that makes the player.

#[cfg(not(windows))]
pub use none::Player;
#[cfg(windows)]
pub use session::Player;

#[cfg(windows)]
mod session {
    use std::marker::PhantomData;
    use std::sync::Arc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use beekeeper_core::actions::{ErrorKind, SystemError};
    use beekeeper_core::panel::art::{self, DEFAULT_ACCENT};
    use beekeeper_core::panel::playback::{Position, player_name};
    use beekeeper_core::panel::{Action, Art, Media, log};
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode,
    };
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Sessions,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::IRandomAccessStreamReference;
    use windows::Win32::System::Com::COINIT_MULTITHREADED;
    use windows::core::HSTRING;

    use crate::panel::lyrics::Lyrics;
    use crate::panel::open;
    use crate::process::check_change;
    use crate::windows_com::Com;
    use crate::windows_media::{answer, refused};

    /// The longest that Windows may take to answer a query, and a player a button.
    const QUERY: Duration = Duration::from_secs(2);
    const COMMAND: Duration = Duration::from_secs(5);
    /// How long until Windows' list of sessions is asked for again while there is none.
    const MANAGER_EVERY: Duration = Duration::from_secs(5);
    /// A cover that is still the one before after this many reads is the new song's too (the same album).
    const SAME_COVER_READS: u32 = 8;
    /// The cover's side, as LiquidNotch, and the largest thumbnail that is decoded: its bytes, and its longer side.
    const COVER_SIDE: u32 = 160;
    const COVER_BYTES: u64 = 8 << 20;
    const COVER_PIXELS: u32 = 8192;
    /// Windows' times count 100 ns.
    const TICKS_PER_SEC: f64 = 10_000_000.0;

    /// The cover of the song that plays.
    #[derive(Default)]
    struct Cover {
        song: String,
        /// With its accent colour.
        art: Option<(Art, [u8; 3])>,
        /// The last picture read, of any song: an equal one keeps its id.
        last: Option<Art>,
        /// The id of the picture shown before this song, which a player may still give for a moment.
        before: Option<u64>,
        reads: u32,
        /// When to read it (again); None once it is the song's.
        due: Option<Instant>,
        ids: u64,
    }

    impl Cover {
        /// Reads the cover of `song` after it changed, and again while there is none or it is the one before: at each
        /// call at first, then ever less often (`art::retry_after`).
        fn update(&mut self, song: String, properties: &Properties, now: Instant) {
            if song != self.song {
                self.before = self.last.as_ref().map(|art| art.id);
                (self.song, self.art) = (song, None);
                (self.reads, self.due) = (0, Some(now));
            }
            if self.due.is_none_or(|due| now < due) {
                return;
            }
            self.reads += 1;
            self.due = Some(now + art::retry_after(self.reads));
            let picture = properties
                .Thumbnail()
                .map_err(|error| format!("none given: {}", error.message()))
                .and_then(decode);
            let picture = match picture {
                Ok(picture) => picture,
                Err(cause) => return log::why("cover", &cause),
            };
            let cover = match &self.last {
                Some(last) if last.width == picture.width && last.bgra == picture.bgra => {
                    last.clone()
                }
                _ => {
                    self.ids += 1;
                    Art {
                        id: self.ids,
                        ..picture
                    }
                }
            };
            if self.before != Some(cover.id) || self.reads >= SAME_COVER_READS {
                self.due = None;
            }
            self.last = Some(cover.clone());
            let accent = art::accent(&cover.bgra);
            self.art = Some((cover, accent));
        }
    }

    /// The player's probe and controls, made, used and dropped on one thread. Nothing runs between calls but a search for
    /// lyrics.
    pub struct Player {
        manager: Option<Sessions>,
        manager_asked: Option<Instant>,
        /// The app id of the player seen last, and its song's title.
        app: String,
        title: String,
        cover: Cover,
        position: Position,
        lyrics: Lyrics,
        _com: Com,
        // COM was joined on this thread: the player stays on it.
        _thread: PhantomData<*const ()>,
    }

    impl Default for Player {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Player {
        /// How often to `sample`, as LiquidNotch; also right after each `act`.
        pub const EVERY: Duration = Duration::from_millis(250);

        pub fn new() -> Self {
            Self {
                // The apartment where WinRT's answers arrive while this thread waits.
                _com: Com::new(COINIT_MULTITHREADED),
                manager: None,
                manager_asked: None,
                app: String::new(),
                title: String::new(),
                cover: Cover::default(),
                position: Position::default(),
                lyrics: Lyrics::new(),
                _thread: PhantomData,
            }
        }

        /// What plays or is paused now, None where nothing does. `lyrics` says whether lyrics are on; nothing is sent to
        /// lrclib.net in a `private` session.
        pub fn sample(&mut self, lyrics: bool, private: bool) -> Option<Media> {
            let Some(mut media) = self.query() else {
                self.position = Position::default();
                return None;
            };
            media.lyrics = self.lyrics.lines(&media, lyrics, private);
            Some(media)
        }

        /// Does a player action; None for any other.
        pub fn act(&mut self, action: &Action) -> Option<Result<(), SystemError>> {
            Some(match action {
                Action::PlayPause => {
                    self.press(|session, until| answer!(session.TryTogglePlayPauseAsync(), until))
                }
                Action::Next => {
                    self.press(|session, until| answer!(session.TrySkipNextAsync(), until))
                }
                Action::Previous => {
                    self.press(|session, until| answer!(session.TrySkipPreviousAsync(), until))
                }
                Action::Seek(to) => self.seek(*to),
                Action::OpenPlayer => open::player(&self.app, &self.title),
                _ => return None,
            })
        }

        fn query(&mut self) -> Option<Media> {
            let session = self.session()?;
            let info = session.GetPlaybackInfo().ok()?;
            let status = info.PlaybackStatus().ok()?;
            // A closed or stopped session neither plays nor is paused.
            if matches!(status, Status::Closed | Status::Stopped) {
                return None;
            }
            let playing = status == Status::Playing;
            let until = Instant::now() + QUERY;
            let properties = answer!(session.TryGetMediaPropertiesAsync(), until).ok();
            let text = |read: windows::core::Result<HSTRING>| {
                read.map_or_else(|_| String::new(), |text| text.to_string())
            };
            let (title, artist, album) = match &properties {
                Some(p) => (text(p.Title()), text(p.Artist()), text(p.AlbumTitle())),
                None => Default::default(),
            };
            self.app = session
                .SourceAppUserModelId()
                .map_or_else(|_| String::new(), |id| id.to_string());
            let app = player_name(&self.app);
            let now = Instant::now();
            let mut new_song = false;
            if let Some(properties) = &properties {
                let song = format!("{app}\n{title}\n{artist}\n{album}");
                new_song = song != self.cover.song;
                self.cover.update(song, properties, now);
                self.title.clone_from(&title);
            }
            let mut media = Media {
                playing,
                title,
                artist,
                album,
                app,
                can_seek: info
                    .Controls()
                    .and_then(|controls| controls.IsPlaybackPositionEnabled())
                    .unwrap_or(false),
                accent: DEFAULT_ACCENT,
                ..Media::default()
            };
            if let Some((cover, accent)) = &self.cover.art {
                (media.art, media.accent) = (Some(cover.clone()), *accent);
            }
            if let Ok(timeline) = session.GetTimelineProperties() {
                let start = timeline.StartTime().map_or(0, |time| time.Duration);
                let end = timeline.EndTime().map_or(0, |time| time.Duration);
                let duration = seconds(end - start);
                if duration > 0.5 {
                    let told = timeline.Position().map_or(0, |time| time.Duration);
                    let age = timeline
                        .LastUpdatedTime()
                        .map_or(0.0, |time| seconds_since(time.UniversalTime));
                    media.duration_secs = duration;
                    media.position_secs = self.position.at(
                        seconds(told - start),
                        age,
                        playing,
                        new_song,
                        duration,
                        now,
                    );
                }
            }
            Some(media)
        }

        /// The session that Windows says is current.
        fn session(&mut self) -> Option<Session> {
            if self.manager.is_none() && ask_again(self.manager_asked, Instant::now()) {
                self.manager_asked = Some(Instant::now());
                self.manager = answer!(Sessions::RequestAsync(), Instant::now() + QUERY)
                    .inspect_err(|error| log::why("player", &error.message))
                    .ok();
            }
            // Without a session the call gives none, which the binding reads as an error.
            self.manager.as_ref()?.GetCurrentSession().ok()
        }

        fn press(
            &mut self,
            button: impl FnOnce(&Session, Instant) -> Result<bool, SystemError>,
        ) -> Result<(), SystemError> {
            let session = self.session().ok_or_else(nothing_plays)?;
            check_change()?;
            if button(&session, Instant::now() + COMMAND)? {
                Ok(())
            } else {
                Err(SystemError::new(
                    ErrorKind::Failed,
                    "The player did not take it.",
                ))
            }
        }

        /// Moves to `to` of the song, 0..=1.
        fn seek(&mut self, to: f32) -> Result<(), SystemError> {
            let session = self.session().ok_or_else(nothing_plays)?;
            let timeline = session.GetTimelineProperties().map_err(refused)?;
            let start = timeline.StartTime().map_err(refused)?.Duration;
            let end = timeline.EndTime().map_err(refused)?.Duration;
            if end <= start {
                return Err(SystemError::new(
                    ErrorKind::Unsupported,
                    "This song cannot be moved in.",
                ));
            }
            let along = (end - start) as f64 * f64::from(to.clamp(0.0, 1.0));
            let target = start + along.round() as i64;
            self.press(|session, until| {
                answer!(session.TryChangePlaybackPositionAsync(target), until)
            })?;
            self.position.jump(seconds(target - start), Instant::now());
            Ok(())
        }
    }

    /// The thumbnail's middle square, `COVER_SIDE` wide, in premultiplied BGRA; its id is still to be given. An error
    /// says why there is none, for `notch.log`.
    fn decode(thumbnail: IRandomAccessStreamReference) -> Result<Art, String> {
        let told = |what: &str, why: String| format!("{what}: {why}");
        let until = Instant::now() + QUERY;
        let stream = answer!(thumbnail.OpenReadAsync(), until)
            .map_err(|error| told("not opened", error.message))?;
        let size = stream
            .Size()
            .map_err(|error| told("no size", error.message()))?;
        if !(1..=COVER_BYTES).contains(&size) {
            return Err(format!("{size} bytes"));
        }
        let decoder = answer!(BitmapDecoder::CreateAsync(&stream), until)
            .map_err(|error| told("not decoded", error.message))?;
        let width = decoder
            .PixelWidth()
            .map_err(|error| told("no width", error.message()))?;
        let height = decoder
            .PixelHeight()
            .map_err(|error| told("no height", error.message()))?;
        if width.max(height) > COVER_PIXELS {
            return Err(format!("{width}x{height} pixels"));
        }
        let fit = art::fit(width, height, COVER_SIDE)
            .ok_or_else(|| format!("{width}x{height} pixels"))?;
        let transform =
            BitmapTransform::new().map_err(|error| told("no resize", error.message()))?;
        transform
            .SetScaledWidth(fit.scaled_width)
            .and_then(|()| transform.SetScaledHeight(fit.scaled_height))
            .and_then(|()| transform.SetInterpolationMode(BitmapInterpolationMode::Fant))
            .and_then(|()| {
                transform.SetBounds(BitmapBounds {
                    X: fit.x,
                    Y: fit.y,
                    Width: fit.side,
                    Height: fit.side,
                })
            })
            .map_err(|error| told("no resize", error.message()))?;
        let read = answer!(
            decoder.GetPixelDataTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &transform,
                ExifOrientationMode::IgnoreExifOrientation,
                ColorManagementMode::DoNotColorManage,
            ),
            until
        )
        .map_err(|error| told("not read", error.message))?;
        let pixels = read
            .DetachPixelData()
            .map_err(|error| told("not read", error.message()))?;
        if pixels.len() != fit.side as usize * fit.side as usize * 4 {
            return Err(format!("{} bytes of pixels", pixels.len()));
        }
        Ok(Art {
            id: 0,
            width: fit.side,
            height: fit.side,
            bgra: Arc::from(&pixels[..]),
        })
    }

    fn seconds(ticks: i64) -> f32 {
        (ticks.max(0) as f64 / TICKS_PER_SEC) as f32
    }

    /// Seconds since a time of Windows, which counts from 1601.
    fn seconds_since(time: i64) -> f32 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |since| since.as_secs_f64())
            + 11_644_473_600.0;
        (now - time as f64 / TICKS_PER_SEC) as f32
    }

    /// Whether to ask Windows for its list of sessions again: at once the first time, then `MANAGER_EVERY` after the
    /// last time it gave none.
    fn ask_again(asked: Option<Instant>, now: Instant) -> bool {
        asked.is_none_or(|at| now.saturating_duration_since(at) >= MANAGER_EVERY)
    }

    fn nothing_plays() -> SystemError {
        SystemError::new(ErrorKind::NotFound, "Nothing plays now.")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        #[allow(clippy::explicit_write)]
        fn a_missing_list_of_sessions_is_asked_for_again_after_five_seconds() {
            let now = Instant::now() + Duration::from_secs(60);
            assert!(ask_again(None, now));
            assert!(!ask_again(Some(now - Duration::from_millis(4999)), now));
            assert!(ask_again(Some(now - Duration::from_secs(5)), now));
            // Past the test harness, for the Windows CI's report of the checklist rows.
            use std::io::Write as _;
            let _ = writeln!(
                std::io::stdout(),
                "\nnotch seen T71: Windows' list of media sessions asked for again every 5 s while there is none"
            );
        }
    }
}

#[cfg(not(windows))]
mod none {
    use std::time::Duration;

    use beekeeper_core::actions::SystemError;
    use beekeeper_core::panel::{Action, Media};

    /// The player needs Windows for now: nothing plays.
    #[derive(Debug, Default)]
    pub struct Player;

    impl Player {
        pub const EVERY: Duration = Duration::from_millis(250);

        pub fn new() -> Self {
            Self
        }

        pub fn sample(&mut self, _lyrics: bool, _private: bool) -> Option<Media> {
            None
        }

        /// An error for a player action; None for any other.
        pub fn act(&mut self, action: &Action) -> Option<Result<(), SystemError>> {
            matches!(
                action,
                Action::PlayPause
                    | Action::Next
                    | Action::Previous
                    | Action::Seek(_)
                    | Action::OpenPlayer
            )
            .then(|| Err(crate::unsupported("The player needs Windows for now.")))
        }
    }
}
