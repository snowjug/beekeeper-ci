// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Cosa sta in primo piano nella pillola, accanto all'ora: lo sceglie chi la usa, nell'ordine che vuole.
use std::cell::RefCell;

use beekeeper_core::panel::{
    Card, Pick,
    pill::{self, Glyph},
};
use serde::{Deserialize, Serialize};

use crate::agenti::{Agente, Quota};
use crate::caratteri::Caratteri;
use crate::state::{AppConfig, AppData};
use crate::theme::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Voce {
    Gpu,
    Cpu,
    CaricoGpu,
    CaricoCpu,
    Ram,
    Vram,
    Watt,
    Rete,
    Meteo,
    Data,
    Agente,
    Batteria,
}
use Voce::*;

/// Oltre diventa una barra, non più una pillola.
pub const MASSIME: usize = 4;

pub fn di_partenza() -> Vec<Voce> {
    vec![Gpu, Cpu, Meteo]
}

impl Voce {
    pub fn icona(self) -> &'static str {
        match self {
            Gpu => "thermometer-hot",
            Cpu => "thermometer-simple",
            CaricoGpu => "graphics-card",
            CaricoCpu => "cpu",
            Ram => "memory",
            Vram => "stack",
            Watt => "lightning",
            Rete => "arrows-down-up",
            Meteo => "cloud-sun",
            Data => "calendar-blank",
            Agente => "robot",
            Batteria => "battery-high",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Cosa {
    Icona(&'static str),
    Testo(String),
    /// Fuori la quota della sessione, dentro quella della settimana
    Anello(Quota, Option<Quota>),
}

/// Un'icona o una scritta, con lo spazio che la separa da quella prima.
#[derive(Clone, PartialEq, Debug)]
pub struct Pezzo {
    pub cosa: Cosa,
    pub corpo: f32,
    pub tinta: [u8; 3],
    pub alfa: f32,
    pub prima: f32,
}

const PESO: i32 = 650;
const BIANCO: [u8; 3] = [255, 255, 255];
const CORPO: f32 = 14.5;

impl Pezzo {
    fn sigla(s: &str) -> Self {
        Self {
            cosa: Cosa::Testo(s.into()),
            corpo: CORPO * 0.70,
            tinta: BIANCO,
            alfa: 0.62,
            prima: 0.0,
        }
    }
    fn icona(n: &'static str, tinta: [u8; 3]) -> Self {
        Self {
            cosa: Cosa::Icona(n),
            corpo: CORPO,
            tinta,
            alfa: 1.0,
            prima: 0.0,
        }
    }
    fn numero(s: impl Into<String>, tinta: [u8; 3]) -> Self {
        Self {
            cosa: Cosa::Testo(s.into()),
            corpo: CORPO,
            tinta,
            alfa: 0.97,
            prima: 4.0,
        }
    }

    pub fn larghezza(&self, car: &Caratteri) -> f32 {
        match &self.cosa {
            Cosa::Icona(_) => self.corpo * 1.12,
            Cosa::Testo(t) => car.larghezza(t, self.corpo, PESO),
            Cosa::Anello(..) => self.corpo,
        }
    }
}

/// Mette quell'agente nella pillola e ce lo tiene; se era già fermo lì, si torna a quelli in uso. Se è già piena prende il posto dell'ultima voce.
pub fn tieni_agente(c: &mut AppConfig, chiave: String) {
    let gia = c.agente == chiave && c.in_vista.contains(&Agente);
    c.agente = if gia { String::new() } else { chiave };
    if !c.in_vista.contains(&Agente) {
        c.in_vista.truncate(MASSIME - 1);
        c.in_vista.push(Agente);
    }
}

/// Quello scelto da chi la usa, se c'è ancora.
pub fn agente_scelto<'a>(v: &'a [Agente], scelto: &str) -> Option<&'a Agente> {
    v.iter()
        .find(|a| a.chiave() == scelto)
        .or_else(|| v.iter().find(|a| a.nome == scelto))
}

/// Oltre non ci starebbero.
pub const AGENTI: usize = 3;

/// Gli agenti da mostrare: quello scelto, se no tutti quelli in uso adesso in T3 Code, se no il più consumato.
pub fn agenti(d: &AppData) -> Vec<&Agente> {
    if let Some(a) = agente_scelto(&d.agenti, &d.config.agente) {
        return vec![a];
    }
    let recenti: Vec<_> = d.usati.iter().filter(|u| u.recente()).collect();
    let mut v: Vec<&Agente> = d
        .agenti
        .iter()
        .filter(|a| recenti.iter().any(|u| a.paga(u)))
        .collect();
    v.truncate(AGENTI);
    if v.is_empty() {
        let sessione = |a: &Agente| a.limiti.first().map_or(0.0, |l| l.adesso());
        v.extend(
            d.agenti
                .iter()
                .max_by(|a, b| sessione(a).total_cmp(&sessione(b))),
        );
    }
    v
}

/// L'arco sfuma dal verde al corallo man mano che la quota si consuma: a pezzetti, ognuno col colore del suo punto.
/// `cresce` va da 0 a 1 mentre l'arco si disegna.
pub fn sfumato(q: Quota, cresce: f32, mut pezzo: impl FnMut(f32, f32, [u8; 3])) {
    let lungo = (q.arco * cresce).clamp(0.0, 1.0);
    if lungo < 0.004 {
        return;
    }
    let n = (lungo * 25.0).ceil().max(4.0) as i32;
    for i in 0..n {
        let (da, a) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        let tinta = q.tinte.0 + (q.tinte.1 - q.tinte.0) * (da + a) * 0.5;
        pezzo(da * lungo, a * lungo, colore_quota((tinta * 100.0) as i32));
    }
}

/// I due cerchi di un anello largo `w`: (raggio, spessore) di fuori e di dentro.
pub fn cerchi(w: f32) -> [(f32, f32); 2] {
    [(w * 0.445, w * 0.105), (w * 0.27, w * 0.105)]
}

/// The pick of the app's data that `v` stands for.
pub fn voce_di(p: Pick) -> Voce {
    match p {
        Pick::GpuTemp => Gpu,
        Pick::GpuLoad => CaricoGpu,
        Pick::CpuTemp => Cpu,
        Pick::CpuLoad => CaricoCpu,
        Pick::Ram => Ram,
        Pick::Vram => Vram,
        Pick::GpuWatts => Watt,
        Pick::Network => Rete,
        Pick::Weather => Meteo,
        Pick::Date => Data,
        Pick::Battery => Batteria,
        Pick::AiUsage => Agente,
    }
}

/// One pick in the pill, as the app formats it.
fn pezzi(c: &Card) -> Vec<Pezzo> {
    let tinta = if c.hot { ARANCIO } else { BIANCO };
    // "°" and "%" go with the number; "W" and "Mb/s" after it, small.
    let attaccata = if c.unit.chars().count() <= 1 && c.unit != "W" {
        c.unit
    } else {
        ""
    };
    let valore = Pezzo::numero(format!("{}{attaccata}", c.value), tinta);
    let mut v = match c.pick {
        Pick::GpuTemp | Pick::GpuLoad => vec![Pezzo::sigla("GPU"), valore],
        Pick::CpuTemp | Pick::CpuLoad => vec![Pezzo::sigla("CPU"), valore],
        Pick::Ram => vec![Pezzo::sigla("RAM"), valore],
        Pick::Vram => vec![Pezzo::sigla("VRAM"), valore],
        Pick::GpuWatts => vec![valore],
        Pick::Date => vec![Pezzo {
            corpo: CORPO * 0.9,
            alfa: 0.80,
            ..valore
        }],
        _ => vec![Pezzo::icona(voce_di(c.pick).icona(), tinta), valore],
    };
    if attaccata.is_empty() && !c.unit.is_empty() {
        v.push(Pezzo {
            prima: 2.0,
            ..Pezzo::sigla(c.unit)
        });
    }
    v
}

/// One agent: outside the session's limit, inside the week's; the number is the session's. With others, it is named.
fn pezzi_agente(a: &Agente, rimasta: bool, nome: bool) -> Vec<Pezzo> {
    let Some(conta) = a.che_conta() else {
        return Vec::new();
    };
    let p = conta.adesso().round() as i32;
    let mut v = Vec::new();
    if nome {
        v.push(Pezzo::sigla(a.corto()));
    }
    let settimana = a.limiti.get(1).map(|l| l.quota(rimasta));
    v.push(Pezzo {
        cosa: Cosa::Anello(conta.quota(rimasta), settimana),
        corpo: 23.0,
        tinta: BIANCO,
        alfa: 1.0,
        prima: 5.0,
    });
    v.push(Pezzo {
        prima: 5.0,
        ..Pezzo::numero(
            conta.quota(rimasta).numero(),
            if p >= 80 { colore_quota(p) } else { BIANCO },
        )
    });
    v
}

/// The app's pill (`panel::Snapshot::pill`), built as the original builds it.
pub fn dall_app(gruppo: &[pill::Piece]) -> Vec<Pezzo> {
    gruppo
        .iter()
        .map(|p| Pezzo {
            cosa: match &p.glyph {
                Glyph::Icon(nome) => Cosa::Icona(nome),
                Glyph::Text(testo) => Cosa::Testo(testo.clone()),
                Glyph::Ring { outer, inner, left } => {
                    // The gradient says how much is used, however it is counted, as `Agente::quota` does.
                    let quota = |q: &pill::Quota| Quota {
                        arco: q.fill,
                        tinte: (if *left { q.used * 0.6 } else { 0.0 }, q.used),
                    };
                    Cosa::Anello(quota(outer), inner.as_ref().map(quota))
                }
            },
            corpo: p.size,
            tinta: p.tint,
            alfa: p.alpha,
            prima: p.before,
        })
        .collect()
}

/// Le voci scelte, pronte da disegnare. Quelle che ora non hanno niente da dire non lasciano buchi.
pub fn fila(d: &AppData) -> Vec<Vec<Pezzo>> {
    // As the app sends it; built here from the cards only where there is none, as on the test bench.
    if !d.pillola.is_empty() {
        return d.pillola.clone();
    }
    let v: Vec<&Card> = d
        .picks
        .iter()
        .filter(|c| !c.value.is_empty() || c.pick == Pick::AiUsage)
        .take(MASSIME)
        .collect();
    let anelli = |out: &mut Vec<Vec<Pezzo>>| {
        let a = agenti(d);
        let rimasta = d.config.quota_rimasta;
        out.extend(
            a.iter()
                .map(|x| pezzi_agente(x, rimasta, a.len() > 1))
                .filter(|p| !p.is_empty()),
        );
    };
    let mut out: Vec<Vec<Pezzo>> = Vec::new();
    for (i, x) in v.iter().enumerate() {
        if x.pick == Pick::AiUsage {
            anelli(&mut out);
            continue;
        }
        let mut p = pezzi(x);
        // The battery's icon tells the level and the charger, as the original's
        if x.pick == Pick::Battery
            && let Some(b) = d.batteria
        {
            let tinta = match b {
                _ if b.in_carica => VERDE,
                _ if b.pct <= 20 => ARANCIO,
                _ => BIANCO,
            };
            p[0] = Pezzo::icona(b.icona(), tinta);
        }
        // "GPU 52° 34%": la sigla non si ripete
        let coppia = matches!(
            (i.checked_sub(1).map(|k| v[k].pick), x.pick),
            (Some(Pick::GpuTemp), Pick::GpuLoad)
                | (Some(Pick::GpuLoad), Pick::GpuTemp)
                | (Some(Pick::CpuTemp), Pick::CpuLoad)
                | (Some(Pick::CpuLoad), Pick::CpuTemp)
        );
        match out.last_mut() {
            Some(u) if coppia => {
                p.remove(0);
                p[0].prima = 7.0;
                u.append(&mut p);
            }
            _ => out.push(p),
        }
    }
    // One kept from the Agents page
    if d.config.in_vista.contains(&Agente) && !v.iter().any(|c| c.pick == Pick::AiUsage) {
        anelli(&mut out);
    }
    out
}

pub fn larga(car: &Caratteri, p: &[Pezzo], k: f32) -> f32 {
    p.iter().enumerate().map(|(i, x)| if i > 0 { x.prima * k } else { 0.0 } + Pezzo { corpo: x.corpo * k, ..x.clone() }.larghezza(car)).sum()
}

pub const MARGINE: f32 = 17.0;
/// Fra una voce e l'altra.
pub const STACCO: f32 = 11.0;
pub const BARRE: f32 = 24.0;

/// Con la musica e "le mie voci" la pillola resta quella di sempre, con le barrette in coda.
pub fn con_barre(d: &AppData) -> bool {
    d.media.playing && !d.config.musica_davanti
}

/// The answer has been said and it listens for what comes next: the pill shows that with a small wave (not over music,
/// which has its own).
pub fn ascolta_ancora(d: &AppData) -> bool {
    d.detta.is_some() && d.voce.state == crate::view::VoiceState::Listening && !d.media.playing
}

thread_local! {
    static CAR: RefCell<Option<Caratteri>> = const { RefCell::new(None) };
    static ULTIMA: RefCell<(String, f32)> = const { RefCell::new((String::new(), 0.0)) };
}

#[cfg(test)]
thread_local! {
    /// How many times the pill was measured, on this thread.
    static MISURE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Più di così non si allarga: un pelo meno del pannello aperto.
const PIENA: f32 = EXPANDED_W - 40.0;

/// Con tanti agenti insieme le ultime voci lasciano il posto a loro.
fn stringi(car: &Caratteri, f: &mut Vec<Vec<Pezzo>>, resto: f32) -> f32 {
    loop {
        let w = resto
            + f.iter().map(|p| STACCO + larga(car, p, 1.0)).sum::<f32>()
            + if f.is_empty() { 0.0 } else { STACCO };
        let altra = f
            .iter()
            .rposition(|p| !p.iter().any(|x| matches!(x.cosa, Cosa::Anello(..))));
        match altra {
            Some(i) if w > PIENA => {
                f.remove(i);
            }
            _ => return w,
        }
    }
}

/// Le voci che nella pillola ci stanno davvero.
pub fn in_pillola(car: &Caratteri, d: &AppData) -> Vec<Vec<Pezzo>> {
    let mut f = fila(d);
    stringi(car, &mut f, intorno(car, d));
    f
}

/// Margini, ora, puntini e barrette.
fn intorno(car: &Caratteri, d: &AppData) -> f32 {
    let spie = d.in_uso.iter().flatten().count();
    2.0 * MARGINE
        + car.larghezza(&d.clock_hhmm, 15.0, PESO)
        + spie as f32 * 11.0
        + if spie > 0 { 4.0 } else { 0.0 }
        + if con_barre(d) || ascolta_ancora(d) {
            BARRE + 6.0
        } else {
            0.0
        }
}

/// Quanto è larga la pillola a riposo. Si rimisura solo quando cambia quello che c'è scritto.
pub fn larga_pillola(d: &AppData) -> f32 {
    let mut f = fila(d);
    let spie = d.in_uso.iter().flatten().count();
    let chiave = format!(
        "{}|{}|{}|{}",
        d.clock_hhmm,
        spie,
        con_barre(d) || ascolta_ancora(d),
        scritto(&f)
    );
    ULTIMA.with(|u| {
        let mut u = u.borrow_mut();
        if u.0 != chiave {
            #[cfg(test)]
            MISURE.with(|m| m.set(m.get() + 1));
            let w = CAR.with(|c| {
                let mut c = c.borrow_mut();
                if c.is_none() {
                    *c = Caratteri::new().ok();
                }
                let Some(car) = c.as_ref() else {
                    return COMPACT_IDLE_W;
                };
                stringi(car, &mut f, intorno(car, d))
            });
            *u = (chiave, w);
        }
        u.1.clamp(120.0, PIENA)
    })
}

/// Tutto quello che si legge, per capire se è cambiato.
pub fn scritto(f: &[Vec<Pezzo>]) -> String {
    f.iter()
        .flatten()
        .map(|p| match &p.cosa {
            Cosa::Icona(n) => format!("{n};"),
            Cosa::Testo(t) => format!("{t};"),
            Cosa::Anello(q, s) => format!("({:.2} {:.2});", q.arco, s.map_or(0.0, |s| s.arco)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(pick: Pick, value: &str, unit: &'static str) -> Card {
        Card {
            pick,
            title: "",
            icon: "",
            value: value.into(),
            unit,
            tint: [255, 255, 255],
            detail: String::new(),
            extra: String::new(),
            hot: false,
            graph: Vec::new(),
            bar: None,
            sky: None,
            range: None,
            ask_city: false,
        }
    }

    fn dati(picks: Vec<Card>) -> AppData {
        AppData {
            picks,
            ..Default::default()
        }
    }

    #[test]
    fn nell_ordine_scelto_e_senza_ripetere_la_sigla() {
        let d = dati(vec![
            pick(Pick::Ram, "44", "%"),
            pick(Pick::GpuTemp, "52", "°"),
            pick(Pick::GpuLoad, "34", "%"),
        ]);
        assert_eq!(scritto(&fila(&d)), "RAM;44%;GPU;52°;34%;");
        let d = dati(vec![
            pick(Pick::GpuLoad, "34", "%"),
            pick(Pick::Ram, "44", "%"),
            pick(Pick::GpuTemp, "52", "°"),
        ]);
        assert_eq!(scritto(&fila(&d)), "GPU;34%;RAM;44%;GPU;52°;");
        // "W" and "Mb/s" stand after the number; one with nothing to say leaves no gap.
        let d = dati(vec![
            pick(Pick::GpuWatts, "80", "W"),
            pick(Pick::Weather, "", ""),
            pick(Pick::Network, "12", "Mb/s"),
        ]);
        assert_eq!(scritto(&fila(&d)), "80;W;arrows-down-up;12;Mb/s;");
    }

    #[test]
    fn la_pillola_si_rimisura_solo_quando_cambia_quello_che_c_e_scritto() {
        let misure = || MISURE.with(std::cell::Cell::get);
        let mut d = dati(vec![pick(Pick::Ram, "44", "%")]);
        let prima = misure();
        let larga = larga_pillola(&d);
        // A colour is nothing to measure again
        d.picks[0].tint = [1, 2, 3];
        assert_eq!(larga_pillola(&d), larga);
        assert_eq!(misure(), prima + 1);
        d.picks[0].value = "45".into();
        larga_pillola(&d);
        assert_eq!(misure(), prima + 2);
        println!("notch seen T12: the pill is measured again only when what it says changes");
    }

    #[test]
    fn al_massimo_quattro() {
        assert_eq!(
            fila(&dati(vec![pick(Pick::Ram, "1", "%"); 6])).len(),
            MASSIME
        );
    }

    #[test]
    fn l_arco_arriva_dove_deve() {
        let fine = |q: f32| {
            let mut v = Vec::new();
            sfumato(
                Quota {
                    arco: q,
                    tinte: (0.0, q),
                },
                1.0,
                |da, a, c| v.push((da, a, c)),
            );
            assert!(
                v.windows(2).all(|p| (p[0].1 - p[1].0).abs() < 1e-5),
                "senza buchi"
            );
            v.last().map_or(0.0, |p| p.1)
        };
        for q in [0.0, 0.01, 0.44, 0.57, 1.0] {
            assert!((fine(q) - q).abs() < 1e-5, "{q}");
        }
    }

    #[test]
    fn si_sceglie_l_agente() {
        let a = |n: &str, g: &str, p| crate::agenti::Agente {
            nome: n.into(),
            gruppo: g.into(),
            istanza: String::new(),
            letto: 0,
            limiti: vec![crate::agenti::Limite {
                minuti: 300,
                usato: p,
                azzera: None,
            }],
        };
        let mut d = AppData {
            agenti: vec![
                a("Claude", "", 80.0),
                a("Antigravity", "Claude + GPT", 12.0),
                a("Antigravity", "Gemini", 8.0),
            ],
            ..Default::default()
        };
        assert_eq!(agenti(&d)[0].nome, "Claude", "senza scelta il più usato");
        tieni_agente(&mut d.config, "Antigravity · Gemini".into());
        assert_eq!(agenti(&d)[0].gruppo, "Gemini");
        assert_eq!(d.config.in_vista, [Gpu, Cpu, Meteo, Agente]);
        d.config.in_vista = vec![Gpu, Cpu, Meteo, Ram];
        tieni_agente(&mut d.config, "Claude".into());
        assert_eq!(
            d.config.in_vista,
            [Gpu, Cpu, Meteo, Agente],
            "piena: al posto dell'ultima"
        );
        tieni_agente(&mut d.config, "Claude".into());
        assert_eq!(
            d.config.agente, "",
            "un altro clic e si torna in automatico"
        );
        d.config.agente = "Sparito".into();
        assert_eq!(agenti(&d)[0].nome, "Claude");
    }

    #[test]
    fn la_pillola_si_allarga_con_quello_che_mostra() {
        let l = |picks: &[Card]| larga_pillola(&dati(picks.to_vec()));
        let (gpu, ram, net) = (
            pick(Pick::GpuTemp, "52", "°"),
            pick(Pick::Ram, "44", "%"),
            pick(Pick::Network, "12", "Mb/s"),
        );
        assert!(
            l(&[]) < l(std::slice::from_ref(&gpu))
                && l(std::slice::from_ref(&gpu)) < l(&[gpu.clone(), ram.clone()])
        );
        assert!(l(&[gpu.clone(), ram.clone(), net]) < 470.0);
        // Past the panel's width the last items leave, never the agents' rings
        let lunga = pick(Pick::Network, &"8".repeat(30), "Mb/s");
        let d = dati(vec![gpu, ram, lunga.clone(), lunga]);
        let car = Caratteri::new().expect("DirectWrite");
        assert!(in_pillola(&car, &d).len() < fila(&d).len());
        assert!(larga_pillola(&d) <= 512.0);
        println!(
            "notch seen T12: the pill is as wide as what it shows, at most 512, and drops the last picks"
        );
    }
}
