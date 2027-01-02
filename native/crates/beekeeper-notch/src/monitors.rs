// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Clock, weather and program name helpers for the drawing. The app collects the data and pushes it in.

use windows::Win32::System::SystemInformation::GetLocalTime;

// Re-exports of the crate's own modules, so that the drawing code's `monitors::…` paths still work.
pub(crate) use crate::backdrop;
pub(crate) use crate::timer;

use crate::lingua::tr;

/// Orologio a 12 ore
pub static ORE12: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 0 = domenica
pub fn giorno(i: usize) -> &'static str {
    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        .get(i)
        .copied()
        .unwrap_or("")
}

/// Ora e minuti come li vuole chi guarda.
pub fn ora(h: u16, m: u16) -> String {
    ora_su(h, m, ORE12.load(std::sync::atomic::Ordering::Relaxed))
}

/// "14:05", or "2:05" on a 12-hour clock: the pill's clock and the timer's "ends at".
fn ora_su(h: u16, m: u16, dodici: bool) -> String {
    if dodici {
        format!("{}:{:02}", (h + 11) % 12 + 1, m)
    } else {
        format!("{h:02}:{m:02}")
    }
}

/// Secondi dalla mezzanotte.
pub fn secondi_del_giorno() -> u32 {
    let st = unsafe { GetLocalTime() };
    st.wHour as u32 * 3600 + st.wMinute as u32 * 60 + st.wSecond as u32
}

/// The time and the date now, as the pill shows them: ("14:05", "Fri 1 Jan").
pub fn read_clock() -> (String, String) {
    let st = unsafe { GetLocalTime() };
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let day = giorno(st.wDayOfWeek as usize);
    let mon = MONTHS
        .get((st.wMonth as usize).wrapping_sub(1))
        .copied()
        .unwrap_or("");
    (
        ora(st.wHour, st.wMinute),
        format!("{} {} {}", day, st.wDay, mon),
    )
}

pub fn wmo_desc(code: i32) -> &'static str {
    match code {
        0 => tr("Sereno"),
        1 => tr("Quasi sereno"),
        2 => tr("Poco nuvoloso"),
        3 => tr("Nuvoloso"),
        45 | 48 => tr("Nebbia"),
        51 | 53 | 55 => tr("Pioviggine"),
        56 | 57 => tr("Pioviggine gelata"),
        61 | 63 | 65 => tr("Pioggia"),
        66 | 67 => tr("Pioggia gelata"),
        71 | 73 | 75 | 77 => tr("Neve"),
        80..=82 => tr("Rovesci"),
        85 | 86 => tr("Rovesci di neve"),
        95 | 96 | 99 => tr("Temporale"),
        _ => tr("Variabile"),
    }
}

/// A program's file name, as people call the program.
pub fn nome_programma(exe: &str) -> String {
    let stem = exe.trim().trim_end_matches(".exe").trim_end_matches(".EXE");
    let lower = stem.to_lowercase();
    match lower.as_str() {
        "spotify" => "Spotify".to_string(),
        "discord" | "discordptb" | "discordcanary" => "Discord".to_string(),
        "brave" => "Brave".to_string(),
        "chrome" => "Chrome".to_string(),
        "firefox" => "Firefox".to_string(),
        "msedge" => "Edge".to_string(),
        "opera" | "opera_gx" => "Opera".to_string(),
        "vlc" => "VLC".to_string(),
        "steam" | "steamwebhelper" => "Steam".to_string(),
        "obs64" | "obs32" => "OBS Studio".to_string(),
        "telegram" => "Telegram".to_string(),
        "whatsapp" => "WhatsApp".to_string(),
        "tidal" => "TIDAL".to_string(),
        "applemusic" => "Apple Music".to_string(),
        "foobar2000" => "foobar2000".to_string(),
        "mpv" => "mpv".to_string(),
        "code" => "VS Code".to_string(),
        _ => {
            let mut chars = stem.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => "App".to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ora_su;

    #[test]
    fn il_dodici_ore_conta_da_dodici() {
        assert_eq!(
            [
                ora_su(0, 30, true),
                ora_su(14, 5, true),
                ora_su(9, 5, false)
            ],
            ["12:30", "2:05", "09:05"]
        );
        println!(
            "notch seen T23: the pill's clock and the timer's \"ends at\" follow the 12-hour setting"
        );
    }
}
