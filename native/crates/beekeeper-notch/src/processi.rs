// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! I programmi che consumano di più, as the System page lists them. The app samples them.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Rows of the list; the drawing has no room (and no click targets) for more.
pub const RIGHE: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Fase {
    #[default]
    Niente,
    /// Gli è stato chiesto di chiudersi
    Chiede,
    /// Non si è chiuso da solo: il prossimo clic lo termina
    Forza,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Processo {
    pub nome: Arc<str>,
    pub pid: u32,
    /// Percentuale di tutto il processore
    pub cpu: f32,
    pub mb: f32,
    /// Windows needs it, or it is Beekeeper: no Close is offered (the app decides).
    pub protetto: bool,
    /// Beekeeper itself.
    pub proprio: bool,
    /// Ha una finestra da portare davanti
    pub finestra: bool,
    pub fase: Fase,
}

/// The list sorted by memory instead of processor.
pub static PER_RAM: AtomicBool = AtomicBool::new(false);

/// The rows that show of all those the app sent, by memory or by processor as [`PER_RAM`] says.
pub fn in_cima(tutti: &[Processo]) -> Vec<Processo> {
    let per_ram = PER_RAM.load(Ordering::Relaxed);
    let mut righe = tutti.to_vec();
    righe.sort_by(|a, b| {
        if per_ram {
            b.mb.total_cmp(&a.mb)
        } else {
            b.cpu.total_cmp(&a.cpu)
        }
    });
    righe.truncate(RIGHE);
    righe
}
