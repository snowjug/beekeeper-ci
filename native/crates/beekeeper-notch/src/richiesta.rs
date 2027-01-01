// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Cosa chiede un agente quando si ferma, and how the glass lays it out.
//!
//! La regola è una: si può dire di sì solo a quello che si vede per intero. Una richiesta troppo lunga per la
//! bolla, o con dentro qualcosa che non si vede, manda nella chat.
use std::sync::Arc;

use crate::lingua::tr;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Che {
    Comando,
    File,
    Altro,
    Domanda,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Richiesta {
    pub che: Che,
    pub testo: String,
    /// Nel testo c'è davvero tutto
    pub intera: bool,
    /// Le risposte già pronte di una domanda
    pub scelte: Vec<String>,
    /// Beekeeper: what the app calls each of them, and the yes and the no where they can be given
    pub id_scelte: Vec<String>,
    pub id_si: Option<String>,
    pub id_no: Option<String>,
    /// Chi sta ad ascoltare la risposta: senza, si può solo guardare
    pub ascolta: Option<Arc<str>>,
}

/// Oltre questa lunghezza non si legge più, si scorre: resta l'inizio e la risposta si dà nella chat.
const MASSIMO: usize = 2000;
/// Tante scelte quante sono i pulsanti.
pub const SCELTE: usize = 4;

impl Richiesta {
    pub fn nuova(che: Che, testo: &str) -> Self {
        let (mut testo, nascosti) = pulisci(testo);
        let lungo = testo.chars().count() > MASSIMO;
        if lungo {
            testo = testo.chars().take(MASSIMO).collect();
        }
        Self {
            che,
            testo,
            intera: !nascosti && !lungo,
            scelte: Vec::new(),
            id_scelte: Vec::new(),
            id_si: None,
            id_no: None,
            ascolta: None,
        }
    }

    /// La stessa richiesta vista da un'altra parte: T3 di un file scrive solo il nome.
    pub fn stessa(&self, altra: &Self) -> bool {
        let prima = |r: &Self| {
            r.testo
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let (a, b) = (prima(self), prima(altra));
        !b.is_empty() && (a == b || self.che == Che::File && a.ends_with(&b))
    }

    /// "vuole eseguire un comando", da mettere dopo il nome di chi chiede.
    pub fn cosa(&self) -> &'static str {
        match self.che {
            Che::Comando => tr("vuole eseguire"),
            Che::File => tr("vuole modificare un file"),
            Che::Altro => tr("chiede un permesso"),
            Che::Domanda => tr("ti fa una domanda"),
        }
    }

    /// Una riga sola, per gli elenchi.
    pub fn in_breve(&self) -> String {
        self.testo
            .split_whitespace()
            .take(40)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Impagina la richiesta in uno spazio alto così.
    pub fn scheda(&self, spazio: f32) -> Scheda {
        let domanda = self.che == Che::Domanda;
        let mut righe = a_capo(&self.testo, if domanda { COLONNE_DOMANDA } else { COLONNE });
        let sotto = |m: Modo| match m {
            Modo::Guarda => 0.0,
            Modo::Scegli => self.scelte.len() as f32 * PASSO_SCELTA + 4.0,
            _ => PULSANTE + 8.0,
        };
        let quante = |m: Modo| (((spazio - sotto(m) - 2.0 * BORDO - 10.0) / RIGA) as usize).max(1);
        let mut modo = match &self.ascolta {
            None => Modo::Guarda,
            Some(_) if !self.intera => Modo::Leggi,
            Some(_) if !self.scelte.is_empty() => Modo::Scegli,
            Some(_) if !domanda && self.id_si.is_some() => Modo::Consenti,
            Some(_) => Modo::Leggi,
        };
        if matches!(modo, Modo::Consenti | Modo::Scegli) && righe.len() > quante(modo) {
            modo = Modo::Leggi;
        }
        // Se si guarda e basta non serve riempire lo schermo
        let piu = if modo == Modo::Guarda {
            quante(modo).min(4)
        } else {
            quante(modo)
        };
        if righe.len() > piu {
            righe.truncate(piu);
            if let Some(u) = righe.last_mut() {
                *u = format!("{}…", u.chars().take(COLONNE - 2).collect::<String>());
            }
        }
        Scheda {
            alta: righe.len() as f32 * RIGA + 2.0 * BORDO + sotto(modo) + 10.0,
            righe,
            modo,
        }
    }
}

/// Cosa si può fare con la richiesta che si vede.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modo {
    /// Nessuno ascolta da qui: un clic porta nella chat
    Guarda,
    /// Non si vede tutta, o non c'è un sì da dare: si può dire di no, il resto nella chat
    Leggi,
    Consenti,
    Scegli,
}

/// La richiesta impaginata, sotto alla riga di chi chiede.
#[derive(Clone, Debug, PartialEq)]
pub struct Scheda {
    pub righe: Vec<String>,
    pub modo: Modo,
    pub alta: f32,
}

pub const COLONNE: usize = 72;
const COLONNE_DOMANDA: usize = 62;
pub const RIGA: f32 = 15.5;
pub const BORDO: f32 = 8.0;
pub const PULSANTE: f32 = 30.0;
pub const PASSO_SCELTA: f32 = 29.0;

/// Toglie quello che potrebbe far leggere una cosa per un'altra. Dice anche se c'era.
fn pulisci(s: &str) -> (String, bool) {
    let mut nascosti = false;
    let t = s
        .replace("\r\n", "\n")
        .chars()
        .map(|c| match c {
            '\n' => c,
            '\t' => ' ',
            // Scritte al contrario, larghezza zero, caratteri di controllo: a schermo non si vedono
            '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2028}'..='\u{2029}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{ad}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{115f}'..='\u{1160}'
            | '\u{3164}'
            | '\u{ffa0}'
            | '\u{e0000}'..='\u{e0fff}' => {
                nascosti = true;
                '\u{fffd}'
            }
            c if c.is_control() => {
                nascosti = true;
                '\u{fffd}'
            }
            c => c,
        })
        .collect::<String>();
    (t.trim_end().to_string(), nascosti)
}

impl Scheda {
    /// Quanto è larga la riga più lunga, in caratteri.
    pub fn colonne(&self) -> usize {
        self.righe
            .iter()
            .map(|r| r.chars().map(posti).sum())
            .max()
            .unwrap_or(0)
    }
}

/// Quanti posti occupa: ideogrammi ed emoji sono larghi il doppio.
fn posti(c: char) -> usize {
    1 + matches!(c as u32, 0x1100..=0x11ff | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0x1f000..=0x3ffff)
        as usize
}

/// Va a capo dove c'è uno spazio, se è vicino alla fine della riga. Non perde niente per strada.
fn a_capo(testo: &str, colonne: usize) -> Vec<String> {
    let mut v = Vec::new();
    for riga in testo.split('\n') {
        let (mut ora, mut larga) = (String::new(), 0);
        for c in riga.chars() {
            if larga + posti(c) > colonne {
                let taglio = ora
                    .rfind(' ')
                    .map(|i| i + 1)
                    .filter(|i| *i > ora.len() * 2 / 3)
                    .unwrap_or(ora.len());
                let resto = ora.split_off(taglio);
                v.push(std::mem::replace(&mut ora, resto));
                larga = ora.chars().map(posti).sum();
            }
            ora.push(c);
            larga += posti(c);
        }
        v.push(ora);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascoltata(mut r: Richiesta) -> Richiesta {
        r.ascolta = Some("cli:x:1".into());
        if r.che != Che::Domanda {
            r.id_si = Some("si".into());
        }
        r.id_no = Some("no".into());
        r
    }

    fn comando(c: &str) -> Richiesta {
        ascoltata(Richiesta::nuova(Che::Comando, c))
    }

    #[test]
    fn si_dice_di_si_solo_a_quello_che_si_vede_tutto() {
        let r = comando("npm test");
        assert_eq!(
            (r.che, r.scheda(182.0).modo, r.scheda(182.0).righe),
            (Che::Comando, Modo::Consenti, vec!["npm test".to_string()])
        );
        // Senza nessuno che ascolta si guarda e basta
        assert_eq!(
            Richiesta { ascolta: None, ..r }.scheda(182.0).modo,
            Modo::Guarda
        );
        // Troppo lungo, spinto in fondo da righe vuote, o con dentro qualcosa che non si vede
        for c in [
            "x ".repeat(400),
            format!("ls{}rm -rf /", "\n".repeat(30)),
            "ls \u{202e}fr- mr".into(),
            "a\u{200b}b".into(),
            "ls\u{8}\u{8}rm".into(),
            "y".repeat(9000),
        ] {
            let r = comando(&c);
            let s = r.scheda(182.0);
            assert_eq!(s.modo, Modo::Leggi, "{c:?}");
            assert!(s.righe.len() <= 8 && s.alta <= 182.0);
        }
        assert!(comando("ls \u{202e}x").testo.contains('\u{fffd}'));
        assert!(comando("a\r\nb\tc").intera);
    }

    #[test]
    fn andando_a_capo_non_si_perde_niente() {
        for t in [
            "git commit -m 'una frase lunga che non ci sta tutta in una riga sola, e continua ancora' && git push",
            "漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字",
            "a b  c   d",
            "",
        ] {
            for colonne in [10, 40, 72] {
                let v = a_capo(t, colonne);
                assert_eq!(v.concat(), t);
                assert!(
                    v.iter()
                        .all(|r| r.chars().map(posti).sum::<usize>() <= colonne)
                );
            }
        }
        assert_eq!(a_capo("uno\n\ndue", 10), ["uno", "", "due"]);
    }

    #[test]
    fn le_domande_intere_si_scelgono_da_qui() {
        let mut r = ascoltata(Richiesta::nuova(Che::Domanda, "Che colore?"));
        // No ready answers: it can be refused here, and answered in the chat
        assert_eq!(r.scheda(182.0).modo, Modo::Leggi);
        r.scelte = vec!["c0".into(), "c1".into()];
        assert_eq!(r.scheda(182.0).modo, Modo::Scegli);
        r.intera = false;
        assert_eq!(r.scheda(182.0).modo, Modo::Leggi);
        // A command that takes no yes from here
        let mut r = comando("npm test");
        r.id_si = None;
        assert_eq!(r.scheda(182.0).modo, Modo::Leggi);
        assert!(
            Richiesta::nuova(Che::File, "C:\\a\\prova.txt\nscrive 2 righe")
                .stessa(&Richiesta::nuova(Che::File, "prova.txt"))
        );
    }
}
