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
    use beekeeper_core::apps::{AppKind, InstalledApp};
    use beekeeper_core::panel::art::{self, DEFAULT_ACCENT};
    use beekeeper_core::panel::playback::{Position, player_name, program_of};
    use beekeeper_core::panel::{Action, Art, Media};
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
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::COINIT_MULTITHREADED;
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyStore, SHGetPropertyStoreForWindow,
    };
    use windows::core::HSTRING;
    use windows_sys::Win32::Foundation::HWND as Window;

    use crate::panel::lyrics::Lyrics;
    use crate::process::check_change;
    use crate::windows::{app_pid, app_windows, bring_forward, launch, process_name};
    use crate::windows_com::Com;
    use crate::windows_media::{answer, refused};

    /// The longest that Windows may take to answer a query, and a player a button.
    const QUERY: Duration = Duration::from_secs(2);
    const COMMAND: Duration = Duration::from_secs(5);
    /// How long until Windows' list of sessions is asked for again while there is none.
    const MANAGER_EVERY: Duration = Duration::from_secs(5);
    /// Some players give a new song's cover a little after its name: it is read a few times, this far apart.
    const COVER_TRIES: u8 = 4;
    const COVER_EVERY: Duration = Duration::from_millis(400);
    /// The cover's side at most, and the largest thumbnail that is decoded: its bytes, and its longer side.
    const COVER_SIDE: u32 = 256;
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
        tries: u8,
        tried: Option<Instant>,
        ids: u64,
    }

    impl Cover {
        /// Reads the cover of `song` after it changed, and again a few times while there is none or it is the one before.
        fn update(&mut self, song: String, properties: &Properties, now: Instant) {
            if song != self.song {
                self.before = self.last.as_ref().map(|art| art.id);
                (self.song, self.art) = (song, None);
                (self.tries, self.tried) = (COVER_TRIES, None);
            }
            if self.tries == 0
                || self
                    .tried
                    .is_some_and(|at| now.duration_since(at) < COVER_EVERY)
            {
                return;
            }
            self.tries -= 1;
            self.tried = Some(now);
            let Some(picture) = properties.Thumbnail().ok().and_then(decode) else {
                return;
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
            if self.before != Some(cover.id) {
                self.tries = 0;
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
        /// The app id of the player seen last.
        app: String,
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
        pub fn new() -> Self {
            Self {
                // The apartment where WinRT's answers arrive while this thread waits.
                _com: Com::new(COINIT_MULTITHREADED),
                manager: None,
                manager_asked: None,
                app: String::new(),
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
                Action::OpenPlayer => open(&self.app),
                _ => return None,
            })
        }

        fn query(&mut self) -> Option<Media> {
            let session = self.session()?;
            let info = session.GetPlaybackInfo().ok()?;
            let status = info.PlaybackStatus().ok()?;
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
            // A stopped or empty session neither plays nor is paused.
            if !playing && (title.is_empty() || matches!(status, Status::Stopped | Status::Closed))
            {
                return None;
            }
            self.app = session
                .SourceAppUserModelId()
                .map_or_else(|_| String::new(), |id| id.to_string());
            let now = Instant::now();
            let mut new_song = false;
            if let Some(properties) = &properties {
                let song = format!("{}\n{title}\n{artist}\n{album}", self.app);
                new_song = song != self.cover.song;
                self.cover.update(song, properties, now);
            }
            let mut media = Media {
                playing,
                title,
                artist,
                album,
                app: player_name(&self.app),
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
            if self.manager.is_none()
                && self
                    .manager_asked
                    .is_none_or(|at| at.elapsed() >= MANAGER_EVERY)
            {
                self.manager_asked = Some(Instant::now());
                self.manager = answer!(Sessions::RequestAsync(), Instant::now() + QUERY).ok();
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

    /// The thumbnail's middle square, at most `COVER_SIDE`, in premultiplied BGRA; its id is still to be given.
    fn decode(thumbnail: IRandomAccessStreamReference) -> Option<Art> {
        let until = Instant::now() + QUERY;
        let stream = answer!(thumbnail.OpenReadAsync(), until).ok()?;
        if !(1..=COVER_BYTES).contains(&stream.Size().ok()?) {
            return None;
        }
        let decoder = answer!(BitmapDecoder::CreateAsync(&stream), until).ok()?;
        let (width, height) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
        if width.max(height) > COVER_PIXELS {
            return None;
        }
        let fit = art::fit(width, height, COVER_SIDE)?;
        let transform = BitmapTransform::new().ok()?;
        transform.SetScaledWidth(fit.scaled_width).ok()?;
        transform.SetScaledHeight(fit.scaled_height).ok()?;
        transform
            .SetInterpolationMode(BitmapInterpolationMode::Fant)
            .ok()?;
        transform
            .SetBounds(BitmapBounds {
                X: fit.x,
                Y: fit.y,
                Width: fit.side,
                Height: fit.side,
            })
            .ok()?;
        let read = answer!(
            decoder.GetPixelDataTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &transform,
                ExifOrientationMode::IgnoreExifOrientation,
                ColorManagementMode::ColorManageToSRgb,
            ),
            until
        )
        .ok()?;
        let pixels = read.DetachPixelData().ok()?;
        (pixels.len() == fit.side as usize * fit.side as usize * 4).then(|| Art {
            id: 0,
            width: fit.side,
            height: fit.side,
            bgra: Arc::from(&pixels[..]),
        })
    }

    /// Brings the player's window forward; a Store app with no window found is started again, which brings it up.
    fn open(id: &str) -> Result<(), SystemError> {
        if id.is_empty() {
            return Err(nothing_plays());
        }
        if let Some(window) = window_of(id) {
            return bring_forward(window);
        }
        if id.contains('!') {
            return launch(&InstalledApp::new(player_name(id), AppKind::Packaged, id));
        }
        Err(SystemError::new(
            ErrorKind::NotFound,
            "The player's window was not found.",
        ))
    }

    /// A window that carries the player's app id, else one of the program that the id names.
    fn window_of(id: &str) -> Option<Window> {
        let listed = app_windows();
        let program = program_of(id);
        listed
            .iter()
            .find(|&&window| app_id(window).is_some_and(|own| own.eq_ignore_ascii_case(id)))
            .or_else(|| {
                listed.iter().find(|&&window| {
                    process_name(app_pid(window))
                        .is_some_and(|name| name.eq_ignore_ascii_case(program))
                })
            })
            .copied()
    }

    /// The app id that a window carries, as players set it on theirs.
    fn app_id(window: Window) -> Option<String> {
        // SAFETY: a window handle, which may be gone; the store and the value are let go of as they drop.
        let id = unsafe {
            SHGetPropertyStoreForWindow::<IPropertyStore>(HWND(window))
                .and_then(|store| store.GetValue(&PKEY_AppUserModel_ID))
        };
        id.ok().map(|id| id.to_string()).filter(|id| !id.is_empty())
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

    fn nothing_plays() -> SystemError {
        SystemError::new(ErrorKind::NotFound, "Nothing plays now.")
    }
}

#[cfg(not(windows))]
mod none {
    use beekeeper_core::actions::SystemError;
    use beekeeper_core::panel::{Action, Media};

    /// The player needs Windows for now: nothing plays.
    #[derive(Debug, Default)]
    pub struct Player;

    impl Player {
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
