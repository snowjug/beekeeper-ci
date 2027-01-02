// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! Where the song is, and the name of the program that plays it.

use std::time::Instant;

/// How far apart two positions that a player tells may be and still be the same telling.
const SAME_SECS: f32 = 0.45;

/// Where the song is. Players tell it now and then (browsers only when something changes): in between it is counted.
#[derive(Debug, Clone, Default)]
pub struct Position {
    /// What the player told last.
    told: f32,
    /// Where the song was at `since`.
    base: f32,
    since: Option<Instant>,
    playing: bool,
}

impl Position {
    /// Seconds into a song of `duration` seconds, of which the player said `told`, `age` seconds ago.
    pub fn at(
        &mut self,
        told: f32,
        age: f32,
        playing: bool,
        new_song: bool,
        duration: f32,
        now: Instant,
    ) -> f32 {
        let ran = |since: Option<Instant>| {
            since.map_or(0.0, |since| {
                now.saturating_duration_since(since).as_secs_f32()
            })
        };
        let ahead = if self.playing { ran(self.since) } else { 0.0 };
        if new_song || self.since.is_none() || (told - self.told).abs() > SAME_SECS {
            // An age that cannot be means that the player does not keep the time up to date.
            let age = if playing && age > 0.0 && told + age < duration {
                age
            } else {
                0.0
            };
            (self.told, self.base, self.since) = (told, told + age, Some(now));
        } else if playing != self.playing {
            // Paused, or playing again with no new position: it goes on from where it was.
            (self.base, self.since) = (self.base + ahead, Some(now));
        }
        self.playing = playing;
        let ahead = if playing { ran(self.since) } else { 0.0 };
        (self.base + ahead).clamp(0.0, duration.max(0.0))
    }

    /// The song was moved to `to` seconds.
    pub fn jump(&mut self, to: f32, now: Instant) {
        (self.told, self.base, self.since) = (to, to, Some(now));
    }
}

/// The player's name, from how it calls itself: "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" is "Spotify".
pub fn player_name(id: &str) -> String {
    const KNOWN: [(&str, &str); 15] = [
        ("spotify", "Spotify"),
        ("brave", "Brave"),
        ("firefox", "Firefox"),
        // Firefox's id where it is installed in its usual folder.
        ("308046b0af4a39cb", "Firefox"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("microsoftedge", "Edge"),
        ("applemusic", "Apple Music"),
        ("apple.music", "Apple Music"),
        ("tidal", "TIDAL"),
        ("vlc", "VLC"),
        ("fluid", "Fluid Music"),
        ("foobar", "foobar2000"),
        ("discord", "Discord"),
        // Windows' own Media Player.
        ("zunemusic", "Media Player"),
    ];
    let id = id.trim();
    let lower = id.to_lowercase();
    KNOWN
        .iter()
        .find(|(part, _)| lower.contains(part))
        .map_or_else(|| program_of(id), |&(_, name)| name)
        .to_string()
}

/// The program that an app id names: "C:\…\Music.Player.exe" is "Music.Player", and "Publisher.Name_hash!App", a
/// Store app's, is "Name".
pub fn program_of(id: &str) -> &str {
    let file = id.rsplit('\\').next().unwrap_or(id);
    if let Some((package, _)) = file.split_once('!') {
        let family = package.split_once('_').map_or(package, |(name, _)| name);
        return family.rsplit('.').next().unwrap_or(family);
    }
    let end = file.len().saturating_sub(4);
    match file.get(end..) {
        Some(extension) if extension.eq_ignore_ascii_case(".exe") => &file[..end],
        _ => file,
    }
}

/// Whether the player is a web browser, whose titles say whatever the page says.
pub fn is_browser(app: &str) -> bool {
    let app = app.to_lowercase();
    app == "edge"
        || [
            "chrome",
            "chromium",
            "firefox",
            "brave",
            "opera",
            "vivaldi",
            "librewolf",
            "waterfox",
            "floorp",
            "helium",
        ]
        .iter()
        .any(|browser| app.contains(browser))
}

/// Whether a window is the player's whose app id is `id`, where the window carries the app id `window_id` and its
/// program is at `path`: "Spotify.exe", "Helium.DU5NRN…" or "Publisher.App_abc!App".
pub fn owns_window(id: &str, window_id: &str, path: &str) -> bool {
    let (id, window_id, path) = (
        id.to_lowercase(),
        window_id.to_lowercase(),
        path.to_lowercase(),
    );
    if id.is_empty() {
        return false;
    }
    if id == window_id {
        return true;
    }
    if let Some((package, _)) = id.split_once('!') {
        let name = package.rsplit_once('_').map_or(package, |(name, _)| name);
        return path.contains(&format!("\\windowsapps\\{name}_"));
    }
    if id.ends_with(".exe") {
        return id.contains('\\') && path == id
            || path.rsplit('\\').next() == id.rsplit('\\').next();
    }
    // A name that the program made up usually holds its folder's. Its file's is no help: many browsers are chrome.exe.
    const COMMON: [&str; 6] = [
        "squirrel",
        "microsoft",
        "windows",
        "google",
        "music",
        "desktop",
    ];
    id.split('.')
        .filter(|part| part.len() > 3 && !COMMON.contains(part))
        .any(|part| path.split('\\').any(|folder| folder == part))
}

/// Whether a window's or a tab's name holds the song's title: browsers put more around it, "(2) Title - YouTube".
pub fn names_song(name: &str, title: &str) -> bool {
    let title = title.trim().to_lowercase();
    !title.is_empty() && name.to_lowercase().contains(&title)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Position, is_browser, names_song, owns_window, player_name, program_of};

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }

    #[test]
    fn the_players_window_is_told_from_others() {
        let helium = r"C:\Users\x\AppData\Local\imput\Helium\Application\chrome.exe";
        assert!(owns_window(
            "Helium.DU5NRNOUCEJ44",
            "Helium.DU5NRNOUCEJ44",
            ""
        ));
        for (id, path) in [
            ("Helium.DU5NRNOUCEJ44", helium),
            (
                "Spotify.exe",
                r"C:\Users\x\AppData\Roaming\Spotify\Spotify.exe",
            ),
            (
                "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
                r"C:\Program Files\WindowsApps\SpotifyAB.SpotifyMusic_1.2_x64__zpdnekdrzrea0\Spotify.exe",
            ),
            (
                "com.squirrel.Discord.Discord",
                r"C:\Users\x\AppData\Local\Discord\app-1.0\Discord.exe",
            ),
        ] {
            assert!(owns_window(id, "", path), "{id} {path}");
        }
        for (id, path) in [
            ("", helium),
            ("Chrome", helium),
            ("Spotify.exe", helium),
            (
                "com.squirrel.Slack.Slack",
                r"C:\Users\x\AppData\Local\Discord\app-1.0\Discord.exe",
            ),
            ("A.B_x!C", helium),
        ] {
            assert!(!owns_window(id, "", path), "{id} {path}");
        }
        assert!(names_song("(2) Song Name - YouTube", "Song name "));
        assert!(!names_song("YouTube", "Song Name") && !names_song("YouTube", " "));
        assert!(is_browser("Edge") && is_browser("Vivaldi.1234") && !is_browser("Spotify"));
    }

    #[test]
    fn the_position_neither_jumps_nor_lags() {
        let start = Instant::now();
        let after = |secs: f32| start + Duration::from_secs_f32(secs);
        let mut position = Position::default();
        let mut at = |told, age, playing, new, secs| {
            position.at(told, age, playing, new, 200.0, after(secs))
        };
        // The panel opens on a song already going: the browser said "0" forty seconds ago.
        assert_eq!(at(0.0, 40.0, true, true, 0.0), 40.0);
        assert!((at(0.0, 45.0, true, false, 5.0) - 45.0).abs() < 0.01);
        // Paused and played again with no new position: it stays where it was.
        assert!((at(0.0, 46.0, false, false, 6.0) - 46.0).abs() < 0.01);
        assert!((at(0.0, 90.0, false, false, 50.0) - 46.0).abs() < 0.01);
        assert!((at(0.0, 91.0, true, false, 51.0) - 46.0).abs() < 0.01);
        assert!((at(0.0, 93.0, true, false, 53.0) - 48.0).abs() < 0.01);
        // A jump forward, then a player whose time is nonsense.
        assert_eq!(at(120.0, 0.0, true, false, 54.0), 120.0);
        assert_eq!(at(10.0, 9.0e9, true, false, 55.0), 10.0);
        position.jump(150.0, after(60.0));
        assert_eq!(
            position.at(150.0, 0.0, true, false, 200.0, after(62.0)),
            152.0
        );
        proven(
            "T80",
            "the song's position is counted between the player's reports, and follows them when they differ",
        );
    }

    #[test]
    fn players_are_named_from_their_app_ids() {
        for (id, name) in [
            ("Spotify.exe", "Spotify"),
            ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify"),
            ("MSEdge", "Edge"),
            ("308046B0AF4A39CB", "Firefox"),
            ("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", "Apple Music"),
            (
                "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
                "Media Player",
            ),
            ("Publisher.Podcasts_1a2b3c!App", "Podcasts"),
            (r"C:\Program Files\Player\Player.EXE", "Player"),
        ] {
            assert_eq!(player_name(id), name, "{id}");
        }
        assert_eq!(program_of("MusicBee.exe"), "MusicBee");
        assert_eq!(program_of("ünï"), "ünï");
        proven(
            "T72",
            "players named as people know them from their app ids",
        );
    }
}
