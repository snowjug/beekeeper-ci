// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Attività dal vivo: what drops down under the pill, for how long and in which colour. The app decides what happened.
use std::sync::Arc;
use std::time::Instant;

use crate::lingua::decimale;
use crate::state::ActiveTab;
use crate::theme::{ACCENTO, ARANCIO, ROSSO, VERDE, VIOLA};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Brano,
    Audio,
    Controller,
    ControllerVia,
    Disco,
    DiscoVia,
    Scaricato,
    MicAcceso,
    MicSpento,
    Maiusc,
    MaiuscVia,
    Sblocco,
    UsaMic,
    UsaCam,
    T3Finito,
    T3Errore,
    T3Aspetta,
    Partita,
    Allarme,
    Schermata,
    /// Letto dallo schermo e messo negli appunti
    Testo,
    TestoNo,
    /// Un agente IA sta per finire la quota
    Quota,
    InCarica,
    Staccata,
    /// Batteria quasi a terra
    Scarica,
    /// C'è una versione nuova
    Aggiorna,
    Aggiornato,
    /// A drop-down of the app's own (`view::Alert`), which says how it looks.
    Avviso,
}

impl Tipo {
    /// Avvisi sullo stesso argomento: il nuovo prende il posto del vecchio invece di mettersi in fila.
    pub fn gruppo(self) -> u8 {
        match self {
            Tipo::Brano => 0,
            Tipo::Audio => 1,
            Tipo::Controller | Tipo::ControllerVia => 2,
            Tipo::Disco | Tipo::DiscoVia => 3,
            Tipo::Scaricato => 4,
            Tipo::MicAcceso | Tipo::MicSpento => 5,
            Tipo::Maiusc | Tipo::MaiuscVia => 6,
            Tipo::Sblocco => 7,
            Tipo::UsaMic => 8,
            Tipo::UsaCam => 9,
            Tipo::T3Finito | Tipo::T3Errore | Tipo::T3Aspetta => 10,
            Tipo::Partita => 11,
            Tipo::Allarme => 12,
            Tipo::Schermata => 13,
            Tipo::Quota => 14,
            Tipo::InCarica | Tipo::Staccata | Tipo::Scarica => 15,
            Tipo::Aggiorna | Tipo::Aggiornato => 16,
            Tipo::Testo | Tipo::TestoNo => 17,
            Tipo::Avviso => 18,
        }
    }

    /// Ha un suo interruttore: non dipende da "Attività dal vivo".
    pub fn proprio(self) -> bool {
        matches!(self.gruppo(), 10..=12 | 14..=18)
    }

    /// Acceso nelle impostazioni?
    pub fn voluto(self, a: &crate::state::Avvisa) -> bool {
        match self.gruppo() {
            0 => a.brani,
            1..=3 => a.dispositivi,
            4 => a.scaricati,
            5 | 6 => a.tasti,
            7 => a.saluto,
            8 | 9 => a.privacy,
            13 => a.schermate,
            _ => true,
        }
    }

    /// Merita di scendere anche sopra a un gioco: non volume, brani e Bloc Maiusc.
    pub fn in_gioco(self) -> bool {
        self.gruppo() != 16 && (self.proprio() || matches!(self.gruppo(), 2 | 5 | 13))
    }

    /// Per quanti secondi vale ancora la pena mostrarlo (es. eravamo nascosti dietro a un gioco).
    pub fn scade(self) -> u64 {
        if self.proprio() && self.gruppo() != 17 {
            900
        } else {
            4
        }
    }

    /// Una riga sola, più stretto.
    pub fn breve(self) -> bool {
        matches!(
            self,
            Tipo::MicAcceso | Tipo::MicSpento | Tipo::Maiusc | Tipo::MaiuscVia
        )
    }

    pub fn durata(self) -> f32 {
        match self {
            Tipo::Scaricato => 4.5,
            Tipo::T3Finito | Tipo::T3Errore => 7.0,
            Tipo::T3Aspetta | Tipo::Partita => 12.0,
            Tipo::Avviso => 5.0,
            Tipo::Allarme | Tipo::Quota | Tipo::Scarica | Tipo::Aggiorna | Tipo::Aggiornato => 8.0,
            Tipo::Schermata => 6.0,
            Tipo::Testo | Tipo::TestoNo => 4.0,
            Tipo::Brano | Tipo::Audio | Tipo::Disco | Tipo::Controller | Tipo::Sblocco => 3.0,
            _ if self.breve() => 1.5,
            _ => 2.4,
        }
    }

    pub fn tinta(self) -> Option<[u8; 3]> {
        match self {
            Tipo::Brano => None,
            Tipo::Audio | Tipo::Scaricato | Tipo::Schermata | Tipo::Testo | Tipo::Aggiorna => {
                Some(ACCENTO)
            }
            Tipo::Controller => Some(VIOLA),
            Tipo::Disco | Tipo::Sblocco | Tipo::Maiusc | Tipo::UsaCam => Some(VERDE),
            Tipo::MicAcceso | Tipo::UsaMic => Some(ARANCIO),
            Tipo::T3Finito => Some(VERDE),
            Tipo::T3Aspetta | Tipo::Quota | Tipo::Scarica => Some(ARANCIO),
            Tipo::InCarica | Tipo::Aggiornato => Some(VERDE),
            Tipo::Staccata => Some(ACCENTO),
            Tipo::Partita => Some(VIOLA),
            Tipo::MicSpento | Tipo::T3Errore | Tipo::Allarme => Some(ROSSO),
            Tipo::ControllerVia | Tipo::DiscoVia | Tipo::MaiuscVia | Tipo::TestoNo => {
                Some([150, 150, 165])
            }
            Tipo::Avviso => Some(ACCENTO),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Evento {
    pub id: u64,
    pub tipo: Tipo,
    pub titolo: String,
    pub sotto: String,
    /// Cosa aprire con un clic (file, unità, conversazione): vedi `dove`.
    pub apri: String,
    pub quando: Instant,
    /// Anteprima al posto dell'icona
    pub mini: Option<(u64, Arc<crate::appunti::Miniatura>)>,
    /// For `Tipo::Avviso`: the app's own drop-down.
    pub altro: Option<Arc<crate::view::Alert>>,
}

/// Dove porta un clic su un avviso.
#[derive(Clone, Debug, PartialEq)]
pub enum Dove {
    /// Si chiude e basta: non c'è altro da vedere
    Niente,
    Scheda(ActiveTab),
    /// Il Centro con le uscite audio e il volume delle app
    Uscite,
    Programmi,
    Aggiornamenti,
    Novita,
    /// Chi sta suonando
    Lettore,
    Apri(String),
    Impostazioni(&'static str),
    /// A click the app hears of (`view::Event::Alert`).
    Chiama(u64),
}

impl Evento {
    /// How long it stays: the app's own time as it is (the person's length is in it), else its kind's, scaled.
    pub fn durata(&self, fattore: f32) -> f32 {
        match &self.altro {
            Some(a) if a.seconds > 0.0 => a.seconds,
            _ => self.tipo.durata() * fattore,
        }
    }

    pub fn tinta(&self) -> Option<[u8; 3]> {
        match &self.altro {
            Some(a) if a.accent != [0; 3] => Some(a.accent),
            _ => self.tipo.tinta(),
        }
    }

    pub fn dove(&self) -> Dove {
        if let Some(a) = &self.altro {
            return if a.clickable {
                Dove::Chiama(a.id)
            } else {
                Dove::Niente
            };
        }
        match self.tipo {
            Tipo::Brano => Dove::Lettore,
            Tipo::Audio => Dove::Uscite,
            Tipo::MicAcceso | Tipo::MicSpento => Dove::Scheda(ActiveTab::ControlCenter),
            Tipo::Allarme => Dove::Programmi,
            Tipo::Partita => Dove::Scheda(ActiveTab::Monitor),
            Tipo::Quota => Dove::Scheda(ActiveTab::Agenti),
            Tipo::InCarica | Tipo::Staccata | Tipo::Scarica => {
                Dove::Impostazioni("ms-settings:batterysaver")
            }
            Tipo::Aggiorna => Dove::Aggiornamenti,
            Tipo::Aggiornato => Dove::Novita,
            Tipo::Sblocco => Dove::Scheda(ActiveTab::Casa),
            Tipo::Testo if !self.apri.is_empty() => Dove::Scheda(ActiveTab::Appunti),
            _ if !self.apri.is_empty() => Dove::Apri(self.apri.clone()),
            _ => Dove::Niente,
        }
    }

    pub fn misura(&self) -> (f32, f32) {
        let n = self
            .titolo
            .chars()
            .count()
            .max(self.sotto.chars().count() * 9 / 10) as f32;
        if self.tipo.breve() {
            ((74.0 + n * 7.4).clamp(170.0, 280.0), 38.0)
        } else {
            let coda = match self.tipo {
                Tipo::Brano => 34.0,
                Tipo::Schermata => 16.0,
                _ => 0.0,
            };
            ((92.0 + coda + n * 7.4).clamp(236.0, 372.0), 54.0)
        }
    }
}

/// The event into the data already in hand, unless the settings keep it quiet.
pub fn aggiungi(
    g: &mut crate::state::AppData,
    tipo: Tipo,
    titolo: String,
    sotto: String,
    apri: String,
    mini: Option<(u64, Arc<crate::appunti::Miniatura>)>,
) {
    if !tipo.proprio() && !(g.config.avvisi && tipo.voluto(&g.config.avvisa)) {
        return;
    }
    g.eventi_seq += 1;
    let id = g.eventi_seq;
    g.eventi.push(Evento {
        id,
        tipo,
        titolo,
        sotto,
        apri,
        quando: Instant::now(),
        mini,
        altro: None,
    });
    let troppi = g.eventi.len().saturating_sub(6);
    g.eventi.drain(..troppi);
}

/// Un download che sta crescendo.
#[derive(Clone, Debug, PartialEq)]
pub struct Scarico {
    /// Vuoto finché il browser non sa come chiamarlo
    pub nome: String,
    pub percorso: String,
    pub byte: u64,
    pub al_secondo: f32,
}

impl Scarico {
    pub fn come_va(&self) -> String {
        if self.al_secondo < 1024.0 {
            peso(self.byte)
        } else {
            format!("{} · {}/s", peso(self.byte), peso(self.al_secondo as u64))
        }
    }
}

fn peso(b: u64) -> String {
    let m = b as f64 / 1_048_576.0;
    if m >= 1024.0 {
        decimale(format!("{:.1} GB", m / 1024.0))
    } else if m >= 1.0 {
        format!("{m:.0} MB")
    } else {
        format!("{} KB", (b / 1024).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogni_avviso_porta_al_posto_giusto() {
        let dove = |tipo, apri: &str| {
            Evento {
                id: 1,
                tipo,
                titolo: String::new(),
                sotto: String::new(),
                apri: apri.into(),
                quando: Instant::now(),
                mini: None,
                altro: None,
            }
            .dove()
        };
        assert_eq!(dove(Tipo::Brano, ""), Dove::Lettore);
        assert_eq!(dove(Tipo::Audio, ""), Dove::Uscite);
        assert_eq!(dove(Tipo::Allarme, ""), Dove::Programmi);
        for t in [
            Tipo::Disco,
            Tipo::Scaricato,
            Tipo::Schermata,
            Tipo::UsaCam,
            Tipo::T3Finito,
            Tipo::T3Errore,
            Tipo::T3Aspetta,
        ] {
            assert_eq!(dove(t, "x"), Dove::Apri("x".into()), "{t:?}");
        }
        // Qui non c'è niente da aprire: niente pannello a caso
        for t in [
            Tipo::Maiusc,
            Tipo::MaiuscVia,
            Tipo::DiscoVia,
            Tipo::Controller,
            Tipo::ControllerVia,
        ] {
            assert_eq!(dove(t, ""), Dove::Niente, "{t:?}");
        }
    }

    #[test]
    fn un_avviso_e_grande_quanto_il_suo_testo() {
        let misura = |tipo, lungo: usize| {
            Evento {
                id: 1,
                tipo,
                titolo: "x".repeat(lungo),
                sotto: String::new(),
                apri: String::new(),
                quando: Instant::now(),
                mini: None,
                altro: None,
            }
            .misura()
        };
        assert_eq!(misura(Tipo::MicAcceso, 5), (170.0, 38.0));
        assert_eq!(misura(Tipo::MicAcceso, 60), (280.0, 38.0));
        assert_eq!(misura(Tipo::Disco, 3), (236.0, 54.0));
        assert_eq!(misura(Tipo::Disco, 60), (372.0, 54.0));
        // A track and a screenshot have something beside the words
        let largo = |tipo| misura(tipo, 22).0 - misura(Tipo::Disco, 22).0;
        assert!((largo(Tipo::Brano) - 34.0).abs() < 0.01);
        assert!((largo(Tipo::Schermata) - 16.0).abs() < 0.01);
    }
}
