// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! Timed lyrics (LRC) from lrclib.net: their lines, the line sung now, and the words that a song is searched by.

use serde_json::Value;

use crate::panel::playback::is_browser;

/// The most lines, and characters in a line, that are kept: the text is what people upload to lrclib.net, and one line
/// may carry many times.
const MOST_LINES: usize = 1000;
const MOST_CHARS: usize = 300;
/// A line shows a little before it is sung, as it is read before it is heard.
const AHEAD_SECS: f32 = 0.3;
/// How far a result's duration may be from the song's.
const CLOSE_SECS: f32 = 4.0;

/// "[01:12.34][02:03]line": each line with the second that it begins at, in order; one may come at several times, and
/// an empty one is a pause.
pub fn parse(lrc: &str) -> Vec<(f32, String)> {
    let mut lines = Vec::new();
    for line in lrc.lines() {
        let mut rest = line.trim();
        let mut times = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(time) = seconds(tag) else { break };
            times.push(time);
            rest = after.trim_start();
        }
        let text: String = rest.chars().take(MOST_CHARS).collect();
        let room = MOST_LINES - lines.len();
        lines.extend(
            times
                .into_iter()
                .take(room)
                .map(|time| (time, text.clone())),
        );
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines
}

/// "01:12.34" or "01:12,34" in seconds; None for other tags, such as "ar:…".
fn seconds(tag: &str) -> Option<f32> {
    let (minutes, secs) = tag.split_once(':')?;
    let minutes: f32 = minutes.parse().ok()?;
    let secs: f32 = secs.replace(',', ".").parse().ok()?;
    let time = minutes * 60.0 + secs;
    (time.is_finite() && minutes >= 0.0 && secs >= 0.0).then_some(time)
}

/// The line sung at `position_secs`; None before the first and in a pause.
pub fn line_at(lines: &[(f32, String)], position_secs: f32) -> Option<&str> {
    let at = position_secs + AHEAD_SECS;
    let index = lines
        .partition_point(|(time, _)| *time <= at)
        .checked_sub(1)?;
    Some(lines[index].1.as_str()).filter(|line| !line.is_empty())
}

/// The title and artist to search by, without what a video's title carries: "The Band - Song (Official Video)" on any
/// channel is ("Song", "The Band"). `app` is the player's name: only a browser's title, or one with no artist, is read
/// as "Artist - Song"; a music app's artist is right.
pub fn search_terms(title: &str, artist: &str, app: &str) -> (String, String) {
    let mut kept = String::new();
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let close = if rest[open..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(length) = rest[open..].find(close) else {
            break;
        };
        let end = open + length + 1;
        kept.push_str(&rest[..open]);
        if !about_the_video(&rest[open..end]) {
            kept.push_str(&rest[open..end]);
        }
        rest = &rest[end..];
    }
    kept.push_str(rest);
    let artist = artist
        .trim_end_matches(" - Topic")
        .trim_end_matches("VEVO")
        .trim();
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    // Spotify's `Song - From "Film"` or `Song - 2011 Remaster`: the release, not a second name.
    let mut song = kept.as_str();
    while let Some((head, tail)) = song.rsplit_once(" - ")
        && about_the_release(tail)
    {
        song = head;
    }
    match song.split_once(" - ") {
        // "Artist - Title", in a video's title (the channel may be anyone's) or a file with no artist.
        Some((left, right)) if artist.is_empty() || is_browser(app) => {
            if right.eq_ignore_ascii_case(artist) {
                (left.into(), artist.into())
            } else {
                (right.into(), left.into())
            }
        }
        _ => (song.into(), artist.into()),
    }
}

/// Whether a bracketed part of a title is about the video or the release, not the song.
fn about_the_video(part: &str) -> bool {
    let part = part.to_lowercase();
    [
        "official",
        "video",
        "audio",
        "lyric",
        "remaster",
        "visualizer",
        "testo",
    ]
    .iter()
    .any(|word| part.contains(word))
        // Whole words only: "birthday" has "hd" in it.
        || part
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == "hd" || word == "4k")
        || from_a_film(part.trim_start_matches(['(', '[']).trim_end_matches([')', ']']))
}

/// "From "Film"", "From the Motion Picture Film": where a song is from (but not a song called "From the Start").
fn from_a_film(part: &str) -> bool {
    part.strip_prefix("from ").is_some_and(|rest| {
        rest.starts_with(['"', '“', '\'', '‘', '«'])
            || ["motion picture", "soundtrack", " film", " movie", " series"]
                .iter()
                .any(|word| rest.contains(word))
    })
}

/// Whether the part of a title after " - " names the release or the version and not the song: `From "Film"`,
/// "2011 Remaster", "Radio Edit", "Live at …".
fn about_the_release(part: &str) -> bool {
    let part = part.trim().to_lowercase();
    let mut words = part
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let first = words.next().unwrap_or_default();
    let last = words.next_back().unwrap_or(first);
    part.contains("remaster")
        || from_a_film(&part)
        || matches!(first, "feat" | "ft")
        || part == "live"
        || ["live at ", "live from ", "live in "]
            .iter()
            .any(|start| part.starts_with(start))
        || [
            "version",
            "edit",
            "mix",
            "remix",
            "edition",
            "soundtrack",
            "instrumental",
            "reprise",
            "demo",
            "karaoke",
            "unplugged",
            "acoustic",
            "mono",
            "stereo",
            "lofi",
            "slowed",
            "reverb",
        ]
        .contains(&last)
}

/// Of lrclib's search results, the timed lyrics whose duration is closest to the song's, within four seconds.
pub fn pick(results: &Value, duration_secs: f32) -> Option<&str> {
    results
        .as_array()?
        .iter()
        .filter_map(|result| {
            let lyrics = result.get("syncedLyrics")?.as_str()?;
            let length = result
                .get("duration")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32;
            let off = if duration_secs > 1.0 {
                (length - duration_secs).abs()
            } else {
                0.0
            };
            (!lyrics.is_empty() && off <= CLOSE_SECS).then_some((lyrics, off))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(lyrics, _)| lyrics)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{MOST_CHARS, MOST_LINES, line_at, parse, pick, search_terms};

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }

    #[test]
    fn lines_follow_the_time_and_pauses_are_silent() {
        let lines = parse(
            "[ar:Someone]\n[00:10.00]first\n[00:05.50][00:20,00] chorus\n[00:15.00]\nno time\n",
        );
        assert_eq!(lines.len(), 4);
        let sung = [1.0, 5.4, 12.0, 16.0, 30.0].map(|position| line_at(&lines, position));
        assert_eq!(
            sung,
            [None, Some("chorus"), Some("first"), None, Some("chorus")]
        );
        assert_eq!(line_at(&[], 3.0), None);
        proven(
            "T85",
            "the lyric line a little before it is sung, none in a gap",
        );
    }

    #[test]
    fn a_huge_upload_is_kept_short() {
        let line = format!("{}{}", "[00:01]".repeat(5000), "x".repeat(5000));
        let lines = parse(&line);
        assert_eq!(lines.len(), MOST_LINES);
        assert_eq!(lines[0].1.len(), MOST_CHARS);
    }

    #[test]
    fn a_video_title_is_searched_by_the_song_and_artist() {
        let terms = |title, artist, app| {
            let (title, artist) = search_terms(title, artist, app);
            format!("{title} | {artist}")
        };
        assert_eq!(
            terms(
                "The Band - Song Name (Official Video) [HD]",
                "Channel",
                "Chrome"
            ),
            "Song Name | The Band"
        );
        assert_eq!(
            terms("Song (feat. Someone)", "The Band - Topic", "Edge"),
            "Song (feat. Someone) | The Band"
        );
        assert_eq!(
            terms("Song (Birthday Version) (4K)", "BandVEVO", "Firefox"),
            "Song (Birthday Version) | Band"
        );
        assert_eq!(
            terms("Song - The Band", "The Band - Topic", "Brave"),
            "Song | The Band"
        );
        assert_eq!(terms("Singer - Song", "", "VLC"), "Song | Singer");
        assert_eq!(
            terms("Laufey - From The Start", "Uploader", "Firefox"),
            "From The Start | Laufey"
        );
    }

    #[test]
    fn a_release_after_the_song_is_not_taken_for_its_name() {
        let terms = |title, artist, app| {
            let (title, artist) = search_terms(title, artist, app);
            format!("{title} | {artist}")
        };
        for (title, app) in [
            (r#"Song - From "Film""#, "Spotify"),
            (r#"Song - From "Film""#, "Chrome"),
            (r#"Song (From "Film")"#, "Apple Music"),
            ("Song - From the Motion Picture Film", "Spotify"),
            ("Song - 2011 Remaster", "Spotify"),
            ("Song - Radio Edit", "Chrome"),
            ("Song - Live at Wembley", "Edge"),
        ] {
            assert_eq!(
                terms(title, "Singer", app),
                "Song | Singer",
                "{title} {app}"
            );
        }
        assert_eq!(
            terms("Singer - Song - Single Version", "Uploader", "Chrome"),
            "Song | Singer"
        );
        // A music app's artist is right: the rest of the title stays.
        assert_eq!(
            terms("Song - Part 2", "Singer", "Spotify"),
            "Song - Part 2 | Singer"
        );
        proven(
            "T86",
            "video titles cleaned; \"Song - From Film\" and other releases not taken for a second name",
        );
    }

    #[test]
    fn the_result_of_the_right_duration_is_picked() {
        let results = json!([
            {"syncedLyrics": null, "duration": 200},
            {"syncedLyrics": "[00:01]no", "duration": 260},
            {"syncedLyrics": "[00:01]yes", "duration": 201.0},
        ]);
        assert_eq!(pick(&results, 200.0), Some("[00:01]yes"));
        assert_eq!(pick(&results, 100.0), None);
        proven(
            "T84",
            "only synced lyrics, of the result that lasts as the song does",
        );
    }
}
