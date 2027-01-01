// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Quanto resta agli agenti IA: sessione, settimana e quando si azzerano. The app reads the limits and pushes them in.
use crate::lingua::{tf, tr};
use crate::t3::{adesso, durata};

#[derive(Clone, Debug, PartialEq)]
pub struct Limite {
    /// Quanto dura la finestra, in minuti: 300 = cinque ore
    pub minuti: i64,
    pub usato: f32,
    /// Secondi dal 1970
    pub azzera: Option<i64>,
}

/// Un agente al lavoro in T3 Code, o che ha appena finito.
#[derive(Clone, Debug, PartialEq)]
pub struct Uso {
    pub istanza: String,
    pub modello: String,
    /// None = sta lavorando
    pub fine: Option<i64>,
}

impl Uso {
    /// Fra un messaggio e l'altro resta in vista: dieci minuti di pausa non sono aver smesso.
    pub fn recente(&self) -> bool {
        self.fine.is_none_or(|f| adesso() - f < 600)
    }
}

/// Una quota pronta da disegnare, da 0 a 1: quanto è lungo l'arco e fra quali tinte sfuma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quota {
    pub arco: f32,
    pub tinte: (f32, f32),
}

impl Quota {
    pub fn numero(&self) -> String {
        format!("{:.0}%", self.arco * 100.0)
    }
}

/// La parola che accompagna i numeri.
pub fn parola(rimasta: bool) -> &'static str {
    if rimasta { tr("rimasto") } else { tr("usato") }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Agente {
    pub nome: String,
    /// Quando lo stesso agente ha quote separate per certi modelli
    pub gruppo: String,
    pub limiti: Vec<Limite>,
    /// Come T3 Code chiama questo agente nelle conversazioni
    pub istanza: String,
    pub letto: i64,
}

impl Agente {
    /// Questa conversazione consuma questa quota? "Claude + GPT" vale per i modelli che si chiamano così.
    pub fn paga(&self, u: &Uso) -> bool {
        let m = u.modello.to_lowercase();
        !self.istanza.is_empty()
            && self.istanza == u.istanza
            && (self.gruppo.is_empty()
                || self
                    .gruppo
                    .to_lowercase()
                    .split(" + ")
                    .any(|p| m.contains(p)))
    }

    /// Per ritrovarlo nelle impostazioni.
    pub fn chiave(&self) -> String {
        if self.gruppo.is_empty() {
            self.nome.clone()
        } else {
            format!("{} · {}", self.nome, self.gruppo)
        }
    }

    /// Nella pillola, quando ce n'è più d'uno.
    pub fn corto(&self) -> &str {
        if self.gruppo.is_empty() {
            &self.nome
        } else {
            &self.gruppo
        }
    }

    /// Il limite che conta adesso: la sessione, a meno che la settimana sia finita. In quel caso
    /// quello che resta della sessione non si può usare.
    pub fn che_conta(&self) -> Option<&Limite> {
        self.limiti
            .iter()
            .find(|l| l.adesso() >= 99.5)
            .or(self.limiti.first())
    }
}

impl Limite {
    /// Dopo l'azzeramento il numero scritto nel file non vale più.
    pub fn adesso(&self) -> f32 {
        if self.azzera.is_some_and(|a| a <= adesso()) {
            0.0
        } else {
            self.usato.clamp(0.0, 100.0)
        }
    }

    pub fn quota(&self, rimasta: bool) -> Quota {
        let u = self.adesso() / 100.0;
        // La tinta dice sempre quanto si è consumato, comunque lo si conti
        if rimasta {
            Quota {
                arco: 1.0 - u,
                tinte: (u * 0.6, u),
            }
        } else {
            Quota {
                arco: u,
                tinte: (0.0, u),
            }
        }
    }

    pub fn nome(&self) -> String {
        match self.minuti {
            10080 => tr("Settimana").into(),
            m if m >= 40000 => tr("Mese").into(),
            m if m >= 1440 => tf("{} giorni", &[&(m / 1440)]),
            m if m >= 60 => tf("{} ore", &[&(m / 60)]),
            _ => tr("Sessione").into(),
        }
    }

    pub fn quando(&self) -> Option<String> {
        self.azzera
            .map(|a| a - adesso())
            .filter(|s| *s > 0)
            .map(manca)
    }
}

/// Oltre un giorno i minuti non servono.
fn manca(s: i64) -> String {
    match s {
        s if s >= 86400 => tf("{} g {} h", &[&(s / 86400), &(s % 86400 / 3600)]),
        s => durata(s.max(60)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settimana_finita_vince_sulla_sessione() {
        let l = |minuti, usato| Limite {
            minuti,
            usato,
            azzera: None,
        };
        let mut a = Agente {
            nome: "Antigravity".into(),
            gruppo: "Claude + GPT".into(),
            istanza: String::new(),
            letto: 0,
            limiti: vec![l(300, 12.5), l(10080, 93.0)],
        };
        assert_eq!(a.che_conta().map(|l| l.minuti), Some(300));
        a.limiti[1].usato = 100.0;
        assert_eq!(a.che_conta().map(|l| l.minuti), Some(10080));
    }

    #[test]
    fn rimasto_come_in_t3() {
        let l = Limite {
            minuti: 300,
            usato: 88.0,
            azzera: None,
        };
        assert_eq!(
            (l.quota(true).numero(), l.quota(false).numero()),
            ("12%".into(), "88%".into())
        );
        assert_eq!(l.quota(true).tinte.1, l.quota(false).tinte.1);
        let l = Limite { usato: 100.0, ..l };
        assert_eq!(l.quota(true).numero(), "0%");
    }
}
