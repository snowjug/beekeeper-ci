// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! I programmi che consumano di più, as the System page lists them. The app samples them.
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Rows of the list; the drawing has no room (and no click targets) for more.
pub const RIGHE: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Fase {
    #[default]
    Niente,
    /// Gli è stato chiesto di chiudersi
    Chiede,
    /// Non si è chiuso da solo: il prossimo clic lo termina
    // Set once the app says a program did not close (its `Closing::Stuck`).
    #[allow(dead_code)]
    Forza,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Processo {
    pub nome: Arc<str>,
    pub pid: u32,
    /// Percentuale di tutto il processore
    pub cpu: f32,
    pub mb: f32,
    pub protetto: bool,
    /// Ha una finestra da portare davanti
    pub finestra: bool,
    pub fase: Fase,
}

/// The list sorted by memory instead of processor.
pub static PER_RAM: AtomicBool = AtomicBool::new(false);

/// Chiudere questi significa bloccare Windows (o il notch).
const PROTETTI: &[&str] = &[
    "system",
    "registry",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "lsaiso",
    "svchost",
    "dwm",
    "explorer",
    "fontdrvhost",
    "sihost",
    "memory compression",
    "secure system",
    "msmpeng",
    "audiodg",
    "beekeeper",
    "system interrupts",
    "startmenuexperiencehost",
    "shellexperiencehost",
    "ctfmon",
    "taskhostw",
    "vmmem",
    "vmmemwsl",
    "spoolsv",
];

/// Windows' own programs and Beekeeper: the list offers no Close for them. With or without ".exe".
pub fn protetto(nome: &str) -> bool {
    PROTETTI.contains(&senza_exe(nome).to_lowercase().as_str())
}

fn senza_exe(n: &str) -> &str {
    let n = n.trim();
    if n.len() > 4
        && n.is_char_boundary(n.len() - 4)
        && n[n.len() - 4..].eq_ignore_ascii_case(".exe")
    {
        &n[..n.len() - 4]
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_processi_di_windows_non_si_chiudono() {
        for n in ["explorer", "DWM", "csrss.exe", "Beekeeper.EXE"] {
            assert!(protetto(n), "{n}");
        }
        assert!(!protetto("Discord.exe"));
        assert_eq!(senza_exe("Discord.EXE"), "Discord");
        assert_eq!(senza_exe("è"), "è");
    }
}
