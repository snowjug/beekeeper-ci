// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Timed song lyrics: which line is sung now. The app finds them and pushes them in while lyrics are on.
use crate::state::{AppData, MediaInfo};

#[derive(Debug, PartialEq)]
pub struct Parole {
    chiave: String,
    /// Secondi dall'inizio e riga
    righe: Vec<(f32, String)>,
}

fn chiave(m: &MediaInfo) -> String {
    format!("{}\n{}", m.title, m.artist)
}

impl Parole {
    /// The lyrics of the song in `m`: each line with the second that it begins at.
    pub fn nuove(m: &MediaInfo, mut righe: Vec<(f32, String)>) -> Self {
        righe.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            chiave: chiave(m),
            righe,
        }
    }
}

/// La riga che si canta adesso; None nelle pause e quando non c'è il testo.
pub fn adesso(d: &AppData) -> Option<&str> {
    let p = d.parole.as_ref()?;
    // Un filo in anticipo: si legge prima di sentire
    let t = d.media.position_secs + 0.30;
    let i = p.righe.partition_point(|r| r.0 <= t).checked_sub(1)?;
    (p.chiave == chiave(&d.media))
        .then(|| p.righe[i].1.as_str())
        .filter(|r| !r.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn segue_il_tempo_e_tace_nelle_pause() {
        let mut d = AppData::default();
        (d.media.title, d.media.artist) = ("Brano".into(), "Tizio".into());
        let righe = [
            (10.0, "prima"),
            (5.5, "ritornello"),
            (20.0, "ritornello"),
            (15.0, ""),
        ];
        d.parole = Some(Arc::new(Parole::nuove(
            &d.media,
            righe.map(|(t, r)| (t, r.to_string())).to_vec(),
        )));
        let mut a = |t: f32| {
            d.media.position_secs = t;
            adesso(&d).map(String::from)
        };
        assert_eq!(
            [a(1.0), a(5.4), a(12.0), a(16.0), a(30.0)],
            [
                None,
                Some("ritornello".into()),
                Some("prima".into()),
                None,
                Some("ritornello".into())
            ]
        );
        d.media.title = "Un altro".into();
        assert_eq!(
            adesso(&d),
            None,
            "le parole di prima non valgono per il brano nuovo"
        );
    }
}
