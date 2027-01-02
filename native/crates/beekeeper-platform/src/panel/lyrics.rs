// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The playing song's timed lyrics from lrclib.net, looked for only while lyrics are on and never in a private session;
//! only the title and artist are sent. Kept in memory for the songs heard.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::FetchError;
use beekeeper_core::panel::Media;
use beekeeper_core::panel::lyrics::{parse, pick, search_terms};

use crate::http;

type Lines = Arc<[(f32, String)]>;
/// Ok(None): lrclib has none for the song. Err: the network failed, so it is asked again later.
type Fetched = Result<Option<Lines>, ()>;

const SEARCH: &str = "https://lrclib.net/api/search";
const TIMEOUT: Duration = Duration::from_secs(10);
/// An answer is a handful of songs with their lyrics.
const LIMIT: u64 = 1 << 20;
/// Players change a song's title and artist one after the other: a song is searched once it holds still.
const SETTLE: Duration = Duration::from_millis(700);
const RETRY: Duration = Duration::from_secs(20);
const KEPT: usize = 32;

/// The lyrics of the songs heard. A search runs on a thread of its own, one at a time, and only when asked for.
pub struct Lyrics {
    fetch: fn(&str, &str, f32) -> Fetched,
    /// The songs searched already, the newest last.
    found: VecDeque<(String, Option<Lines>)>,
    /// The song asked about last, and since when.
    asked: Option<(String, Instant)>,
    searching: Option<(String, Receiver<Fetched>)>,
    /// After the network failed: no search until then.
    paused_until: Option<Instant>,
}

impl Default for Lyrics {
    fn default() -> Self {
        Self::fetching(fetch)
    }
}

impl Lyrics {
    pub fn new() -> Self {
        Self::default()
    }

    fn fetching(fetch: fn(&str, &str, f32) -> Fetched) -> Self {
        Self {
            fetch,
            found: VecDeque::new(),
            asked: None,
            searching: None,
            paused_until: None,
        }
    }

    /// The lines of `media`'s song once they have come: None while lyrics are off, in a private session and for a song
    /// without them. A song is searched only while it plays. Returns at once.
    pub fn lines(&mut self, media: &Media, on: bool, private: bool) -> Option<Lines> {
        self.lines_at(media, on, private, Instant::now())
    }

    fn lines_at(&mut self, media: &Media, on: bool, private: bool, now: Instant) -> Option<Lines> {
        if !on || private {
            self.asked = None;
            return None;
        }
        self.collect(now);
        let (title, artist) = search_terms(&media.title, &media.artist, &media.app);
        if title.is_empty() || artist.is_empty() {
            return None;
        }
        let song = format!("{title}\n{artist}");
        if let Some((_, lines)) = self.found.iter().find(|(found, _)| *found == song) {
            return lines.clone();
        }
        if !media.playing {
            return None;
        }
        let still = match &self.asked {
            Some((asked, since)) if *asked == song => now.duration_since(*since) >= SETTLE,
            _ => {
                self.asked = Some((song.clone(), now));
                false
            }
        };
        let paused = self.paused_until.is_some_and(|until| now < until);
        // A song with no length is a stream, or not read yet.
        if !still || paused || self.searching.is_some() || media.duration_secs < 1.0 {
            return None;
        }
        let (send, receive) = mpsc::channel();
        let (fetch, duration) = (self.fetch, media.duration_secs);
        // "Song - Film" can be read either way round: with nothing found, the other order is tried.
        let either_way = media.title.contains(" - ");
        thread::spawn(move || {
            let mut found = fetch(&title, &artist, duration);
            if either_way && matches!(found, Ok(None)) {
                found = fetch(&artist, &title, duration);
            }
            let _ = send.send(found);
        });
        self.searching = Some((song, receive));
        None
    }

    /// Keeps the answer of a search once it came.
    fn collect(&mut self, now: Instant) {
        let Some((song, receive)) = &self.searching else {
            return;
        };
        match receive.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(lines)) => {
                self.found.push_back((song.clone(), lines));
                if self.found.len() > KEPT {
                    self.found.pop_front();
                }
            }
            Ok(Err(())) | Err(TryRecvError::Disconnected) => {
                self.paused_until = Some(now + RETRY);
            }
        }
        self.searching = None;
    }
}

fn fetch(title: &str, artist: &str, duration_secs: f32) -> Fetched {
    let query = [("track_name", title), ("artist_name", artist)];
    match http::search_json(SEARCH, &query, TIMEOUT, LIMIT) {
        Ok(results) => Ok(pick(&results, duration_secs)
            .map(parse)
            .filter(|lines| !lines.is_empty())
            .map(Lines::from)),
        // Refused as asked, or an answer of no use: asking again would give the same.
        Err(FetchError::Status(status)) if status < 500 && status != 429 => Ok(None),
        Err(FetchError::Json) => Ok(None),
        Err(_) => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use beekeeper_core::panel::Media;

    use super::{Fetched, Lines, Lyrics};

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }

    #[test]
    fn a_title_that_reads_both_ways_is_searched_both_ways() {
        fn film_after_song(title: &str, _: &str, _: f32) -> Fetched {
            Ok((title == "Song").then(|| Lines::from(vec![(1.0, "found".to_string())])))
        }
        let media = Media {
            title: "Song - Film".into(),
            artist: "Channel".into(),
            app: "Chrome".into(),
            playing: true,
            duration_secs: 200.0,
            ..Media::default()
        };
        let start = Instant::now();
        let later = start + Duration::from_secs(1);
        let mut lyrics = Lyrics::fetching(film_after_song);
        lyrics.lines_at(&media, true, false, start);
        let lines = (0..500).find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            lyrics.lines_at(&media, true, false, later)
        });
        assert_eq!(lines.as_deref(), Some(&[(1.0, "found".to_string())][..]));
    }

    #[test]
    fn lyrics_are_searched_only_when_on_and_never_in_a_private_session() {
        fn found(title: &str, _: &str, _: f32) -> Fetched {
            Ok(Some(Lines::from(vec![(1.0, title.to_string())])))
        }
        let media = Media {
            title: "Song".into(),
            artist: "Band".into(),
            playing: true,
            duration_secs: 200.0,
            ..Media::default()
        };
        let start = Instant::now();
        // Past the wait for the song to hold still.
        let later = start + Duration::from_secs(1);
        for (on, private) in [(false, false), (true, true), (false, true)] {
            let mut lyrics = Lyrics::fetching(found);
            assert!(lyrics.lines_at(&media, on, private, start).is_none());
            assert!(lyrics.lines_at(&media, on, private, later).is_none());
            assert!(lyrics.searching.is_none(), "{on} {private}");
        }
        let mut lyrics = Lyrics::fetching(found);
        assert!(lyrics.lines_at(&media, true, false, start).is_none());
        assert!(lyrics.searching.is_none());
        let lines = (0..500).find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            lyrics.lines_at(&media, true, false, later)
        });
        assert_eq!(lines.as_deref(), Some(&[(1.0, "Song".to_string())][..]));
        // Kept, but not shown in a private session.
        assert!(lyrics.lines_at(&media, true, true, later).is_none());
        proven(
            "T84",
            "lyrics searched only when on, once the song holds still, never in a private session",
        );
    }

    #[test]
    fn a_paused_song_is_not_searched_and_a_failure_pauses_all_searches() {
        fn down(_: &str, _: &str, _: f32) -> Fetched {
            Err(())
        }
        let song = |title: &str, playing| Media {
            title: title.into(),
            artist: "Band".into(),
            playing,
            duration_secs: 200.0,
            ..Media::default()
        };
        let start = Instant::now();
        let later = start + Duration::from_secs(1);
        let mut lyrics = Lyrics::fetching(down);
        let paused = song("Paused", false);
        lyrics.lines_at(&paused, true, false, start);
        lyrics.lines_at(&paused, true, false, later);
        assert!(lyrics.searching.is_none());
        let (one, two) = (song("One", true), song("Two", true));
        lyrics.lines_at(&one, true, false, start);
        lyrics.lines_at(&one, true, false, later);
        assert!(lyrics.searching.is_some());
        for _ in 0..500 {
            std::thread::sleep(Duration::from_millis(10));
            lyrics.collect(later);
            if lyrics.searching.is_none() {
                break;
            }
        }
        // Another song, within the 20 seconds and after them.
        lyrics.lines_at(&two, true, false, later);
        lyrics.lines_at(&two, true, false, later + Duration::from_secs(19));
        assert!(lyrics.searching.is_none());
        lyrics.lines_at(&two, true, false, later + Duration::from_secs(21));
        assert!(lyrics.searching.is_some());
        proven(
            "T84",
            "a paused song is not searched; after a failure no search for 20 s",
        );
    }
}
