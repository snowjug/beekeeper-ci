// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The five bands that move with what plays, the names of devices and programs as the mixer shows them, and its rows.

use std::f32::consts::TAU;

use crate::panel::AppSound;

/// A volume that is set above this can be heard, and unmutes.
pub const AUDIBLE: f32 = 0.005;

/// A step of the volume wheel from `level`: the new level, and whether it unmutes, which only a raise does.
pub fn step(level: f32, by: f32) -> (f32, bool) {
    let next = (level + by).clamp(0.0, 1.0);
    (next, by > 0.0 && next > AUDIBLE)
}

/// The programs that Beekeeper starts to be part of itself: the web views that show its pages, and its model server.
const HELPERS: [&str; 2] = ["msedgewebview2", "llama-server"];

/// Whether the process `pid` is Beekeeper's: `own` itself, or one of its helpers that it started, or that such a helper
/// did. What it opens for the user ("open Spotify") is not. `look` gives a process's parent, when it started and its
/// program's file name; a "parent" that started after its child is another program that took a dead one's id.
pub fn own_process(
    pid: u32,
    own: u32,
    look: impl Fn(u32) -> Option<(Option<u32>, u64, String)>,
) -> bool {
    let mut child = pid;
    // Deeper than a web view's processes go.
    for _ in 0..16 {
        if child == own {
            return true;
        }
        let Some((Some(parent), started, name)) = look(child) else {
            return false;
        };
        let name = name.to_ascii_lowercase();
        if !HELPERS.contains(&name.trim_end_matches(".exe"))
            || parent == child
            || look(parent).is_none_or(|(_, before, _)| before > started)
        {
            return false;
        }
        child = parent;
    }
    false
}

/// Five bands, 0..=1, shaped from the output's stereo peaks: they rise fast and fall slowly.
#[derive(Debug, Clone, Default)]
pub struct Bands {
    values: [f32; 5],
    peak: f32,
    phase: f32,
}

impl Bands {
    /// The bands `dt` seconds after the last call, for the peaks that the left and right channels have now.
    pub fn update(&mut self, left: f32, right: f32, muted: bool, dt: f32) -> [f32; 5] {
        let dt = dt.clamp(0.005, 0.15);
        let peak = if muted {
            0.0
        } else {
            left.max(right).clamp(0.0, 1.0)
        };
        let energy = peak.powf(0.72);
        let transient = ((peak - self.peak).max(0.0) * 3.0).clamp(0.0, 0.55);
        let stereo = (left - right).clamp(-0.35, 0.35);
        self.peak = peak;
        if energy > 0.015 {
            self.phase = (self.phase + dt * (5.5 + energy * 9.0)) % (TAU * 4.0);
        }
        let targets = if energy < 0.012 {
            [0.0; 5]
        } else {
            let wave = |speed: f32, offset: f32| (self.phase * speed + offset).sin().abs();
            [
                (energy * (0.78 + 0.22 * wave(0.85, 0.0)) + transient * 0.45 + stereo * 0.25)
                    .clamp(0.08, 1.0),
                (energy * (0.88 + 0.24 * wave(1.15, 0.9)) + transient * 0.55).clamp(0.10, 1.0),
                (energy * (0.96 + 0.20 * wave(1.45, 1.8)) + transient * 0.65).clamp(0.12, 1.0),
                (energy * (0.84 + 0.26 * wave(1.75, 2.7)) + transient * 0.48).clamp(0.09, 1.0),
                (energy * (0.70 + 0.28 * wave(2.15, 3.5)) + transient * 0.35 - stereo * 0.25)
                    .clamp(0.07, 1.0),
            ]
        };
        let attack = 1.0 - (-dt * 26.0).exp();
        let decays = [8.5_f32, 9.5, 10.5, 11.5, 12.5];
        for ((band, target), decay) in self.values.iter_mut().zip(targets).zip(decays) {
            if target >= *band {
                *band += (target - *band) * attack;
            } else {
                *band += (target - *band) * (1.0 - (-dt * decay).exp());
                if *band < 0.004 {
                    *band = 0.0;
                }
            }
        }
        self.values
    }
}

/// A device's name without the kind of device around it: "Speakers (PRO X 2)" is "PRO X 2", and
/// "Odyssey G5 (NVIDIA High Definition Audio)" is "Odyssey G5".
pub fn device_name(raw: &str) -> String {
    // Kinds that a name may only begin with, and kinds that are the whole text before the brackets.
    const BEGINS: [&str; 7] = [
        "altoparlanti",
        "speakers",
        "microfono",
        "microphone",
        "cuffie",
        "headphones",
        "auricolari",
    ];
    const WHOLE: [&str; 4] = ["headset", "linea in ingresso", "line in", "dispositivo"];
    let name = raw.trim();
    if name.is_empty() {
        return "Audio".to_string();
    }
    if let (Some(open), Some(close)) = (name.find('('), name.rfind(')'))
        && close > open + 1
    {
        let before = name[..open].trim();
        let kind = before.to_lowercase();
        let generic =
            WHOLE.contains(&kind.as_str()) || BEGINS.iter().any(|begin| kind.starts_with(begin));
        let chosen = if generic {
            &name[open + 1..close]
        } else {
            before
        };
        let short = chosen
            .trim()
            .trim_end_matches(" Wireless Controller")
            .trim_end_matches(" High Definition Audio")
            .trim_end_matches(" Audio")
            .trim();
        if !short.is_empty() {
            return short.to_string();
        }
    }
    name.to_string()
}

/// A program's name as people know it, from its file: "msedge.exe" is "Edge".
pub fn app_name(program: &str) -> String {
    let stem = program
        .trim()
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE");
    let known = match stem.to_lowercase().as_str() {
        "spotify" => "Spotify",
        "discord" | "discordptb" | "discordcanary" => "Discord",
        "brave" => "Brave",
        "chrome" => "Chrome",
        "firefox" => "Firefox",
        "msedge" => "Edge",
        "opera" | "opera_gx" => "Opera",
        "vlc" => "VLC",
        "steam" | "steamwebhelper" => "Steam",
        "obs64" | "obs32" => "OBS Studio",
        "telegram" => "Telegram",
        "whatsapp" => "WhatsApp",
        "tidal" => "TIDAL",
        "applemusic" => "Apple Music",
        "foobar2000" => "foobar2000",
        "mpv" => "mpv",
        "code" => "VS Code",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    let mut letters = stem.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => "App".to_string(),
    }
}

/// One row for each program from its sessions: a session that plays stands for it. Those that play come first, then
/// by name.
pub fn rows(sessions: impl IntoIterator<Item = AppSound>) -> Vec<AppSound> {
    let mut rows: Vec<AppSound> = Vec::new();
    for session in sessions {
        match rows.iter_mut().find(|row| row.pid == session.pid) {
            Some(row) if session.active && !row.active => {
                row.active = true;
                row.sound = session.sound;
            }
            Some(_) => {}
            None => rows.push(session),
        }
    }
    rows.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::{Bands, app_name, device_name, own_process, rows, step};
    use crate::panel::{AppSound, Level};

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }

    #[test]
    fn the_wheel_unmutes_only_when_it_raises() {
        assert_eq!(step(0.5, 0.04), (0.54, true));
        assert_eq!(step(0.5, -0.04), (0.46, false));
        assert_eq!(step(0.98, 0.04), (1.0, true));
        assert_eq!(step(0.02, -0.04), (0.0, false));
    }

    #[test]
    fn beekeeper_and_its_helpers_are_its_own_and_what_it_opens_is_not() {
        // Id, parent, start and program: Beekeeper (10), its web view (20) and that one's sound process (30), a
        // program that it opened for the user (40) with a web view of its own (45), its model server (60), another
        // program's web view (70), and one (50) whose parent's id went to a newer program (80).
        let processes: [(u32, Option<u32>, u64, &str); 9] = [
            (10, None, 1, "beekeeper.exe"),
            (20, Some(10), 2, "msedgewebview2.exe"),
            (30, Some(20), 3, "MsEdgeWebView2.exe"),
            (40, Some(10), 4, "ms-teams.exe"),
            (45, Some(40), 5, "msedgewebview2.exe"),
            (50, Some(80), 6, "msedgewebview2.exe"),
            (60, Some(10), 7, "llama-server.exe"),
            (70, Some(1), 8, "msedgewebview2.exe"),
            (80, Some(10), 9, "msedgewebview2.exe"),
        ];
        let look = |pid: u32| {
            processes
                .iter()
                .find(|(id, ..)| *id == pid)
                .map(|&(_, parent, started, name)| (parent, started, name.to_string()))
        };
        for (pid, own) in [
            (10, true),
            (20, true),
            (30, true),
            (40, false),
            (45, false),
            (50, false),
            (60, true),
            (70, false),
            (90, false),
        ] {
            assert_eq!(own_process(pid, 10, look), own, "{pid}");
        }
    }

    #[test]
    fn the_bands_rise_with_what_plays_and_fall_to_nothing() {
        let mut bands = Bands::default();
        let playing = bands.update(0.8, 0.7, false, 0.033);
        assert!(playing.iter().all(|&band| band > 0.1), "{playing:?}");
        let mut silent = playing;
        for _ in 0..45 {
            silent = bands.update(0.0, 0.0, false, 0.05);
        }
        assert!(silent.iter().all(|&band| band < 0.01), "{silent:?}");
        assert_eq!(Bands::default().update(0.95, 0.95, true, 0.033), [0.0; 5]);
        proven(
            "T83",
            "the five bars rise with the left and right peaks, fall to nothing, and rest when muted",
        );
    }

    #[test]
    fn devices_and_programs_are_named_as_people_know_them() {
        for (raw, name) in [
            ("Altoparlanti (PRO X 2 LIGHTSPEED)", "PRO X 2 LIGHTSPEED"),
            ("Odyssey G5 (NVIDIA High Definition Audio)", "Odyssey G5"),
            (
                "Altoparlanti (DualSense Edge Wireless Controller)",
                "DualSense Edge",
            ),
            ("Microphone (PRO X 2 LIGHTSPEED)", "PRO X 2 LIGHTSPEED"),
            ("Realtek Digital Output", "Realtek Digital Output"),
            ("", "Audio"),
        ] {
            assert_eq!(device_name(raw), name, "{raw}");
        }
        for (program, name) in [
            ("Spotify.exe", "Spotify"),
            ("msedge", "Edge"),
            ("obs64.exe", "OBS Studio"),
            ("zoom", "Zoom"),
        ] {
            assert_eq!(app_name(program), name, "{program}");
        }
        proven(
            "T52 T72",
            "device names without the kind around them; players named as people know them",
        );
    }

    #[test]
    fn a_program_has_one_row_that_its_playing_session_stands_for() {
        let session = |pid, name: &str, level, active| AppSound {
            pid,
            name: name.to_string(),
            sound: Level {
                level,
                muted: false,
            },
            active,
        };
        let listed = rows([
            session(7, "Zoom", 1.0, false),
            session(5, "Edge", 0.2, false),
            session(3, "Spotify", 0.9, true),
            session(5, "Edge", 0.6, true),
        ]);
        assert_eq!(
            listed,
            [
                session(5, "Edge", 0.6, true),
                session(3, "Spotify", 0.9, true),
                session(7, "Zoom", 1.0, false),
            ]
        );
    }
}
