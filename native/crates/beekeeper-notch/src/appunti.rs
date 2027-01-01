// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Gli ultimi testi e immagini copiati, as the clipboard page shows them. The app keeps the history and copies back.
use std::sync::Arc;
use std::time::Instant;

/// BGRA, già piccola.
#[derive(Debug)]
pub struct Miniatura {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // The drawing shows `Ritaglio::anteprima`; the app keeps the real text.
pub enum Cosa {
    Testo(Arc<str>),
    Immagine { mini: Arc<Miniatura> },
}

#[derive(Clone, Debug)]
pub struct Ritaglio {
    pub id: u64,
    /// The first lines of a text, or a picture's size.
    pub anteprima: Arc<str>,
    pub cosa: Cosa,
    pub quando: Instant,
}

/// Le prime righe, senza rientri e spazi doppi.
pub fn anteprima(t: &str) -> String {
    let mut s = String::new();
    for r in t.lines().map(str::trim).filter(|r| !r.is_empty()).take(7) {
        if !s.is_empty() {
            s.push('\n');
        }
        s.extend(r.chars().take(150));
        if s.chars().count() > 260 {
            break;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anteprima_pulita() {
        assert_eq!(anteprima("\n\n   ciao  \r\n\t\r\n  mondo"), "ciao\nmondo");
        assert!(anteprima(&"è".repeat(9000)).chars().count() <= 150);
    }
}
