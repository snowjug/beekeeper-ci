// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Batteria e caricatore, sui portatili. The app reads it.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Batteria {
    pub pct: u8,
    pub in_carica: bool,
}

impl Batteria {
    pub fn icona(self) -> &'static str {
        match self.pct {
            _ if self.in_carica => "battery-charging",
            0..=20 => "battery-low",
            21..=60 => "battery-medium",
            61..=90 => "battery-high",
            _ => "battery-full",
        }
    }
}
