// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Icone Phosphor (MIT): un tratto sottile e, sotto, la stessa forma come un velo di vetro.
//! In coda al nome: `+` forma piena, `!` solo il tratto, più spesso, per i segni piccoli.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    Velo,
    Pieno,
    Segno,
}

/// Velo (se c'è), tratto e modo di disegnarli.
pub fn glifo(nome: &str) -> Option<(Option<char>, char, Modo)> {
    use Modo::*;
    Some(match nome {
        "app-window" => (Some('\u{e5da}'), '\u{e5db}', Velo),
        "arrow-counter-clockwise!" => (None, '\u{e038}', Segno),
        "arrow-down!" => (None, '\u{e03e}', Segno),
        "arrow-fat-line-up" => (Some('\u{e522}'), '\u{e523}', Velo),
        "arrow-fat-line-up+" => (Some('\u{e522}'), '\u{e523}', Pieno),
        "arrow-square-out" => (Some('\u{e5de}'), '\u{e5df}', Velo),
        "arrow-up!" => (None, '\u{e08e}', Segno),
        "bell" => (Some('\u{e0ce}'), '\u{e0cf}', Velo),
        "bell+" => (Some('\u{e0ce}'), '\u{e0cf}', Pieno),
        "bell-slash" => (Some('\u{e0d4}'), '\u{e0d5}', Velo),
        "bell-slash+" => (Some('\u{e0d4}'), '\u{e0d5}', Pieno),
        "bell-z" => (Some('\u{e5ee}'), '\u{e5ef}', Velo),
        "caret-down!" => (None, '\u{e136}', Segno),
        "caret-left!" => (None, '\u{e138}', Segno),
        "caret-right!" => (None, '\u{e13a}', Segno),
        "caret-up!" => (None, '\u{e13c}', Segno),
        "chart-bar" => (Some('\u{e150}'), '\u{e151}', Velo),
        "chat-circle-dots" => (Some('\u{e16c}'), '\u{e16d}', Velo),
        "chat-text" => (Some('\u{e17a}'), '\u{e17b}', Velo),
        "check!" => (None, '\u{e182}', Segno),
        "check-circle" => (Some('\u{e184}'), '\u{e185}', Velo),
        "clipboard-text" => (Some('\u{e198}'), '\u{e199}', Velo),
        "cloud" => (Some('\u{e1aa}'), '\u{e1ab}', Velo),
        "cloud-fog" => (Some('\u{e53c}'), '\u{e53d}', Velo),
        "cloud-lightning" => (Some('\u{e1b2}'), '\u{e1b3}', Velo),
        "cloud-moon" => (Some('\u{e53e}'), '\u{e53f}', Velo),
        "cloud-rain" => (Some('\u{e1b4}'), '\u{e1b5}', Velo),
        "cloud-snow" => (Some('\u{e1b8}'), '\u{e1b9}', Velo),
        "cloud-sun" => (Some('\u{e540}'), '\u{e541}', Velo),
        "cpu" => (Some('\u{e610}'), '\u{e611}', Velo),
        "drop" => (Some('\u{e210}'), '\u{e211}', Velo),
        "eject" => (Some('\u{e212}'), '\u{e213}', Velo),
        "eye" => (Some('\u{e220}'), '\u{e221}', Velo),
        "file" => (Some('\u{e230}'), '\u{e231}', Velo),
        "frame-corners" => (Some('\u{e626}'), '\u{e627}', Velo),
        "game-controller" => (Some('\u{e26e}'), '\u{e26f}', Velo),
        "gauge" => (Some('\u{e628}'), '\u{e629}', Velo),
        "gear-six" => (Some('\u{e272}'), '\u{e273}', Velo),
        "graphics-card" => (Some('\u{e612}'), '\u{e613}', Velo),
        "hard-drive" => (Some('\u{e29e}'), '\u{e29f}', Velo),
        "headphones" => (Some('\u{e2a6}'), '\u{e2a7}', Velo),
        "image" => (Some('\u{e2ca}'), '\u{e2cb}', Velo),
        "lock" => (Some('\u{e2fa}'), '\u{e2fb}', Velo),
        "lock-open" => (Some('\u{e306}'), '\u{e307}', Velo),
        "memory" => (Some('\u{e9c4}'), '\u{e9c5}', Velo),
        "magnifying-glass" => (Some('\u{e30c}'), '\u{e30d}', Velo),
        "microphone" => (Some('\u{e326}'), '\u{e327}', Velo),
        "microphone-slash" => (Some('\u{e328}'), '\u{e329}', Velo),
        "minus!" => (None, '\u{e32a}', Segno),
        "monitor" => (Some('\u{e32e}'), '\u{e32f}', Velo),
        "moon" => (Some('\u{e330}'), '\u{e331}', Velo),
        "moon-stars" => (Some('\u{e58e}'), '\u{e58f}', Velo),
        "music-note" => (Some('\u{e33c}'), '\u{e33d}', Velo),
        "music-notes" => (Some('\u{e340}'), '\u{e341}', Velo),
        "pause+" => (Some('\u{e39e}'), '\u{e39f}', Pieno),
        "play+" => (Some('\u{e3d0}'), '\u{e3d1}', Pieno),
        "plus!" => (None, '\u{e3d4}', Segno),
        "power!" => (None, '\u{e3da}', Segno),
        "push-pin" => (Some('\u{e3e2}'), '\u{e3e3}', Velo),
        "push-pin+" => (Some('\u{e3e2}'), '\u{e3e3}', Pieno),
        "question-mark!" => (None, '\u{e3e9}', Segno),
        "shield-check" => (Some('\u{e40c}'), '\u{e40f}', Velo),
        "skip-back+" => (Some('\u{e5a4}'), '\u{e5a5}', Pieno),
        "skip-forward+" => (Some('\u{e5a6}'), '\u{e5a7}', Pieno),
        "sliders-horizontal" => (Some('\u{e434}'), '\u{e435}', Velo),
        "sparkle" => (Some('\u{e6a2}'), '\u{e6a3}', Velo),
        "speaker-hifi" => (Some('\u{ea08}'), '\u{ea09}', Velo),
        "speaker-high" => (Some('\u{e44a}'), '\u{e44b}', Velo),
        "speaker-low" => (Some('\u{e44c}'), '\u{e44d}', Velo),
        "speaker-none" => (Some('\u{e44e}'), '\u{e44f}', Velo),
        "speaker-slash" => (Some('\u{e45a}'), '\u{e45b}', Velo),
        "stack" => (Some('\u{e466}'), '\u{e467}', Velo),
        "sun" => (Some('\u{e472}'), '\u{e473}', Velo),
        "sun-dim" => (Some('\u{e474}'), '\u{e475}', Velo),
        "text-aa" => (Some('\u{e6ee}'), '\u{e6ef}', Velo),
        "terminal-window" => (Some('\u{eae8}'), '\u{eae9}', Velo),
        "thermometer-hot" => (Some('\u{e5ca}'), '\u{e5cb}', Velo),
        "timer" => (Some('\u{e492}'), '\u{e493}', Velo),
        "trash" => (Some('\u{e4a6}'), '\u{e4a7}', Velo),
        "tray" => (Some('\u{e4aa}'), '\u{e4ab}', Velo),
        "tray-arrow-down" => (Some('\u{e010}'), '\u{e011}', Velo),
        "video-camera" => (Some('\u{e4da}'), '\u{e4db}', Velo),
        "x!" => (None, '\u{e4f6}', Segno),
        "x-circle" => (Some('\u{e4f8}'), '\u{e4f9}', Velo),
        "leaf" => (Some('\u{e2da}'), '\u{e2db}', Velo),
        "palette" => (Some('\u{e6c8}'), '\u{e6c9}', Velo),
        "translate" => (Some('\u{e4a2}'), '\u{e4a3}', Velo),
        "keyboard" => (Some('\u{e2d8}'), '\u{e2d9}', Velo),
        "clock" => (Some('\u{e19a}'), '\u{e19b}', Velo),
        "cursor-click" => (Some('\u{e7c8}'), '\u{e7c9}', Velo),
        "resize" => (Some('\u{ed6e}'), '\u{ed6f}', Velo),
        "squares-four" => (Some('\u{e464}'), '\u{e465}', Velo),
        "info" => (Some('\u{e2ce}'), '\u{e2cf}', Velo),
        "folder-open" => (Some('\u{e256}'), '\u{e257}', Velo),
        "certificate" => (Some('\u{e766}'), '\u{e767}', Velo),
        "hand-tap" => (Some('\u{ec90}'), '\u{ec91}', Velo),
        "hand-waving" => (Some('\u{e580}'), '\u{e581}', Velo),
        "lightning" => (Some('\u{e2de}'), '\u{e2df}', Velo),
        "film-strip" => (Some('\u{e792}'), '\u{e793}', Velo),
        "circle-half" => (Some('\u{e18c}'), '\u{e18d}', Velo),
        "thermometer-simple" => (Some('\u{e5cc}'), '\u{e5cd}', Velo),
        "bell-ringing" => (Some('\u{e5e8}'), '\u{e5e9}', Velo),
        "hourglass-medium" => (Some('\u{e2b8}'), '\u{e2b9}', Velo),
        "flag-checkered" => (Some('\u{ea38}'), '\u{ea39}', Velo),
        "arrows-clockwise" => (Some('\u{e094}'), '\u{e095}', Velo),
        "download-simple" => (Some('\u{e20c}'), '\u{e20d}', Velo),
        "arrows-down-up" => (Some('\u{e098}'), '\u{e099}', Velo),
        "battery-charging" => (Some('\u{e0ba}'), '\u{e0bb}', Velo),
        "battery-full" => (Some('\u{e0c0}'), '\u{e0c1}', Velo),
        "battery-high" => (Some('\u{e0c2}'), '\u{e0c3}', Velo),
        "battery-low" => (Some('\u{e0c4}'), '\u{e0c5}', Velo),
        "battery-medium" => (Some('\u{e0c6}'), '\u{e0c7}', Velo),
        "calendar-blank" => (Some('\u{e10a}'), '\u{e10b}', Velo),
        "microphone-stage" => (Some('\u{e75c}'), '\u{e75d}', Velo),
        "house-simple" => (Some('\u{e2c6}'), '\u{e2c7}', Velo),
        "star+" => (Some('\u{e46a}'), '\u{e46b}', Pieno),
        "star" => (Some('\u{e46a}'), '\u{e46b}', Velo),
        "robot" => (Some('\u{e762}'), '\u{e763}', Velo),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    /// Ogni nome scritto nei disegni deve avere il suo simbolo, altrimenti resterebbe un buco.
    #[test]
    fn nessuna_icona_mancante() {
        for (f, testo) in [
            ("pannelli.rs", include_str!("pannelli.rs")),
            ("voice.rs", include_str!("voice.rs")),
        ] {
            for (i, riga) in testo.lines().enumerate() {
                for pezzo in riga
                    .split("icona(\"")
                    .skip(1)
                    .chain(riga.split("Riga::new(\"").skip(1))
                {
                    let nome = pezzo.split('"').next().unwrap();
                    assert!(
                        super::glifo(nome).is_some() || crate::loghi::pixel(nome).is_some(),
                        "{f}:{}: {nome}",
                        i + 1
                    );
                }
            }
        }
    }
}
