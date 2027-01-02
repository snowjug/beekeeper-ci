//! Contenuti del notch: lastre di vetro, simboli a tratto sottile, una sola tinta d'accento.
use beekeeper_core::panel::CityProblem;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::ID2D1GeometrySink;

use crate::animation::{
    Bolla, Come, DURATE, HitId, MotionState, POSTI, PRONTA, RIGA_ATTESA, RITAGLI, Rullo, Satellite,
    TransientHudKind, minuti,
};
use crate::appunti::Cosa;
use crate::caratteri::FISSO;
use crate::caratteri::Lato::{self, *};
use crate::eventi::Tipo;
use crate::lingua::{decimale, gradi, tf, tr};
use crate::processi::Fase;
use crate::renderer::{Renderer, pt, r};
use crate::richiesta::{BORDO, Che, Modo, PASSO_SCELTA, PULSANTE, RIGA, Richiesta, Scheda};
use crate::state::{ActiveTab, AppData};
use crate::theme::*;
use crate::voci::Pezzo;

const N: i32 = 450; // normale
pub(crate) const M: i32 = 550; // medio
pub(crate) const S: i32 = 650; // semigrassetto

pub(crate) const T1: f32 = 0.97;
pub(crate) const T2: f32 = 0.76;
pub(crate) const T3: f32 = 0.62;

/// Angoli delle lastre.
const RAGGIO: f32 = 16.0;

/// Da 0 a 1 con un rimbalzo, per le icone che saltano fuori.
fn balzo(t: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else {
        1.0 - (-9.5 * t).exp() * (15.0 * t).cos()
    }
}

/// "aspetta te · 4 min": con più agenti fermi si vede chi lo è da più tempo.
fn attesa(detto: String, l: &crate::t3::Lavoro) -> String {
    crate::t3::attesa_di(l).map_or(detto.clone(), |t| format!("{detto} · {t}"))
}

/// Da 0 a 1 in un quarto di secondo, frenando.
fn entra(t: f32) -> f32 {
    1.0 - (1.0 - (t / 0.26).clamp(0.0, 1.0)).powi(3)
}

/// Il lampo bianco sull'anteprima di una schermata nuova, la sua opacità al secondo `t`.
fn lampo(t: f32) -> f32 {
    (1.0 - t / 0.45).clamp(0.0, 1.0) * 0.85
}

/// La copertina di un brano nuovo si gira come una carta: la larghezza che mostra (di 1) al secondo `t`.
fn giro_copertina(t: f32) -> f32 {
    let g = 1.0 - (1.0 - ((t - 0.04) / 0.62).clamp(0.0, 1.0)).powi(3);
    ((1.0 - g) * std::f32::consts::PI).cos().abs().max(0.02)
}

/// Le tessere entrano una dopo l'altra: da 0 a 1 per la numero `i`.
pub(crate) fn cascata(m: &MotionState, i: usize) -> f32 {
    let p = m.rivela.pos.min(m.tab_trans_t.pos).clamp(0.0, 1.0);
    let t = ((p - 0.07 * i as f32) / 0.5).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Chi entra con la cascata sale di 6 mentre compare.
pub(crate) fn salita(t: f32) -> f32 {
    6.0 * (1.0 - t)
}

/// Una casella entra un po' più piccola; col mouse sopra cresce un filo, premuta si stringe.
fn scala_tessera(entrata: f32, sopra: f32, premuta: f32) -> f32 {
    (0.88 + 0.12 * entrata) * (1.0 + 0.012 * sopra - 0.035 * premuta)
}

/// In pausa la copertina si ritira un po'; `suona` va da 0 (ferma) a 1.
fn scala_copertina(suona: f32) -> f32 {
    0.92 + 0.08 * suona
}

/// La freccia premuta fa un saltino dalla sua parte.
fn spinta_salto(id: HitId, premuta: f32) -> f32 {
    match id {
        HitId::MediaPrev => -4.0 * premuta,
        HitId::MediaNext => 4.0 * premuta,
        _ => 0.0,
    }
}

/// Il triangolo lascia il posto alle due stanghette: (grandezza, alfa) di ognuno, con `p` da 0 (fermo) a 1.
fn forme_riproduzione(p: f32) -> [(f32, f32); 2] {
    [
        (1.0 - 0.45 * p, (1.0 - p * 1.6).max(0.0)),
        (0.55 + 0.45 * p, (p * 1.6 - 0.6).max(0.0)),
    ]
}

/// Quale disco mostrare: si danno il cambio ogni 4 secondi.
fn disco_di_turno(quanti: usize, secondi: u64) -> usize {
    (secondi / 4) as usize % quanti.max(1)
}

/// Il pieno delle barre dei programmi: il più pesante, ma per la CPU non meno del 4%.
fn pieno_barre(valori: impl Iterator<Item = f32>, ram: bool) -> f32 {
    valori.fold(if ram { 1.0 } else { 4.0 }, f32::max)
}

/// Quanto è girato l'arco di chi scarica, dalla fase dell'animazione.
fn giro_scarico(fase: f32) -> f32 {
    fase * 1.1
}

/// Il gesto del simbolo di una casella mentre cambia: (giro, grandezza). La luna entra ruotando, la campana si scuote,
/// l'occhio si abbassa, il microfono schiocca e le forbici si stringono premute.
fn gesto(id: HitId, acceso: f32, sopra: f32, premuta: f32) -> (f32, f32) {
    let a_meta = 4.0 * acceso * (1.0 - acceso);
    match id {
        HitId::ActNightLight => (-0.55 * (1.0 - acceso), 1.0 + 0.10 * a_meta),
        HitId::Silenzio => (
            (acceso * std::f32::consts::TAU * 1.5).sin() * 0.30 * (1.0 - acceso),
            1.0,
        ),
        HitId::Sveglio => (0.0, 1.0 - 0.35 * a_meta),
        HitId::CcMicToggle => (0.0, 1.0 + 0.22 * a_meta),
        HitId::ActSnip => (0.0, 1.0 + 0.10 * sopra - 0.22 * premuta),
        _ => (0.0, 1.0 + 0.08 * sopra),
    }
}

/// Il sole della luminosità: fioco sotto la metà.
fn sole(livello: f32) -> &'static str {
    if livello < 0.5 { "sun-dim" } else { "sun" }
}

/// La freccia di "azzera" gira premuta.
fn giro_annulla(premuta: f32) -> f32 {
    -2.6 * premuta
}

/// Simbolo di riserva quando la shell non ha l'icona di chi notifica.
fn simbolo_app(nome: &str) -> &'static str {
    match nome {
        "Sicurezza di Windows" | "Windows Security" => "shield-check",
        "Sistema" | "System" | "Windows Update" => "gear-six+",
        "Agente IA" | "AI agent" => "terminal-window",
        _ => "chat-circle-dots",
    }
}

pub(crate) fn gradi_gpu(d: &AppData) -> (String, [u8; 3]) {
    // As the app sends them, in the person's unit and with every sensor sample, System open or not.
    if let Some([gpu, _]) = &d.heat {
        return (gpu.value.clone(), gpu.tint);
    }
    if d.gpu.available {
        (
            format!("{}°", gradi(d.gpu.temp_c)),
            vivo(colore_temperatura(d.gpu.temp_c)),
        )
    } else {
        ("--".into(), [200, 200, 210])
    }
}

/// Senza Afterburner la temperatura non si può leggere: al suo posto il carico.
pub(crate) fn gradi_cpu(d: &AppData) -> (String, [u8; 3]) {
    if let Some([_, cpu]) = &d.heat {
        return (cpu.value.clone(), cpu.tint);
    }
    match d.cpu_temp {
        Some(t) => (format!("{}°", gradi(t)), vivo(colore_cpu(t))),
        None => (format!("{}%", d.cpu_pct), [235, 235, 245]),
    }
}

/// Il nome del file del programma, reso leggibile.
fn nome_processo(n: &str) -> String {
    match n.to_lowercase().as_str() {
        "msedgewebview2" => return "Edge WebView".into(),
        "msmpeng" => return "Antivirus".into(),
        "dwm" => return tr("Grafica di Windows").into(),
        "explorer" => return tr("Esplora risorse").into(),
        _ => {}
    }
    crate::monitors::nome_programma(n)
}

fn percento(v: f32) -> String {
    if v < 9.95 {
        decimale(format!("{v:.1}%"))
    } else {
        format!("{v:.0}%")
    }
}

fn peso(mb: f32) -> String {
    if mb >= 1000.0 {
        decimale(format!("{:.1} GB", mb / 1024.0))
    } else {
        format!("{mb:.0} MB")
    }
}

fn mmss(s: f32) -> String {
    let s = s.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

fn altoparlante(v: f32, muto: bool) -> &'static str {
    match v {
        _ if muto => "speaker-slash",
        v if v < 0.34 => "speaker-none",
        v if v < 0.67 => "speaker-low",
        _ => "speaker-high",
    }
}

fn uscita(nome: &str) -> &'static str {
    let n = nome.to_lowercase();
    if ["monitor", "odyssey", "tv", "hdmi", "display"]
        .iter()
        .any(|k| n.contains(k))
    {
        "monitor"
    } else if ["dualsense", "controller", "xbox"]
        .iter()
        .any(|k| n.contains(k))
    {
        "game-controller"
    } else if ["speaker", "altoparlant", "realtek"]
        .iter()
        .any(|k| n.contains(k))
    {
        "speaker-hifi"
    } else {
        "headphones"
    }
}

pub(crate) fn meteo(codice: i32, giorno: bool) -> (&'static str, [u8; 3]) {
    let b = [235, 240, 255];
    match codice {
        0 if giorno => ("sun", GIALLO),
        0 => ("moon-stars", [196, 220, 255]),
        1 | 2 if giorno => ("cloud-sun", b),
        1 | 2 => ("cloud-moon", b),
        45 | 48 => ("cloud-fog", b),
        51..=57 => ("cloud-rain", b),
        61..=67 | 80..=82 => ("cloud-rain", b),
        71..=77 | 85 | 86 => ("cloud-snow", b),
        95.. => ("cloud-lightning", b),
        _ => ("cloud", b),
    }
}

/// "14:00", o "2 PM" con l'orologio a 12 ore.
fn ora_intera(h: u8) -> String {
    beekeeper_core::panel::cards::hour_label(
        h,
        crate::monitors::ORE12.load(std::sync::atomic::Ordering::Relaxed),
    )
}

impl Renderer {
    // ── Mattoncini ───────────────────────────────────────────────────────────

    pub(crate) fn tessera(&self, q: D2D_RECT_F, raggio: f32, luce: f32) {
        self.pieno(q, raggio, bianco(0.075 + 0.055 * luce));
        self.filo_di_luce(q, raggio, 0.62 + 0.38 * luce);
    }

    /// Larghezza di ogni posto mentre le cifre scorrono: quello che nasce si apre, quello che sparisce si chiude.
    fn larghi_rullo(&self, t: &Rullo, corpo: f32, peso: i32) -> Vec<f32> {
        let p = t.t.pos.clamp(0.0, 1.0);
        let w = |k: Option<char>| {
            k.map_or(0.0, |k| {
                self.car.larghezza(k.encode_utf8(&mut [0; 4]), corpo, peso)
            })
        };
        t.coppie()
            .into_iter()
            .map(|(a, b)| w(a) * (1.0 - p) + w(b) * p)
            .collect()
    }

    pub(crate) fn largo_rullo(&self, t: &Rullo, corpo: f32, peso: i32) -> f32 {
        if t.t.pos > 0.998 {
            self.car.larghezza(&t.ora, corpo, peso)
        } else {
            self.larghi_rullo(t, corpo, peso).iter().sum()
        }
    }

    /// Cifre che scorrono: si muove solo quella che cambia, in su se il numero cresce e in giù se cala.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rullo(
        &self,
        t: &Rullo,
        q: D2D_RECT_F,
        corpo: f32,
        peso: i32,
        lato: Lato,
        c: D2D1_COLOR_F,
    ) {
        let p = t.t.pos;
        if p > 0.998 {
            self.testo(&t.ora, q, corpo, peso, lato, c);
            return;
        }
        let larghi = self.larghi_rullo(t, corpo, peso);
        let tot: f32 = larghi.iter().sum();
        let mut x = match lato {
            Sx => q.left,
            Centro => (q.left + q.right - tot) * 0.5,
            Dx => q.right - tot,
        };
        // Quelle grandi fanno meno strada, se no passano sopra alle scritte vicine
        let passo = (corpo * 0.95).min(13.0) * if t.giu { -1.0 } else { 1.0 };
        for ((a, b), w) in t.coppie().into_iter().zip(larghi) {
            let scrivi = |k: Option<char>, dy: f32, alfa: f32| {
                if let Some(k) = k {
                    let riq = D2D_RECT_F {
                        left: x - 6.0,
                        top: q.top + dy,
                        right: x + w + 6.0,
                        bottom: q.bottom + dy,
                    };
                    self.testo(
                        k.encode_utf8(&mut [0; 4]),
                        riq,
                        corpo,
                        peso,
                        Centro,
                        D2D1_COLOR_F {
                            a: c.a * alfa.clamp(0.0, 1.0),
                            ..c
                        },
                    );
                }
            };
            if a == b {
                scrivi(b, 0.0, 1.0);
            } else {
                scrivi(a, -passo * p, 1.0 - p * 2.1);
                scrivi(b, passo * (1.0 - p), p * 1.7 - 0.5);
            }
            x += w;
        }
    }

    /// Barre della musica, simmetriche rispetto alla linea centrale.
    pub(crate) fn barre(&self, dx: f32, cy: f32, alt: f32, m: &MotionState, c: [u8; 3]) {
        let (w, g) = (2.8, 2.4);
        for (i, v) in [2usize, 0, 4, 1, 3].into_iter().enumerate() {
            let h = (m.eq_bars[v].clamp(0.0, 1.0) * alt).max(w);
            let x = dx - (5 - i) as f32 * (w + g) + g;
            self.pieno(r(x, cy - h * 0.5, w, h), w * 0.5, col(c, 1.0));
        }
    }

    /// Cursore: una lastra di vetro che si riempie di luce, con la presa sul bordo.
    #[allow(clippy::too_many_arguments)]
    fn cursore_spesso(
        &self,
        q: D2D_RECT_F,
        v: f32,
        tiro: f32,
        gonfio: f32,
        luce: f32,
        simbolo: &str,
        testo: &str,
    ) {
        let g = gonfio.clamp(-0.2, 1.2);
        // Tirata oltre la fine si allunga di là e si assottiglia, come una gomma
        let q = D2D_RECT_F {
            left: q.left + tiro.min(0.0),
            right: q.right + tiro.max(0.0),
            top: q.top + 0.16 * tiro.abs(),
            bottom: q.bottom - 0.16 * tiro.abs(),
        };
        let q = D2D_RECT_F {
            left: q.left - 1.5 * g,
            top: q.top - 1.5 * g,
            right: q.right + 1.5 * g,
            bottom: q.bottom + 1.5 * g,
        };
        let h = q.bottom - q.top;
        self.tessera(q, RAGGIO.min(h * 0.36), luce);
        let v = v.clamp(0.0, 1.0);
        let cy = (q.top + q.bottom) * 0.5;
        // Il numero sta a destra; quando la presa gli arriva addosso passa dall'altra parte
        let (mut fine, mut chiaro) = (q.right - 16.0, 1.0);
        if v > 0.004 {
            const M: f32 = 4.0;
            let l = r(
                q.left + M,
                q.top + M,
                h - 2.0 * M + (q.right - q.left - h) * v,
                h - 2.0 * M,
            );
            let raggio = RAGGIO.min(h * 0.36) - 3.0;
            self.pieno(l, raggio, col(ACCENTO, 0.30 + 0.08 * luce));
            self.filo_di_luce(l, raggio, 0.8);
            let (pw, ph) = (3.0 + g, (h - 2.0 * M) * (0.44 + 0.12 * luce.max(g)));
            self.pieno(
                r(l.right - 7.0 - pw * 0.5, cy - ph * 0.5, pw, ph),
                pw * 0.5,
                bianco(0.92),
            );
            let presa = l.right - 7.0;
            let t = ((presa - (q.right - 58.0)) / 16.0).clamp(0.0, 1.0);
            chiaro = (2.0 * t - 1.0).abs();
            if t > 0.5 {
                fine = presa - 11.0;
            }
        }
        self.icona(simbolo, q.left + h * 0.5, cy, 13.0 + h * 0.16, bianco(0.96));
        self.testo(
            testo,
            D2D_RECT_F {
                // Room for a word, as "Unsupported"; the text ends at `fine`.
                left: fine - 96.0,
                right: fine,
                ..q
            },
            12.0,
            S,
            Dx,
            bianco(0.88 * chiaro),
        );
    }

    fn pulsante_tondo(
        &self,
        x: f32,
        y: f32,
        raggio: f32,
        hov: f32,
        pr: f32,
        fondo: D2D1_COLOR_F,
        f: impl FnOnce(&Self),
    ) {
        self.attorno(x, y, 1.0 + 0.055 * hov - 0.07 * pr, 0.0, || {
            self.cerchio(x, y, raggio, fondo);
            f(self);
        });
    }

    // ── Pillola ──────────────────────────────────────────────────────────────

    pub(crate) fn pillola(
        &mut self,
        sx: f32,
        dx: f32,
        alto: f32,
        basso: f32,
        m: &MotionState,
        d: &AppData,
    ) {
        let cy = (alto + basso) * 0.5;
        let voci = crate::voci::in_pillola(&self.car, d);
        if d.media.playing && d.config.musica_davanti {
            let lato = (basso - alto - 14.0).clamp(18.0, 34.0);
            self.disegna_copertina(
                r(sx + 8.0, cy - lato * 0.5, lato, lato),
                lato * 0.27,
                m.current_accent(),
            );
            self.barre(dx - 15.0, cy, 18.0, m, vivo(m.current_accent()));
            let x = sx + 8.0 + lato + 10.0;
            // Ora e prime voci restano in vista anche con la musica: quelle che ci stanno
            const K: f32 = 0.76;
            let col_dx = dx - 48.0;
            let mut larghe = Vec::new();
            let mut tot = 0.0;
            for p in &voci {
                let w = crate::voci::larga(&self.car, p, K);
                let con = tot + w + if larghe.is_empty() { 0.0 } else { 8.0 };
                if con > 108.0 {
                    break;
                }
                larghe.push(w);
                tot = con;
            }
            if larghe.is_empty() {
                self.rullo(
                    &m.orologio,
                    r(col_dx - 60.0, cy - 8.5, 60.0, 17.0),
                    14.0,
                    S,
                    Dx,
                    bianco(T1),
                );
            } else {
                self.rullo(
                    &m.orologio,
                    r(col_dx - 60.0, cy - 16.5, 60.0, 17.0),
                    13.0,
                    S,
                    Dx,
                    bianco(T1),
                );
                let mut xv = col_dx - tot;
                for (p, w) in voci.iter().zip(&larghe) {
                    self.voce(p, xv, cy + 8.0, K);
                    xv += w + 8.0;
                }
            }
            let wo = self.car.larghezza(&d.clock_hhmm, 13.0, S);
            self.spie(col_dx - wo - 23.0, cy - 8.0, m);
            let q = |y: f32, h: f32| D2D_RECT_F {
                left: x,
                top: y,
                right: col_dx
                    - tot.max(
                        wo + if d.in_uso.iter().any(|u| u.is_some()) {
                            26.0
                        } else {
                            0.0
                        },
                    )
                    - 12.0,
                bottom: y + h,
            };
            let titolo = [&d.media.title, &d.media.source_app]
                .into_iter()
                .find(|s| !s.is_empty());
            let sotto = [&d.media.artist, &d.media.source_app]
                .into_iter()
                .find(|s| !s.is_empty());
            self.testo(
                titolo.map_or(tr("In riproduzione"), |s| s),
                q(cy - 15.5, 16.0),
                12.5,
                S,
                Sx,
                bianco(T1),
            );
            match crate::parole::adesso(d) {
                Some(p) => self.testo(
                    p,
                    q(cy + 0.5, 14.0),
                    11.0,
                    M,
                    Sx,
                    col(vivo(m.current_accent()), 0.95),
                ),
                None => self.testo(
                    sotto.map_or("", |s| s),
                    q(cy + 0.5, 14.0),
                    11.0,
                    M,
                    Sx,
                    bianco(T2),
                ),
            }
            return;
        }
        use crate::voci::{MARGINE, STACCO, larga};
        let listening = crate::voci::ascolta_ancora(d);
        if voci.is_empty()
            && !crate::voci::con_barre(d)
            && !listening
            && d.in_uso.iter().all(|u| u.is_none())
        {
            return self.rullo(
                &m.orologio,
                r(sx, alto, dx - sx, basso - alto),
                15.0,
                S,
                Centro,
                bianco(T1),
            );
        }
        self.rullo(
            &m.orologio,
            r(sx + MARGINE, alto, 80.0, basso - alto),
            15.0,
            S,
            Sx,
            bianco(T1),
        );
        let mut x = sx + MARGINE + self.car.larghezza(&d.clock_hhmm, 15.0, S);
        for (i, p) in voci.iter().enumerate() {
            x += STACCO;
            if i == 0 {
                self.pieno(r(x, cy - 7.5, 1.0, 15.0), 0.5, bianco(0.22));
                x += STACCO;
            }
            self.voce(p, x, cy, 1.0);
            x += larga(&self.car, p, 1.0);
        }
        self.spie(x + 11.0, cy, m);
        if crate::voci::con_barre(d) {
            self.barre(dx - 15.0, cy, 15.0, m, vivo(m.current_accent()));
        }
        if listening {
            // Still listening for what comes next: a small wave that moves with his voice
            for (i, x) in [dx - 22.0, dx - 16.0, dx - 10.0].into_iter().enumerate() {
                let h = 4.0 + 10.0 * m.onde_voce[i + 1].clamp(0.0, 1.0);
                self.pieno(r(x - 1.5, cy - h * 0.5, 3.0, h), 1.5, bianco(0.92));
            }
        }
    }

    /// Una delle voci in primo piano, un pezzo dopo l'altro.
    fn voce(&self, pezzi: &[Pezzo], x: f32, cy: f32, k: f32) {
        let mut x = x;
        for (i, p) in pezzi.iter().enumerate() {
            let p = Pezzo {
                corpo: p.corpo * k,
                ..p.clone()
            };
            x += if i > 0 { p.prima * k } else { 0.0 };
            let w = p.larghezza(&self.car);
            match &p.cosa {
                crate::voci::Cosa::Icona(n) => {
                    self.icona(n, x + w * 0.5, cy, p.corpo, col(p.tinta, p.alfa))
                }
                // Le sigle piccole poggiano sulla riga dei numeri
                crate::voci::Cosa::Testo(t) => {
                    let giu = if p.corpo < 11.0 * k { 0.6 } else { 0.0 };
                    self.testo(
                        t,
                        r(x, cy - 12.0 + giu, w + 20.0, 24.0),
                        p.corpo,
                        S,
                        Sx,
                        col(p.tinta, p.alfa),
                    );
                }
                crate::voci::Cosa::Anello(q, sett) => {
                    for ((raggio, spesso), q) in
                        crate::voci::cerchi(w).into_iter().zip([Some(*q), *sett])
                    {
                        let Some(q) = q else { continue };
                        self.arco(x + w * 0.5, cy, raggio, 1.0, spesso, bianco(0.17));
                        crate::voci::sfumato(q, 1.0, |da, a, c| {
                            self.arco_da(x + w * 0.5, cy, raggio, da, a, spesso, col(c, 1.0))
                        });
                    }
                }
            }
            x += w;
        }
    }

    /// "GPU 52°": sigla piccola e numero grande, colorato secondo il calore. Restituisce dove finisce.
    fn calore(
        &self,
        x: f32,
        cy: f32,
        corpo: f32,
        sigla: &str,
        (testo, c): (String, [u8; 3]),
    ) -> f32 {
        let p = corpo * 0.70;
        self.testo(sigla, r(x, cy - 11.4, 60.0, 24.0), p, S, Sx, bianco(T2));
        let x = x + self.car.larghezza(sigla, p, S) + corpo * 0.28;
        self.testo(
            &testo,
            r(x, cy - 12.0, 60.0, 24.0),
            corpo,
            S,
            Sx,
            col(c, 1.0),
        );
        x + self.car.larghezza(&testo, corpo, S)
    }

    /// Puntini come su macOS: arancione se un'app ascolta il microfono, verde se usa la webcam.
    fn spie(&self, x: f32, cy: f32, m: &MotionState) {
        let mut x = x;
        for (s, c) in m.spie.iter().zip([ARANCIO, VERDE]) {
            let v = s.pos.max(0.0);
            if v > 0.01 {
                self.cerchio(x, cy, 5.6 * v, col(c, 0.22));
                self.cerchio(x, cy, 3.2 * v, col(c, 1.0));
                x += 11.0 * v.min(1.0);
            }
        }
    }

    /// Il numerino in alto a destra di una bolla.
    fn numerino(&self, x: f32, y: f32, raggio: f32, quanto: &str, c: [u8; 3]) {
        let (bx, by) = (x + raggio * 0.60, y - raggio * 0.56);
        self.cerchio(bx, by, 7.5, col(c, 1.0));
        self.testo(
            quanto,
            r(bx - 12.0, by - 8.0, 24.0, 16.0),
            9.5,
            700,
            Centro,
            inchiostro(0.95),
        );
    }

    pub(crate) fn satellite(
        &mut self,
        b: &Bolla,
        x: f32,
        y: f32,
        raggio: f32,
        m: &MotionState,
        d: &AppData,
    ) {
        match &b.cosa {
            Satellite::Timer => {
                let q = d.timer.remaining_secs as f32 / d.timer.total_secs.max(1) as f32;
                self.arco(x, y, raggio - 5.0, 1.0, 2.2, bianco(0.16));
                self.arco(x, y, raggio - 5.0, q, 2.2, col(ACCENTO, 1.0));
                let min = d.timer.remaining_secs.div_ceil(60);
                let (quanto, corpo) = if min > 99 {
                    (format!("{}h", (min + 30) / 60), 11.0)
                } else {
                    (min.to_string(), 11.5)
                };
                self.testo(
                    &quanto,
                    r(x - 20.0, y - 10.0, 40.0, 20.0),
                    corpo,
                    S,
                    Centro,
                    bianco(T1),
                );
            }
            Satellite::Scarichi => {
                self.arco(x, y, raggio - 4.0, 1.0, 2.4, col(ACCENTO, 0.22));
                self.attorno(x, y, 1.0, giro_scarico(m.phase), || {
                    self.arco(x, y, raggio - 4.0, 0.28, 2.4, col(ACCENTO, 1.0))
                });
                self.icona("arrow-down!", x, y, raggio * 0.92, bianco(T1));
                if d.scarichi.len() > 1 {
                    self.numerino(x, y, raggio, &d.scarichi.len().to_string(), ACCENTO);
                }
            }
            Satellite::T3(thread) => {
                let Some((l, come)) = &b.agente else { return };
                let c = match come {
                    Come::Aspetta => ARANCIO,
                    Come::Lavora => ACCENTO,
                    Come::Finito => VERDE,
                    Come::Errore => ROSSO,
                };
                match come {
                    Come::Aspetta => {
                        // Respira finché non si risponde
                        let p = 0.5 + 0.5 * (m.phase * 1.4).sin();
                        self.cerchio(x, y, raggio - 1.5, col(c, 0.16 + 0.20 * p));
                        self.arco(x, y, raggio - 3.5, 1.0, 2.6, col(c, 0.65 + 0.35 * p));
                        // Sull'ambra un logo arancione non si leggerebbe
                        self.cerchio(x, y, raggio - 5.0, inchiostro(0.62));
                    }
                    Come::Lavora => {
                        self.arco(x, y, raggio - 4.0, 1.0, 2.4, col(c, 0.22));
                        self.attorno(x, y, 1.0, m.phase * 1.1, || {
                            self.arco(x, y, raggio - 4.0, 0.28, 2.4, col(c, 1.0))
                        });
                    }
                    // Fermo: ha finito, e resta lì finché non lo si guarda
                    Come::Finito | Come::Errore => {}
                }
                let lato = raggio
                    * if matches!(come, Come::Finito | Come::Errore) {
                        1.12
                    } else {
                        0.98
                    };
                let (chiave, segno) = crate::t3::figura_di(&l.chi, thread);
                self.icona_app(
                    &chiave,
                    r(x - lato * 0.5, y - lato * 0.5, lato, lato),
                    c,
                    segno,
                );
                match come {
                    Come::Aspetta => self.numerino(x, y, raggio, "?", c),
                    Come::Finito | Come::Errore => {
                        // A tick or a cross, so that done and failed are not told apart by colour alone
                        let (bx, by) = (x + raggio * 0.58, y - raggio * 0.54);
                        let segno = if *come == Come::Finito {
                            "check!"
                        } else {
                            "x!"
                        };
                        self.cerchio(bx, by, 7.4, inchiostro(0.55));
                        self.cerchio(bx, by, 5.6, col(c, 1.0));
                        self.icona(segno, bx, by, 8.0, inchiostro(0.95));
                    }
                    Come::Lavora => {}
                }
            }
            Satellite::Altri(n) => self.testo(
                &format!("+{n}"),
                r(x - 20.0, y - 10.0, 40.0, 20.0),
                12.5,
                S,
                Centro,
                bianco(T1),
            ),
            Satellite::File => {
                self.icona("tray", x, y, raggio * 1.05, bianco(T1));
                self.numerino(x, y, raggio, &d.ripiano.len().to_string(), ACCENTO);
            }
            Satellite::Notifiche => {
                let mut nuove = crate::t3::da_leggere(d);
                let Some(a) = nuove.next() else { return };
                let n = nuove.count() + 1;
                let l = raggio * 1.24;
                self.icona_app(
                    &a.app_id,
                    r(x - l * 0.5, y - l * 0.5, l, l),
                    a.app_accent_rgb,
                    simbolo_app(&a.app_name),
                );
                if n > 1 {
                    self.numerino(
                        x,
                        y,
                        raggio,
                        &if n > 9 { "9+".into() } else { n.to_string() },
                        ACCENTO,
                    );
                }
            }
        }
    }

    /// Al posto della pillola mentre il mouse è su una bolla: di cosa si tratta e cosa succede con un clic.
    pub(crate) fn sbircia(&self, b: &Bolla, sx: f32, dx: f32, alto: f32, basso: f32, d: &AppData) {
        let (mut titolo, dopo) = match &b.cosa {
            Satellite::T3(_) => {
                let Some((l, come)) = &b.agente else { return };
                let dopo = match come {
                    Come::Aspetta => attesa(tr("aspetta te").into(), l),
                    Come::Lavora => crate::t3::durata(crate::t3::adesso() - l.inizio),
                    Come::Finito => tr("ha finito").into(),
                    Come::Errore => tr("errore").into(),
                };
                (l.titolo.to_string(), dopo)
            }
            Satellite::Altri(n) => (tf("Altre {} cose in corso", &[n]), String::new()),
            Satellite::Timer => (
                if d.timer.etichetta.is_empty() {
                    "Timer".to_string()
                } else {
                    d.timer.etichetta.clone()
                },
                crate::monitors::timer::orologio(d.timer.remaining_secs),
            ),
            Satellite::Scarichi => match d.scarichi.as_slice() {
                [] => return,
                [s] => (
                    if s.nome.is_empty() {
                        tr("Download in corso").to_string()
                    } else {
                        s.nome.clone()
                    },
                    s.come_va(),
                ),
                v => (tf("{} download in corso", &[&v.len()]), String::new()),
            },
            Satellite::File => (
                if d.ripiano.len() == 1 {
                    d.ripiano[0].nome.clone()
                } else {
                    tf("{} file sul ripiano", &[&d.ripiano.len()])
                },
                String::new(),
            ),
            Satellite::Notifiche => (non_lette(d), String::new()),
        };
        let agente = b
            .agente
            .as_ref()
            .filter(|_| matches!(b.cosa, Satellite::T3(_)));
        if self.car.larghezza(&titolo, 13.0, S) > dx - sx - 33.0
            && agente.is_some_and(|a| crate::attese::e_di_qui(&a.0.thread))
        {
            titolo = crate::attese::in_breve(&titolo).to_string();
        }
        let mut w = if dopo.is_empty() {
            0.0
        } else {
            self.car.larghezza(&dopo, 12.0, S) + 12.0
        };
        // Come sta lo dice già la bolla: se manca lo spazio, conta di più il nome
        let detto = agente.is_some_and(|a| a.1 != Come::Lavora);
        let stretto = |w: f32| detto && self.car.larghezza(&titolo, 13.0, S) > dx - sx - 33.0 - w;
        let mut dopo = dopo;
        if stretto(w) {
            // Da quanto aspetta la bolla non lo dice: quello si tiene, se ci sta
            dopo = agente
                .and_then(|a| crate::t3::attesa_di(&a.0))
                .unwrap_or_default();
            w = if dopo.is_empty() {
                0.0
            } else {
                self.car.larghezza(&dopo, 12.0, S) + 12.0
            };
        }
        self.testo(
            &titolo,
            D2D_RECT_F {
                left: sx + 17.0,
                top: alto,
                right: dx - 16.0 - w,
                bottom: basso,
            },
            13.0,
            S,
            Sx,
            bianco(T1),
        );
        self.testo(
            &dopo,
            D2D_RECT_F {
                left: dx - 16.0 - w,
                top: alto,
                right: dx - 16.0,
                bottom: basso,
            },
            12.0,
            S,
            Dx,
            bianco(T2),
        );
    }

    // ── Avvisi brevi ─────────────────────────────────────────────────────────

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn avviso(
        &mut self,
        sx: f32,
        dx: f32,
        alto: f32,
        basso: f32,
        ok: bool,
        m: &MotionState,
        d: &AppData,
    ) {
        let cy = (alto + basso) * 0.5;
        let h = basso - alto;
        let livello = |se: &Self, simbolo: &str, v: f32, tinta: [u8; 3], testo: String| {
            se.icona(simbolo, sx + 24.0, cy, 18.0, bianco(T1));
            let (x0, x1) = (sx + 44.0, dx - 56.0);
            se.pieno(r(x0, cy - 4.0, x1 - x0, 8.0), 4.0, bianco(0.18));
            if v > 0.003 {
                se.pieno(
                    r(x0, cy - 4.0, 8.0 + (x1 - x0 - 8.0) * v, 8.0),
                    4.0,
                    col(tinta, 1.0),
                );
            }
            se.testo(&testo, r(dx - 62.0, alto, 46.0, h), 12.5, S, Dx, bianco(T1));
        };
        match m.hud_visto {
            TransientHudKind::Notification => {
                let Some(n) = m.popup_notif.clone() else {
                    return;
                };
                self.zona(
                    ok,
                    r(sx - 2.0, 0.0, dx - sx + 4.0, basso + 4.0),
                    HitId::NotifPopupOpen,
                );
                // L'icona salta fuori, poi arriva il testo
                let t = m.hud_eta;
                let k = balzo(t - 0.06).max(0.01);
                self.attorno(sx + 36.0, cy, k, 0.0, || {
                    self.icona_app(
                        &n.app_id,
                        r(sx + 15.0, cy - 21.0, 42.0, 42.0),
                        n.app_accent_rgb,
                        simbolo_app(&n.app_name),
                    );
                });
                if m.raffica > 1 {
                    let k = balzo(t - 0.18);
                    self.cerchio(sx + 55.0, cy - 18.0, 8.5 * k, col(ACCENTO, 1.0));
                    if k > 0.6 {
                        self.testo(
                            &m.raffica.min(99).to_string(),
                            r(sx + 41.0, cy - 26.0, 28.0, 16.0),
                            10.0,
                            700,
                            Centro,
                            inchiostro(0.95),
                        );
                    }
                }
                let tutto = self.alfa;
                let e = entra(t - 0.10);
                self.alfa = tutto * e;
                let hov = m.hover[HitId::NotifPopupDismiss as usize]
                    .max(m.hover[HitId::NotifPopupOpen as usize]);
                let x = sx + 69.0 + 14.0 * (1.0 - e);
                let titolo = if n.title.is_empty() {
                    &n.app_name
                } else {
                    &n.title
                };
                self.testo(
                    titolo,
                    D2D_RECT_F {
                        left: x,
                        top: cy - 25.0,
                        right: dx - 62.0,
                        bottom: cy - 7.0,
                    },
                    13.5,
                    S,
                    Sx,
                    bianco(T1),
                );
                let e = entra(t - 0.17);
                self.alfa = tutto * e;
                let x = sx + 69.0 + 14.0 * (1.0 - e);
                let corpo = if n.body.is_empty() {
                    &n.app_name
                } else {
                    &n.body
                };
                self.testo_in(
                    corpo,
                    D2D_RECT_F {
                        left: x,
                        top: cy - 7.0,
                        right: dx - 20.0,
                        bottom: cy + 26.0,
                    },
                    12.5,
                    N,
                    Sx,
                    true,
                    bianco(0.74),
                );
                self.alfa = tutto;
                let (bx, by) = (dx - 26.0, cy - 16.0);
                self.testo(
                    &n.time_hhmm,
                    D2D_RECT_F {
                        left: dx - 70.0,
                        top: cy - 25.0,
                        right: dx - 18.0,
                        bottom: cy - 7.0,
                    },
                    11.0,
                    M,
                    Dx,
                    bianco(T3 * (1.0 - hov)),
                );
                self.icona("x-circle", bx, by, 18.0, bianco(0.72 * hov));
                self.zona(
                    ok,
                    r(bx - 13.0, by - 13.0, 26.0, 26.0),
                    HitId::NotifPopupDismiss,
                );
            }
            TransientHudKind::Volume | TransientHudKind::None => {
                let v = m.vol_bar.pos.clamp(0.0, 1.0);
                let muto = d.audio.muted || v <= 0.005;
                let n = if muto {
                    0
                } else {
                    (d.audio.volume * 100.0).round() as i32
                };
                livello(
                    self,
                    altoparlante(v, muto),
                    v,
                    [255, 255, 255],
                    format!("{n}%"),
                );
            }
            TransientHudKind::Brightness => {
                let v = m.bright_bar.pos.clamp(0.0, 1.0);
                livello(
                    self,
                    "sun",
                    v,
                    [255, 255, 255],
                    format!("{}%", (v * 100.0).round() as i32),
                );
            }
            TransientHudKind::Evento => self.evento(sx, dx, alto, basso, ok, m, d),
            TransientHudKind::Toast => {
                self.icona("check-circle", sx + 24.0, cy, 18.0, col(VERDE, 1.0));
                self.testo(
                    &d.action_toast,
                    D2D_RECT_F {
                        left: sx + 42.0,
                        top: alto,
                        right: dx - 18.0,
                        bottom: basso,
                    },
                    12.5,
                    M,
                    Sx,
                    bianco(T1),
                );
            }
            TransientHudKind::TimerDone => {
                let p = (m.phase * 3.2).sin() * 0.06 + 1.0;
                self.attorno(sx + 24.0, cy, p, m.bell_swing_angle(), || {
                    self.icona("timer", sx + 24.0, cy, 18.0, col(ACCENTO, 1.0))
                });
                let e = &d.timer.etichetta;
                let detto = if e.is_empty() {
                    tr("Timer terminato").to_string()
                } else {
                    tf("{} · tempo scaduto", &[e])
                };
                self.testo(
                    &detto,
                    D2D_RECT_F {
                        left: sx + 42.0,
                        top: alto,
                        right: dx - 18.0,
                        bottom: basso,
                    },
                    13.0,
                    S,
                    Sx,
                    bianco(T1),
                );
            }
        }
    }

    /// Sotto la pillola, che resta com'è: chi aspetta una risposta. Una riga ciascuno, e ogni riga porta al suo.
    pub(crate) fn richieste(
        &mut self,
        sx: f32,
        dx: f32,
        alto: f32,
        basso: f32,
        ok: bool,
        m: &MotionState,
    ) {
        let tutto = self.alfa;
        let alta = RIGA_ATTESA;
        // Mentre il vetro si apre o si chiude, una riga si vede solo quando c'è già dentro
        let dentro = |y: f32| ((basso - y - alta + 14.0) / 10.0).clamp(0.0, 1.0);
        let in_vista = m.attese_in_vista();
        for (i, a) in m.attese.iter().take(in_vista).enumerate() {
            let (l, id) = (&a.lavoro, HitId::ATTESA[i]);
            let y = alto + a.y.pos;
            let cy = y + alta * 0.5 - 1.5;
            self.zona(ok, r(sx, y, dx - sx, alta), id);
            let (hov, t) = (m.hover[id as usize], a.eta);
            self.alfa = tutto * dentro(y);
            if hov > 0.01 {
                self.pieno(
                    r(sx + 7.0, y + 3.0, dx - sx - 14.0, alta - 7.0),
                    13.0,
                    bianco(0.09 * hov),
                );
            }
            self.pieno(r(sx + 17.0, y, dx - sx - 34.0, 1.0), 0.5, bianco(0.12));
            let (lato, ix) = (21.0, sx + 28.0);
            self.attorno(ix, cy, balzo(t - 0.10).max(0.01), 0.0, || {
                let (chiave, segno) = crate::t3::figura_di(&l.chi, &l.thread);
                self.icona_app(
                    &chiave,
                    r(ix - lato * 0.5, cy - lato * 0.5, lato, lato),
                    ACCENTO,
                    segno,
                );
            });
            let e = entra(t - 0.14);
            self.alfa *= e;
            let dopo = match &a.scheda {
                Some((r, _)) => format!(
                    "{} {}",
                    if l.chi.is_empty() {
                        tr("L'agente")
                    } else {
                        &l.chi
                    },
                    r.cosa()
                ),
                None if l.chi.is_empty() => attesa(tr("aspetta te").into(), l),
                None => attesa(tf("{} aspetta te", &[&l.chi]), l),
            };
            let w = self.car.larghezza(&dopo, 12.0, S);
            let x = sx + 47.0 + 12.0 * (1.0 - e);
            // Col mouse sopra una freccia dice che di lì si va
            let fine = dx - 18.0 - 13.0 * hov;
            self.testo(
                crate::t3::in_riga(l),
                D2D_RECT_F {
                    left: x,
                    top: cy - 12.0,
                    right: fine - w - 11.0,
                    bottom: cy + 12.0,
                },
                13.0,
                S,
                Sx,
                bianco(T1),
            );
            self.testo(
                &dopo,
                D2D_RECT_F {
                    left: fine - w - 4.0,
                    top: cy - 12.0,
                    right: fine,
                    bottom: cy + 12.0,
                },
                12.0,
                S,
                Dx,
                col(ARANCIO, 0.88 + 0.12 * hov),
            );
            self.icona("caret-right!", dx - 21.0, cy, 11.0, col(ARANCIO, hov));
            if let Some((r, s)) = &a.scheda {
                self.alfa = tutto * e;
                self.richiesta(sx, dx, y + alta - 1.0, basso, ok, r, s, a.pronta, id, m);
            }
        }
        if m.attese.len() > in_vista {
            let y = alto + m.attese[in_vista].y.pos;
            self.zona(ok, r(sx, y, dx - sx, alta), HitId::AttesaAltri);
            self.alfa = tutto * dentro(y);
            self.pieno(r(sx + 17.0, y, dx - sx - 34.0, 1.0), 0.5, bianco(0.12));
            let t = tf("Altri {} aspettano te", &[&(m.attese.len() - in_vista)]);
            self.testo(
                &t,
                r(sx + 18.0, y, dx - sx - 36.0, alta - 3.0),
                12.0,
                S,
                Centro,
                col(ARANCIO, 0.88 + 0.12 * m.hover[HitId::AttesaAltri as usize]),
            );
        }
        self.alfa = tutto;
    }

    /// Cosa chiede, parola per parola, e i pulsanti per rispondere.
    #[allow(clippy::too_many_arguments)]
    fn richiesta(
        &mut self,
        sx: f32,
        dx: f32,
        y: f32,
        basso: f32,
        ok: bool,
        q: &Richiesta,
        s: &Scheda,
        eta: f32,
        riga: HitId,
        m: &MotionState,
    ) {
        let base = self.alfa;
        // Il vetro si sta ancora aprendo: si vede solo quello che c'è già dentro
        let dentro = |giu: f32| ((basso - giu + 8.0) / 10.0).clamp(0.0, 1.0);
        let domanda = q.che == Che::Domanda;
        let (x0, x1) = (sx + 14.0, dx - 14.0);
        let testo = s.righe.len() as f32 * RIGA + 2.0 * BORDO;
        self.alfa = base * dentro(y + testo * 0.5);
        if !domanda {
            self.pieno(r(x0, y, x1 - x0, testo), 11.0, rgba(8, 10, 22, 0.34));
        }
        for (i, t) in s.righe.iter().enumerate() {
            let ry = y + BORDO + i as f32 * RIGA;
            self.alfa = base * dentro(ry + RIGA);
            let (corpo, peso, c) = if domanda {
                (13.0, M, bianco(T1))
            } else {
                (
                    11.5,
                    FISSO,
                    bianco(if q.che == Che::File && i > 0 && i + 1 == s.righe.len() {
                        0.66
                    } else {
                        0.94
                    }),
                )
            };
            self.testo(
                t,
                D2D_RECT_F {
                    left: x0 + if domanda { 4.0 } else { 11.0 },
                    top: ry,
                    right: x1,
                    bottom: ry + RIGA,
                },
                corpo,
                peso,
                Sx,
                c,
            );
        }
        if s.modo == Modo::Guarda {
            self.zona(ok, r(sx, y, dx - sx, s.alta), riga);
            self.alfa = base;
            return;
        }
        // Finché non si possono premere si vedono appena
        let accesi = 0.35 + 0.65 * ((eta - PRONTA + 0.2) / 0.2).clamp(0.0, 1.0);
        let premibili = ok && eta >= PRONTA;
        let tasto = |se: &mut Self, b: D2D_RECT_F, t: &str, tinta: Option<[u8; 3]>, id: HitId| {
            let (h, p) = (m.hover[id as usize], m.press[id as usize]);
            se.zona(premibili, b, id);
            se.alfa = base * dentro(b.bottom) * accesi;
            let raggio = (b.bottom - b.top) * 0.5;
            se.attorno(
                (b.left + b.right) * 0.5,
                (b.top + b.bottom) * 0.5,
                1.0 + 0.008 * h - 0.03 * p,
                0.0,
                || {
                    match tinta {
                        Some(c) => se.pieno(b, raggio, col(c, 0.80 + 0.20 * h)),
                        None => se.tessera(b, raggio, h),
                    }
                    let c = if tinta.is_some() {
                        inchiostro(0.95)
                    } else {
                        bianco(T1)
                    };
                    se.testo(
                        t,
                        D2D_RECT_F {
                            left: b.left + 12.0,
                            right: b.right - 12.0,
                            ..b
                        },
                        12.5,
                        S,
                        Centro,
                        c,
                    );
                },
            );
        };
        let mut yb = y + testo;
        if s.modo == Modo::Scegli {
            yb += 2.0;
            for (t, id) in q.scelte.iter().zip(HitId::SCELTA) {
                tasto(self, r(x0, yb, x1 - x0, PASSO_SCELTA - 4.0), t, None, id);
                yb += PASSO_SCELTA;
            }
        } else {
            yb += 8.0;
            let (t, tinta, id) = if s.modo == Modo::Consenti {
                (tr("Consenti"), Some(VERDE), HitId::RispSi)
            } else if q.intera {
                (tr("Rispondi nella chat"), None, HitId::RispVai)
            } else {
                (tr("Leggi tutto nella chat"), None, HitId::RispVai)
            };
            if q.id_no.is_some() {
                let w = (x1 - x0 - 8.0) * 0.5;
                tasto(
                    self,
                    r(x0, yb, w, PULSANTE),
                    tr("Nega"),
                    None,
                    HitId::RispNo,
                );
                tasto(self, r(x0 + w + 8.0, yb, w, PULSANTE), t, tinta, id);
            } else {
                tasto(self, r(x0, yb, x1 - x0, PULSANTE), t, tinta, id);
            }
        }
        self.alfa = base;
    }

    /// The tick, cross or question mark on an agent's logo, popping as `k` grows.
    fn segno_agente(&self, ix: f32, cy: f32, segno: &str, k: f32, tinta: [u8; 3]) {
        let (bx, by) = (ix + 13.0, cy + 12.0);
        self.cerchio(bx, by, 9.0 * k, col(tinta, 1.0));
        self.attorno(bx, by, k.max(0.01), 0.0, || {
            self.icona(segno, bx, by, 11.0, inchiostro(0.95))
        });
    }

    /// Attività dal vivo: ogni icona ha il suo piccolo gesto.
    #[allow(clippy::too_many_arguments)]
    fn evento(
        &mut self,
        sx: f32,
        dx: f32,
        alto: f32,
        basso: f32,
        ok: bool,
        m: &MotionState,
        d: &AppData,
    ) {
        let Some(ev) = m.evento.clone() else { return };
        let (cy, t) = ((alto + basso) * 0.5, m.hud_eta);
        self.zona(
            ok,
            r(sx - 2.0, 0.0, dx - sx + 4.0, basso + 4.0),
            HitId::Avviso,
        );
        let tinta = ev.tinta().unwrap_or(m.current_accent());
        let breve = ev.tipo.breve();
        let raggio = if breve { 11.0 } else { 18.0 };
        let ix = sx + if breve { 23.0 } else { 29.0 };
        let salto = balzo(t - 0.05);
        let tutto = self.alfa;

        let tondo = |se: &Self, simbolo: &str, angolo: f32, dy: f32, k: f32| {
            // Una lente di vetro appena tinta, con il simbolo nel suo colore
            let l = raggio * salto.max(0.0);
            if l > 1.0 {
                let q = r(ix - l, cy - l, 2.0 * l, 2.0 * l);
                se.pieno(q, l, col(tinta, 0.20));
                se.filo_di_luce(q, l, 0.9);
            }
            let c = col(vivo(tinta), 1.0);
            se.attorno(ix, cy, (salto * k).max(0.01), angolo, || {
                se.icona(
                    simbolo,
                    ix,
                    cy + dy,
                    raggio * if breve { 1.2 } else { 1.16 },
                    c,
                )
            });
        };
        // Onde che si allargano dall'icona
        if matches!(
            ev.tipo,
            Tipo::Audio | Tipo::Controller | Tipo::UsaMic | Tipo::UsaCam
        ) {
            for ritardo in [0.18, 0.46] {
                let p = ((t - ritardo) / 0.75).clamp(0.0, 1.0);
                if p > 0.0 && p < 1.0 {
                    self.arco(
                        ix,
                        cy,
                        raggio + 9.0 * p,
                        1.0,
                        1.6,
                        col(tinta, 0.55 * (1.0 - p)),
                    );
                }
            }
        }
        let scossa = |forza: f32| {
            ((t - 0.10).max(0.0) * 30.0).sin() * forza * (-(t - 0.10).max(0.0) * 5.0).exp()
        };
        match ev.tipo {
            Tipo::Brano => {
                let sx = giro_copertina(t);
                let l = 38.0 * (0.82 + 0.18 * salto);
                self.disegna_copertina(
                    r(ix - l * 0.5 * sx, cy - l * 0.5, l * sx, l),
                    l * 0.25 * sx,
                    tinta,
                );
                self.barre(dx - 18.0, cy, 20.0, m, vivo(tinta));
            }
            Tipo::Audio => tondo(self, uscita(&ev.titolo), scossa(0.22), 0.0, 1.0),
            Tipo::Controller => tondo(self, "game-controller", scossa(0.45), 0.0, 1.0),
            Tipo::ControllerVia => tondo(self, "game-controller", 0.0, 0.0, 1.0),
            Tipo::Disco | Tipo::DiscoVia => {
                // Si infila, oppure sfila verso l'alto
                let p = 1.0 - entra(t - 0.12);
                let dy = if ev.tipo == Tipo::Disco {
                    -9.0 * p
                } else {
                    5.0 * p
                };
                tondo(
                    self,
                    if ev.tipo == Tipo::Disco {
                        "hard-drive"
                    } else {
                        "eject"
                    },
                    0.0,
                    dy,
                    1.0,
                );
            }
            Tipo::Scaricato => {
                // L'anello si chiude, la freccia scende e diventa una spunta
                let fatto = entra(t - 0.62);
                self.cerchio(ix, cy, raggio * salto, col(tinta, 0.22));
                self.arco(
                    ix,
                    cy,
                    raggio - 1.5,
                    ((t - 0.08) / 0.55).clamp(0.0, 1.0),
                    2.6,
                    col(tinta, 1.0 - fatto),
                );
                if fatto < 0.99 {
                    let dy = 2.0 * ((t * 9.0).sin()) + 7.0 * fatto;
                    self.icona(
                        "arrow-down!",
                        ix,
                        cy + dy,
                        raggio * 0.95,
                        bianco(1.0 - fatto),
                    );
                }
                if fatto > 0.0 {
                    let k = balzo(t - 0.62);
                    self.cerchio(ix, cy, raggio * k, col(VERDE, 1.0));
                    self.attorno(ix, cy, k.max(0.01), 0.0, || {
                        self.icona("check!", ix, cy, raggio * 1.05, inchiostro(0.95))
                    });
                }
            }
            Tipo::MicAcceso => tondo(self, "microphone", 0.0, 0.0, 1.0),
            Tipo::MicSpento => tondo(self, "microphone-slash", scossa(0.5), 0.0, 1.0),
            Tipo::Maiusc => tondo(
                self,
                "arrow-fat-line-up+",
                0.0,
                4.0 * (1.0 - balzo(t - 0.10)),
                1.0,
            ),
            Tipo::MaiuscVia => tondo(self, "arrow-fat-line-up", 0.0, 0.0, 1.0),
            Tipo::Sblocco => {
                let aperto = t > 0.42;
                let k = if aperto {
                    0.8 + 0.2 * balzo(t - 0.42)
                } else {
                    1.0
                };
                tondo(
                    self,
                    if aperto { "lock-open" } else { "lock" },
                    if aperto { 0.0 } else { scossa(0.25) },
                    0.0,
                    k,
                );
            }
            Tipo::UsaMic => tondo(self, "microphone", 0.0, 0.0, 1.0),
            Tipo::UsaCam => tondo(self, "video-camera", 0.0, 0.0, 1.0),
            Tipo::T3Finito | Tipo::T3Errore | Tipo::T3Aspetta => {
                let l = 36.0;
                // The app's own drop-down says whose it is
                let (chiave, disegno) = match &ev.altro {
                    Some(a) if !a.app.is_empty() => (a.app.clone(), "robot"),
                    _ => crate::t3::figura(d, &ev.apri),
                };
                self.attorno(ix, cy, salto.max(0.01), 0.0, || {
                    self.icona_app(
                        &chiave,
                        r(ix - l * 0.5, cy - l * 0.5, l, l),
                        ACCENTO,
                        disegno,
                    );
                });
                let segno = match ev.tipo {
                    Tipo::T3Finito => "check!",
                    Tipo::T3Errore => "x!",
                    _ => "question-mark!",
                };
                self.segno_agente(ix, cy, segno, balzo(t - 0.34), tinta);
            }
            // Beekeeper: the app's own drop-downs may carry a thumbnail too
            Tipo::Schermata | Tipo::Avviso if ev.mini.is_some() => {
                if let Some((id, mini)) = &ev.mini {
                    // L'anteprima si posa, con un lampo che svanisce
                    let q = r(sx + 10.0, cy - 18.0, 52.0, 36.0);
                    let cx = sx + 36.0;
                    self.attorno(cx, cy, (0.7 + 0.3 * salto).max(0.01), 0.0, || {
                        self.miniatura(*id, mini, q, 10.0);
                        self.pieno(q, 10.0, bianco(lampo(t)));
                        self.filo_di_luce(q, 10.0, 1.0);
                    });
                }
            }
            Tipo::Schermata => tondo(self, "frame-corners", 0.0, 0.0, 1.0),
            Tipo::Testo => tondo(self, "text-aa", 0.0, 0.0, 1.0),
            Tipo::TestoNo => tondo(self, "text-aa", scossa(0.3), 0.0, 1.0),
            Tipo::Partita => tondo(self, "game-controller", scossa(0.45), 0.0, 1.0),
            Tipo::Quota => tondo(self, "robot", scossa(0.3), 0.0, 1.0),
            Tipo::Aggiorna => tondo(
                self,
                "download-simple",
                0.0,
                -8.0 * (1.0 - balzo(t - 0.12)),
                1.0,
            ),
            Tipo::Aggiornato => tondo(self, "check!", 0.0, 0.0, 1.0),
            Tipo::InCarica => tondo(self, "battery-charging", 0.0, 0.0, 1.0),
            Tipo::Staccata => tondo(self, "battery-medium", 0.0, 0.0, 1.0),
            Tipo::Scarica => tondo(self, "battery-low", scossa(0.3), 0.0, 1.0),
            Tipo::Allarme => tondo(
                self,
                "thermometer-hot",
                scossa(0.3),
                0.0,
                1.0 + 0.06 * (t * 7.0).sin(),
            ),
            Tipo::Avviso => {
                let a = ev.altro.clone().unwrap_or_default();
                if a.app.is_empty() {
                    let icon = if crate::icone::glifo(&a.icon).is_some() {
                        a.icon.as_str()
                    } else {
                        "sparkle"
                    };
                    tondo(self, icon, 0.0, 0.0, 1.0);
                } else {
                    let l = 36.0;
                    self.attorno(ix, cy, salto.max(0.01), 0.0, || {
                        self.icona_app(
                            &a.app,
                            r(ix - l * 0.5, cy - l * 0.5, l, l),
                            tinta,
                            "sparkle",
                        )
                    });
                }
                if a.kind == crate::view::AlertKind::AgentWaiting {
                    self.segno_agente(ix, cy, "question-mark!", balzo(t - 0.34), tinta);
                }
                if let Some(p) = a.progress {
                    self.arco(
                        ix,
                        cy,
                        raggio + 3.0,
                        p.clamp(0.0, 1.0),
                        2.4,
                        col(tinta, 1.0),
                    );
                }
            }
        }

        // Testo: scivola dentro una riga dopo l'altra
        let destra = dx - if ev.tipo == Tipo::Brano { 48.0 } else { 18.0 };
        let x = if ev.mini.is_some() {
            sx + 74.0
        } else {
            ix + raggio + if breve { 9.0 } else { 13.0 }
        };
        let e = entra(t - 0.09);
        self.alfa = tutto * e;
        let riga = |a: f32, b: f32, e: f32| D2D_RECT_F {
            left: x + 14.0 * (1.0 - e),
            top: cy + a,
            right: destra,
            bottom: cy + b,
        };
        if breve {
            self.testo(&ev.titolo, riga(-12.0, 12.0, e), 13.0, S, Sx, bianco(T1));
        } else {
            self.testo(&ev.titolo, riga(-18.5, 0.5, e), 13.5, S, Sx, bianco(T1));
            let e = entra(t - 0.16);
            self.alfa = tutto * e;
            let sotto = if ev.tipo == Tipo::Brano && ev.sotto.is_empty() {
                &d.media.source_app
            } else {
                &ev.sotto
            };
            self.testo(sotto, riga(0.5, 17.5, e), 12.0, M, Sx, bianco(T2));
        }
        self.alfa = tutto;
    }

    // ── Pannello aperto ──────────────────────────────────────────────────────

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pannello(
        &mut self,
        cx: f32,
        alto: f32,
        tab: ActiveTab,
        notif: bool,
        mixer: bool,
        app_vol: Option<(u32, f32)>,
        m: &MotionState,
        d: &AppData,
    ) {
        let (sx, dx) = (cx - EXPANDED_W * 0.5 + 20.0, cx + EXPANDED_W * 0.5 - 20.0);
        let cy = alto + 25.0;
        let nf = m.notif_panel_t.pos.clamp(0.0, 1.0);

        self.rullo(
            &m.orologio,
            r(sx, cy - 10.0, 60.0, 20.0),
            13.5,
            S,
            Sx,
            bianco(T1),
        );
        let wo = self.car.larghezza(&d.clock_hhmm, 13.5, S);
        self.testo(
            &d.date_short,
            r(sx + wo + 7.0, cy - 10.0, 90.0, 20.0),
            12.0,
            M,
            Sx,
            bianco(T2),
        );

        // Schede: solo simboli, quella attiva si allarga e mostra il nome
        let voci = [
            (HitId::TabCasa, "Home", "house-simple"),
            (HitId::TabControl, tr("Centro"), "sliders-horizontal"),
            (HitId::TabMedia, "Media", "music-notes"),
            (HitId::TabMonitor, tr("Sistema"), "gauge"),
            (HitId::TabTimer, "Timer", "timer"),
            (HitId::TabFile, tr("Ripiano"), "tray"),
            (HitId::TabAppunti, tr("Appunti"), "clipboard-text"),
            (HitId::TabAgenti, tr("Agenti"), "robot"),
        ];
        const ULTIMA: usize = 7;
        let pos = m.tab_x.pos;
        // Con le notifiche o le impostazioni aperte nessuna scheda è accesa
        let attive = (1.0 - nf).clamp(0.0, 1.0);
        let peso = |i: usize| (1.0 - (pos - i as f32).abs()).clamp(0.0, 1.0) * attive;
        let nome_w = |se: &Self, i: usize| se.car.larghezza(voci[i].1, 12.0, S) + 10.0;
        // Quelle tolte nelle impostazioni non occupano posto, a meno che non siano aperte
        let c = &d.config;
        let in_vista = [
            c.schede.casa,
            true,
            c.schede.media,
            c.schede.sistema,
            c.schede.timer,
            c.schede.ripiano,
            c.appunti,
            c.schede.agenti && !d.agenti.is_empty(),
        ];
        // Quando sono tante si stringono, per non finire sotto a data e temperature
        let quante = in_vista.iter().filter(|v| **v).count();
        let chiusa = match quante {
            8.. => 23.0,
            7 => 25.5,
            _ => 29.0,
        };
        let larghi: Vec<f32> = (0..voci.len())
            .map(|i| chiusa * if in_vista[i] { 1.0 } else { peso(i) } + nome_w(self, i) * peso(i))
            .collect();
        let tot: f32 = larghi.iter().sum();
        // Prima delle schede c'è la campanella: insieme stanno in mezzo fra la data e le temperature
        const CAMPANA: f32 = 36.0;
        let x0 = cx + 2.5 - tot * 0.5 + CAMPANA * 0.5;
        let camp = x0 - 3.0 - 6.0 - 15.0;
        self.pieno(r(x0 - 3.0, cy - 15.0, tot + 6.0, 30.0), 15.0, bianco(0.07));
        // L'indicatore interpola fra le due schede vicine e si stira con la velocità
        let i0 = pos.floor().clamp(0.0, ULTIMA as f32) as usize;
        let i1 = (i0 + 1).min(ULTIMA);
        let f = (pos - i0 as f32).clamp(-0.15, 1.0);
        let inizio = |i: usize| x0 + larghi[..i].iter().sum::<f32>();
        let ix = inizio(i0) + (inizio(i1) - inizio(i0)) * f;
        let iw = larghi[i0] + (larghi[i1] - larghi[i0]) * f;
        let st = (m.tab_x.vel.abs() * 1.3).min(12.0);
        self.pieno(
            r(
                ix - st * 0.5,
                cy - 12.0 + st * 0.10,
                iw + st,
                24.0 - st * 0.20,
            ),
            12.0,
            bianco(0.17 * attive),
        );
        let mut x = x0;
        for (i, (id, nome, simbolo)) in voci.into_iter().enumerate() {
            let p = peso(i);
            if larghi[i] < 20.0 {
                x += larghi[i];
                continue;
            }
            let hov = m.hover[id as usize];
            let c = bianco(0.55 + 0.42 * p.max(hov * 0.7));
            let ix = x + chiusa * 0.5 + p * 1.5;
            self.attorno(
                ix,
                cy,
                1.0 + 0.07 * hov - 0.12 * m.press[id as usize],
                0.0,
                || self.icona(simbolo, ix, cy, 15.5, c),
            );
            if p > 0.05 {
                let a = ((p - 0.35) / 0.65).clamp(0.0, 1.0);
                self.testo(
                    nome,
                    r(x + chiusa - 1.0, cy - 12.0, nome_w(self, i) + 6.0, 24.0),
                    12.0,
                    S,
                    Sx,
                    bianco(T1 * a),
                );
            }
            self.zona(true, r(x, cy - 15.0, larghi[i], 30.0), id);
            x += larghi[i];
        }

        // Ingranaggio e puntina
        let punta = dx - 9.0;
        let ingr = punta - 30.0;
        // A timer that runs out while the panel is open says so where the temperatures stand.
        if m.hud_kind == TransientHudKind::TimerDone && m.hud_remaining > 0.0 {
            let e = &d.timer.etichetta;
            let detto = if e.is_empty() {
                tr("Timer terminato").to_string()
            } else {
                tf("{} · tempo scaduto", &[e])
            };
            let spazio = r(x + 6.0, cy - 10.0, (ingr - 23.0 - x - 6.0).max(0.0), 20.0);
            self.testo(&detto, spazio, 12.0, S, Dx, col(ACCENTO, 1.0));
        } else {
            let x = ingr
                - 21.0
                - self.car.larghezza("GPU", 8.4, S)
                - 3.4
                - self.car.larghezza("88°", 12.0, S);
            self.calore(x, cy - 7.2, 12.0, "GPU", gradi_gpu(d));
            self.calore(x, cy + 7.2, 12.0, "CPU", gradi_cpu(d));
        }
        for (x, id) in [(ingr, HitId::Ingranaggio), (punta, HitId::PinToggle)] {
            let hov = m.hover[id as usize];
            self.cerchio(x, cy, 14.0, bianco(0.10 * hov));
            self.zona(true, r(x - 15.0, cy - 16.0, 30.0, 32.0), id);
        }
        let hi = m.hover[HitId::Ingranaggio as usize];
        self.attorno(ingr, cy, 1.0 + 0.06 * hi, 0.52 * hi, || {
            self.icona("gear-six", ingr, cy, 16.5, bianco(0.72 + 0.25 * hi))
        });
        if d.novita.uscita.is_some() {
            self.cerchio(ingr + 7.0, cy - 7.0, 3.6, col(ACCENTO, 1.0));
        }
        // Le notifiche: un pulsante grande quanto le schede. Ci portano anche ora e data, come in Windows
        let id = HitId::NotifBellToggle;
        let (hb, pb) = (m.hover[id as usize], m.press[id as usize]);
        let non_lette = d.notifications.unread_count;
        let nuove = if non_lette > 0 { 1.0 - nf } else { 0.0 };
        self.cerchio(
            camp,
            cy,
            15.0,
            bianco(0.07 + 0.10 * nf + 0.08 * hb * (1.0 - nf)),
        );
        self.cerchio(camp, cy, 15.0, col(ACCENTO, (0.26 + 0.12 * hb) * nuove));
        self.attorno(
            camp,
            cy - 6.0,
            1.0 + 0.06 * hb - 0.10 * pb,
            m.bell_swing_angle(),
            || {
                self.icona(
                    if d.silenzio {
                        "bell-slash+"
                    } else if nf > 0.5 || non_lette > 0 {
                        "bell+"
                    } else {
                        "bell"
                    },
                    camp,
                    cy,
                    17.0,
                    bianco(0.76 + 0.22 * hb.max(nf).max(nuove)),
                );
            },
        );
        if nuove > 0.01 {
            let t = if non_lette > 9 {
                "9+".into()
            } else {
                non_lette.to_string()
            };
            let (bx, by) = (camp + 10.5, cy - 9.5);
            self.cerchio(bx, by, 7.0, col(ACCENTO, nuove));
            self.testo(
                &t,
                r(bx - 12.0, by - 8.0, 24.0, 16.0),
                if t.len() > 1 { 8.5 } else { 9.5 },
                700,
                Centro,
                inchiostro(0.95 * nuove),
            );
        }
        let wd = self.car.larghezza(&d.date_short, 12.0, M);
        self.zona(true, r(sx - 4.0, cy - 15.0, wo + 7.0 + wd + 6.0, 30.0), id);
        self.zona(true, r(camp - 18.0, cy - 17.0, 34.0, 34.0), id);
        let hp = m.hover[HitId::PinToggle as usize];
        let fissato = d.config.pinned;
        self.attorno(punta, cy, 1.0 + 0.06 * hp, 0.0, || {
            let c = if fissato {
                col(ACCENTO, 1.0)
            } else {
                bianco(0.72 + 0.25 * hp)
            };
            self.icona(
                if fissato { "push-pin+" } else { "push-pin" },
                punta,
                cy,
                15.5,
                c,
            );
        });

        if nf < 0.99 {
            self.alfa = (1.0 - nf * 2.2).max(0.0);
            self.scheda(tab, !notif, cx, alto - 8.0 * nf, mixer, app_vol, m, d);
        }
        if nf > 0.01 {
            self.alfa = ((nf - 0.35) / 0.65).max(0.0);
            self.notifiche(notif, sx, dx, alto + 52.0 + 14.0 * (1.0 - nf), m, d);
        }
        self.alfa = 1.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn scheda(
        &mut self,
        t: ActiveTab,
        ok: bool,
        cx: f32,
        alto: f32,
        mixer: bool,
        app_vol: Option<(u32, f32)>,
        m: &MotionState,
        d: &AppData,
    ) {
        let (sx, dx) = (cx - EXPANDED_W * 0.5 + 20.0, cx + EXPANDED_W * 0.5 - 20.0);
        let y = alto + 52.0;
        match t {
            ActiveTab::ControlCenter => {
                let base = self.alfa;
                let mx = m.mixer_t.pos.clamp(0.0, 1.0);
                if mx < 0.99 {
                    self.alfa = base * (1.0 - mx * 1.6).clamp(0.0, 1.0);
                    self.centro(ok && !mixer, sx - 14.0 * mx, dx - 14.0 * mx, y, m, d);
                }
                if mx > 0.01 {
                    self.alfa = base * (mx * 1.6 - 0.6).clamp(0.0, 1.0);
                    self.mixer(
                        ok && mixer,
                        sx + 14.0 * (1.0 - mx),
                        dx + 14.0 * (1.0 - mx),
                        y,
                        app_vol,
                        m,
                        d,
                    );
                }
                self.alfa = base;
            }
            ActiveTab::Casa => self.casa(ok, sx, dx, y, m, d),
            ActiveTab::Media => self.media(ok, sx, dx, y, m, d),
            ActiveTab::Monitor => {
                let base = self.alfa;
                let p = m.proc_t.pos.clamp(0.0, 1.0);
                if p < 0.99 {
                    self.alfa = base * (1.0 - p * 1.6).clamp(0.0, 1.0);
                    self.sistema(ok && !m.dentro, sx - 14.0 * p, dx - 14.0 * p, y, m, d);
                }
                if p > 0.01 {
                    self.alfa = base * (p * 1.6 - 0.6).clamp(0.0, 1.0);
                    let (ok, sx, dx) =
                        (ok && m.dentro, sx + 14.0 * (1.0 - p), dx + 14.0 * (1.0 - p));
                    if m.previsioni {
                        self.previsioni(ok, sx, dx, y, m, d)
                    } else {
                        self.processi(ok, sx, dx, y, m, d)
                    }
                }
                self.alfa = base;
            }
            ActiveTab::Timer => self.timer(ok, sx, dx, y, m, d),
            ActiveTab::File => self.ripiano(ok, sx, dx, y, m, d),
            ActiveTab::Appunti => self.appunti(ok, sx, dx, y, m, d),
            ActiveTab::Agenti => self.agenti(ok, sx, dx, y, m, d),
        }
    }

    /// Come il Centro di Controllo del Mac: a sinistra i cursori, a destra tessere che dicono come stanno le cose.
    /// Tre righe alte uguali; altezza utile: 166 da y.
    fn centro(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        const H: f32 = 48.0;
        const PASSO: f32 = 59.0;
        let w = 226.0;
        let hov = |id: HitId| m.hover[id as usize];

        // Audio e schermo
        let base = self.alfa;
        self.alfa = base * cascata(m, 0);
        let q = r(sx, y, w, H);
        let v = m.vol_bar.pos.clamp(0.0, 1.0);
        let muto = d.audio.muted || v <= 0.005;
        let n = if muto { 0 } else { (v * 100.0).round() as i32 };
        self.cursore_spesso(
            q,
            v,
            m.tiro[0].pos,
            m.vol_swell.pos,
            hov(HitId::CcVolSlider),
            altoparlante(v, muto),
            &format!("{n}"),
        );
        self.zona(ok, q, HitId::CcVolSlider);
        self.zona(ok, r(sx, y, 42.0, H), HitId::CcVolMute);
        if ok {
            self.cc_vol_slider_rect = Some(r(sx + 24.0, y, w - 48.0, H));
        }
        self.alfa = base * cascata(m, 2);
        let q = r(sx, y + PASSO, w, H);
        let presa = r(sx + 24.0, y + PASSO, w - 48.0, H);
        if d.config.luminosita {
            let b = m.bright_bar.pos.clamp(0.0, 1.0);
            let scritta = if d.brightness.available {
                format!("{}", (b * 100.0).round() as i32)
            } else {
                tr("Non supportata").to_string()
            };
            self.cursore_spesso(
                q,
                b,
                m.tiro[1].pos,
                m.bright_swell.pos,
                hov(HitId::CcBrightSlider),
                sole(b),
                &scritta,
            );
            self.zona(ok, q, HitId::CcBrightSlider);
            if ok {
                self.cc_bright_slider_rect = Some(presa);
                self.cc_bright_card_rect = Some(q);
            }
        } else {
            let v = m.mic_bar.pos.clamp(0.0, 1.0);
            let spento = d.mic.muted || !d.mic.available;
            self.cursore_spesso(
                q,
                v,
                m.tiro[2].pos,
                m.mic_swell.pos,
                hov(HitId::CcMicSlider),
                if spento {
                    "microphone-slash"
                } else {
                    "microphone"
                },
                &format!("{}", (v * 100.0).round() as i32),
            );
            self.zona(ok, q, HitId::CcMicSlider);
            if ok {
                self.cc_mic_slider_rect = Some(presa);
            }
        }

        self.alfa = base;
        // Uscita audio + mixer
        let q = r(sx, y + 2.0 * PASSO, w, H);
        let cy = y + 2.0 * PASSO + H * 0.5;
        let nome = if d.audio.active_device_name.is_empty() {
            tr("Uscita audio")
        } else {
            &d.audio.active_device_name
        };
        self.capsula(
            4,
            q,
            uscita(nome),
            nome,
            tr("Uscita audio"),
            0.0,
            44.0,
            m,
            HitId::CcDeviceCycle,
        );
        self.zona(ok, q, HitId::CcDeviceCycle);
        let hm = hov(HitId::CcMixerToggle);
        let mx = sx + w - H * 0.5;
        self.alfa = base * cascata(m, 4);
        self.pulsante_tondo(
            mx,
            cy,
            16.0,
            hm,
            m.press[HitId::CcMixerToggle as usize],
            bianco(0.10 + 0.08 * hm),
            |se| {
                se.icona("sliders-horizontal", mx, cy, 16.0, bianco(0.92));
            },
        );
        self.zona(
            ok,
            r(mx - 22.0, cy - 22.0, 44.0, 44.0),
            HitId::CcMixerToggle,
        );

        self.alfa = base;

        // Tessere: piene di luce quando è acceso
        let gx = sx + w + 12.0;
        let lw = (dx - gx - 10.0) * 0.5;
        let mic = m.mic_on.pos.clamp(0.0, 1.0);
        let [notte, zitto, sveglio] = [0, 1, 2].map(|i| m.interruttori[i].pos.clamp(0.0, 1.0));
        let stato_mic = match (&d.in_uso[0], d.mic.available, d.mic.muted) {
            (_, false, _) => tr("Non c'è"),
            (_, _, true) => tr("Spento"),
            (Some(chi), _, _) => chi,
            _ => tr("Acceso"),
        };
        let voci = [
            (
                HitId::CcMicToggle,
                tr("Microfono"),
                stato_mic,
                if mic > 0.5 {
                    "microphone"
                } else {
                    "microphone-slash"
                },
                mic,
            ),
            (
                HitId::ActNightLight,
                tr("Notturna"),
                match d.notturna {
                    Some(true) => tr("Accesa"),
                    Some(false) => tr("Spenta"),
                    None => tr("Apri"),
                },
                "moon",
                notte,
            ),
            (
                HitId::Silenzio,
                tr("Silenzio"),
                if d.silenzio {
                    tr("Niente avvisi")
                } else {
                    tr("Avvisi attivi")
                },
                if d.silenzio { "bell-slash" } else { "bell" },
                zitto,
            ),
            (
                HitId::Sveglio,
                tr("Sveglio"),
                if d.sveglio {
                    tr("Sempre")
                } else {
                    tr("Spento")
                },
                "eye",
                sveglio,
            ),
            (
                HitId::ActSnip,
                tr("Cattura"),
                tr("Schermo"),
                "frame-corners",
                0.0,
            ),
            (
                HitId::ActTaskMgr,
                tr("Programmi"),
                tr("Consumi"),
                "chart-bar",
                0.0,
            ),
        ];
        for (i, (id, nome, stato, simbolo, acceso)) in voci.into_iter().enumerate() {
            let q = r(
                gx + (lw + 10.0) * (i % 2) as f32,
                y + PASSO * (i / 2) as f32,
                lw,
                H,
            );
            let testo = id == HitId::ActSnip && d.config.testo;
            self.capsula(
                i + 1,
                q,
                simbolo,
                nome,
                stato,
                acceso,
                if testo { 40.0 } else { 10.0 },
                m,
                id,
            );
            self.zona(ok, q, id);
            if testo {
                // Stessa tessera, l'altra cosa che si prende dallo schermo
                let (x, cy) = (q.right - 23.0, (q.top + q.bottom) * 0.5);
                let h = m.hover[HitId::ActTesto as usize];
                self.alfa = base * cascata(m, i + 1);
                self.pulsante_tondo(
                    x,
                    cy,
                    14.0,
                    h,
                    m.press[HitId::ActTesto as usize],
                    bianco(0.10 + 0.10 * h),
                    |se| se.icona("text-aa", x, cy, 15.0, bianco(0.86 + 0.14 * h)),
                );
                self.alfa = base;
                self.zona(ok, r(x - 19.0, cy - 20.0, 40.0, 40.0), HitId::ActTesto);
            }
        }
    }

    /// Lastra con simbolo, nome e stato. Accesa, si riempie di luce tutta quanta.
    #[allow(clippy::too_many_arguments)]
    fn capsula(
        &mut self,
        i: usize,
        q: D2D_RECT_F,
        simbolo: &str,
        nome: &str,
        stato: &str,
        acceso: f32,
        fine: f32,
        m: &MotionState,
        id: HitId,
    ) {
        let (h, p) = (m.hover[id as usize], m.press[id as usize]);
        let (cx, cy) = ((q.left + q.right) * 0.5, (q.top + q.bottom) * 0.5);
        let (base, e) = (self.alfa, cascata(m, i));
        self.alfa = base * e;
        self.attorno(cx, cy, scala_tessera(e, h, p), 0.0, || {
            self.tessera(q, RAGGIO, h.max(acceso));
            self.pieno(q, RAGGIO, col(ACCENTO, 0.24 * acceso));
            let x = q.left + 25.0;
            // Ogni simbolo ha il suo gesto mentre cambia
            let (giro, k) = gesto(id, acceso, h, p);
            self.attorno(x, cy, k, giro, || {
                self.icona_piena(
                    simbolo,
                    x,
                    cy,
                    21.0,
                    bianco(0.82 + 0.18 * acceso.max(h)),
                    acceso,
                )
            });
            let riga = |a: f32, b: f32| D2D_RECT_F {
                left: q.left + 45.0,
                top: cy + a,
                right: q.right - fine,
                bottom: cy + b,
            };
            self.testo(nome, riga(-16.5, 0.5), 12.0, S, Sx, bianco(T1));
            self.testo(
                stato,
                riga(0.0, 15.5),
                10.5,
                M,
                Sx,
                bianco(T2 + 0.16 * acceso),
            );
        });
        self.alfa = base;
    }

    /// "1–3 / 5" beside a column of the mixer that the wheel can move.
    fn quante(&mut self, sx: f32, dx: f32, y: f32, da: usize, n: usize) {
        if n <= 3 {
            return;
        }
        self.testo(
            &format!("{}–{} / {n}", da + 1, da + 3),
            r(sx, y - 4.0, dx - sx, 16.0),
            10.5,
            M,
            Dx,
            bianco(T3),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn mixer(
        &mut self,
        ok: bool,
        sx: f32,
        dx: f32,
        y: f32,
        app_vol: Option<(u32, f32)>,
        m: &MotionState,
        d: &AppData,
    ) {
        let w = 228.0;
        self.testo(
            tr("Uscita"),
            r(sx + 2.0, y - 4.0, 120.0, 16.0),
            11.5,
            S,
            Sx,
            bianco(T2),
        );
        // Every device and app, three at a time (the original shows the first three only)
        let da = m.mixer_da[0].min(d.audio.devices.len().saturating_sub(3));
        self.quante(sx + w - 70.0, sx + w, y, da, d.audio.devices.len());
        for (i, dev) in d.audio.devices.iter().skip(da).take(3).enumerate() {
            let id = [HitId::CcDevice0, HitId::CcDevice1, HitId::CcDevice2][i];
            let q = r(sx, y + 16.0 + 36.0 * i as f32, w, 34.0);
            let h = m.hover[id as usize];
            self.pieno(
                q,
                12.0,
                bianco(if dev.is_default { 0.12 } else { 0.0 } + 0.06 * h),
            );
            let cy = q.top + 17.0;
            self.icona_piena(
                uscita(&dev.name),
                sx + 20.0,
                cy,
                17.0,
                if dev.is_default {
                    col(ACCENTO, 1.0)
                } else {
                    bianco(0.75)
                },
                dev.is_default as u8 as f32,
            );
            self.testo(
                &dev.name,
                D2D_RECT_F {
                    left: sx + 37.0,
                    right: sx + w - 30.0,
                    ..q
                },
                12.5,
                M,
                Sx,
                bianco(if dev.is_default { T1 } else { 0.78 }),
            );
            if dev.is_default {
                self.icona("check!", sx + w - 17.0, cy, 14.0, bianco(0.85));
            }
            self.zona(ok, q, id);
        }
        let q = r(sx, y + 130.0, w, 36.0);
        let mic = m.mic_bar.pos.clamp(0.0, 1.0);
        let spento = d.mic.muted || !d.mic.available;
        self.cursore_spesso(
            q,
            mic,
            m.tiro[2].pos,
            m.mic_swell.pos,
            m.hover[HitId::CcMicSlider as usize],
            if spento {
                "microphone-slash"
            } else {
                "microphone"
            },
            &format!("{}", (mic * 100.0).round() as i32),
        );
        self.zona(ok, q, HitId::CcMicSlider);
        self.zona(ok, r(sx, y + 130.0, 34.0, 36.0), HitId::CcMicToggle);
        if ok {
            self.cc_mic_slider_rect = Some(r(sx + 18.0, y + 130.0, w - 36.0, 36.0));
        }

        let ax = sx + w + 22.0;
        self.testo(
            tr("App"),
            r(ax, y - 4.0, 120.0, 16.0),
            11.5,
            S,
            Sx,
            bianco(T2),
        );
        let (hx, hy) = (dx - 9.0, y + 3.0);
        let h = m.hover[HitId::CcMixerToggle as usize];
        self.icona("x-circle", hx, hy, 20.0, bianco(0.42 + 0.4 * h));
        self.zona(
            ok,
            r(hx - 14.0, hy - 14.0, 28.0, 28.0),
            HitId::CcMixerToggle,
        );
        if d.audio.sessions.is_empty() {
            self.testo(
                tr("Nessuna app sta suonando"),
                r(ax, y + 60.0, dx - ax, 30.0),
                12.5,
                M,
                Centro,
                bianco(T3),
            );
        }
        let da = m.mixer_da[1].min(d.audio.sessions.len().saturating_sub(3));
        if ok {
            self.mixer_app_x = ax;
        }
        self.quante(dx - 92.0, dx - 22.0, y, da, d.audio.sessions.len());
        for (i, s) in d.audio.sessions.iter().skip(da).take(3).enumerate() {
            let (im, iv) = [
                (HitId::CcAppMute0, HitId::CcAppVol0),
                (HitId::CcAppMute1, HitId::CcAppVol1),
                (HitId::CcAppMute2, HitId::CcAppVol2),
            ][i];
            let cy = y + 16.0 + 50.0 * i as f32 + 25.0;
            let base = self.alfa;
            if s.muted {
                self.alfa = base * 0.45;
            }
            self.icona_app(
                &format!("pid:{}", s.pid),
                r(ax, cy - 17.0, 34.0, 34.0),
                [90, 90, 110],
                "music-note",
            );
            self.alfa = base;
            self.zona(ok, r(ax, cy - 18.0, 36.0, 36.0), im);
            let v = app_vol
                .filter(|(p, _)| *p == s.pid)
                .map_or(if s.muted { 0.0 } else { s.volume }, |(_, v)| v)
                .clamp(0.0, 1.0);
            let bx = ax + 46.0;
            let hn = m.hover[HitId::APP[i] as usize];
            let fine = self.car.larghezza(&s.name, 12.5, M).min(dx - 60.0 - bx);
            self.testo(
                &s.name,
                D2D_RECT_F {
                    left: bx,
                    top: cy - 17.0,
                    right: dx - 40.0,
                    bottom: cy,
                },
                12.5,
                M,
                Sx,
                bianco(T1),
            );
            self.freccia_fuori(bx + fine + 9.0, cy - 8.0, hn);
            self.zona(ok, r(bx, cy - 20.0, dx - bx, 20.0), HitId::APP[i]);
            self.testo(
                &format!("{}", (v * 100.0).round() as i32),
                D2D_RECT_F {
                    left: dx - 40.0,
                    top: cy - 17.0,
                    right: dx,
                    bottom: cy,
                },
                11.5,
                M,
                Dx,
                bianco(T2),
            );
            let g = m.hover[iv as usize];
            let bh = 6.0 + 3.0 * g;
            self.pieno(
                r(bx, cy + 9.0 - bh * 0.5, dx - bx, bh),
                bh * 0.5,
                bianco(0.16),
            );
            if v > 0.004 {
                self.pieno(
                    r(bx, cy + 9.0 - bh * 0.5, bh + (dx - bx - bh) * v, bh),
                    bh * 0.5,
                    bianco(0.94),
                );
            }
            self.zona(ok, r(bx, cy, dx - bx, 20.0), iv);
            if ok {
                self.cc_app_slider_rects[i] = Some((s.pid, r(bx, cy, dx - bx, 20.0)));
            }
        }
    }

    fn media(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        let me = &d.media;
        let acc = vivo(m.current_accent());
        // In pausa la copertina si ritira un po', come in Musica
        let p = m.play.pos.clamp(-0.1, 1.1);
        let lato = 84.0;
        let ha = m.hover[HitId::MediaApri as usize];
        let (ax, ay) = (sx + lato * 0.5, y + lato * 0.5);
        let q = r(sx, y, lato, lato);
        self.attorno(ax, ay, scala_copertina(p), 0.0, || {
            for i in 0..5 {
                let e = i as f32 * 2.2;
                self.pieno(
                    r(q.left - e, q.top - e + 5.0, lato + 2.0 * e, lato + 2.0 * e),
                    19.0 + e,
                    rgba(0, 0, 0, 0.055),
                );
            }
            self.disegna_copertina(q, 19.0, acc);
            // Un clic porta a chi sta suonando
            if ha > 0.01 {
                self.pieno(q, 19.0, inchiostro(0.42 * ha));
                self.icona("arrow-square-out", ax, ay, 26.0, bianco(0.96 * ha));
            }
        });
        self.zona(
            ok && me.has_session && !me.app.is_empty(),
            D2D_RECT_F {
                left: sx,
                top: y - 4.0,
                right: dx - 50.0,
                bottom: y + lato + 2.0,
            },
            HitId::MediaApri,
        );

        let tx = sx + lato + 18.0;
        let titolo = if me.has_session && !me.title.is_empty() {
            me.title.as_str()
        } else {
            tr("Niente in riproduzione")
        };
        let sotto = if me.has_session {
            me.artist.as_str()
        } else {
            tr("Avvia un brano e apparirà qui")
        };
        self.testo(
            titolo,
            D2D_RECT_F {
                left: tx,
                top: y + 12.0,
                right: dx - 50.0,
                bottom: y + 38.0,
            },
            19.0,
            S,
            Sx,
            bianco(T1),
        );
        self.testo(
            sotto,
            D2D_RECT_F {
                left: tx,
                top: y + 38.0,
                right: dx - 50.0,
                bottom: y + 57.0,
            },
            13.5,
            M,
            Sx,
            bianco(T2),
        );
        if let Some(p) = crate::parole::adesso(d) {
            self.testo(
                p,
                D2D_RECT_F {
                    left: tx,
                    top: y + 60.0,
                    right: dx,
                    bottom: y + 80.0,
                },
                13.5,
                S,
                Sx,
                col(acc, 1.0),
            );
        } else if !me.source_app.is_empty() && me.has_session {
            self.testo(
                &me.source_app,
                D2D_RECT_F {
                    left: tx,
                    top: y + 58.0,
                    right: dx - 50.0,
                    bottom: y + 74.0,
                },
                11.0,
                S,
                Sx,
                col(acc, 0.95),
            );
        }
        self.barre(dx, y + 30.0, 26.0, m, acc);

        // Avanzamento
        let by = y + 105.0;
        let g = m.hover[HitId::MediaScrubber as usize];
        let (b0, b1) = (sx + 42.0, dx - 42.0);
        let bh = 6.0 + 4.0 * g;
        self.pieno(r(b0, by - bh * 0.5, b1 - b0, bh), bh * 0.5, bianco(0.18));
        let v = m.media_bar.clamp(0.0, 1.0);
        if v > 0.002 {
            self.pieno(
                r(b0, by - bh * 0.5, bh + (b1 - b0 - bh) * v, bh),
                bh * 0.5,
                bianco(0.78 + 0.2 * g),
            );
        }
        let ora = v * me.duration_secs;
        self.testo(
            &mmss(ora),
            r(sx, by - 10.0, 40.0, 20.0),
            11.0,
            M,
            Sx,
            bianco(T2),
        );
        self.testo(
            &format!("-{}", mmss(me.duration_secs - ora)),
            r(dx - 40.0, by - 10.0, 40.0, 20.0),
            11.0,
            M,
            Dx,
            bianco(T2),
        );
        let q = r(b0, by - 12.0, b1 - b0, 24.0);
        self.zona(ok && me.can_seek, q, HitId::MediaScrubber);
        if ok {
            self.scrubber_rect = Some(q);
        }

        // Comandi
        let cy = y + 144.0;
        self.comandi(ok, (sx + dx) * 0.5, cy, 62.0, 1.0, m);
        // Volume a sinistra, uscita a destra
        let vol = m.vol_bar.pos.clamp(0.0, 1.0);
        let muto = d.audio.muted || vol <= 0.005;
        self.icona(
            altoparlante(vol, muto),
            sx + 9.0,
            cy,
            16.0,
            bianco(0.62 + 0.3 * m.hover[HitId::VolMuteBtn as usize]),
        );
        self.zona(ok, r(sx - 6.0, cy - 15.0, 30.0, 30.0), HitId::VolMuteBtn);
        let q = r(sx + 28.0, cy - 11.0, 92.0, 22.0);
        let g = m.hover[HitId::VolSlider as usize].max(m.vol_swell.pos);
        let bh = 5.0 + 3.0 * g;
        let tiro = m.tiro[0].pos;
        let (bx, bw, bh) = (
            q.left + tiro.min(0.0),
            92.0 + tiro.abs(),
            bh - 0.12 * tiro.abs(),
        );
        self.pieno(r(bx, cy - bh * 0.5, bw, bh), bh * 0.5, bianco(0.18));
        if !muto {
            self.pieno(
                r(bx, cy - bh * 0.5, bh + (bw - bh) * vol, bh),
                bh * 0.5,
                bianco(0.78 + 0.2 * g),
            );
        }
        self.zona(ok, q, HitId::VolSlider);
        if ok {
            self.vol_slider_rect = Some(q);
        }
        let hd = m.hover[HitId::CcDeviceCycle as usize];
        let nome = &d.audio.active_device_name;
        let wn = self.car.larghezza(nome, 11.5, M).min(100.0);
        self.testo(
            nome,
            r(dx - wn - 2.0, cy - 10.0, wn + 2.0, 20.0),
            11.5,
            M,
            Dx,
            bianco(T2 + 0.3 * hd),
        );
        self.icona(
            uscita(nome),
            dx - wn - 15.0,
            cy,
            15.0,
            bianco(T2 + 0.3 * hd),
        );
        self.zona(
            ok,
            r(dx - wn - 28.0, cy - 14.0, wn + 30.0, 28.0),
            HitId::CcDeviceCycle,
        );
    }

    /// Indietro, riproduci e avanti; `k` è la grandezza rispetto alla scheda Media.
    pub(crate) fn comandi(
        &mut self,
        ok: bool,
        cx: f32,
        cy: f32,
        passo: f32,
        k: f32,
        m: &MotionState,
    ) {
        let p = m.play.pos.clamp(-0.1, 1.1);
        for (id, x, corpo) in [
            (HitId::MediaPrev, cx - passo, 27.0 * k),
            (HitId::MediaPlayPause, cx, 34.0 * k),
            (HitId::MediaNext, cx + passo, 27.0 * k),
        ] {
            let (h, pr) = (m.hover[id as usize], m.press[id as usize]);
            self.cerchio(x, cy, 23.0 * k * (0.8 + 0.2 * h), bianco(0.10 * h));
            let spinta = spinta_salto(id, pr);
            self.attorno(x, cy, 1.0 + 0.05 * h - 0.14 * pr, 0.0, || match id {
                HitId::MediaPlayPause => {
                    let [(play, play_alfa), (pausa, pausa_alfa)] =
                        forme_riproduzione(p.clamp(0.0, 1.0));
                    self.attorno(x, cy, play, 0.0, || {
                        self.icona("play+", x + 1.5 * k, cy, corpo, bianco(play_alfa))
                    });
                    self.attorno(x, cy, pausa, 0.0, || {
                        self.icona("pause+", x, cy, corpo, bianco(pausa_alfa))
                    });
                }
                HitId::MediaPrev => self.icona("skip-back+", x + spinta, cy, corpo, bianco(0.95)),
                _ => self.icona("skip-forward+", x + spinta, cy, corpo, bianco(0.95)),
            });
            let mezza = (25.0 * k).min(passo * 0.5);
            self.zona(ok, r(x - mezza, cy - 25.0 * k, 2.0 * mezza, 50.0 * k), id);
        }
    }

    fn sistema(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        // Quattro anelli sottili; oltre il 90% cambiano tinta
        let g = &d.gpu;
        // Without the card's total there is no share to draw.
        let vram = if g.vram_total_gb > 0.0 {
            g.vram_used_gb / g.vram_total_gb
        } else {
            0.0
        };
        let voci = [
            (
                "CPU",
                "cpu",
                d.cpu_pct as f32 / 100.0,
                format!("{}%", d.cpu_pct),
            ),
            (
                "GPU",
                "graphics-card",
                g.util_pct as f32 / 100.0,
                format!("{}%", g.util_pct),
            ),
            (
                "RAM",
                "memory",
                d.ram_pct as f32 / 100.0,
                format!("{:.0} GB", d.ram_used_gb),
            ),
            ("VRAM", "stack", vram, format!("{:.1} GB", g.vram_used_gb)),
        ];
        let passo = (dx - sx) / 4.0;
        for (i, (nome, simbolo, q, valore)) in voci.into_iter().enumerate() {
            let x = sx + passo * i as f32;
            let (cx, cy) = (x + 30.0, y + 44.0);
            // La GPU al massimo è normale mentre si gioca
            let c = if q > 0.9 && nome != "GPU" {
                ARANCIO
            } else {
                ACCENTO
            };
            self.cerchio(cx, cy, 21.0, bianco(0.05));
            self.arco(cx, cy, 25.0, 1.0, 3.0, bianco(0.13));
            self.arco(cx, cy, 25.0, q, 3.0, col(c, 1.0));
            self.icona(simbolo, cx, cy, 20.0, bianco(0.95));
            self.testo(
                &valore,
                r(x + 64.0, cy - 18.0, passo - 62.0, 20.0),
                15.0,
                S,
                Sx,
                bianco(T1),
            );
            self.testo(
                nome,
                r(x + 64.0, cy + 1.0, passo - 62.0, 16.0),
                10.5,
                M,
                Sx,
                bianco(T2),
            );
        }

        // Rete, temperature, programmi, meteo
        let ty = y + 98.0;
        let h = 68.0;
        let larghi = [138.0, 122.0, 138.0, dx - sx - 398.0 - 30.0];
        let posto = |i: usize| {
            r(
                sx + larghi[..i].iter().sum::<f32>() + 10.0 * i as f32,
                ty,
                larghi[i],
                h,
            )
        };
        let base = self.alfa;
        self.alfa = base * cascata(m, 1);
        let q = posto(0);
        self.tessera(q, 20.0, 0.0);
        self.traccia(
            &d.net_history,
            1.0,
            r(q.left + 1.0, ty + 26.0, larghi[0] - 2.0, 41.0),
            ACCENTO,
        );
        for (i, (s, v)) in [
            ("arrow-down!", d.net_down_mbps),
            ("arrow-up!", d.net_up_mbps),
        ]
        .into_iter()
        .enumerate()
        {
            let x = q.left + 12.0 + 62.0 * i as f32;
            self.icona(s, x + 4.0, ty + 19.0, 12.0, bianco(T2));
            let t = if v >= 100.0 {
                format!("{v:.0}")
            } else {
                format!("{v:.1}")
            };
            self.testo(
                &format!("{t} Mb"),
                r(x + 12.0, ty + 9.0, 60.0, 20.0),
                11.0,
                S,
                Sx,
                bianco(T1),
            );
        }

        self.alfa = base * cascata(m, 2);
        let q = posto(1);
        self.tessera(q, 20.0, 0.0);
        let x = q.left + 12.0;
        let fine = self.calore(x, ty + 22.0, 13.0, "GPU", gradi_gpu(d));
        self.calore(fine + 9.0, ty + 22.0, 13.0, "CPU", gradi_cpu(d));
        let mut sotto = Vec::new();
        if g.available && g.power_w > 0 {
            sotto.push(format!("{} W", g.power_w));
        }
        // Con più dischi si danno il cambio
        let giro = disco_di_turno(d.disks.len(), crate::t3::adesso() as u64);
        if let Some(k) = d.disks.get(giro) {
            sotto.push(format!("{} {:.0} GB", k.mount, k.free_gb));
        }
        self.testo(
            &sotto.join(" · "),
            D2D_RECT_F {
                left: x,
                top: ty + 38.0,
                right: q.right - 6.0,
                bottom: ty + 56.0,
            },
            11.0,
            M,
            Sx,
            bianco(T2),
        );

        // Chi sta consumando di più; un clic apre l'elenco
        self.alfa = base * cascata(m, 3);
        let q = posto(2);
        let hp = m.hover[HitId::ProcApri as usize];
        self.tessera(q, 20.0, hp);
        let (cy, x) = (ty + 34.0, q.left + 12.0);
        let (nome, uso) = match &d.primo_processo {
            Some(p) => {
                self.icona_app(
                    &format!("pid:{}", p.pid),
                    r(x, cy - 14.0, 28.0, 28.0),
                    [90, 90, 110],
                    "chart-bar",
                );
                (nome_processo(&p.nome), format!("{} CPU", percento(p.cpu)))
            }
            None => {
                self.icona("chart-bar", x + 14.0, cy, 20.0, bianco(T2));
                (tr("Programmi").into(), tr("Consumi").into())
            }
        };
        self.testo(
            &nome,
            D2D_RECT_F {
                left: x + 36.0,
                top: cy - 17.0,
                right: q.right - 20.0,
                bottom: cy,
            },
            12.0,
            S,
            Sx,
            bianco(T1),
        );
        self.testo(
            &uso,
            D2D_RECT_F {
                left: x + 36.0,
                top: cy,
                right: q.right - 20.0,
                bottom: cy + 16.0,
            },
            11.0,
            M,
            Sx,
            bianco(T2),
        );
        self.icona(
            "caret-right!",
            q.right - 13.0,
            cy,
            11.0,
            bianco(T3 + 0.4 * hp),
        );
        self.zona(ok, q, HitId::ProcApri);

        self.alfa = base * cascata(m, 4);
        let q = posto(3);
        let me = &d.weather;
        self.tessera(
            q,
            20.0,
            if me.available {
                m.hover[HitId::MeteoApri as usize]
            } else {
                0.0
            },
        );
        if me.available {
            self.zona(ok, q, HitId::MeteoApri);
            let (ico, c) = meteo(me.wmo_code, me.is_day);
            self.icona(ico, q.left + 24.0, ty + 24.0, 21.0, col(c, 1.0));
            self.testo(
                &format!("{}°", gradi(me.temp_c)),
                r(q.left + 40.0, ty + 12.0, 44.0, 24.0),
                16.0,
                S,
                Sx,
                bianco(T1),
            );
            self.testo(
                &format!("{}° / {}°", gradi(me.min_c), gradi(me.max_c)),
                r(q.left, ty + 41.0, larghi[3], 16.0),
                11.0,
                M,
                Centro,
                bianco(T2),
            );
        } else {
            // Senza una città scelta il riquadro fa da pulsante
            let da_scegliere = me.desc == crate::state::SENZA_CITTA;
            let hov = m.hover[HitId::Citta as usize];
            let (t, a) = if da_scegliere {
                (tr("Scegli\nla città"), T2 + 0.35 * hov)
            } else {
                (tr("Meteo\nassente"), T3)
            };
            self.testo_in(t, q, 11.5, M, Centro, true, bianco(a));
            if da_scegliere {
                self.zona(ok, q, HitId::Citta);
            }
        }
        self.alfa = base;
    }

    /// I quattro programmi che consumano di più, con il pulsante per chiuderli.
    fn processi(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        let cy = y + 5.0;
        for (id, s, x) in [
            (HitId::ProcEsci, "caret-left!", sx + 11.0),
            (HitId::ActTaskMgr, "arrow-square-out", dx - 11.0),
        ] {
            let h = m.hover[id as usize];
            self.cerchio(x, cy, 13.0, bianco(0.08 + 0.10 * h));
            self.icona(s, x, cy, 14.0, bianco(T2 + 0.35 * h));
            self.zona(ok, r(x - 15.0, cy - 15.0, 30.0, 30.0), id);
        }
        self.testo(
            tr("Programmi"),
            r(sx + 32.0, y - 5.0, 140.0, 20.0),
            14.0,
            S,
            Sx,
            bianco(T1),
        );
        // Selettore CPU / RAM
        let (lw, sel) = (50.0, m.per_ram.pos.clamp(-0.1, 1.1));
        let x0 = dx - 32.0 - 2.0 * lw;
        self.pieno(
            r(x0 - 2.0, cy - 13.0, 2.0 * lw + 4.0, 26.0),
            13.0,
            bianco(0.08),
        );
        self.pieno(r(x0 + lw * sel, cy - 11.0, lw, 22.0), 11.0, bianco(0.19));
        for (i, (id, t)) in [(HitId::ProcCpu, "CPU"), (HitId::ProcRam, "RAM")]
            .into_iter()
            .enumerate()
        {
            let q = r(x0 + lw * i as f32, cy - 13.0, lw, 26.0);
            let su = 1.0 - (sel - i as f32).abs().min(1.0);
            self.testo(
                t,
                q,
                11.5,
                S,
                Centro,
                bianco(T2 + 0.35 * su.max(m.hover[id as usize])),
            );
            self.zona(ok, q, id);
        }
        if d.processi.is_empty() {
            self.testo(
                tr("Un attimo…"),
                r(sx, y + 70.0, dx - sx, 24.0),
                12.5,
                M,
                Centro,
                bianco(T3),
            );
        }
        let ram = sel > 0.5;
        let max = pieno_barre(
            d.processi.iter().map(|p| if ram { p.mb } else { p.cpu }),
            ram,
        );
        for (i, p) in d.processi.iter().enumerate() {
            let (id, ry) = (HitId::PROC_VIA[i], y + 26.0 + 35.5 * i as f32);
            let cy = ry + 16.0;
            let q = r(sx, ry, dx - sx, 32.0);
            let hn = if p.finestra {
                m.hover[HitId::PROC_NOME[i] as usize]
            } else {
                0.0
            };
            self.tessera(q, 12.0, 0.7 * hn);
            self.zona(
                ok && p.finestra,
                D2D_RECT_F {
                    right: dx - 82.0,
                    ..q
                },
                HitId::PROC_NOME[i],
            );
            if ok {
                self.processi_in_vista[i] = Some((p.nome.clone(), p.fase));
            }
            self.icona_app(
                &format!("pid:{}", p.pid),
                r(sx + 8.0, cy - 11.0, 22.0, 22.0),
                [90, 90, 110],
                "app-window",
            );
            let nome = nome_processo(&p.nome);
            let fine = self.car.larghezza(&nome, 12.5, S).min(140.0);
            self.testo(
                &nome,
                r(sx + 40.0, ry, 140.0, 32.0),
                12.5,
                S,
                Sx,
                bianco(T1),
            );
            self.freccia_fuori(sx + 40.0 + fine + 10.0, cy, hn);
            // Barra e valore
            let (bx, bw) = (sx + 200.0, 130.0);
            let v = if ram { p.mb } else { p.cpu };
            self.pieno(r(bx, cy - 3.0, bw, 6.0), 3.0, bianco(0.12));
            self.pieno(
                r(
                    bx,
                    cy - 3.0,
                    6.0 + (bw - 6.0) * (v / max).clamp(0.0, 1.0),
                    6.0,
                ),
                3.0,
                col(ACCENTO, 1.0),
            );
            let t = if ram { peso(p.mb) } else { percento(p.cpu) };
            self.testo(
                &t,
                r(bx + bw + 4.0, ry, 62.0, 32.0),
                12.0,
                S,
                Dx,
                bianco(0.88),
            );
            if p.protetto {
                self.testo(
                    if p.proprio { tr("sono io") } else { "Windows" },
                    r(dx - 82.0, ry, 76.0, 32.0),
                    11.0,
                    M,
                    Centro,
                    bianco(T3),
                );
                continue;
            }
            let (h, pr) = (m.hover[id as usize], m.press[id as usize]);
            let q = r(dx - 78.0, cy - 11.5, 70.0, 23.0);
            let (t, fondo, ink) = match p.fase {
                Fase::Niente => (tr("Chiudi"), bianco(0.10 + 0.10 * h), bianco(0.92)),
                Fase::Chiede => (tr("Chiudo…"), bianco(0.06), bianco(T3)),
                Fase::Forza => (tr("Forza"), col(ROSSO, 0.80 + 0.20 * h), inchiostro(0.95)),
            };
            self.attorno(
                (q.left + q.right) * 0.5,
                cy,
                1.0 + 0.03 * h - 0.08 * pr,
                0.0,
                || {
                    self.pieno(q, 11.5, fondo);
                    self.testo(t, q, 11.5, S, Centro, ink);
                },
            );
            self.zona(ok && p.fase != Fase::Chiede, q, id);
        }
    }

    /// Accanto a un nome, col mouse sopra: il clic porta alla sua finestra.
    fn freccia_fuori(&self, x: f32, cy: f32, h: f32) {
        if h > 0.01 {
            self.icona("arrow-square-out", x + 2.0 * h, cy, 13.0, bianco(0.8 * h));
        }
    }

    /// The city being typed, where the forecast's title and "Change city" are.
    fn campo_citta(&mut self, ok: bool, q: D2D_RECT_F, testo: &str) {
        self.pieno(q, 13.0, col(ACCENTO, 0.16));
        self.zona(ok, q, HitId::Citta);
        let (x0, x1, cy) = (q.left + 12.0, q.right - 12.0, (q.top + q.bottom) * 0.5);
        if testo.is_empty() {
            let riga = D2D_RECT_F {
                left: x0 + 6.0,
                ..q
            };
            self.testo(tr("La tua città, poi Invio"), riga, 12.5, M, Sx, bianco(T2));
        }
        // A long name shows its end, where it is typed
        let mut da = 0;
        while self.car.larghezza(&testo[da..], 13.5, S) > x1 - x0 - 4.0 {
            let Some(c) = testo[da..].chars().next() else {
                break;
            };
            da += c.len_utf8();
        }
        let visto = &testo[da..];
        let mut w = 0.0;
        if !visto.is_empty() {
            let riga = D2D_RECT_F { left: x0, ..q };
            self.testo(visto, riga, 13.5, S, Sx, bianco(T1));
            // Uno spazio in fondo non si misura: si conta a parte
            let coda = visto.len() - visto.trim_end().len();
            w = self.car.larghezza(visto.trim_end(), 13.5, S) + 3.8 * coda as f32;
        }
        self.pieno(r(x0 + w + 1.0, cy - 8.0, 1.6, 16.0), 0.8, col(ACCENTO, 1.0));
    }

    /// Il meteo delle prossime ore e dei prossimi giorni.
    fn previsioni(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        let (me, cy) = (&d.weather, y + 5.0);
        let h = m.hover[HitId::ProcEsci as usize];
        self.cerchio(sx + 11.0, cy, 13.0, bianco(0.08 + 0.10 * h));
        self.icona("caret-left!", sx + 11.0, cy, 14.0, bianco(T2 + 0.35 * h));
        self.zona(ok, r(sx - 4.0, cy - 15.0, 30.0, 30.0), HitId::ProcEsci);
        let typing = m.scrive.as_ref().filter(|s| s.citta);
        if let Some(s) = typing {
            self.campo_citta(ok, r(sx + 32.0, cy - 13.0, dx - sx - 32.0, 26.0), &s.testo);
        } else {
            let t = tr("Cambia città");
            let w = self.car.larghezza(t, 11.5, S) + 24.0;
            let (q, h) = (
                r(dx - w, cy - 13.0, w, 26.0),
                m.hover[HitId::Citta as usize],
            );
            self.pieno(q, 13.0, bianco(0.08 + 0.10 * h));
            self.testo(t, q, 11.5, S, Centro, bianco(T2 + 0.35 * h));
            self.zona(ok, q, HitId::Citta);
            let titolo = match d.citta_problema {
                Some(CityProblem::NotFound) => {
                    tr("Città non trovata: prova il nome completo").into()
                }
                Some(CityProblem::Offline) => tr("Non riesco a collegarmi, riprova").into(),
                Some(CityProblem::Searching) => tr("Cerco...").into(),
                None if me.available => format!(
                    "{} · {}°, {}",
                    me.city,
                    gradi(me.temp_c),
                    crate::monitors::wmo_desc(me.wmo_code)
                ),
                None => tr("Meteo").into(),
            };
            self.testo(
                &titolo,
                D2D_RECT_F {
                    left: sx + 32.0,
                    top: y - 5.0,
                    right: dx - w - 10.0,
                    bottom: y + 15.0,
                },
                14.0,
                S,
                Sx,
                match d.citta_problema {
                    Some(CityProblem::NotFound | CityProblem::Offline) => col(ARANCIO, 1.0),
                    Some(CityProblem::Searching) | None => bianco(T1),
                },
            );
            // What the original leaves out: how it feels, the air, the wind, and old numbers said so
            if me.available && !me.ore.is_empty() {
                let mut dettagli = tf(
                    "Percepiti {}° · Umidità {}% · Vento {} km/h",
                    &[&me.feels_like_c, &me.humidity, &me.wind_kmh],
                );
                if me.stale {
                    dettagli = format!("{dettagli} · {}", tr("dati vecchi"));
                }
                self.testo(
                    &dettagli,
                    D2D_RECT_F {
                        left: sx + 32.0,
                        top: y + 12.0,
                        right: dx,
                        bottom: y + 26.0,
                    },
                    10.5,
                    M,
                    Sx,
                    bianco(T3),
                );
            }
        }
        if me.ore.is_empty() && me.giorni.is_empty() {
            self.testo(
                tr("Previsioni in arrivo…"),
                r(sx, y + 70.0, dx - sx, 24.0),
                12.5,
                M,
                Centro,
                bianco(T3),
            );
            return;
        }
        let (alto, base) = (y + 26.0, self.alfa);
        if !me.ore.is_empty() {
            let q = r(sx, alto, dx - sx, 70.0);
            self.tessera(q, 18.0, 0.0);
            let passo = (dx - sx - 12.0) / me.ore.len() as f32;
            for (i, (ora, codice, giorno, t)) in me.ore.iter().enumerate() {
                let x = sx + 6.0 + passo * i as f32;
                let (ico, c) = meteo(*codice, *giorno);
                self.testo(
                    &ora_intera(*ora),
                    r(x, alto + 7.0, passo, 15.0),
                    10.5,
                    M,
                    Centro,
                    bianco(T2),
                );
                self.icona(ico, x + passo * 0.5, alto + 34.0, 19.0, col(c, 1.0));
                self.testo(
                    &format!("{}°", gradi(*t)),
                    r(x, alto + 47.0, passo, 17.0),
                    12.5,
                    S,
                    Centro,
                    bianco(T1),
                );
            }
        }
        let (alto, vuoto) = (alto + 78.0, 8.0);
        let passo = (dx - sx + vuoto) / me.giorni.len().max(1) as f32;
        for (i, (giorno, codice, min, max)) in me.giorni.iter().enumerate() {
            let q = r(sx + passo * i as f32, alto, passo - vuoto, 62.0);
            self.alfa = base * cascata(m, i);
            self.tessera(q, 16.0, 0.0);
            let (ico, c) = meteo(*codice, true);
            self.testo(
                crate::monitors::giorno(*giorno as usize),
                D2D_RECT_F {
                    left: q.left + 11.0,
                    top: alto + 8.0,
                    right: q.right - 30.0,
                    bottom: alto + 26.0,
                },
                12.0,
                S,
                Sx,
                bianco(T1),
            );
            self.icona(ico, q.right - 20.0, alto + 18.0, 19.0, col(c, 1.0));
            self.testo(
                &format!("{}° / {}°", gradi(*min), gradi(*max)),
                D2D_RECT_F {
                    left: q.left + 11.0,
                    top: alto + 36.0,
                    right: q.right - 6.0,
                    bottom: alto + 54.0,
                },
                11.5,
                M,
                Sx,
                bianco(T2),
            );
        }
        self.alfa = base;
    }

    /// Andamento con riempimento sfumato; la scala arriva almeno fino a `cima`.
    pub(crate) fn traccia(&self, v: &[f32], cima: f32, q: D2D_RECT_F, c: [u8; 3]) {
        if v.len() < 3 {
            return;
        }
        let max = v.iter().copied().fold(cima, f32::max);
        let passo = (q.right - q.left) / (v.len() - 1) as f32;
        let p = |i: usize| {
            pt(
                q.left + passo * i as f32,
                q.bottom - 4.0 - (v[i] / max) * (q.bottom - q.top - 10.0),
            )
        };
        let curva = |s: &ID2D1GeometrySink| unsafe {
            for i in 1..v.len() {
                let (a, b) = (p(i - 1), p(i));
                let mx = (a.X + b.X) * 0.5;
                s.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: pt(mx, a.Y),
                    point2: pt(mx, b.Y),
                    point3: b,
                });
            }
        };
        let area = self.percorso(|s| unsafe {
            s.BeginFigure(pt(q.left, q.bottom), D2D1_FIGURE_BEGIN_FILLED);
            s.AddLine(p(0));
            curva(s);
            s.AddLine(pt(q.right, q.bottom));
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        });
        let linea = self.percorso(|s| unsafe {
            s.BeginFigure(p(0), D2D1_FIGURE_BEGIN_HOLLOW);
            curva(s);
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        // Gli angoli seguono quelli della tessera che lo contiene
        self.dentro(
            D2D_RECT_F {
                top: q.top - 40.0,
                ..q
            },
            19.0,
            || unsafe {
                if let Some(a) = area {
                    self.rt.FillGeometry(&a, self.pen(col(c, 0.16)), None);
                }
                if let Some(l) = linea {
                    self.rt
                        .DrawGeometry(&l, self.pen(col(c, 0.9)), 1.6, &self.tondo);
                }
            },
        );
    }

    fn timer(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        let t = &d.timer;
        let (cx, cy, raggio) = (sx + 83.0, y + 83.0, 73.0);
        let q = m.anello.pos.clamp(0.0, 1.0);
        self.cerchio(cx, cy, raggio - 6.0, bianco(0.04));
        let (h, p) = if t.in_corso() {
            (0.0, 0.0)
        } else {
            (
                m.hover[HitId::TimerAnello as usize],
                m.press[HitId::TimerAnello as usize],
            )
        };
        if !t.in_corso() {
            // Da fermo si gira come una manopola: un giro è un'ora
            self.zona(
                ok,
                r(cx - 86.0, cy - 86.0, 172.0, 172.0),
                HitId::TimerAnello,
            );
            if ok {
                self.anello = Some((cx, cy));
            }
            for i in 0..12 {
                let a = i as f32 / 12.0 * std::f32::consts::TAU;
                self.cerchio(
                    cx + a.sin() * (raggio - 9.0),
                    cy - a.cos() * (raggio - 9.0),
                    if i % 3 == 0 { 1.5 } else { 1.0 },
                    bianco((0.22 + 0.4 * h) * if i % 3 == 0 { 1.0 } else { 0.7 }),
                );
            }
        }
        self.arco(cx, cy, raggio, 1.0, 3.0, bianco(0.14 + 0.06 * h));
        self.arco(cx, cy, raggio, q, 3.0, col(ACCENTO, 1.0));
        // Una goccia di luce in testa all'arco
        let a = q * std::f32::consts::TAU;
        let (gx, gy) = (cx + a.sin() * raggio, cy - a.cos() * raggio);
        self.cerchio(
            gx,
            gy,
            8.0 + 3.0 * h + 1.5 * p,
            col(ACCENTO, 0.25 + 0.10 * h),
        );
        self.cerchio(gx, gy, 4.6 + 1.6 * h, bianco(1.0));
        self.rullo(
            &m.conto,
            r(cx - 60.0, cy - 26.0, 120.0, 40.0),
            if t.remaining_secs < 3600 { 31.0 } else { 25.0 },
            500,
            Centro,
            bianco(T1),
        );
        let stato = if !t.etichetta.is_empty() && (t.running || t.remaining_secs < t.total_secs) {
            t.etichetta.as_str()
        } else if t.running {
            tr("in corso")
        } else if t.in_corso() {
            tr("in pausa")
        } else {
            tr("pronto")
        };
        self.testo(
            stato,
            r(cx - 50.0, cy + 14.0, 100.0, 18.0),
            11.5,
            M,
            Centro,
            bianco(T2),
        );

        // Comandi e durate
        let bx = sx + 184.0;
        let (hs, ps) = (
            m.hover[HitId::TimerStartPause as usize],
            m.press[HitId::TimerStartPause as usize],
        );
        let (x, by) = (bx + 27.0, y + 24.0);
        self.pulsante_tondo(x, by, 24.0, hs, ps, col(ACCENTO, 0.24 + 0.12 * hs), |se| {
            se.icona(
                if t.running { "pause+" } else { "play+" },
                x + if t.running { 0.0 } else { 1.5 },
                by,
                22.0,
                bianco(1.0),
            );
        });
        self.zona(
            ok,
            r(x - 28.0, by - 28.0, 56.0, 56.0),
            HitId::TimerStartPause,
        );
        let (hr, pr) = (
            m.hover[HitId::TimerReset as usize],
            m.press[HitId::TimerReset as usize],
        );
        let x2 = bx + 91.0;
        self.pulsante_tondo(x2, by, 24.0, hr, 0.0, bianco(0.11 + 0.08 * hr), |se| {
            se.attorno(x2, by, 1.0, giro_annulla(pr), || {
                se.icona("arrow-counter-clockwise!", x2, by, 20.0, bianco(0.95))
            });
        });
        self.zona(ok, r(x2 - 28.0, by - 28.0, 56.0, 56.0), HitId::TimerReset);
        let durate = [
            (HitId::TimerPreset5, "5 min", 300),
            (HitId::TimerPreset15, "15 min", 900),
            (HitId::TimerPreset25, "25 min", 1500),
            (HitId::TimerAddMin, "+1 min", 0),
        ];
        for (i, (id, nome, s)) in durate.into_iter().enumerate() {
            let q = r(
                bx + 62.0 * (i % 2) as f32,
                y + 56.0 + 35.0 * (i / 2) as f32,
                56.0,
                30.0,
            );
            let h = m.hover[id as usize];
            let scelto = s > 0 && t.total_secs == s;
            let (px, py) = ((q.left + q.right) * 0.5, (q.top + q.bottom) * 0.5);
            // A preset waits while a countdown runs or is paused: it must not end it.
            let attivo = s == 0 || !t.in_corso();
            let prima = self.alfa;
            if !attivo {
                self.alfa = prima * 0.6;
            }
            self.attorno(
                px,
                py,
                1.0 + 0.03 * h - 0.07 * m.press[id as usize],
                0.0,
                || {
                    self.tessera(q, 11.0, h);
                    self.pieno(q, 11.0, col(ACCENTO, if scelto { 0.26 } else { 0.0 }));
                    self.testo(
                        nome,
                        q,
                        12.0,
                        S,
                        Centro,
                        bianco(if scelto { 1.0 } else { 0.85 }),
                    );
                },
            );
            self.alfa = prima;
            self.zona(ok && attivo, q, id);
        }

        self.scrivi_timer(
            ok,
            D2D_RECT_F {
                left: bx,
                top: y + 130.0,
                right: dx,
                bottom: y + 166.0,
            },
            m,
        );

        // Selettore: si gira con la rotella; in alto i numeri più grandi
        let q = r(sx + 324.0, y, dx - sx - 324.0, 121.0);
        self.tessera(q, RAGGIO, 0.0);
        let (cx, cy) = ((q.left + q.right) * 0.5, y + 60.5);
        let libero = if t.in_corso() { 0.45 } else { 1.0 };
        // Tacche come su una ghiera, che scorrono con i numeri
        for k in -14..=14 {
            let dist = k as f32 / 4.0 - m.ruota.pos.fract()
                + if m.ruota.pos.fract() > 0.5 { 1.0 } else { 0.0 };
            if dist.abs() > 1.95 {
                continue;
            }
            let ty = cy - (dist * 0.52).sin() * 60.0;
            let lunga = if k % 4 == 0 { 13.0 } else { 7.0 };
            self.pieno(
                r(q.left + 14.0, ty - 0.6, lunga, 1.2),
                0.6,
                bianco(0.38 * libero * (1.0 - dist.abs() / 2.0)),
            );
        }
        self.pieno(
            r(q.left + 14.0, cy - 1.0, 22.0, 2.0),
            1.0,
            col(ACCENTO, libero),
        );
        let base = self.alfa;
        let pos = m.ruota.pos.clamp(-0.4, DURATE as f32 - 0.6);
        for k in -2..=2 {
            let i = pos.round() as i32 + k;
            let dist = i as f32 - pos;
            if i < 0 || i as usize >= DURATE || dist.abs() > 2.3 {
                continue;
            }
            // Il tamburo: verso i bordi i numeri si stringono e svaniscono
            let a = dist * 0.52;
            let (ny, k) = (cy - a.sin() * 56.0, a.cos());
            self.alfa = base * libero * (1.0 - dist.abs() * 0.48).clamp(0.0, 1.0);
            self.attorno(
                cx - 14.0,
                ny,
                (0.55 + 0.45 * k) * (1.0 - 0.10 * dist.abs().min(1.0)),
                0.0,
                || {
                    self.testo(
                        &minuti(i as usize).to_string(),
                        r(cx - 64.0, ny - 18.0, 74.0, 36.0),
                        23.0,
                        if dist.abs() < 0.5 { S } else { 500 },
                        Dx,
                        bianco(T1),
                    );
                },
            );
        }
        self.alfa = base * libero;
        self.testo(
            "min",
            r(cx + 17.0, cy - 12.0, 50.0, 26.0),
            14.0,
            S,
            Sx,
            bianco(T2),
        );
        self.alfa = base;
        for (id, s, ay) in [
            (HitId::MinutiPiu, "caret-up!", y + 18.0),
            (HitId::MinutiMeno, "caret-down!", y + 103.0),
        ] {
            let h = m.hover[id as usize];
            let x = q.right - 18.0;
            self.cerchio(x, ay, 10.0, bianco((0.06 + 0.10 * h) * libero));
            self.icona(s, x, ay, 10.0, bianco((T2 + 0.3 * h) * libero));
            // Tutta la metà fa da pulsante
            self.zona(
                ok && !t.in_corso(),
                r(
                    q.left,
                    if id == HitId::MinutiPiu { y } else { cy + 15.0 },
                    q.right - q.left,
                    45.0,
                ),
                id,
            );
        }
    }

    /// Il campo dove si scrive "20 pizza" o "18:30 riunione".
    fn scrivi_timer(&mut self, ok: bool, q: D2D_RECT_F, m: &MotionState) {
        // Non ha capito: una scossetta, che si spegne subito
        let no = if m.scossa < 0.45 {
            (m.scossa * 42.0).sin() * 6.0 * (-m.scossa * 9.0).exp()
        } else {
            0.0
        };
        let q = D2D_RECT_F {
            left: q.left + no,
            right: q.right + no,
            ..q
        };
        let h = m.hover[HitId::TimerScrivi as usize];
        let cy = (q.top + q.bottom) * 0.5;
        self.tessera(q, 13.0, h);
        self.zona(ok, q, HitId::TimerScrivi);
        self.icona("keyboard", q.left + 20.0, cy, 17.0, bianco(T2 + 0.2 * h));
        let (x0, mut x1) = (q.left + 37.0, q.right - 13.0);
        let riga = |a: f32, b: f32| D2D_RECT_F {
            left: a,
            top: q.top,
            right: b,
            bottom: q.bottom,
        };
        let Some(s) = &m.scrive else {
            self.testo(
                tr("Scrivi: 20 pizza, oppure 18:30 riunione"),
                riga(x0, x1),
                12.5,
                M,
                Sx,
                bianco(T2 + 0.15 * h),
            );
            return;
        };
        self.pieno(q, 13.0, col(ACCENTO, 0.16));
        // A destra si vede già cosa ha capito, read as the app will read it (Hindi and Hinglish too)
        let adesso = crate::monitors::secondi_del_giorno();
        let capito = beekeeper_core::panel::timer::typed_here(&s.testo);
        let detto = match &capito {
            Some(c) => {
                let fine = (adesso + c.secs) % 86_400;
                format!(
                    "{} · {}",
                    crate::monitors::timer::orologio(c.secs),
                    tf(
                        "suona alle {}",
                        &[&crate::monitors::ora(
                            (fine / 3600) as u16,
                            (fine / 60 % 60) as u16
                        )]
                    )
                )
            }
            None if s.no => tr("Prima i minuti o l'ora").to_string(),
            None => String::new(),
        };
        if !detto.is_empty() {
            let w = self.car.larghezza(&detto, 12.0, S);
            self.testo(
                &detto,
                riga(x1 - w - 4.0, x1),
                12.0,
                S,
                Dx,
                if capito.is_some() {
                    bianco(T2)
                } else {
                    col(ARANCIO, 1.0)
                },
            );
            x1 -= w + 16.0;
        }
        // Se non ci sta, si vede la fine: è lì che si scrive
        let mut da = 0;
        while self.car.larghezza(&s.testo[da..], 13.5, S) > x1 - x0 - 4.0 {
            let Some(c) = s.testo[da..].chars().next() else {
                break;
            };
            da += c.len_utf8();
        }
        let visto = &s.testo[da..];
        self.testo(visto, riga(x0, x1 + 8.0), 13.5, S, Sx, bianco(T1));
        // Uno spazio in fondo non si misura: si conta a parte
        let coda = visto.len() - visto.trim_end().len();
        let w = if visto.is_empty() {
            0.0
        } else {
            self.car.larghezza(visto.trim_end(), 13.5, S) + 3.8 * coda as f32
        };
        self.pieno(r(x0 + w + 1.0, cy - 8.0, 1.6, 16.0), 0.8, col(ACCENTO, 1.0));
    }

    /// Una scheda per agente: un anello per la sessione, uno per la settimana. Oltre tre, schede basse su due file.
    fn agenti(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        let n = d.agenti.len().min(6);
        if n == 0 {
            let cx = (sx + dx) * 0.5;
            self.icona("robot", cx, y + 60.0, 34.0, bianco(T3));
            self.testo(
                tr("Ancora niente"),
                r(cx - 160.0, y + 88.0, 320.0, 22.0),
                14.5,
                S,
                Centro,
                bianco(T1),
            );
            self.testo(
                tr("Le quote compaiono quando usi un agente in T3 Code"),
                r(cx - 220.0, y + 110.0, 440.0, 20.0),
                12.0,
                M,
                Centro,
                bianco(T2),
            );
            return;
        }
        let base = self.alfa;
        let basse = n > 3;
        let colonne = if basse { 3 } else { n };
        let w = (dx - sx - 10.0 * (colonne - 1) as f32) / colonne as f32;
        let nella_pillola = if d.config.in_vista.contains(&crate::voci::Voce::Agente) {
            crate::voci::agenti(d)
        } else {
            Vec::new()
        };
        let rimasta = d.config.quota_rimasta;
        let raggruppati = d.agenti.iter().any(|a| !a.gruppo.is_empty());
        for (i, a) in d.agenti.iter().take(n).enumerate() {
            let t = cascata(m, i);
            self.alfa = base * t;
            let h = if basse { 78.0 } else { 166.0 };
            let q = r(
                sx + (w + 10.0) * (i % colonne) as f32,
                y + 88.0 * (i / colonne) as f32 + salita(t),
                w,
                h,
            );
            // Quello con la stella piena è nella pillola; un clic su un altro lo sostituisce
            let id = HitId::AGENTE[i];
            let hov = m.hover[id as usize];
            let scelto = nella_pillola.iter().any(|s| std::ptr::eq(*s, a));
            self.tessera(q, 20.0, hov);
            let (tx, ty) = (q.right - 19.0, q.top + if basse { 17.0 } else { 21.0 });
            self.icona(
                if scelto { "star+" } else { "star" },
                tx,
                ty,
                14.0,
                if scelto {
                    col(ACCENTO, 1.0)
                } else {
                    bianco(T3 + 0.45 * hov)
                },
            );
            self.zona(ok, q, id);
            if basse {
                let intero = a.chiave();
                let nome = if self.car.larghezza(&intero, 12.5, S) < w - 63.0 || a.gruppo.is_empty()
                {
                    &intero
                } else {
                    &a.gruppo
                };
                let logo = crate::loghi::di(&a.nome);
                if let Some(l) = logo {
                    self.icona_app(
                        l,
                        r(q.left + 12.0, q.top + 8.5, 17.0, 17.0),
                        ACCENTO,
                        "robot",
                    );
                }
                let nx = if logo.is_some() { 33.0 } else { 14.0 };
                self.testo(
                    nome,
                    r(q.left + nx, q.top + 8.0, w - nx - 28.0, 18.0),
                    12.5,
                    S,
                    Sx,
                    bianco(T1),
                );
                for (k, l) in a.limiti.iter().enumerate() {
                    let (v, ry) = (l.quota(rimasta), q.top + 30.0 + 21.0 * k as f32);
                    self.testo(
                        &l.nome(),
                        r(q.left + 14.0, ry, 58.0, 16.0),
                        10.5,
                        M,
                        Sx,
                        bianco(T2),
                    );
                    let largo = w - 14.0 - 60.0 - 48.0;
                    self.pieno(r(q.left + 74.0, ry + 6.0, largo, 4.0), 2.0, bianco(0.13));
                    if v.arco >= 0.005 {
                        self.pieno(
                            r(q.left + 74.0, ry + 6.0, (largo * v.arco * t).max(4.0), 4.0),
                            2.0,
                            col(colore_quota(l.adesso() as i32), 1.0),
                        );
                    }
                    self.testo(
                        &v.numero(),
                        r(q.right - 50.0, ry, 38.0, 16.0),
                        11.0,
                        S,
                        Dx,
                        bianco(T1),
                    );
                }
                continue;
            }
            match crate::loghi::di(&a.nome) {
                Some(l) => self.icona_app(
                    l,
                    r(q.left + 12.0, q.top + 10.0, 22.0, 22.0),
                    ACCENTO,
                    "robot",
                ),
                None => self.icona("robot", q.left + 23.0, q.top + 21.0, 17.0, bianco(0.92)),
            }
            self.testo(
                &a.nome,
                r(q.left + 38.0, q.top + 10.0, w - 68.0, 22.0),
                13.5,
                S,
                Sx,
                bianco(T1),
            );
            // Di quali modelli è la quota
            self.testo(
                &a.gruppo,
                r(q.left + 38.0, q.top + 28.0, w - 50.0, 16.0),
                11.0,
                M,
                Sx,
                bianco(T2),
            );
            // Con una sola finestra l'anello sta in mezzo
            let passo = (w - 12.0) / a.limiti.len().max(1) as f32;
            for (k, l) in a.limiti.iter().enumerate() {
                let v = l.quota(rimasta);
                let (cx, cy) = (
                    q.left + 6.0 + passo * (k as f32 + 0.5),
                    q.top + if raggruppati { 82.0 } else { 73.0 },
                );
                self.arco(cx, cy, 27.0, 1.0, 4.0, bianco(0.13));
                if v.arco >= 0.005 {
                    crate::voci::sfumato(v, t, |da, a, c| {
                        self.arco_da(cx, cy, 27.0, da, a, 4.0, col(c, 1.0))
                    });
                }
                self.testo(
                    &v.numero(),
                    r(cx - 27.0, cy - 14.0, 54.0, 20.0),
                    13.0,
                    S,
                    Centro,
                    bianco(T1),
                );
                self.testo(
                    crate::agenti::parola(rimasta),
                    r(cx - 27.0, cy + 2.0, 54.0, 13.0),
                    8.8,
                    M,
                    Centro,
                    bianco(T2),
                );
                self.testo(
                    &l.nome(),
                    r(cx - passo * 0.5, cy + 35.0, passo, 17.0),
                    11.5,
                    S,
                    Centro,
                    bianco(T1),
                );
                // Quanto manca a ripartire da zero
                self.testo(
                    &l.quando().unwrap_or_else(|| {
                        if l.adesso() < 0.5 {
                            tr("non usata").into()
                        } else {
                            String::new()
                        }
                    }),
                    r(cx - passo * 0.5, cy + 51.0, passo, 16.0),
                    10.5,
                    M,
                    Centro,
                    bianco(T2),
                );
            }
        }
        self.alfa = base;
    }

    /// Gli ultimi testi e immagini copiati.
    fn appunti(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        let n = d.appunti.len();
        let cx = (sx + dx) * 0.5;
        if n == 0 {
            let (titolo, sotto) = if d.config.appunti {
                (
                    tr("Ancora niente"),
                    tr("Quello che copi compare qui. Resta solo in memoria, mai su disco"),
                )
            } else {
                (tr("Appunti spenti"), tr("Si accendono dalle impostazioni"))
            };
            self.icona("clipboard-text", cx, y + 60.0, 34.0, bianco(T3));
            self.testo(
                titolo,
                r(cx - 160.0, y + 88.0, 320.0, 22.0),
                14.5,
                S,
                Centro,
                bianco(T1),
            );
            self.testo(
                sotto,
                r(cx - 220.0, y + 110.0, 440.0, 20.0),
                12.0,
                M,
                Centro,
                bianco(T2),
            );
            return;
        }
        let base = self.alfa;
        self.testo(
            tr("Appunti"),
            r(sx, y - 5.0, 100.0, 20.0),
            14.0,
            S,
            Sx,
            bianco(T1),
        );
        let wt = self.car.larghezza(tr("Appunti"), 14.0, S);
        self.testo(
            tr("un clic per ricopiare"),
            r(sx + wt + 8.0, y - 4.0, 200.0, 20.0),
            12.0,
            M,
            Sx,
            bianco(T2),
        );
        let hs = m.hover[HitId::RitSvuota as usize];
        self.cerchio(dx - 11.0, y + 5.0, 13.0, bianco(0.08 + 0.10 * hs));
        self.icona("trash", dx - 11.0, y + 5.0, 14.0, bianco(T2 + 0.35 * hs));
        self.zona(ok, r(dx - 25.0, y - 9.0, 28.0, 28.0), HitId::RitSvuota);

        const LARGA: f32 = 120.5;
        let passo = (dx - sx - LARGA) / (RITAGLI - 1) as f32;
        for v in &d.appunti {
            let Some(t) = m.ritagli.iter().find(|t| t.id == v.id) else {
                continue;
            };
            let pos = t.x.pos - m.rit_scroll.pos;
            let lato = if pos < 0.0 {
                1.0 + pos
            } else {
                (RITAGLI as f32 - pos).min(1.0)
            };
            if lato <= 0.01 {
                continue;
            }
            let q = r(sx + pos * passo, y + 25.0, LARGA, 133.0);
            let posto = pos.round();
            let (mut hov, mut via, mut premuto) = (0.0, 0.0, 0.0);
            if (0.0..RITAGLI as f32).contains(&posto) && (pos - posto).abs() < 0.25 {
                let s = posto as usize;
                let (id, x) = (HitId::RITAGLIO[s], HitId::RITAGLIO_VIA[s]);
                via = m.hover[x as usize];
                hov = m.hover[id as usize].max(via);
                premuto = m.press[id as usize];
                self.zona(ok, q, id);
                self.zona(ok, r(q.right - 27.0, q.top + 1.0, 26.0, 26.0), x);
                if ok {
                    self.ritagli_in_vista[s] = Some(v.id);
                }
            }
            let k = balzo(t.eta);
            self.alfa = base * lato * k.clamp(0.0, 1.0);
            let (mx, my) = ((q.left + q.right) * 0.5, (q.top + q.bottom) * 0.5);
            let scala = (0.6 + 0.4 * k).max(0.01) * (1.0 + 0.015 * hov - 0.05 * premuto);
            self.attorno(mx, my, scala, 0.0, || {
                self.tessera(q, 17.0, hov);
                match &v.cosa {
                    Cosa::Testo(_) => {
                        let corto = v.anteprima.chars().count() <= 24;
                        let (corpo, lato) = if corto { (14.0, Centro) } else { (11.0, Sx) };
                        let area = D2D_RECT_F {
                            left: q.left + 11.0,
                            top: q.top + 11.0,
                            right: q.right - 11.0,
                            bottom: q.bottom - 27.0,
                        };
                        self.testo_in(
                            &v.anteprima,
                            area,
                            corpo,
                            if corto { S } else { M },
                            lato,
                            true,
                            bianco(0.92),
                        );
                    }
                    Cosa::Immagine { mini, .. } => {
                        // Intera, senza tagli
                        let (aw, ah) = (LARGA - 14.0, 98.0);
                        let s = (aw / mini.w as f32).min(ah / mini.h as f32);
                        let (w, h) = (mini.w as f32 * s, mini.h as f32 * s);
                        self.miniatura(
                            v.id,
                            mini,
                            r(mx - w * 0.5, q.top + 7.0 + (ah - h) * 0.5, w, h),
                            9.0,
                        );
                    }
                }
                let eta = v.quando.elapsed().as_secs() as i64;
                let quando = if eta < 60 {
                    tr("adesso").to_string()
                } else {
                    tf("{} fa", &[&crate::t3::durata(eta)])
                };
                let (s, t) = match &v.cosa {
                    Cosa::Testo(_) => ("text-aa", quando),
                    _ => ("image", v.anteprima.to_string()),
                };
                self.icona(s, q.left + 17.0, q.bottom - 14.0, 11.0, bianco(T3));
                self.testo(
                    &t,
                    r(q.left + 28.0, q.bottom - 23.0, LARGA - 34.0, 18.0),
                    10.5,
                    M,
                    Sx,
                    bianco(T3),
                );
                // Ricopiato: la spunta copre la tessera per un attimo
                if let Some((_, e)) = m.copiato.filter(|c| c.0 == v.id) {
                    let a = (1.0 - ((e - 0.9) / 0.4).clamp(0.0, 1.0)) * entra(e);
                    self.pieno(q, 17.0, rgba(20, 24, 40, 0.78 * a));
                    self.attorno(mx, my - 8.0, balzo(e).max(0.01), 0.0, || {
                        self.icona("check-circle", mx, my - 8.0, 34.0, col(VERDE, a))
                    });
                    self.testo(
                        tr("Copiato"),
                        r(q.left, my + 14.0, LARGA, 20.0),
                        12.5,
                        S,
                        Centro,
                        bianco(T1 * a),
                    );
                } else {
                    self.icona(
                        "x-circle",
                        q.right - 14.0,
                        q.top + 14.0,
                        17.0,
                        bianco((0.60 + 0.38 * via) * hov),
                    );
                }
            });
        }
        self.alfa = base;
        if n > RITAGLI {
            let (w, dentro) = (56.0, 56.0 * RITAGLI as f32 / n as f32);
            let f = (m.rit_scroll.pos / (n - RITAGLI) as f32).clamp(0.0, 1.0);
            self.pieno(r(cx - w * 0.5, y + 163.0, w, 3.0), 1.5, bianco(0.12));
            self.pieno(
                r(cx - w * 0.5 + (w - dentro) * f, y + 163.0, dentro, 3.0),
                1.5,
                bianco(0.55),
            );
        }
    }

    /// Ripiano: i file lasciati qui, pronti da riprendere.
    fn ripiano(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        let base = self.alfa;
        let sopra = m.rilascio.pos.clamp(0.0, 1.0);
        let n = d.ripiano.len();
        let cx = (sx + dx) * 0.5;

        if n > 0 && sopra < 0.99 {
            let vis = base * (1.0 - sopra * 1.8).max(0.0);
            self.alfa = vis;
            let quanti = if n == 1 {
                tr("1 elemento").to_string()
            } else {
                tf("{} elementi", &[&n])
            };
            self.testo(
                tr("Ripiano"),
                r(sx, y - 5.0, 100.0, 20.0),
                14.0,
                S,
                Sx,
                bianco(T1),
            );
            let wt = self.car.larghezza(tr("Ripiano"), 14.0, S);
            self.testo(
                &quanti,
                r(sx + wt + 8.0, y - 4.0, 120.0, 20.0),
                12.0,
                M,
                Sx,
                bianco(T2),
            );
            let hs = m.hover[HitId::RipSvuota as usize];
            self.cerchio(dx - 11.0, y + 5.0, 13.0, bianco(0.08 + 0.10 * hs));
            self.icona("trash", dx - 11.0, y + 5.0, 14.0, bianco(T2 + 0.35 * hs));
            self.zona(ok, r(dx - 25.0, y - 9.0, 28.0, 28.0), HitId::RipSvuota);
            if n > 1 {
                let ht = m.hover[HitId::RipTutti as usize];
                let q = r(dx - 146.0, y - 8.0, 114.0, 26.0);
                self.pieno(q, 13.0, bianco(0.10 + 0.08 * ht));
                self.icona("stack", q.left + 16.0, y + 5.0, 13.0, bianco(0.85));
                self.testo(
                    tr("Trascina tutti"),
                    D2D_RECT_F {
                        left: q.left + 28.0,
                        ..q
                    },
                    11.5,
                    S,
                    Sx,
                    bianco(T1),
                );
                self.zona(ok, q, HitId::RipTutti);
            }

            const LARGA: f32 = 96.0;
            let passo = (dx - sx - LARGA) / (POSTI - 1) as f32;
            for v in &d.ripiano {
                let Some(t) = m.tessere.iter().find(|t| t.id == v.id) else {
                    continue;
                };
                let pos = t.x.pos - m.rip_scroll.pos;
                // Sfuma chi esce dai lati
                let lato = if pos < 0.0 {
                    1.0 + pos
                } else {
                    (POSTI as f32 - pos).min(1.0)
                };
                if lato <= 0.01 {
                    continue;
                }
                let q = r(sx + pos * passo, y + 25.0, LARGA, 133.0);
                let posto = pos.round();
                let mut hov = 0.0;
                let mut via = None;
                let mut premuto = 0.0;
                if (0.0..POSTI as f32).contains(&posto) && (pos - posto).abs() < 0.25 {
                    let s = posto as usize;
                    let (id, x) = (HitId::RIPIANO[s], HitId::RIPIANO_VIA[s]);
                    hov = m.hover[id as usize].max(m.hover[x as usize]);
                    premuto = m.press[id as usize];
                    via = Some(m.hover[x as usize]);
                    self.zona(ok, q, id);
                    self.zona(ok, r(q.right - 27.0, q.top + 1.0, 26.0, 26.0), x);
                    if ok {
                        self.ripiano_in_vista[s] = Some(v.id);
                    }
                }
                let k = balzo(t.eta);
                self.alfa = vis * lato * k.clamp(0.0, 1.0);
                let mx = (q.left + q.right) * 0.5;
                let scala = (0.6 + 0.4 * k).max(0.01) * (1.0 + 0.02 * hov - 0.05 * premuto);
                self.attorno(mx, (q.top + q.bottom) * 0.5, scala, 0.0, || {
                    self.tessera(q, 17.0, hov);
                    let l = 62.0;
                    let iy = q.top + 16.0 - 2.0 * hov;
                    self.icona_app(
                        &format!("file:{}", v.percorso),
                        r(mx - l * 0.5, iy, l, l),
                        [120, 130, 160],
                        "file",
                    );
                    let nome = D2D_RECT_F {
                        left: q.left + 7.0,
                        top: q.top + 85.0,
                        right: q.right - 7.0,
                        bottom: q.bottom - 8.0,
                    };
                    self.testo_in(&v.nome, nome, 11.5, M, Centro, true, bianco(0.90));
                    if let Some(h) = via {
                        self.icona(
                            "x-circle",
                            q.right - 14.0,
                            q.top + 14.0,
                            17.0,
                            bianco((0.60 + 0.38 * h) * hov),
                        );
                    }
                });
            }
            // Barretta di scorrimento
            if n > POSTI {
                self.alfa = vis;
                let (w, dentro) = (56.0, 56.0 * POSTI as f32 / n as f32);
                let f = (m.rip_scroll.pos / (n - POSTI) as f32).clamp(0.0, 1.0);
                self.pieno(r(cx - w * 0.5, y + 163.0, w, 3.0), 1.5, bianco(0.12));
                self.pieno(
                    r(cx - w * 0.5 + (w - dentro) * f, y + 163.0, dentro, 3.0),
                    1.5,
                    bianco(0.55),
                );
            }
        }

        if n == 0 || sopra > 0.01 {
            // Con dei file sul ripiano la zona di rilascio lascia il posto prima che tornino in vista
            self.alfa = base
                * if n == 0 {
                    1.0
                } else {
                    ((sopra - 0.4) / 0.6).max(0.0)
                };
            let g = 2.0 * sopra;
            let q = r(
                sx + 1.0 - g,
                y - 3.0 - g,
                dx - sx - 2.0 + 2.0 * g,
                166.0 + 2.0 * g,
            );
            self.pieno(q, 24.0, bianco(0.045 * (1.0 - sopra)));
            self.pieno(q, 24.0, col(ACCENTO, 0.20 * sopra));
            self.tratteggio(
                q,
                24.0,
                -m.phase * 2.5 * sopra,
                1.5,
                bianco(0.24 * (1.0 - sopra)),
            );
            self.tratteggio(
                q,
                24.0,
                -m.phase * 2.5 * sopra,
                2.0,
                col([90, 175, 255], 0.95 * sopra),
            );
            let salto = (m.phase * 2.2).sin() * 3.0 * sopra;
            let iy = y + 56.0 + salto;
            self.attorno(cx, iy, 1.0 + 0.14 * sopra, 0.0, || {
                self.icona_piena(
                    "tray-arrow-down",
                    cx,
                    iy,
                    36.0,
                    bianco(0.60 + 0.38 * sopra),
                    0.4 * sopra,
                );
            });
            let titolo = if sopra > 0.5 || n > 0 {
                tr("Lascia qui")
            } else {
                tr("Trascina qui i file")
            };
            self.testo(
                titolo,
                r(cx - 160.0, y + 88.0, 320.0, 22.0),
                14.5,
                S,
                Centro,
                bianco(T1),
            );
            self.testo(
                tr("Restano a portata finché non li riprendi"),
                r(cx - 180.0, y + 110.0, 360.0, 20.0),
                12.0,
                M,
                Centro,
                bianco(T2),
            );
        }
        self.alfa = base;
    }

    /// Notifiche a pile, una per app.
    fn notifiche(&mut self, ok: bool, sx: f32, dx: f32, y: f32, m: &MotionState, d: &AppData) {
        use crate::pile::{ALTA, SPORGE, VISTA, quando};
        let n = d.notifications.items.len();
        self.testo(
            tr("Notifiche"),
            r(sx, y - 5.0, 160.0, 20.0),
            14.0,
            S,
            Sx,
            bianco(T1),
        );
        if n > 0 {
            let wt = self.car.larghezza(tr("Notifiche"), 14.0, S);
            self.testo(
                &n.to_string(),
                r(sx + wt + 8.0, y - 4.0, 60.0, 20.0),
                12.0,
                M,
                Sx,
                bianco(T2),
            );
        }
        for (i, (id, s)) in [
            (HitId::NotifWinCenter, "arrow-square-out"),
            (HitId::NotifClearAll, "trash"),
            (
                HitId::Silenzio,
                if d.silenzio {
                    "bell-slash+"
                } else {
                    "bell-slash"
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let x = dx - 11.0 - 32.0 * i as f32;
            let (h, p) = (m.hover[id as usize], m.press[id as usize]);
            let acceso = if id == HitId::Silenzio {
                m.interruttori[1].pos.clamp(0.0, 1.0)
            } else {
                0.0
            };
            self.pulsante_tondo(x, y + 5.0, 13.0, h, p, bianco(0.08 + 0.10 * h), |se| {
                se.cerchio(x, y + 5.0, 13.0, col(ACCENTO, 0.32 * acceso));
                se.icona(s, x, y + 5.0, 14.0, bianco(T2 + 0.35 * h.max(acceso)));
            });
            self.zona(ok, r(x - 15.0, y - 10.0, 30.0, 30.0), id);
        }
        let base = self.alfa;
        let vuoto = m.pile.schede.is_empty();
        if vuoto {
            let cx = (sx + dx) * 0.5;
            self.icona(
                if d.silenzio { "bell-z" } else { "bell" },
                cx,
                y + 74.0,
                32.0,
                bianco(T3),
            );
            self.testo(
                tr("Tutto tranquillo"),
                r(cx - 120.0, y + 97.0, 240.0, 22.0),
                14.0,
                S,
                Centro,
                bianco(T1),
            );
            self.testo(
                if d.silenzio {
                    tr("Gli avvisi sono in silenzio")
                } else {
                    tr("Qui trovi le notifiche, divise per app")
                },
                r(cx - 160.0, y + 118.0, 320.0, 20.0),
                12.0,
                M,
                Centro,
                bianco(T2),
            );
            return;
        }
        let vy = y + 24.0;
        let scorso = m.notif_scroll.pos;
        // Chi esce dal riquadro svanisce, invece di essere tagliato di netto
        // In alto svanisce presto, per non passare sopra al titolo
        let sfuma = |a: f32, b: f32| {
            ((vy + VISTA + 1.0 - a) / (b - a))
                .min(1.0 - (vy - a) / 15.0)
                .clamp(0.0, 1.0)
        };
        let mut slot = 0;
        let piano = windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE;
        // Una scheda tirata via non esce dal vetro
        unsafe {
            self.rt.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: sx - 19.5,
                    top: vy - 24.0,
                    right: dx + 19.5,
                    bottom: vy + VISTA + 40.0,
                },
                piano,
            );
        }
        // Al contrario: quelle davanti coprono quelle dietro
        for (i, s) in m.pile.schede.iter().enumerate().rev() {
            let ry = vy + s.y.pos - scorso;
            let vista = sfuma(ry, ry + ALTA);
            // Un rimbalzo appena accennato, che non esce dai bordi
            let k = balzo(s.eta);
            let k = k.min(1.0 + (k - 1.0) * 0.25);
            let presenza = s.vis.pos.clamp(0.0, 1.0);
            let a = base
                * vista
                * if s.via {
                    presenza * presenza * presenza
                } else {
                    presenza
                }
                * k.clamp(0.0, 1.0);
            if a < 0.01 {
                continue;
            }
            let intera = s.intera.pos.clamp(0.0, 1.0);
            let (cx, cy) = ((sx + dx) * 0.5, ry + ALTA * 0.5);
            if intera < 0.98 {
                // Nella pila si vede solo il bordo che sporge
                let rientro = 11.0 * s.fondo.pos.max(0.0);
                let sx = sx + s.x.pos;
                let dx = dx + s.x.pos;
                self.alfa =
                    a * (1.0 - intera) * (1.0 - ((s.x.pos.abs() - 110.0) / 220.0).clamp(0.0, 0.85));
                unsafe {
                    self.rt.PushAxisAlignedClip(
                        &r(sx, ry + ALTA - SPORGE + 0.5, dx - sx, SPORGE + 4.0),
                        piano,
                    );
                    let q = r(sx + rientro, ry, dx - sx - 2.0 * rientro, ALTA);
                    self.pieno(q, 14.0, bianco(0.115 - 0.025 * s.fondo.pos));
                    self.filo_di_luce(q, 14.0, 0.45);
                    self.rt.PopAxisAlignedClip();
                }
            }
            if intera < 0.02 {
                continue;
            }
            let t3 = crate::t3::e_riga(s.n.id);
            let mut via = 0.0;
            let mut premuto = 0.0;
            let q = r(sx, ry, dx - sx, ALTA);
            if intera > 0.9 && !s.via && vista > 0.6 && slot < self.visible_notif_ids.len() {
                let (id, x) = (HitId::NOTIFICA[slot], HitId::NOTIFICA_VIA[slot]);
                (via, premuto) = (m.hover[x as usize], m.press[id as usize]);
                self.zona(
                    ok,
                    D2D_RECT_F {
                        top: q.top.max(vy),
                        bottom: q.bottom.min(vy + VISTA),
                        ..q
                    },
                    id,
                );
                self.zona(ok && !t3, r(dx - 38.0, ry + 6.0, 34.0, 32.0), x);
                if ok {
                    self.visible_notif_ids[slot] = Some(s.n.id);
                }
                slot += 1;
            }
            self.alfa = a * intera;
            // Le scritte compaiono quando la scheda è uscita da sotto quella davanti
            let fuori = match i.checked_sub(1).map(|j| &m.pile.schede[j]) {
                Some(p) if p.n.app_id == s.n.app_id && !p.via => {
                    ((s.y.pos - p.y.pos - 26.0) / 18.0).clamp(0.0, 1.0)
                }
                _ => 1.0,
            };
            let hov = s.hov;
            let scala =
                (0.86 + 0.14 * k) * (0.96 + 0.04 * intera) * (1.0 + 0.006 * hov - 0.02 * premuto);
            let sp = s.x.pos;
            if !t3 && !s.via && sp.abs() > 6.0 {
                // Nello spazio lasciato libero si vede cosa succede a lasciarla
                let k = (sp.abs() / crate::pile::SOGLIA).min(1.0);
                let pronta = k >= 1.0;
                let x = if sp > 0.0 {
                    sx + (sp * 0.5).min(24.0)
                } else {
                    dx + (sp * 0.5).max(-24.0)
                };
                self.attorno(x, cy, 0.6 + 0.4 * k, 0.0, || {
                    if pronta {
                        self.cerchio(x, cy, 14.0, col(ROSSO, 0.30));
                    }
                    self.icona(
                        "trash",
                        x,
                        cy,
                        17.0,
                        if pronta {
                            bianco(1.0)
                        } else {
                            bianco(0.75 * k)
                        },
                    );
                });
            }
            // Più si allontana e più svanisce
            self.alfa *= 1.0 - ((sp.abs() - 110.0) / 220.0).clamp(0.0, 0.85);
            self.attorno(cx, cy, scala, 0.0, || {
                self.tessera(r(sx + sp, ry, dx - sx, ALTA), 15.0, hov)
            });
            self.alfa *= fuori;
            self.attorno(cx, cy, scala, 0.0, || {
                let (sx, dx) = (sx + sp, dx + sp);
                self.attorno(sx + 25.0, cy, 1.0 + 0.05 * hov, 0.0, || {
                    self.icona_app(
                        &s.n.app_id,
                        r(sx + 9.0, cy - 16.0, 32.0, 32.0),
                        s.n.app_accent_rgb,
                        simbolo_app(&s.n.app_name),
                    );
                });
                if s.nuova {
                    // Filo di luce sul fianco: arrivata da quando hai guardato l'ultima volta
                    self.pieno(r(sx + 3.0, cy - 9.0, 2.6, 18.0), 1.3, col(ACCENTO, 1.0));
                }
                let pila = s.conta > 1;
                let titolo = if s.n.title.is_empty() {
                    &s.n.app_name
                } else {
                    &s.n.title
                };
                let fine = dx - if pila { 74.0 } else { 64.0 };
                self.testo(
                    titolo,
                    D2D_RECT_F {
                        left: sx + 52.0,
                        top: ry + 5.0,
                        right: fine,
                        bottom: ry + 22.0,
                    },
                    12.5,
                    S,
                    Sx,
                    bianco(T1),
                );
                self.testo(
                    &s.n.body.replace('\n', " "),
                    D2D_RECT_F {
                        left: sx + 52.0,
                        top: ry + 22.0,
                        right: fine,
                        bottom: ry + 39.0,
                    },
                    11.5,
                    N,
                    Sx,
                    bianco(0.70),
                );
                let resta = if t3 { 1.0 } else { 1.0 - hov };
                let (alto, basso) = if pila {
                    (ry + 5.0, ry + 22.0)
                } else {
                    (ry, ry + ALTA)
                };
                self.testo(
                    &quando(&s.n),
                    D2D_RECT_F {
                        left: dx - 76.0,
                        top: alto,
                        right: dx - 13.0,
                        bottom: basso,
                    },
                    11.0,
                    M,
                    Dx,
                    bianco(if t3 { T2 } else { T3 } * resta),
                );
                if pila {
                    let t = format!("+{}", s.conta - 1);
                    let w = self.car.larghezza(&t, 10.5, S) + 22.0;
                    let q = r(dx - 11.0 - w, ry + 23.0, w, 16.0);
                    self.pieno(q, 8.0, bianco(0.14 * resta));
                    self.testo(
                        &t,
                        D2D_RECT_F {
                            left: q.left + 6.0,
                            ..q
                        },
                        10.5,
                        S,
                        Sx,
                        bianco(0.88 * resta),
                    );
                    self.icona(
                        "caret-down!",
                        q.right - 9.0,
                        ry + 31.0,
                        8.0,
                        bianco(0.8 * resta),
                    );
                }
                if !t3 {
                    self.cerchio(
                        dx - 21.0,
                        cy,
                        11.0 * (0.6 + 0.4 * hov),
                        bianco((0.10 + 0.14 * via) * hov),
                    );
                    self.icona("x!", dx - 21.0, cy, 11.0, bianco((0.70 + 0.28 * via) * hov));
                }
            });
        }
        unsafe {
            self.rt.PopAxisAlignedClip();
        }
        // Testata della pila aperta
        if let Some(t) = &m.pile.testata {
            let ry = vy + t.y.pos - scorso;
            let v = t.vis.pos.clamp(0.0, 1.0);
            // Compare quando la prima scheda le ha lasciato il posto
            let sotto = m
                .pile
                .schede
                .iter()
                .find(|s| s.n.app_id == t.n.app_id && !s.via)
                .map_or(1.0, |s| ((s.y.pos - t.y.pos - 13.0) / 12.0).clamp(0.0, 1.0));
            self.alfa = base * v * sotto * sfuma(ry, ry + 23.0);
            let cy = ry + 11.0;
            self.icona_app(
                &t.n.app_id,
                r(sx + 4.0, cy - 8.5, 17.0, 17.0),
                t.n.app_accent_rgb,
                simbolo_app(&t.n.app_name),
            );
            self.testo(
                &t.n.app_name,
                r(sx + 28.0, cy - 11.0, 180.0, 22.0),
                12.5,
                S,
                Sx,
                bianco(T1),
            );
            let w = self.car.larghezza(&t.n.app_name, 12.5, S);
            self.testo(
                &t.quante.to_string(),
                r(sx + 34.0 + w, cy - 11.0, 50.0, 22.0),
                12.0,
                M,
                Sx,
                bianco(T2),
            );
            for (id, nome, simbolo, w, fine) in [
                (HitId::PilaVia, tr("Cancella"), "x!", 78.0, dx),
                (
                    HitId::PilaChiudi,
                    tr("Riduci"),
                    "caret-up!",
                    68.0,
                    dx - 84.0,
                ),
            ] {
                let (h, p) = (m.hover[id as usize], m.press[id as usize]);
                let q = r(fine - w, cy - 11.0, w, 22.0);
                self.attorno(
                    (q.left + q.right) * 0.5,
                    cy,
                    1.0 + 0.03 * h - 0.08 * p,
                    0.0,
                    || {
                        self.pieno(q, 11.0, bianco(0.10 + 0.10 * h));
                        self.icona(simbolo, q.left + 14.0, cy, 9.0, bianco(0.85));
                        self.testo(
                            nome,
                            D2D_RECT_F {
                                left: q.left + 24.0,
                                ..q
                            },
                            11.0,
                            S,
                            Sx,
                            bianco(0.92),
                        );
                    },
                );
                self.zona(ok && v > 0.8 && self.alfa > 0.5, q, id);
            }
        }
        self.alfa = base;
        let max = m.pile.scorrimento_massimo();
        if max > 1.0 {
            let h = VISTA * VISTA / (VISTA + max);
            let f = (scorso / max).clamp(0.0, 1.0);
            // Mentre si tira una scheda si fa da parte
            let c = 1.0 - (m.pile.spostata() / 14.0).min(1.0);
            self.pieno(
                r(dx + 7.0, vy + (VISTA - h) * f, 3.0, h),
                1.5,
                bianco(0.30 * c),
            );
        }
    }
}

/// What the pill says with the pointer on the notifications' bubble.
fn non_lette(d: &AppData) -> String {
    let nuove: Vec<_> = crate::t3::da_leggere(d).collect();
    match nuove.as_slice() {
        [n] => format!("{} · {}", n.title, n.body.replace('\n', " ")),
        // Tutte dalla stessa app: lo dice
        [n, ..] if nuove.iter().all(|x| x.app_id == n.app_id) => {
            tf("{} nuove da {}", &[&nuove.len(), &n.app_name])
        }
        _ => tf("{} notifiche da leggere", &[&nuove.len()]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_caselle_entrano_rispondono_al_mouse_e_si_premono() {
        let vicino = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{a}, not {b}");
        vicino(scala_tessera(0.0, 0.0, 0.0), 0.88);
        vicino(scala_tessera(1.0, 1.0, 0.0), 1.012);
        vicino(scala_tessera(1.0, 0.0, 1.0), 0.965);
        println!(
            "notch seen T42: a tile enters from 88%, grows 1.2% under the pointer and shrinks 3.5% pressed"
        );
    }

    #[test]
    fn le_carte_entrano_una_dopo_l_altra_salendo() {
        let mut m = MotionState::new();
        m.rivela.snap(0.3);
        m.tab_trans_t.snap(1.0);
        let t: Vec<f32> = (0..4).map(|i| cascata(&m, i)).collect();
        assert!(t.windows(2).all(|w| w[0] > w[1]), "{t:?}");
        assert_eq!((salita(0.0), salita(1.0)), (6.0, 0.0));
        m.rivela.snap(1.0);
        assert!((0..5).all(|i| cascata(&m, i) == 1.0));
        println!("notch seen T24 T102: cards come in one after another, each rising 6 px");
    }

    #[test]
    fn la_copertina_in_pausa_si_ritira_e_i_tasti_si_trasformano() {
        let vicino = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{a}, not {b}");
        vicino(scala_copertina(0.0), 0.92);
        vicino(scala_copertina(1.0), 1.0);
        println!("notch seen T76: the cover draws back to 92% while paused");

        let [play, pausa] = forme_riproduzione(0.0);
        assert_eq!((play.1, pausa.1), (1.0, 0.0), "stopped: the triangle");
        let [play, pausa] = forme_riproduzione(1.0);
        vicino(play.1, 0.0);
        vicino(pausa.1, 1.0);
        let [play, pausa] = forme_riproduzione(0.5);
        assert!(play.0 < 1.0 && pausa.0 < 1.0 && play.1 < 1.0 && pausa.1 < 1.0);
        let spinte = [HitId::MediaPrev, HitId::MediaPlayPause, HitId::MediaNext]
            .map(|id| spinta_salto(id, 1.0));
        assert_eq!(spinte, [-4.0, 0.0, 4.0]);
        println!(
            "notch seen T81: play and pause morph by size and fade, the skip arrows nudge 4 px when pressed"
        );
    }

    #[test]
    fn i_dischi_si_danno_il_cambio_e_le_barre_hanno_un_pieno() {
        assert_eq!(
            [0, 3, 4, 7, 8, 12].map(|s| disco_di_turno(2, s)),
            [0, 0, 1, 1, 0, 1]
        );
        assert_eq!(disco_di_turno(0, 5), 0);
        println!("notch seen T89: fixed disks take turns every 4 s");
        assert_eq!(pieno_barre([2.0, 1.0].into_iter(), false), 4.0);
        assert_eq!(pieno_barre([31.0, 6.0].into_iter(), false), 31.0);
        assert_eq!(pieno_barre([900.0, 1200.0].into_iter(), true), 1200.0);
        println!("notch seen T94: program bars against the heaviest, CPU not under 4%");
    }

    #[test]
    fn ogni_casella_ha_il_suo_gesto_mentre_cambia() {
        // Off, the moon is turned away; on, it stands upright
        assert!(gesto(HitId::ActNightLight, 0.0, 0.0, 0.0).0 < -0.5);
        assert_eq!(gesto(HitId::ActNightLight, 1.0, 0.0, 0.0), (0.0, 1.0));
        // The bell shakes on the way, still at both ends
        assert!(gesto(HitId::Silenzio, 0.5, 0.0, 0.0).0.abs() > 0.1);
        for fine in [0.0, 1.0] {
            assert!(gesto(HitId::Silenzio, fine, 0.0, 0.0).0.abs() < 1e-5);
        }
        assert!(gesto(HitId::Sveglio, 0.5, 0.0, 0.0).1 < 0.7, "the eye dips");
        assert!(
            gesto(HitId::CcMicToggle, 0.5, 0.0, 0.0).1 > 1.2,
            "the mic pops"
        );
        assert!(
            gesto(HitId::ActSnip, 0.0, 0.0, 1.0).1 < 0.8,
            "the snip is squeezed"
        );
        println!(
            "notch seen T43: the moon turns in, the bell shakes, the eye dips, the mic pops, the snip squeezes"
        );
    }

    #[test]
    fn il_sole_fioco_e_la_freccia_che_gira() {
        assert_eq!(
            [0.0, 0.49, 0.5, 1.0].map(sole),
            ["sun-dim", "sun-dim", "sun", "sun"]
        );
        println!("notch seen T49: the brightness slider's sun is dim under half");
        assert_eq!(giro_annulla(0.0), 0.0);
        assert!(giro_annulla(1.0) < -2.0);
        println!("notch seen T109: the reset arrow spins while pressed");
    }

    #[test]
    fn chi_scarica_gira_di_continuo() {
        let (mut m, d) = (MotionState::new(), AppData::default());
        let prima = giro_scarico(m.phase);
        for _ in 0..120 {
            m.step_dt(1.0 / 120.0, None, false, &d);
        }
        let giro = giro_scarico(m.phase) - prima;
        assert!((giro - 2.86).abs() < 0.02, "{giro} rad in a second");
        println!("notch seen T119: the download bubble's arc turns 2.9 rad a second");
    }

    #[test]
    fn la_bolla_delle_notifiche_dice_chi_scrive() {
        let _g = crate::lingua::prova(crate::lingua::Lingua::English);
        let mut d = AppData::default();
        let nota = |app: &str, title: &str| crate::state::NotificationItem {
            id: 1,
            app_id: app.into(),
            app_name: app.into(),
            app_accent_rgb: [0; 3],
            title: title.into(),
            body: "Hi\nthere".into(),
            time_hhmm: "10:00".into(),
            arrival_unix: 0,
            read: false,
            attiva: String::new(),
            protocollo: false,
        };
        let mut say = |items| {
            d.notifications.items = items;
            non_lette(&d)
        };
        assert_eq!(say(vec![nota("Discord", "Alex")]), "Alex · Hi there");
        let from_one = vec![nota("Discord", "Alex"), nota("Discord", "Sam")];
        assert_eq!(say(from_one), "2 new from Discord");
        let mixed = vec![nota("Discord", "Alex"), nota("Mail", "Sam")];
        assert_eq!(say(mixed), "2 new notifications");
    }

    #[test]
    fn le_icone_saltano_fuori_e_le_righe_scivolano_dentro() {
        assert_eq!((balzo(0.0), entra(0.0)), (0.0, 0.0));
        let picco = (1..100)
            .map(|i| balzo(i as f32 / 100.0))
            .fold(0.0, f32::max);
        assert!(picco > 1.05 && (balzo(1.0) - 1.0).abs() < 0.01);
        assert!(entra(0.13) > 0.8 && entra(0.26) == 1.0 && entra(1.0) == 1.0);
    }

    #[test]
    fn la_schermata_lampeggia_di_bianco_e_si_posa() {
        assert!(lampo(0.0) > 0.8 && lampo(0.2) > 0.3 && lampo(0.45) == 0.0);
    }

    #[test]
    fn la_copertina_si_gira_come_una_carta() {
        // Di fronte, di taglio a metà giro, e di nuovo di fronte.
        assert!(giro_copertina(0.0) > 0.99 && giro_copertina(0.17) < 0.1);
        assert!(giro_copertina(0.4) > 0.5 && giro_copertina(0.7) > 0.99);
    }

    #[test]
    fn le_icone_seguono_il_volume_l_uscita_e_il_tempo() {
        let volume = [0.0, 0.2, 0.5, 0.9].map(|v| altoparlante(v, false));
        assert_eq!(
            volume,
            [
                "speaker-none",
                "speaker-none",
                "speaker-low",
                "speaker-high"
            ]
        );
        assert_eq!(altoparlante(0.9, true), "speaker-slash");
        let uscite = [
            "LG TV",
            "DualSense Wireless Controller",
            "Speakers (Realtek(R) Audio)",
            "WH-1000XM5",
        ]
        .map(uscita);
        assert_eq!(
            uscite,
            ["monitor", "game-controller", "speaker-hifi", "headphones"]
        );
        let cielo = [(0, true), (0, false), (61, true), (45, false)];
        assert_eq!(
            cielo.map(|(codice, giorno)| meteo(codice, giorno).0),
            ["sun", "moon-stars", "cloud-rain", "cloud-fog"]
        );
    }
}
