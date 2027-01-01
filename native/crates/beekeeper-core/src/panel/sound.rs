// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The five bands that move with what plays, the names of devices and programs as the mixer shows them, and its rows.

use std::f32::consts::TAU;

use crate::panel::AppSound;

/// The most programs that the mixer lists.
pub const APPS_SHOWN: usize = 6;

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
    use super::{Bands, app_name, device_name, rows};
    use crate::panel::{AppSound, Level};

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
