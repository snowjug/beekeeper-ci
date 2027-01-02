// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Agent conversations as the glass draws them: which work, which have finished and which wait for an answer. The
//! app pushes them in.
use std::sync::Arc;
use std::time::SystemTime;

use crate::lingua::{tf, tr};
use crate::richiesta::Richiesta;
use crate::state::{AppData, NotificationItem};

/// Una conversazione al lavoro, di T3 Code o di un agente nel terminale.
#[derive(Clone, Debug, PartialEq)]
pub struct Lavoro {
    pub thread: Arc<str>,
    pub titolo: Arc<str>,
    /// L'agente che ci lavora: "Claude", "Gemini", "Codex"...
    pub chi: Arc<str>,
    /// Secondi dal 1970: da quando lavora o, se aspetta, da quando
    pub inizio: i64,
    pub aspetta: bool,
}

/// Una conversazione finita che non è ancora stata aperta.
#[derive(Clone, Debug, PartialEq)]
pub struct Finita {
    pub lavoro: Lavoro,
    /// Secondi dal 1970
    pub fine: i64,
    /// Si è fermata per un errore
    pub errore: bool,
}

/// Una conversazione, e cosa sta chiedendo.
pub type Chiesta = (Arc<str>, Arc<Richiesta>);

/// Cosa chiede chi aspetta. Fra più richieste insieme vale quella che si vede in T3 Code, se si riconosce.
pub fn chiede(d: &AppData, l: &Lavoro) -> Option<Arc<Richiesta>> {
    if !d.config.chiedono || !l.aspetta {
        return None;
    }
    let sua = d.chieste_t3.iter().find(|c| c.0 == l.thread).map(|c| &c.1);
    let ascoltate = || d.richieste.iter().filter(|c| c.0 == l.thread).map(|c| &c.1);
    let scelta = ascoltate()
        .find(|r| sua.is_some_and(|s| r.stessa(s)))
        .or(ascoltate().next())
        .or(sua)?;
    Some(if d.config.rispondi || scelta.ascolta.is_none() {
        scelta.clone()
    } else {
        Arc::new(Richiesta {
            ascolta: None,
            ..(**scelta).clone()
        })
    })
}

/// Le righe di T3 nell'elenco delle notifiche hanno un numero che le vere non possono avere.
const RIGA: u64 = 1 << 62;

/// Il logo dell'agente che porta avanti quella conversazione, altrimenti il disegno da usare.
pub fn figura(d: &AppData, thread: &str) -> (String, &'static str) {
    let chi =
        d.t3.iter()
            .chain(d.finite.iter().map(|f| &f.lavoro))
            .find(|l| *l.thread == *thread)
            .map(|l| l.chi.clone());
    figura_di(chi.as_deref().unwrap_or_default(), thread)
}

pub fn figura_di(chi: &str, thread: &str) -> (String, &'static str) {
    if let Some(l) = crate::loghi::di(chi) {
        return (l.into(), "robot");
    }
    // An empty icon key: only the drawing shows.
    (
        String::new(),
        if crate::attese::e_di_qui(thread) {
            "terminal-window"
        } else {
            "chat-text"
        },
    )
}

/// Il titolo nella riga di chi aspetta. Lì il nome dell'agente è scritto a parte: del terminale resta la cartella.
pub fn in_riga(l: &Lavoro) -> &str {
    if crate::attese::e_di_qui(&l.thread) {
        crate::attese::in_breve(&l.titolo)
    } else {
        &l.titolo
    }
}

/// Chi aspetta una risposta, in ordine.
pub fn in_attesa(d: &AppData) -> impl Iterator<Item = &Lavoro> {
    d.t3.iter().filter(|l| l.aspetta)
}

/// Le notifiche di Windows che meritano una bolla. Quelle di T3 Code no, se i suoi agenti hanno già la loro.
pub fn da_leggere(d: &AppData) -> impl Iterator<Item = &NotificationItem> {
    let doppie = d.config.t3 && d.config.bolla.t3;
    d.notifications
        .items
        .iter()
        .filter(move |n| !n.read && !(doppie && n.app_id == crate::animation::T3))
}

pub fn adesso() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs() as i64)
}

pub fn durata(s: i64) -> String {
    match s.max(0) {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// Da quanto aspetta. Il primo minuto non si dice: non serve ancora.
pub fn attesa_di(l: &Lavoro) -> Option<String> {
    let s = adesso() - l.inizio;
    (l.aspetta && l.inizio > 0 && s >= 60).then(|| durata(s))
}

/// Il numero di una riga dell'elenco: dipende dalla conversazione e non dal posto, che può cambiare sotto il mouse.
fn riga(thread: &str) -> u64 {
    RIGA | (thread.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    }) & (RIGA - 1))
}

/// L'elenco del pannello notifiche: in cima chi aspetta, poi le conversazioni al lavoro e le notifiche vere.
pub fn elenco(d: &AppData) -> Vec<NotificationItem> {
    let ora = adesso();
    let detto = |l: &Lavoro| {
        let t = if l.aspetta {
            tr("Aspetta una tua risposta")
        } else {
            tr("Al lavoro")
        };
        if let Some(r) = chiede(d, l) {
            return format!(
                "{} {}: {}",
                if l.chi.is_empty() {
                    tr("L'agente")
                } else {
                    &l.chi
                },
                r.cosa(),
                r.in_breve()
            );
        }
        // Nel terminale il nome dell'agente è già nel titolo
        if l.chi.is_empty() || crate::attese::e_di_qui(&l.thread) {
            t.into()
        } else {
            format!("{} · {t}", l.chi)
        }
    };
    let riga_di = |l: &Lavoro, body: String, quanto: i64| NotificationItem {
        id: riga(&l.thread),
        app_id: figura_di(&l.chi, &l.thread).0,
        app_name: tr("Agente IA").into(),
        app_accent_rgb: crate::theme::ACCENTO,
        title: l.titolo.to_string(),
        body,
        time_hhmm: durata(quanto),
        arrival_unix: l.inizio,
        read: true,
        attiva: String::new(),
        protocollo: false,
    };
    let mut v: Vec<NotificationItem> = in_attesa(d)
        .map(|l| riga_di(l, detto(l), ora - l.inizio))
        .collect();
    v.extend(da_vedere(d).map(|f| {
        riga_di(
            &f.lavoro,
            {
                let t = if f.errore {
                    tr("Si è fermato per un errore").into()
                } else if f.lavoro.inizio > 0 {
                    tf("Ha finito · {}", &[&durata(f.fine - f.lavoro.inizio)])
                } else {
                    tr("Ha finito").into()
                };
                if f.lavoro.chi.is_empty() {
                    t
                } else {
                    format!("{} · {t}", f.lavoro.chi)
                }
            },
            ora - f.fine,
        )
    }));
    v.extend(
        d.t3.iter()
            .rev()
            .filter(|l| !l.aspetta)
            .map(|l| riga_di(l, detto(l), ora - l.inizio)),
    );
    v.extend(d.notifications.items.iter().cloned());
    v
}

pub fn da_riga(d: &AppData, id: u64) -> Option<Arc<str>> {
    d.t3.iter()
        .chain(d.finite.iter().map(|f| &f.lavoro))
        .find(|l| riga(&l.thread) == id)
        .map(|l| l.thread.clone())
}

/// Quelle finite e non ancora aperte. Se è ripartita non conta più.
pub fn da_vedere(d: &AppData) -> impl Iterator<Item = &Finita> {
    d.finite
        .iter()
        .filter(|f| d.config.bolla.finiti && !d.t3.iter().any(|l| l.thread == f.lavoro.thread))
}

/// Aperta da qui: la bolla se ne va subito, senza aspettare l'app.
pub fn vista(d: &mut AppData, thread: &str) {
    d.finite.retain(|f| *f.lavoro.thread != *thread);
}

pub fn e_riga(id: u64) -> bool {
    id & RIGA != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_righe_dell_elenco_seguono_la_conversazione() {
        let l = |t: &str, aspetta| Lavoro {
            thread: t.into(),
            titolo: t.into(),
            chi: "Gemini".into(),
            inizio: 0,
            aspetta,
        };
        let mut d = AppData {
            t3: vec![l("a", false), l("b", true), l("c", false)],
            ..Default::default()
        };
        let v = elenco(&d);
        assert_eq!(
            v.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(),
            ["b", "c", "a"],
            "prima chi aspetta"
        );
        assert_eq!(v[0].body, "Gemini · Waiting for your answer");
        // Fra il disegno e il clic una finisce: il clic porta ancora dove c'era scritto
        d.t3.remove(1);
        assert_eq!(da_riga(&d, v[1].id).as_deref(), Some("c"));
        assert!(da_riga(&d, v[0].id).is_none() && e_riga(v[0].id) && !e_riga(77));
    }

    #[test]
    fn durate_leggibili() {
        assert_eq!(
            [durata(42), durata(125), durata(3700)],
            ["42 s", "2 min", "1 h 1 min"]
        );
    }
}
