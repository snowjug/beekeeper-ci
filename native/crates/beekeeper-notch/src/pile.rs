//! Elenco delle notifiche raggruppate per app: ogni app è una pila, un clic la apre sul posto.
//! Qui si decide dove sta ogni scheda; le molle la portano lì.
use std::collections::HashSet;

use crate::animation::Spring;
use crate::lingua::{tf, tr};
use crate::state::{AppData, NotificationItem};

pub const ALTA: f32 = 44.0;
const PASSO: f32 = 48.0;
/// Quanto sporge ogni scheda sotto quella davanti.
pub const SPORGE: f32 = 5.0;
const TESTATA: f32 = 27.0;
/// Altezza visibile dell'elenco.
pub const VISTA: f32 = 142.0;

pub struct Scheda {
    pub n: NotificationItem,
    pub y: Spring,
    /// 0 = nascosta nella pila, 1 = scheda intera
    pub intera: Spring,
    pub vis: Spring,
    /// Scivola di lato quando viene scartata
    pub x: Spring,
    /// Posto nella pila: 0 davanti
    pub fondo: Spring,
    /// Quante ne rappresenta (1 = solo se stessa)
    pub conta: usize,
    pub eta: f32,
    pub via: bool,
    pub nuova: bool,
    pub hov: f32,
}

pub struct Testata {
    pub n: NotificationItem,
    pub quante: usize,
    pub y: Spring,
    pub vis: Spring,
}

#[derive(Default)]
pub struct Pile {
    pub schede: Vec<Scheda>,
    pub testata: Option<Testata>,
    /// App con la pila aperta
    pub aperta: Option<String>,
    pub alta: f32,
    /// Appena aperta: l'elenco la porta in cima
    pub in_cima: bool,
    /// Arrivate mentre l'elenco era chiuso
    da_vedere: HashSet<u64>,
}

struct Posto {
    i: usize,
    y: f32,
    fondo: usize,
    conta: usize,
    intera: bool,
}

/// Ordine per app secondo la più recente; T3 non si impila, ogni conversazione conta per sé.
fn disponi(
    v: &[NotificationItem],
    aperta: Option<&str>,
) -> (Vec<Posto>, Option<(f32, usize, usize)>, f32) {
    let mut gruppi: Vec<Vec<usize>> = Vec::new();
    for (i, n) in v.iter().enumerate() {
        match gruppi
            .iter_mut()
            .find(|g| v[g[0]].app_id == n.app_id && !crate::t3::e_riga(n.id))
        {
            Some(g) => g.push(i),
            None => gruppi.push(vec![i]),
        }
    }
    let (mut posti, mut testata, mut y) = (Vec::with_capacity(v.len()), None, 0.0);
    for g in &gruppi {
        if g.len() > 1 && aperta == Some(v[g[0]].app_id.as_str()) {
            testata = Some((y, g[0], g.len()));
            y += TESTATA;
        } else if g.len() > 1 {
            for (k, i) in g.iter().enumerate() {
                let fondo = k.min(3);
                posti.push(Posto {
                    i: *i,
                    y: y + SPORGE * fondo.min(2) as f32,
                    fondo,
                    conta: if k == 0 { g.len() } else { 1 },
                    intera: k == 0,
                });
            }
            y += PASSO + SPORGE * (g.len() - 1).min(2) as f32;
            continue;
        }
        for i in g {
            posti.push(Posto {
                i: *i,
                y,
                fondo: 0,
                conta: 1,
                intera: true,
            });
            y += PASSO;
        }
    }
    (posti, testata, (y - PASSO + ALTA).max(0.0))
}

/// Più si tira e meno cede, fino a `max`.
pub fn tende(quanto: f32, max: f32) -> f32 {
    max * (1.0 - (-quanto.max(0.0) / (max * 5.0)).exp())
}

/// Oltre questa distanza una scheda lasciata se ne va. Con un colpo secco basta meno.
pub const SOGLIA: f32 = 84.0;

pub fn si_toglie(dx: f32, al_secondo: f32) -> bool {
    dx.abs() > SOGLIA
        || (dx.abs() > 24.0 && al_secondo.abs() > 650.0 && al_secondo.signum() == dx.signum())
}

fn molla(v: f32) -> Spring {
    Spring::molla(v, 0.42, 0.84).with_precision(0.05, 0.3)
}

fn quota(v: f32) -> Spring {
    Spring::molla(v, 0.34, 0.95).fine()
}

impl Pile {
    pub fn sincronizza(&mut self, aperto: bool, visibile: bool, d: &AppData) {
        if !visibile && !aperto {
            if !self.schede.is_empty() {
                (self.schede, self.testata, self.aperta) = (Vec::new(), None, None);
            }
            self.da_vedere = d
                .notifications
                .items
                .iter()
                .filter(|n| !n.read)
                .map(|n| n.id)
                .collect();
            return;
        }
        let v = crate::t3::elenco(d);
        let prima_volta = self.schede.is_empty();
        let (posti, testata, alta) = disponi(&v, self.aperta.as_deref());
        self.alta = alta;
        if testata.is_none() {
            // La pila si è svuotata o ne è rimasta una sola
            self.aperta = None;
        }
        for s in &mut self.schede {
            if !s.via && !v.iter().any(|n| n.id == s.n.id) {
                s.via = true;
                s.vis.set_target(0.0);
                if s.x.target == 0.0 {
                    s.x.set_target(90.0);
                }
            }
        }
        let mut nate = 0;
        for p in &posti {
            let n = &v[p.i];
            let k = match self.schede.iter().position(|s| s.n.id == n.id && !s.via) {
                Some(k) => k,
                None => {
                    // All'apertura entrano in cascata; una nuova scende dall'alto
                    let eta = if prima_volta {
                        -0.045 * nate.min(6) as f32
                    } else {
                        0.0
                    };
                    nate += p.intera as usize;
                    self.schede.push(Scheda {
                        n: n.clone(),
                        y: molla(if prima_volta { p.y } else { p.y - 26.0 }),
                        intera: quota(p.intera as u8 as f32),
                        vis: quota(0.0),
                        x: quota(0.0),
                        fondo: quota(p.fondo as f32),
                        conta: p.conta,
                        eta,
                        via: false,
                        nuova: !n.read || self.da_vedere.contains(&n.id),
                        hov: 0.0,
                    });
                    self.schede.len() - 1
                }
            };
            let s = &mut self.schede[k];
            s.n = n.clone();
            s.conta = p.conta;
            s.y.set_target(p.y);
            s.fondo.set_target(p.fondo as f32);
            s.intera.set_target(if p.intera { 1.0 } else { 0.0 });
            s.vis.set_target(if p.fondo > 2 { 0.0 } else { 1.0 });
        }
        // Dalla più in alto alla più in basso: chi sta davanti si disegna per ultimo
        self.schede.sort_by(|a, b| {
            a.y.target
                .total_cmp(&b.y.target)
                .then(a.fondo.target.total_cmp(&b.fondo.target))
        });
        match (testata, &mut self.testata) {
            (Some((y, i, quante)), Some(t)) if t.n.app_id == v[i].app_id => {
                t.quante = quante;
                t.y.set_target(y);
                t.vis.set_target(1.0);
            }
            (Some((y, i, quante)), t) => {
                let mut vis = quota(0.0);
                vis.set_target(1.0);
                *t = Some(Testata {
                    n: v[i].clone(),
                    quante,
                    y: molla(y),
                    vis,
                });
            }
            (None, Some(t)) => t.vis.set_target(0.0),
            _ => {}
        }
    }

    pub fn passo(&mut self, dt: f32, sopra: Option<u64>) {
        for s in &mut self.schede {
            s.eta += dt;
            for m in [&mut s.y, &mut s.intera, &mut s.vis, &mut s.x, &mut s.fondo] {
                m.step(dt);
            }
            let h = if sopra == Some(s.n.id) { 1.0 } else { 0.0 };
            s.hov += (h - s.hov) * (dt * 16.0).min(1.0);
            if (h - s.hov).abs() < 0.005 {
                s.hov = h;
            }
        }
        self.schede.retain(|s| !(s.via && s.vis.pos < 0.02));
        if let Some(t) = &mut self.testata {
            t.y.step(dt);
            t.vis.step(dt);
        }
        if self
            .testata
            .as_ref()
            .is_some_and(|t| t.vis.target == 0.0 && t.vis.pos < 0.02)
        {
            self.testata = None;
        }
    }

    pub fn ferme(&self) -> bool {
        self.schede.iter().all(|s| {
            s.eta > 0.9
                && !s.via
                && (s.hov == 0.0 || s.hov == 1.0)
                && [&s.y, &s.intera, &s.vis, &s.x, &s.fondo]
                    .iter()
                    .all(|m| m.is_at_rest())
        }) && self
            .testata
            .as_ref()
            .is_none_or(|t| t.y.is_at_rest() && t.vis.is_at_rest())
    }

    pub fn scorrimento_massimo(&self) -> f32 {
        (self.alta - VISTA).max(0.0)
    }

    /// La scheda, e se è una pila chiusa anche quelle che ha sotto: si muovono tutte insieme.
    fn insieme(&mut self, id: u64) -> impl Iterator<Item = &mut Scheda> {
        let app = self.pila(id);
        self.schede
            .iter_mut()
            .filter(move |s| !s.via && (s.n.id == id || app.as_ref() == Some(&s.n.app_id)))
    }

    /// Quanto è lontana dal suo posto quella più spostata.
    pub fn spostata(&self) -> f32 {
        self.schede
            .iter()
            .map(|s| s.x.pos.abs())
            .fold(0.0, f32::max)
    }

    /// Il mouse la sta tirando di lato. Quelle che non si possono togliere fanno resistenza.
    pub fn tira(&mut self, id: u64, dx: f32) {
        let dx = if crate::t3::e_riga(id) {
            dx.signum() * tende(dx.abs(), 26.0)
        } else {
            dx
        };
        for s in self.insieme(id) {
            s.x.snap(dx);
        }
    }

    /// Lasciata: vola via da quella parte, oppure torna al suo posto con un rimbalzo.
    pub fn lascia(&mut self, id: u64, via: Option<f32>) {
        for s in self.insieme(id) {
            s.x.regola(
                if via.is_some() { 0.34 } else { 0.38 },
                if via.is_some() { 1.0 } else { 0.68 },
            );
            s.x.set_target(via.map_or(0.0, |v| v.signum() * 300.0));
        }
    }

    /// Se la scheda rappresenta una pila chiusa, l'app da aprire.
    pub fn pila(&self, id: u64) -> Option<String> {
        self.schede
            .iter()
            .find(|s| s.n.id == id && s.conta > 1)
            .map(|s| s.n.app_id.clone())
    }

    pub fn di_app(&self, app: &str) -> Vec<u64> {
        self.schede
            .iter()
            .filter(|s| !s.via && s.n.app_id == app && !crate::t3::e_riga(s.n.id))
            .map(|s| s.n.id)
            .collect()
    }
}

/// "adesso", "12 min", l'ora, oppure quanti giorni fa.
pub fn quando(n: &NotificationItem) -> String {
    if crate::t3::e_riga(n.id) || n.arrival_unix == 0 {
        return n.time_hhmm.clone();
    }
    match crate::t3::adesso() - n.arrival_unix {
        s if s < 60 => tr("adesso").into(),
        s if s < 3600 => format!("{} min", s / 60),
        s if s < 86_400 => n.time_hhmm.clone(),
        s if s < 172_800 => tr("ieri").into(),
        s => tf("{} giorni", &[&(s / 86_400)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(id: u64, app: &str) -> NotificationItem {
        NotificationItem {
            id,
            app_id: app.into(),
            app_name: app.into(),
            app_accent_rgb: [0; 3],
            title: String::new(),
            body: String::new(),
            time_hhmm: "10:00".into(),
            arrival_unix: 0,
            read: false,
            attiva: String::new(),
            protocollo: false,
        }
    }

    fn dati(v: &[(u64, &str)]) -> AppData {
        let mut d = AppData::default();
        d.notifications.items = v.iter().map(|(i, a)| n(*i, a)).collect();
        d
    }

    fn gira(p: &mut Pile, d: &AppData) {
        for _ in 0..240 {
            p.sincronizza(true, true, d);
            p.passo(1.0 / 120.0, None);
        }
    }

    #[test]
    fn all_apertura_entrano_a_cascata_e_le_nuove_scendono_dall_alto() {
        let mut p = Pile::default();
        let prima = dati(&[(9, "a"), (8, "b"), (7, "c")]);
        p.sincronizza(true, true, &prima);
        let eta: Vec<f32> = p.schede.iter().map(|s| s.eta).collect();
        assert_eq!(eta, [0.0, -0.045, -0.09]);
        gira(&mut p, &prima);
        p.sincronizza(
            true,
            true,
            &dati(&[(10, "d"), (9, "a"), (8, "b"), (7, "c")]),
        );
        let nuova = p.schede.iter().find(|s| s.n.id == 10).map(|s| &s.y);
        assert!(nuova.is_some_and(|y| y.pos < y.target - 20.0));
        // Past the sixth they wait no longer
        let mut p = Pile::default();
        let otto: Vec<(u64, &str)> = (1..=8)
            .rev()
            .zip(["a", "b", "c", "d", "e", "f", "g", "h"])
            .collect();
        p.sincronizza(true, true, &dati(&otto));
        let ultima = p.schede.iter().map(|s| s.eta).fold(0.0, f32::min);
        assert!((ultima + 0.27).abs() < 1e-4, "{ultima}");
    }

    #[test]
    fn il_tempo_parla_la_lingua_scelta() {
        let _g = crate::lingua::prova(crate::lingua::Lingua::English);
        let mut x = n(1, "a");
        let mut a = |s: i64| {
            x.arrival_unix = crate::t3::adesso() - s;
            quando(&x)
        };
        assert_eq!(
            [a(5), a(400), a(90_000), a(300_000)],
            ["now", "6 min", "yesterday", "3 days"]
        );
    }

    #[test]
    fn una_pila_per_app() {
        let d = dati(&[(9, "a"), (8, "b"), (7, "a"), (6, "a")]);
        let mut p = Pile::default();
        gira(&mut p, &d);
        let v: Vec<(u64, f32, usize)> = p
            .schede
            .iter()
            .map(|s| (s.n.id, s.y.pos, s.conta))
            .collect();
        assert_eq!(v, [(9, 0.0, 3), (7, 5.0, 1), (6, 10.0, 1), (8, 58.0, 1)]);
        assert_eq!((p.pila(9).as_deref(), p.pila(8)), (Some("a"), None));
        assert!(p.ferme());
        // Agents' rows never stack
        let rows = dati(&[((1 << 62) | 1, "t3"), ((1 << 62) | 2, "t3")]);
        let mut p = Pile::default();
        gira(&mut p, &rows);
        let alone = |s: &Scheda| s.conta == 1 && s.intera.pos > 0.99;
        assert!(p.schede.len() == 2 && p.schede.iter().all(alone));
    }

    #[test]
    fn si_apre_e_si_richiude() {
        let d = dati(&[(9, "a"), (8, "b"), (7, "a")]);
        let mut p = Pile::default();
        gira(&mut p, &d);
        p.aperta = Some("a".into());
        gira(&mut p, &d);
        let v: Vec<(u64, f32)> = p.schede.iter().map(|s| (s.n.id, s.y.pos)).collect();
        assert_eq!(v, [(9, 27.0), (7, 75.0), (8, 123.0)]);
        assert_eq!(p.testata.as_ref().map(|t| t.quante), Some(2));
        p.aperta = None;
        gira(&mut p, &d);
        assert!(p.testata.is_none() && p.pila(9).is_some());
    }

    #[test]
    fn si_trascina_via() {
        assert!(si_toglie(90.0, 0.0) && si_toglie(-90.0, 0.0) && si_toglie(30.0, 900.0));
        assert!(
            !si_toglie(60.0, 100.0) && !si_toglie(10.0, 2000.0),
            "troppo poco"
        );
        assert!(!si_toglie(40.0, -900.0), "la stava riportando indietro");
        let d = dati(&[(9, "a"), (8, "b")]);
        let mut p = Pile::default();
        gira(&mut p, &d);
        let x = |p: &Pile| p.schede.iter().find(|s| s.n.id == 9).map(|s| s.x.pos);
        p.tira(9, 40.0);
        gira(&mut p, &d);
        assert_eq!(x(&p), Some(40.0), "sta sotto al mouse");
        p.lascia(9, None);
        gira(&mut p, &d);
        assert_eq!(x(&p), Some(0.0));
        // Via verso sinistra: continua di lì, non torna indietro
        p.tira(9, -100.0);
        p.lascia(9, Some(-100.0));
        let resta = dati(&[(8, "b")]);
        p.sincronizza(true, true, &resta);
        p.passo(1.0 / 60.0, None);
        assert!(x(&p).unwrap() < -100.0);
        gira(&mut p, &resta);
        assert_eq!(p.schede.len(), 1);
        // Una pila chiusa si muove tutta, le altre app no
        let d = dati(&[(9, "a"), (8, "a"), (7, "b")]);
        let mut p = Pile::default();
        gira(&mut p, &d);
        p.tira(9, 50.0);
        let x = |i: u64| p.schede.iter().find(|s| s.n.id == i).unwrap().x.pos;
        assert_eq!((x(9), x(8), x(7), p.spostata()), (50.0, 50.0, 0.0, 50.0));
    }

    #[test]
    fn scartando_restano_le_altre() {
        let mut p = Pile::default();
        gira(&mut p, &dati(&[(9, "a"), (7, "a"), (8, "b")]));
        p.aperta = Some("a".into());
        gira(&mut p, &dati(&[(9, "a"), (7, "a"), (8, "b")]));
        gira(&mut p, &dati(&[(7, "a"), (8, "b")]));
        assert_eq!(p.schede.iter().map(|s| s.n.id).collect::<Vec<_>>(), [7, 8]);
        assert!(
            p.aperta.is_none(),
            "con una sola non c'è più una pila da chiudere"
        );
        gira(&mut p, &AppData::default());
        assert!(p.schede.is_empty() && p.scorrimento_massimo() == 0.0);
    }
}
