// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! La prima pagina del pannello: le voci scelte per la pillola, in grande, e sotto il brano che suona.
use std::sync::LazyLock;

use beekeeper_core::panel::{Card, Pick};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

use crate::agenti::{Quota, parola};
use crate::animation::{HitId, MotionState, Rullo};
use crate::caratteri::Lato::*;
use crate::lingua::{tf, tr};
use crate::pannelli::{M, S, T1, T2, T3, cascata};
use crate::renderer::{Renderer, r};
use crate::state::{ActiveTab, AppData};
use crate::theme::*;
use crate::voci;

/// Sotto alle cifre: un andamento se c'è spazio, altrimenti una barra.
#[derive(Default)]
struct Carta<'a> {
    icona: &'static str,
    nome: String,
    valore: String,
    unita: &'static str,
    tinta: [u8; 3],
    sotto: String,
    /// Si aggiunge solo se ci sta
    coda: String,
    andamento: Option<(&'a [f32], f32)>,
    barra: Option<f32>,
    /// Today's lowest and highest as written, and where now is between them, 0..=1.
    escursione: Option<(String, String, f32)>,
    /// Sessione e settimana
    anelli: Option<(Quota, Option<Quota>)>,
    /// Più agenti insieme, una riga ciascuno
    insieme: Vec<(String, Quota, Option<Quota>, String)>,
    grande: Option<(&'static str, [u8; 3])>,
    /// Il meteo senza città: il riquadro fa da pulsante
    citta: bool,
}

const BIANCO: [u8; 3] = [255, 255, 255];

/// The agent kept from the Agents page, when no pick of the app stands for it.
static AGENTE: LazyLock<Card> = LazyLock::new(|| Card {
    pick: Pick::AiUsage,
    title: "AI",
    icon: "robot",
    value: String::new(),
    unit: "",
    tint: BIANCO,
    detail: String::new(),
    extra: String::new(),
    hot: false,
    graph: Vec::new(),
    bar: None,
    sky: None,
    range: None,
    ask_city: false,
});

/// Le voci scelte, una carta ciascuna. Temperatura e uso della stessa scheda stanno insieme.
fn scelte(d: &AppData) -> Vec<&Card> {
    let mut v: Vec<&Card> = Vec::new();
    for x in d.picks.iter().take(voci::MASSIME) {
        let gemella = match x.pick {
            Pick::GpuTemp => Some(Pick::GpuLoad),
            Pick::GpuLoad => Some(Pick::GpuTemp),
            Pick::CpuTemp => Some(Pick::CpuLoad),
            Pick::CpuLoad => Some(Pick::CpuTemp),
            _ => None,
        };
        if !v
            .iter()
            .any(|c| c.pick == x.pick || Some(c.pick) == gemella)
        {
            v.push(x);
        }
    }
    if d.config.in_vista.contains(&voci::Voce::Agente)
        && v.len() < voci::MASSIME
        && !v.iter().any(|c| c.pick == Pick::AiUsage)
        && !d.agenti.is_empty()
    {
        v.push(&AGENTE);
    }
    v
}

/// Dove porta un clic sulla carta, se c'è una scheda che ne dice di più.
fn porta_di(c: &Card, d: &AppData) -> Option<ActiveTab> {
    let t = match c.pick {
        Pick::Date | Pick::Battery => return None,
        Pick::Weather if c.value.is_empty() => return None,
        Pick::AiUsage => ActiveTab::Agenti,
        _ => ActiveTab::Monitor,
    };
    d.config.mostra(t).then_some(t)
}

pub fn porta(d: &AppData, i: usize) -> Option<ActiveTab> {
    scelte(d).get(i).and_then(|c| porta_di(c, d))
}

/// I numeri in grande, uno per casella.
pub fn valori(d: &AppData) -> impl Iterator<Item = String> + '_ {
    scelte(d).into_iter().map(|c| carta(c, d).valore)
}

/// Quella casella è il meteo: porta alle previsioni.
pub fn e_meteo(d: &AppData, i: usize) -> bool {
    scelte(d).get(i).is_some_and(|c| c.pick == Pick::Weather)
}

/// Claude's and Codex's limits, as the original's card: one agent with its rings, or each with its own row.
fn carta_agenti(d: &AppData) -> Option<Carta<'static>> {
    let rimasta = d.config.quota_rimasta;
    let v = voci::agenti(d);
    let base = Carta {
        icona: "robot",
        nome: tr("Agenti IA").into(),
        tinta: BIANCO,
        ..Default::default()
    };
    if v.len() > 1 {
        let insieme = v
            .iter()
            .filter_map(|a| {
                let q = a.che_conta()?.quota(rimasta);
                let settimana = a.limiti.get(1).map(|l| l.quota(rimasta));
                Some((a.corto().to_string(), q, settimana, q.numero()))
            })
            .collect();
        return Some(Carta {
            valore: "-".into(),
            unita: parola(rimasta),
            insieme,
            ..base
        });
    }
    let (a, conta) = v.first().and_then(|a| Some((a, a.che_conta()?)))?;
    Some(Carta {
        nome: a.nome.clone(),
        valore: conta.quota(rimasta).numero(),
        unita: parola(rimasta),
        sotto: conta.quando().unwrap_or_default(),
        coda: a.gruppo.clone(),
        anelli: Some((
            conta.quota(rimasta),
            a.limiti.get(1).map(|l| l.quota(rimasta)),
        )),
        ..base
    })
}

fn carta<'a>(c: &'a Card, d: &AppData) -> Carta<'a> {
    if c.pick == Pick::AiUsage
        && let Some(agenti) = carta_agenti(d)
    {
        return agenti;
    }
    let icona = match (c.pick, d.batteria) {
        (Pick::Battery, Some(b)) => b.icona(),
        _ => c.icon,
    };
    // The card as the app says it: its icon and tint, the watts where they fit, the weather's sky and range.
    Carta {
        icona,
        nome: c.title.into(),
        valore: c.value.clone(),
        unita: c.unit,
        tinta: if c.hot { ARANCIO } else { c.tint },
        sotto: c.detail.clone(),
        coda: c.extra.clone(),
        andamento: (!c.graph.is_empty()).then_some((&c.graph[..], 1.0)),
        barra: c.bar,
        grande: c.sky,
        escursione: c
            .range
            .clone()
            .map(|(min, max)| (min, max, c.bar.unwrap_or(0.5))),
        // Il meteo senza città: il riquadro chiede la città
        citta: c.ask_city,
        ..Default::default()
    }
}

const ALTA: f32 = 166.0;
const STRISCIA: f32 = 50.0;
const CASELLE: [HitId; voci::MASSIME] = [HitId::Casa0, HitId::Casa1, HitId::Casa2, HitId::Casa3];

pub fn casella(id: HitId) -> Option<usize> {
    CASELLE.iter().position(|c| *c == id)
}

impl Renderer {
    pub(crate) fn casa(
        &mut self,
        ok: bool,
        sx: f32,
        dx: f32,
        y: f32,
        m: &MotionState,
        d: &AppData,
    ) {
        let base = self.alfa;
        let v = scelte(d);
        let brano = d.media.has_session && !d.media.title.is_empty();
        let h = if brano { ALTA - STRISCIA - 10.0 } else { ALTA };
        if v.is_empty() {
            self.casa_vuota(ok, r(sx, y, dx - sx, h), m);
        }
        let w = (dx - sx - 10.0 * v.len().saturating_sub(1) as f32) / v.len().max(1) as f32;
        for (i, x) in v.iter().take(CASELLE.len()).enumerate() {
            let t = cascata(m, i);
            self.alfa = base * t;
            let q = r(sx + (w + 10.0) * i as f32, y + 6.0 * (1.0 - t), w, h);
            let c = carta(x, d);
            let id = if c.citta { HitId::Citta } else { CASELLE[i] };
            let si_apre = c.citta || porta_di(x, d).is_some();
            self.carta(
                q,
                &c,
                &m.carte[i],
                if si_apre { m.hover[id as usize] } else { 0.0 },
                t,
                !brano,
            );
            if si_apre {
                self.zona(ok, q, id);
            }
        }
        if brano {
            let t = cascata(m, v.len());
            self.alfa = base * t;
            self.striscia(
                ok,
                r(sx, y + ALTA - STRISCIA + 6.0 * (1.0 - t), dx - sx, STRISCIA),
                m,
                d,
            );
        }
        self.alfa = base;
    }

    fn carta(&self, q: D2D_RECT_F, c: &Carta, num: &Rullo, luce: f32, t: f32, alta: bool) {
        self.tessera(q, 20.0, luce);
        let (x, fine) = (q.left + 14.0, q.right - 14.0);
        let testo_x = if c.icona.is_empty() { x } else { x + 22.0 };
        self.icona(c.icona, x + 7.0, q.top + 21.0, 16.0, bianco(0.85));
        self.testo(
            &c.nome,
            D2D_RECT_F {
                left: testo_x,
                top: q.top + 11.0,
                right: q.right - 8.0,
                bottom: q.top + 31.0,
            },
            12.5,
            S,
            Sx,
            bianco(0.80),
        );
        if c.valore.is_empty() {
            // Il meteo che ancora non c'è
            let s = if c.citta {
                tr("Scegli\nla città")
            } else {
                tr("Meteo\nassente")
            };
            let a = if c.citta { T2 + 0.35 * luce } else { T3 };
            return self.testo_in(
                s,
                D2D_RECT_F {
                    top: q.top + 22.0,
                    ..q
                },
                12.5,
                M,
                Centro,
                true,
                bianco(a),
            );
        }
        if !c.insieme.is_empty() {
            return self.carta_insieme(q, c, t, alta);
        }
        if let Some(a) = c.anelli {
            return self.carta_anelli(q, c, num, a, t, alta);
        }

        let (corpo, su, giu) = if alta {
            (36.0, 59.0, 80.0)
        } else {
            (26.0, 48.0, 63.0)
        };
        let cy = q.top + su;
        self.rullo(
            num,
            D2D_RECT_F {
                left: x - 1.0,
                top: cy - 24.0,
                right: q.right,
                bottom: cy + 24.0,
            },
            corpo,
            S,
            Sx,
            col(c.tinta, T1),
        );
        if !c.unita.is_empty() {
            let ux = x + self.largo_rullo(num, corpo, S) + 4.0;
            let giro = corpo * 0.18;
            self.testo(
                c.unita,
                D2D_RECT_F {
                    left: ux,
                    top: cy - 12.0 + giro,
                    right: q.right,
                    bottom: cy + 12.0 + giro,
                },
                corpo * 0.42,
                S,
                Sx,
                bianco(T2),
            );
        }
        if let Some((ico, tinta)) = c.grande {
            let g = if alta { 38.0 } else { 30.0 };
            self.icona(ico, fine - g * 0.5 + 2.0, cy, g, col(tinta, 1.0));
        }
        let intero = format!("{}{}", c.sotto, c.coda);
        let sotto = if self.car.larghezza(&intero, 11.5, M) < q.right - 8.0 - x {
            &intero
        } else {
            &c.sotto
        };
        self.testo(
            sotto,
            D2D_RECT_F {
                left: x,
                top: q.top + giu,
                right: q.right - 8.0,
                bottom: q.top + giu + 18.0,
            },
            11.5,
            M,
            Sx,
            bianco(T2),
        );

        let by = q.bottom - if alta { 24.0 } else { 15.0 };
        if let Some((da, a, p)) = &c.escursione {
            let (wa, wb) = (
                self.car.larghezza(da, 11.0, S),
                self.car.larghezza(a, 11.0, S),
            );
            self.testo(da, r(x, by - 9.0, wa + 4.0, 18.0), 11.0, S, Sx, bianco(T2));
            self.testo(
                a,
                r(fine - wb - 4.0, by - 9.0, wb + 4.0, 18.0),
                11.0,
                S,
                Dx,
                bianco(T2),
            );
            // Dove siamo fra la minima e la massima di oggi
            let (b0, b1) = (x + wa + 7.0, fine - wb - 7.0);
            self.pieno(r(b0, by - 2.0, b1 - b0, 4.0), 2.0, bianco(0.16));
            let p = p.clamp(0.0, 1.0);
            self.cerchio(b0 + 3.0 + (b1 - b0 - 6.0) * p, by, 4.2, bianco(0.95));
            return;
        }
        match (c.andamento, c.barra) {
            (Some((v, cima)), _) if alta => self.traccia(
                v,
                cima,
                r(q.left + 1.0, q.bottom - 58.0, q.right - q.left - 2.0, 57.0),
                ACCENTO,
            ),
            (_, Some(p)) => {
                self.pieno(r(x, by - 2.5, fine - x, 5.0), 2.5, bianco(0.14));
                let piena = 5.0 + (fine - x - 5.0) * p.clamp(0.0, 1.0) * t;
                self.pieno(
                    r(x, by - 2.5, piena, 5.0),
                    2.5,
                    if c.tinta == BIANCO || c.andamento.is_some() {
                        col(ACCENTO, 1.0)
                    } else {
                        col(c.tinta, 1.0)
                    },
                );
            }
            _ => {}
        }
    }

    /// Più agenti in uso: ognuno col suo anello, il nome e quanto resta.
    fn carta_insieme(&self, q: D2D_RECT_F, c: &Carta, t: f32, alta: bool) {
        let n = c.insieme.len() as f32;
        let (su, giu) = (
            q.top + if alta { 40.0 } else { 33.0 },
            q.bottom - if alta { 10.0 } else { 7.0 },
        );
        let passo = (giu - su) / n;
        let lato = (passo - 4.0).min(44.0);
        let largo = q.right - q.left > 200.0;
        if largo {
            self.testo(
                c.unita,
                D2D_RECT_F {
                    left: q.right - 90.0,
                    top: q.top + 11.0,
                    right: q.right - 15.0,
                    bottom: q.top + 31.0,
                },
                11.0,
                M,
                Dx,
                bianco(T2),
            );
        }
        for (i, (nome, fuori, dentro, numero)) in c.insieme.iter().enumerate() {
            let (cx, cy) = (q.left + 13.0 + lato * 0.5, su + passo * (i as f32 + 0.5));
            for (v, (raggio, tratto)) in [Some(*fuori), *dentro].into_iter().zip(voci::cerchi(lato))
            {
                let Some(v) = v else { continue };
                self.arco(cx, cy, raggio, 1.0, tratto, bianco(0.13));
                voci::sfumato(v, t, |da, a, k| {
                    self.arco_da(cx, cy, raggio, da, a, tratto, col(k, 1.0))
                });
            }
            let x = cx + lato * 0.5 + 8.0;
            let fine = q.right - 4.0;
            if largo {
                let wn = self.car.larghezza(numero, 16.0, S);
                self.testo(
                    nome,
                    D2D_RECT_F {
                        left: x,
                        top: cy - 10.0,
                        right: q.right - 18.0 - wn,
                        bottom: cy + 10.0,
                    },
                    12.5,
                    S,
                    Sx,
                    bianco(0.80),
                );
                self.testo(
                    numero,
                    r(q.right - 15.0 - wn, cy - 12.0, wn + 2.0, 24.0),
                    16.0,
                    S,
                    Sx,
                    bianco(T1),
                );
            } else if passo >= 32.0 {
                let corpo = if passo >= 40.0 { 15.0 } else { 13.5 };
                self.testo(
                    nome,
                    D2D_RECT_F {
                        left: x,
                        top: cy - 17.0,
                        right: fine,
                        bottom: cy - 1.0,
                    },
                    10.5,
                    M,
                    Sx,
                    bianco(T2),
                );
                self.testo(
                    numero,
                    D2D_RECT_F {
                        left: x,
                        top: cy - 3.0,
                        right: fine,
                        bottom: cy + 17.0,
                    },
                    corpo,
                    S,
                    Sx,
                    bianco(T1),
                );
            } else {
                let wn = self.car.larghezza(numero, 12.0, S);
                self.testo(
                    numero,
                    r(x - 2.0, cy - 10.0, wn + 2.0, 20.0),
                    12.0,
                    S,
                    Sx,
                    bianco(T1),
                );
                self.testo(
                    nome,
                    D2D_RECT_F {
                        left: x + wn + 2.0,
                        top: cy - 9.0,
                        right: fine,
                        bottom: cy + 10.0,
                    },
                    9.8,
                    M,
                    Sx,
                    bianco(T2),
                );
            }
        }
    }

    /// L'agente IA: fuori la sessione, dentro la settimana, come nella pillola.
    fn carta_anelli(
        &self,
        q: D2D_RECT_F,
        c: &Carta,
        num: &Rullo,
        (sessione, settimana): (Quota, Option<Quota>),
        t: f32,
        alta: bool,
    ) {
        let w = q.right - q.left;
        let stretta = w < 150.0;
        let lato = if alta {
            84.0
        } else if stretta {
            48.0
        } else {
            54.0
        };
        // Largo c'è posto per le scritte di fianco, stretto vanno sotto
        let fianco = !alta || w > 200.0;
        let cx = if fianco {
            q.left + 14.0 + lato * 0.5
        } else {
            (q.left + q.right) * 0.5
        };
        let cy = q.top
            + if !alta {
                66.0
            } else if fianco {
                94.0
            } else {
                80.0
            };
        for (v, (raggio, tratto)) in [Some(sessione), settimana]
            .into_iter()
            .zip(voci::cerchi(lato))
        {
            let Some(v) = v else { continue };
            self.arco(cx, cy, raggio, 1.0, tratto * 0.85, bianco(0.13));
            voci::sfumato(v, t, |da, a, k| {
                self.arco_da(cx, cy, raggio, da, a, tratto * 0.85, col(k, 1.0))
            });
        }
        if fianco {
            let x = cx + lato * 0.5 + if stretta { 6.0 } else { 12.0 };
            let corpo = if alta {
                32.0
            } else if stretta {
                17.0
            } else {
                20.0
            };
            let mezzo = if stretta { cy } else { cy - 8.0 };
            self.rullo(
                num,
                D2D_RECT_F {
                    left: x,
                    top: mezzo - 20.0,
                    right: q.right,
                    bottom: mezzo + 20.0,
                },
                corpo,
                S,
                Sx,
                bianco(T1),
            );
            if !stretta {
                let (ux, giro) = (x + self.largo_rullo(num, corpo, S) + 5.0, corpo * 0.16);
                self.testo(
                    c.unita,
                    D2D_RECT_F {
                        left: ux,
                        top: mezzo - 12.0 + giro,
                        right: q.right - 6.0,
                        bottom: mezzo + 12.0 + giro,
                    },
                    12.0,
                    S,
                    Sx,
                    bianco(T2),
                );
            }
            if mezzo < cy {
                let giu = mezzo + corpo * 0.62;
                let intero = if c.sotto.is_empty() {
                    String::new()
                } else {
                    tf("riparte tra {}", &[&c.sotto])
                };
                let intero = if c.coda.is_empty() {
                    intero
                } else if c.sotto.is_empty() {
                    c.coda.clone()
                } else {
                    format!("{} · {}", c.coda, c.sotto)
                };
                let corto = if c.coda.is_empty() { &c.sotto } else { &c.coda };
                let sotto = if self.car.larghezza(&intero, 11.5, M) < q.right - 8.0 - x {
                    &intero
                } else {
                    corto
                };
                self.testo(
                    sotto,
                    D2D_RECT_F {
                        left: x,
                        top: giu,
                        right: q.right - 8.0,
                        bottom: giu + 18.0,
                    },
                    11.5,
                    M,
                    Sx,
                    bianco(T2),
                );
            }
        } else {
            let (wv, wu) = (
                self.largo_rullo(num, 17.0, S),
                self.car.larghezza(c.unita, 11.0, S),
            );
            let x = cx - (wv + 4.0 + wu) * 0.5;
            self.rullo(
                num,
                r(x, q.top + 122.0, wv + 4.0, 22.0),
                17.0,
                S,
                Sx,
                bianco(T1),
            );
            self.testo(
                c.unita,
                r(x + wv + 4.0, q.top + 124.0, wu + 6.0, 20.0),
                11.0,
                S,
                Sx,
                bianco(T2),
            );
            self.testo(
                if c.coda.is_empty() { &c.sotto } else { &c.coda },
                r(q.left + 4.0, q.top + 142.0, w - 8.0, 16.0),
                11.0,
                M,
                Centro,
                bianco(T2),
            );
        }
    }

    /// Il brano in una riga, con i comandi a portata.
    fn striscia(&mut self, ok: bool, q: D2D_RECT_F, m: &MotionState, d: &AppData) {
        let me = &d.media;
        let acc = vivo(m.current_accent());
        let apre = d.config.mostra(ActiveTab::Media);
        self.tessera(
            q,
            20.0,
            if apre {
                m.hover[HitId::CasaBrano as usize]
            } else {
                0.0
            },
        );
        let cy = (q.top + q.bottom) * 0.5;
        self.disegna_copertina(r(q.left + 8.0, cy - 17.0, 34.0, 34.0), 10.0, acc);
        let comandi = q.right - 66.0;
        self.barre(comandi - 58.0, cy, 18.0, m, acc);
        let (x, fine) = (q.left + 54.0, comandi - 94.0);
        self.testo(
            &me.title,
            D2D_RECT_F {
                left: x,
                top: cy - 17.0,
                right: fine,
                bottom: cy + 1.0,
            },
            13.0,
            S,
            Sx,
            bianco(T1),
        );
        let (sotto, c) = match crate::parole::adesso(d) {
            Some(p) => (p, col(acc, 1.0)),
            None => (me.artist.as_str(), bianco(T2)),
        };
        self.testo(
            sotto,
            D2D_RECT_F {
                left: x,
                top: cy,
                right: fine,
                bottom: cy + 17.0,
            },
            11.5,
            M,
            Sx,
            c,
        );
        self.zona(
            ok && apre,
            D2D_RECT_F { right: fine, ..q },
            HitId::CasaBrano,
        );
        self.comandi(ok, comandi, cy, 36.0, 0.68, m);
    }

    fn casa_vuota(&mut self, ok: bool, q: D2D_RECT_F, m: &MotionState) {
        let hov = m.hover[HitId::ImpTutte as usize];
        let (cx, cy) = ((q.left + q.right) * 0.5, (q.top + q.bottom) * 0.5);
        self.tessera(q, 20.0, hov);
        self.icona("star", cx, cy - 22.0, 26.0, bianco(T2 + 0.3 * hov));
        self.testo(
            tr("Scegli cosa mettere qui"),
            r(q.left, cy - 2.0, q.right - q.left, 22.0),
            14.5,
            S,
            Centro,
            bianco(T1),
        );
        self.testo(
            tr("Impostazioni, Primo piano"),
            r(q.left, cy + 19.0, q.right - q.left, 18.0),
            12.0,
            M,
            Centro,
            bianco(T2),
        );
        self.zona(ok, q, HitId::ImpTutte);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(pick: Pick, value: &str) -> Card {
        Card {
            pick,
            title: "GPU",
            icon: "",
            value: value.into(),
            unit: "",
            tint: BIANCO,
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

    #[test]
    fn carte_e_porte() {
        let mut d = AppData {
            picks: vec![
                pick(Pick::Date, "27"),
                pick(Pick::GpuTemp, "62°"),
                pick(Pick::GpuLoad, "3%"),
                // No city saved: the app asks for one.
                Card {
                    ask_city: true,
                    ..pick(Pick::Weather, "")
                },
            ],
            ..Default::default()
        };
        // Temperatura e uso della GPU sono una carta sola
        assert_eq!(
            scelte(&d).iter().map(|c| c.pick).collect::<Vec<_>>(),
            [Pick::Date, Pick::GpuTemp, Pick::Weather]
        );
        assert_eq!(porta(&d, 0), None);
        assert_eq!(porta(&d, 1), Some(ActiveTab::Monitor));
        assert_eq!(
            porta(&d, 2),
            None,
            "the weather without a city goes to the settings, not to a page"
        );
        assert!(e_meteo(&d, 2) && carta(scelte(&d)[2], &d).citta);
        // Una scheda tolta non si apre da qui
        d.config.schede.sistema = false;
        assert_eq!(porta(&d, 1), None);
    }

    #[test]
    fn ogni_voce_ha_la_sua_icona() {
        let names = [
            "gpu", "gpu-load", "cpu", "cpu-load", "ram", "vram", "watts", "network", "weather",
            "date", "battery", "ai-usage",
        ];
        for p in names.map(|n| Pick::named(n).unwrap()) {
            assert!(
                crate::icone::glifo(voci::voce_di(p).icona()).is_some(),
                "{p:?}"
            );
        }
    }
}
