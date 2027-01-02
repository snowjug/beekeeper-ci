use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use crate::eventi::{Dove, Evento, Tipo};
use crate::state::{ActiveTab, AppData, NotchStyle, NotificationItem};
use crate::theme::{
    CANVAS_W, COMPACT_IDLE_H, COMPACT_IDLE_W, COMPACT_MEDIA_H, COMPACT_MEDIA_W, EXPANDED_H,
    EXPANDED_W, HUD_PILL_H, HUD_PILL_W, NOTIF_BANNER_H, NOTIF_BANNER_W,
};

/// Le righe che si aprono sotto la pillola: una per ogni agente che aspetta.
pub const RIGA_ATTESA: f32 = 34.0;
/// Oltre queste, un'ultima riga dice quanti altri.
const RIGHE_ATTESA: usize = 4;
/// Lo spazio sotto alla pillola per tutte le righe insieme, scheda compresa.
const SPAZIO_ATTESE: f32 = 216.0;
/// Un pulsante appena comparso non si può ancora premere: il clic poteva essere per quello che c'era prima.
pub const PRONTA: f32 = 0.6;

/// Quante righe hanno il loro agente. Se non ci stanno tutti, l'ultimo posto dice quanti altri sono.
fn righe_attesa(n: usize, posto: usize) -> usize {
    if n > posto {
        posto.saturating_sub(1).max(1)
    } else {
        n
    }
}

/// Come si chiama T3 Code nelle notifiche di Windows, e quanto si aspetta l'avviso del notch prima di mostrare la sua.
pub const T3: &str = "com.t3tools.t3code";
const ATTESA_T3: f32 = 1.6;

/// Per quanti secondi respira la luce di chi aspetta.
const RESPIRO: f32 = 30.0;

static PERIODO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
    /// Animations off. Per thread: only the drawing thread reads it, and tests share the process.
    static FERME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Called on the thread that moves the glass.
pub fn animazioni(si: bool) {
    FERME.set(!si);
}

fn ferme() -> bool {
    FERME.get()
}

/// Quanti aggiornamenti saltare per restare attorno ai 60 al secondo, qualunque sia il monitor.
pub fn passo_risparmio() -> u8 {
    salti(
        60.0,
        f32::from_bits(PERIODO.load(std::sync::atomic::Ordering::Relaxed)),
    )
}

/// Quanti aggiornamenti saltare fra un fotogramma e l'altro per farne circa `al_secondo`.
fn salti(al_secondo: f32, periodo: f32) -> u8 {
    let p = if periodo > 0.0 {
        periodo.max(1.0 / 500.0)
    } else {
        1.0 / 60.0
    };
    ((1.0 / al_secondo / p).round() as u8).saturating_sub(1)
}

/// Barre della musica, conto alla rovescia, luce che respira.
const PIANO: f32 = 55.0;
/// La sola bolla che gira, magari per ore.
const PIANISSIMO: f32 = 14.0;

pub fn imposta_periodo(p: f32) {
    PERIODO.store(p.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Il messaggio arriva con un ritardo variabile, ma il fotogramma si vede a passi fissi:
/// arrotondando ai periodi del monitor il moto resta uniforme.
fn regolare(dt: f32) -> f32 {
    let p = f32::from_bits(PERIODO.load(std::sync::atomic::Ordering::Relaxed));
    if p <= 0.0 {
        dt
    } else {
        (dt / p).round().max(1.0) * p
    }
}

/// Il cielo, come il resto del desktop, quando non c'è una copertina da cui prendere il colore.
pub const ACCENTO: [u8; 3] = crate::theme::ACCENTO;

#[repr(usize)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    TabControl,
    TabMedia,
    TabMonitor,
    TabTimer,
    NotifBellToggle,
    PinToggle,
    // Control Center Audio, Brightness, Output Devices, Mic & Per-App Mixer
    CcVolMute,
    CcVolSlider,
    CcMixerToggle,
    CcBrightSlider,
    CcDevice0,
    CcDevice1,
    CcDevice2,
    CcDeviceCycle,
    CcMicToggle,
    CcMicSlider,
    CcAppMute0,
    CcAppVol0,
    CcAppMute1,
    CcAppVol1,
    CcAppMute2,
    CcAppVol2,
    // Quick Actions & Glass/Utility Toggles
    ActSnip,
    ActTesto,
    ActNightLight,
    ActTaskMgr,
    // Media Tab
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaScrubber,
    VolMuteBtn,
    VolSlider,
    // Timer Tab
    TimerStartPause,
    TimerReset,
    TimerPreset5,
    TimerPreset15,
    TimerPreset25,
    TimerAddMin,
    // Live Notification Popup & Notification Center Feed
    NotifPopupOpen,
    NotifPopupDismiss,
    NotifClearAll,
    NotifWinCenter,
    NotifCard0,
    NotifCard1,
    NotifCard2,
    NotifCard3,
    NotifCard4,
    NotifDismiss0,
    NotifDismiss1,
    NotifDismiss2,
    NotifDismiss3,
    NotifDismiss4,
    PilaChiudi,
    PilaVia,
    // Bolle accanto alla pillola
    Bolla,
    Bolla1,
    Bolla2,
    Bolla3,
    Bolla4,
    Bolla5,
    // Attività dal vivo
    Avviso,
    // Chi aspetta una risposta: una riga ciascuno, poi quelli che non ci stanno
    Attesa0,
    Attesa1,
    Attesa2,
    Attesa3,
    AttesaAltri,
    // Rispondere a chi aspetta
    RispSi,
    RispNo,
    RispVai,
    Scelta0,
    Scelta1,
    Scelta2,
    Scelta3,
    // Ripiano dei file: cinque posti in vista
    TabFile,
    Rip0,
    Rip1,
    Rip2,
    Rip3,
    Rip4,
    RipVia0,
    RipVia1,
    RipVia2,
    RipVia3,
    RipVia4,
    RipTutti,
    RipSvuota,
    Citta,
    // Appunti: quattro posti in vista
    TabAppunti,
    Rit0,
    Rit1,
    Rit2,
    Rit3,
    RitVia0,
    RitVia1,
    RitVia2,
    RitVia3,
    RitSvuota,
    TabAgenti,
    // Prima pagina: le voci scelte e il brano
    TabCasa,
    Casa0,
    Casa1,
    Casa2,
    Casa3,
    CasaBrano,
    // Agenti IA: un clic tiene quello nella pillola
    Ag0,
    Ag1,
    Ag2,
    Ag3,
    Ag4,
    Ag5,
    // Programmi che consumano
    ProcApri,
    ProcEsci,
    ProcCpu,
    ProcRam,
    ProcVia0,
    ProcVia1,
    ProcVia2,
    ProcVia3,
    ProcNome0,
    ProcNome1,
    ProcNome2,
    ProcNome3,
    MeteoApri,
    // Portano al programma: chi suona, e le righe del mixer
    MediaApri,
    CcApp0,
    CcApp1,
    CcApp2,
    // Centro
    Silenzio,
    Sveglio,
    // Aprono la finestra delle impostazioni: l'ingranaggio e l'invito nella Home vuota
    Ingranaggio,
    ImpTutte,
    // Durata del timer
    MinutiPiu,
    MinutiMeno,
    TimerScrivi,
    TimerAnello,
    // Beekeeper's voice in the glass: the answer's buttons, the notice's, the close mark and the microphone
    Rispondi0,
    Rispondi1,
    Rispondi2,
    Rispondi3,
    Rispondi4,
    Rispondi5,
    NotaTasto,
    Chiudi,
    Microfono,
    /// Sempre l'ultimo: serve a contarli
    Ultimo,
}

pub const HIT_COUNT: usize = HitId::Ultimo as usize;

/// File in vista senza scorrere.
pub const POSTI: usize = 5;
/// Notifiche cliccabili in vista.
pub const SLOT: usize = 5;
/// Ritagli in vista senza scorrere.
pub const RITAGLI: usize = 4;

/// Durate del selettore: di minuto in minuto fino a mezz'ora, poi di cinque in cinque fino a tre ore.
pub const DURATE: usize = 60;
pub fn minuti(i: usize) -> u32 {
    if i < 30 {
        i as u32 + 1
    } else {
        30 + 5 * (i as u32 - 29)
    }
}

/// I minuti a cui punta il mouse girando l'anello: un giro è un'ora. In cima ci si ferma, non si ricomincia.
pub fn giro(prima: Option<u32>, angolo: f32) -> u32 {
    let m = (angolo.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * 60.0).round()
        as u32
        % 60;
    let m = match prima {
        Some(p) if p >= 45 && m <= 15 => 60,
        Some(p) if p <= 15 && m >= 45 => 1,
        _ => {
            if m == 0 {
                60
            } else {
                m
            }
        }
    };
    minuti(posto_durata(m * 60))
}

/// La posizione nel selettore più vicina a una durata.
pub fn posto_durata(secs: u32) -> usize {
    (0..DURATE)
        .min_by_key(|i| (minuti(*i) * 60).abs_diff(secs))
        .unwrap_or(0)
}

impl HitId {
    pub const RIPIANO: [HitId; POSTI] = [
        HitId::Rip0,
        HitId::Rip1,
        HitId::Rip2,
        HitId::Rip3,
        HitId::Rip4,
    ];
    pub const RIPIANO_VIA: [HitId; POSTI] = [
        HitId::RipVia0,
        HitId::RipVia1,
        HitId::RipVia2,
        HitId::RipVia3,
        HitId::RipVia4,
    ];
    pub const NOTIFICA: [HitId; SLOT] = [
        HitId::NotifCard0,
        HitId::NotifCard1,
        HitId::NotifCard2,
        HitId::NotifCard3,
        HitId::NotifCard4,
    ];
    pub const NOTIFICA_VIA: [HitId; SLOT] = [
        HitId::NotifDismiss0,
        HitId::NotifDismiss1,
        HitId::NotifDismiss2,
        HitId::NotifDismiss3,
        HitId::NotifDismiss4,
    ];
    pub const RITAGLIO: [HitId; RITAGLI] = [HitId::Rit0, HitId::Rit1, HitId::Rit2, HitId::Rit3];
    pub const RITAGLIO_VIA: [HitId; RITAGLI] = [
        HitId::RitVia0,
        HitId::RitVia1,
        HitId::RitVia2,
        HitId::RitVia3,
    ];
    pub const BOLLE: [HitId; BOLLE_MAX] = [
        HitId::Bolla,
        HitId::Bolla1,
        HitId::Bolla2,
        HitId::Bolla3,
        HitId::Bolla4,
        HitId::Bolla5,
    ];
    pub const ATTESA: [HitId; RIGHE_ATTESA] = [
        HitId::Attesa0,
        HitId::Attesa1,
        HitId::Attesa2,
        HitId::Attesa3,
    ];
    pub const SCELTA: [HitId; crate::richiesta::SCELTE] = [
        HitId::Scelta0,
        HitId::Scelta1,
        HitId::Scelta2,
        HitId::Scelta3,
    ];
    pub const AGENTE: [HitId; 6] = [
        HitId::Ag0,
        HitId::Ag1,
        HitId::Ag2,
        HitId::Ag3,
        HitId::Ag4,
        HitId::Ag5,
    ];
    pub const PROC_VIA: [HitId; 4] = [
        HitId::ProcVia0,
        HitId::ProcVia1,
        HitId::ProcVia2,
        HitId::ProcVia3,
    ];
    pub const PROC_NOME: [HitId; 4] = [
        HitId::ProcNome0,
        HitId::ProcNome1,
        HitId::ProcNome2,
        HitId::ProcNome3,
    ];
    pub const APP: [HitId; 3] = [HitId::CcApp0, HitId::CcApp1, HitId::CcApp2];
    pub const RISPOSTA: [HitId; 6] = [
        HitId::Rispondi0,
        HitId::Rispondi1,
        HitId::Rispondi2,
        HitId::Rispondi3,
        HitId::Rispondi4,
        HitId::Rispondi5,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TransientHudKind {
    None,
    Volume,
    Brightness,
    Toast,
    TimerDone,
    Notification,
    /// Attività dal vivo: vedi `evento`
    Evento,
}

/// Expanding optical glass refraction ripple spawned on click interactions.
#[derive(Clone, Copy, Debug)]
pub struct GlassRipple {
    pub x: f32,
    pub y: f32,
    pub t: f32, // 0.0 -> 1.0
    pub active: bool,
    pub forza: f32,
}

impl Default for GlassRipple {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            t: 1.0,
            active: false,
            forza: 0.0,
        }
    }
}

/// True 2nd-order damped harmonic oscillator integrated with real delta-time sub-steps.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub pos: f32,
    pub vel: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub eps_pos: f32,
    pub eps_vel: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            pos: initial,
            vel: 0.0,
            target: initial,
            stiffness,
            damping,
            eps_pos: 0.035,
            eps_vel: 0.14,
        }
    }

    pub fn with_precision(mut self, eps_pos: f32, eps_vel: f32) -> Self {
        self.eps_pos = eps_pos;
        self.eps_vel = eps_vel;
        self
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Si apre con un rimbalzo, si chiude più in fretta e senza. Vale quando cambia direzione, non a ogni fotogramma.
    /// `su` e `giu`: durata e smorzamento verso un valore più grande e più piccolo.
    pub fn verso(&mut self, target: f32, su: (f32, f32), giu: (f32, f32)) {
        if target != self.target {
            let (r, z) = if target > self.target { su } else { giu };
            self.regola(r, z);
            self.target = target;
        }
    }

    /// Molla descritta come su macOS: durata della risposta in secondi e smorzamento (1 = nessun rimbalzo).
    pub fn regola(&mut self, risposta: f32, smorzamento: f32) {
        let w = std::f32::consts::TAU / risposta;
        self.stiffness = w * w;
        self.damping = 2.0 * smorzamento * w;
    }

    pub fn molla(initial: f32, risposta: f32, smorzamento: f32) -> Self {
        let mut s = Self::new(initial, 1.0, 1.0);
        s.regola(risposta, smorzamento);
        s
    }

    pub fn fine(self) -> Self {
        self.with_precision(0.002, 0.012)
    }

    pub fn snap(&mut self, val: f32) {
        self.pos = val;
        self.target = val;
        self.vel = 0.0;
    }

    pub fn impulse(&mut self, dv: f32) {
        self.vel += dv;
    }

    pub fn is_at_rest(&self) -> bool {
        (self.pos - self.target).abs() <= self.eps_pos && self.vel.abs() <= self.eps_vel
    }

    pub fn step(&mut self, dt: f32) {
        // Senza animazioni si arriva subito
        if self.is_at_rest() || ferme() {
            self.pos = self.target;
            self.vel = 0.0;
            return;
        }
        let clamped_dt = dt.clamp(0.0005, 0.050);
        let steps = ((clamped_dt / 0.0030).ceil() as usize).max(1);
        let h = clamped_dt / (steps as f32);
        for _ in 0..steps {
            let disp = self.pos - self.target;
            let acc = -self.stiffness * disp - self.damping * self.vel;
            self.vel += acc * h;
            self.pos += self.vel * h;
        }
        if self.is_at_rest() {
            self.pos = self.target;
            self.vel = 0.0;
        }
    }
}

/// Testo le cui cifre scorrono quando cambiano.
#[derive(Clone, Debug)]
pub struct Rullo {
    pub prima: String,
    pub ora: String,
    /// Il numero scende: le cifre nuove arrivano dall'alto
    pub giu: bool,
    pub t: Spring,
}

impl Default for Rullo {
    fn default() -> Self {
        Self {
            prima: String::new(),
            ora: String::new(),
            giu: false,
            t: Spring::molla(1.0, 0.42, 0.78).fine(),
        }
    }
}

/// Quanto vale un numero scritto: "-5°", "9,8", "1:04:59".
fn vale(s: &str) -> f32 {
    let n: String = s
        .chars()
        .filter_map(|c| match c {
            '−' | '-' => Some('-'),
            ',' | '.' => Some('.'),
            '0'..='9' => Some(c),
            _ => None,
        })
        .collect();
    n.parse().unwrap_or(0.0)
}

impl Rullo {
    fn imposta(&mut self, s: &str) {
        if s != self.ora {
            self.giu = vale(s) < vale(&self.ora);
            self.prima = std::mem::replace(&mut self.ora, s.to_string());
            self.t.snap(if self.prima.is_empty() { 1.0 } else { 0.0 });
            self.t.set_target(1.0);
        }
    }

    /// Senza scorrere: prima non si vedeva.
    fn ferma(&mut self, s: &str) {
        self.t.snap(1.0);
        if s != self.ora {
            self.ora = s.to_string();
        }
    }

    /// Cosa c'era e cosa c'è in ogni posto, partendo da destra: le unità stanno sopra alle unità.
    pub fn coppie(&self) -> Vec<(Option<char>, Option<char>)> {
        let (a, b): (Vec<char>, Vec<char>) =
            (self.prima.chars().collect(), self.ora.chars().collect());
        let n = a.len().max(b.len());
        let k = |v: &[char], i: usize| (i + v.len()).checked_sub(n).map(|j| v[j]);
        (0..n).map(|i| (k(&a, i), k(&b, i))).collect()
    }
}

/// Cosa mostra una bolla.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Satellite {
    Timer,
    Scarichi,
    Notifiche,
    File,
    /// Una conversazione di un agente
    T3(Arc<str>),
    /// Quelle che non ci stanno, tutte insieme
    Altri(usize),
}

impl Satellite {
    fn stessa(&self, o: &Self) -> bool {
        self == o || matches!((self, o), (Self::Altri(_), Self::Altri(_)))
    }
}

/// Come sta un agente nella sua bolla.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Come {
    Lavora,
    Aspetta,
    Finito,
    Errore,
}

/// Quante se ne disegnano, contando quelle che se ne stanno andando, e quante ne stanno fuori insieme.
pub const BOLLE_MAX: usize = 6;
const BOLLE_FUORI: usize = 4;
/// Una bolla spunta con un rimbalzo e rientra senza.
const FUORI: (f32, f32) = (0.46, 0.68);
const DENTRO: (f32, f32) = (0.32, 1.0);
/// Vetro libero fra la pillola e la prima bolla, e fra una bolla e l'altra.
pub const STACCO: f32 = 8.0;
pub const FRA_BOLLE: f32 = 7.0;

/// Una bolla accanto alla pillola: nasce lì dentro, si stacca e si mette in fila.
pub struct Bolla {
    pub cosa: Satellite,
    /// 1 a destra, -1 a sinistra
    pub lato: f32,
    /// 0 nella pillola, 1 al suo posto
    pub t: Spring,
    /// Che posto ha nella fila
    pub posto: Spring,
    /// L'agente com'era l'ultima volta: serve anche mentre se ne va
    pub agente: Option<(crate::t3::Lavoro, Come)>,
}

/// L'agente di una conversazione, al lavoro o finita da poco.
fn agente(d: &AppData, thread: &str) -> Option<(crate::t3::Lavoro, Come)> {
    let vivo = d.t3.iter().find(|l| *l.thread == *thread).map(|l| {
        (
            l.clone(),
            if l.aspetta {
                Come::Aspetta
            } else {
                Come::Lavora
            },
        )
    });
    vivo.or_else(|| {
        d.finite
            .iter()
            .find(|f| *f.lavoro.thread == *thread)
            .map(|f| {
                (
                    f.lavoro.clone(),
                    if f.errore { Come::Errore } else { Come::Finito },
                )
            })
    })
}

/// Tessere del Centro che si accendono: luce notturna, silenzio, sveglio.
pub const INTERRUTTORI: usize = 3;

/// Fa scivolare le tessere al loro posto; quelle nuove saltano fuori una dopo l'altra. Dice se ne è arrivata una.
fn disponi(tessere: &mut Vec<Tessera>, ids: &[u64], avvio: bool) -> bool {
    tessere.retain(|t| ids.contains(&t.id));
    let mut nuove = 0;
    for (i, id) in ids.iter().enumerate() {
        if let Some(t) = tessere.iter_mut().find(|t| t.id == *id) {
            t.x.set_target(i as f32);
            continue;
        }
        nuove += 1;
        let eta = if avvio {
            9.0
        } else {
            -0.055 * nuove.min(6) as f32
        };
        tessere.push(Tessera {
            id: *id,
            eta,
            x: Spring::molla(i as f32, 0.38, 0.80).fine(),
        });
    }
    nuove > 0
}

/// Un file sul ripiano o un ritaglio: quando è arrivato e dove sta scivolando.
pub struct Tessera {
    pub id: u64,
    pub eta: f32,
    pub x: Spring,
}

pub struct MotionState {
    /// Quelle accanto alla pillola, nell'ordine in cui sono arrivate
    pub bolle: Vec<Bolla>,
    /// L'ultimo avviso rientrato da solo, e quando
    pub(crate) finito: Option<(TransientHudKind, Instant)>,
    /// Comparsa del pannello, indipendente dalla forma: così non resta mai vuoto.
    pub rivela: Spring,
    /// La pillola si inclina verso il cursore.
    pub lean: Spring,
    pub orologio: Rullo,
    pub conto: Rullo,
    /// I numeri grandi della prima pagina
    pub carte: [Rullo; crate::voci::MASSIME],
    carte_viste: bool,
    /// 0 = play, 1 = pausa
    pub play: Spring,
    pub mic_on: Spring,
    pub interruttori: [Spring; INTERRUTTORI],
    /// Onda sul bordo a ritmo di musica.
    pub onda: f32,
    /// Bordo acceso: un agente è fermo finché non gli si risponde
    chiama: Spring,
    chiama_eta: f32,
    /// Le conversazioni che aspettavano al giro prima
    in_attesa: Vec<std::sync::Arc<str>>,
    pub cursore_dentro: bool,
    /// C'è un gioco a schermo intero: si scende solo per gli avvisi, poi si torna su.
    pub gioco: bool,
    /// Stepped aside for a window, not a game: every alert still drops down and can be clicked.
    pub via: bool,
    /// 0 = al suo posto, 1 = tutto sopra il bordo dello schermo
    pub su: Spring,
    pub last_tick: Instant,
    /// Time of the last frame beyond its step (`step`).
    indietro: f32,
    // Buoyant under-damped liquid silhouette springs (subtle physical stretch & settle!)
    pub w: Spring,
    pub h: Spring,
    pub top_y: Spring,
    pub ear_r: Spring,
    pub bottom_r: Spring,
    pub expand_t: Spring,
    pub hud_t: Spring,
    // Liquid mercury active-tab pill + directional tab content transition
    pub tab_x: Spring,
    pub active_tab_cached: ActiveTab,
    pub prev_tab: ActiveTab,
    pub tab_trans_t: Spring,
    pub tab_dir: f32,
    // Smooth panel flips (Notification Center & Per-App Mixer)
    pub notif_panel_t: Spring,
    pub notif_scroll: Spring,
    pub pile: crate::pile::Pile,
    /// Notifica sotto il mouse
    pub sopra: Option<u64>,
    pub tessere: Vec<Tessera>,
    pub rip_scroll: Spring,
    pub ritagli: Vec<Tessera>,
    pub rit_scroll: Spring,
    /// Il ritaglio appena rimesso negli appunti, e da quanto
    pub copiato: Option<(u64, f32)>,
    /// Una pagina al posto degli anelli: i programmi o le previsioni
    pub dentro: bool,
    pub previsioni: bool,
    pub proc_t: Spring,
    pub per_ram: Spring,
    /// Selettore dei minuti
    pub ruota: Spring,
    /// Qualcuno sta trascinando dei file sopra il notch
    pub trascina: bool,
    pub rilascio: Spring,
    pub mixer_t: Spring,
    /// The first device and app that the mixer's two columns show, moved by the wheel.
    pub mixer_da: [usize; 2],
    // Value bars + iOS 26 elastic slider swell springs
    pub vol_bar: Spring,
    pub bright_bar: Spring,
    pub mic_bar: Spring,
    pub vol_swell: Spring,
    pub bright_swell: Spring,
    pub mic_swell: Spring,
    pub mic_peak: f32,
    pub media_bar: f32,
    // Live cursor-tracking specular light springs
    pub cursor_x: Spring,
    pub cursor_y: Spring,
    pub cursor_glow: Spring,
    // Smooth chromatic accent & live backdrop 90ms crossfade
    pub accent_r: Spring,
    pub accent_g: Spring,
    pub accent_b: Spring,
    pub backdrop_fade: f32,
    pub last_backdrop_id: u64,
    // Audio EQ, per-control hover/press, click ripples & notification effects
    pub eq_bars: [f32; 5],
    pub hover: [f32; HIT_COUNT],
    pub press: [f32; HIT_COUNT],
    pub ripples: [GlassRipple; 4],
    pub next_ripple_idx: usize,
    pub phase: f32,
    pub hud_kind: TransientHudKind,
    /// L'ultimo avviso mostrato: serve mentre svanisce
    pub hud_visto: TransientHudKind,
    /// Altezza della pillola quando resta intera e l'avviso le si apre sotto. 0 se l'avviso prende il suo posto
    pub piano: f32,
    pub hud_remaining: f32,
    pub hud_total: f32,
    /// Secondi da quando è comparso l'avviso: guida le animazioni delle icone
    pub hud_eta: f32,
    pub evento: Option<Evento>,
    /// Chi aspetta, finché le righe sono aperte: ognuna con i secondi da quando c'è e il suo posto
    pub attese: Vec<Attesa>,
    /// Quello che si sta scrivendo nel timer
    pub scrive: Option<Scrive>,
    /// Secondi dall'ultimo Invio su qualcosa che non si capisce: il campo si scuote
    pub scossa: f32,
    /// Quanto è pieno l'anello del timer: da fermo dice i minuti su un'ora, mentre corre quello che resta
    pub anello: Spring,
    /// Volume, luminosità e microfono tirati oltre la fine, in punti
    pub tiro: [Spring; 3],
    coda: VecDeque<Evento>,
    /// Il primo della coda era stato interrotto: torna quando ha finito chi gli è passato davanti
    ripreso: bool,
    ultimo_evento: u64,
    /// Messaggi arrivati di fila mentre il banner è aperto
    pub raffica: u32,
    /// Spie di microfono e webcam in uso
    pub spie: [Spring; 2],
    pub popup_notif: Option<NotificationItem>,
    /// La notifica di T3 Code tenuta da parte, e per quanto ancora: di solito arriva prima dell'avviso del notch
    di_t3: Option<(NotificationItem, f32)>,
    pub notif_wave_t: f32, // 0.0 -> 1.0 expanding arrival prism shockwave
    pub bell_ring_t: f32,  // 0.0 -> 1.0 bell pendulum oscillation
    pub drop_neck_t: f32,  // 0.0 -> 1.0 Versailles GlassDrop metaball bezel neck release
    pub prev_expanded: bool,
    pub last_audio_hud_seq: u64,
    pub last_bright_hud_seq: u64,
    pub last_toast_seq: u64,
    pub last_timer_done_seq: u64,
    pub last_notif_seq: u64,
    pub initialized_seqs: bool,
    /// The voice in the glass: its presence 0..=1, the orb, how loud it is (smoothed) and the last levels, which
    /// ripple the edge.
    pub voce_t: Spring,
    pub orbe: crate::voice::Orbe,
    pub livello: f32,
    pub onde_voce: [f32; 5],
    voce_prima: bool,
}

impl MotionState {
    pub fn new() -> Self {
        Self {
            bolle: Vec::new(),
            finito: None,
            rivela: Spring::molla(0.0, 0.5, 1.0).fine(),
            lean: Spring::molla(0.0, 0.5, 0.7),
            orologio: Rullo::default(),
            conto: Rullo::default(),
            carte: Default::default(),
            carte_viste: false,
            play: Spring::molla(0.0, 0.32, 0.72).fine(),
            mic_on: Spring::molla(1.0, 0.3, 0.9).fine(),
            interruttori: [Spring::molla(0.0, 0.32, 0.78).fine(); INTERRUTTORI],
            onda: 0.0,
            chiama: Spring::molla(0.0, 0.7, 1.0).fine(),
            chiama_eta: 0.0,
            in_attesa: Vec::new(),
            cursore_dentro: false,
            gioco: false,
            via: false,
            su: Spring::molla(0.0, 0.42, 0.84).fine(),
            last_tick: Instant::now(),
            indietro: 0.0,
            // Silky Versailles/Dobra fluid springs (ζ ≈ 0.82 -> buoyant yet crisp settle, seamless mid-flight redirects)
            w: Spring::new(COMPACT_IDLE_W, 330.0, 29.5),
            h: Spring::new(COMPACT_IDLE_H, 310.0, 28.5),
            top_y: Spring::new(0.0, 320.0, 27.5),
            ear_r: Spring::new(11.5, 320.0, 27.5),
            bottom_r: Spring::new(16.5, 320.0, 27.5),
            expand_t: Spring::new(0.0, 295.0, 24.5).with_precision(0.002, 0.01),
            hud_t: Spring::new(0.0, 380.0, 26.5).with_precision(0.002, 0.01),
            tab_x: Spring::new(0.0, 420.0, 26.0).with_precision(0.002, 0.01),
            active_tab_cached: ActiveTab::ControlCenter,
            prev_tab: ActiveTab::ControlCenter,
            tab_trans_t: Spring::molla(1.0, 0.52, 1.0).with_precision(0.003, 0.015),
            tab_dir: 1.0,
            notif_panel_t: Spring::new(0.0, 360.0, 28.5).with_precision(0.003, 0.015),
            notif_scroll: Spring::molla(0.0, 0.36, 0.95).with_precision(0.05, 0.3),
            pile: Default::default(),
            sopra: None,
            tessere: Vec::new(),
            rip_scroll: Spring::molla(0.0, 0.36, 0.95).fine(),
            ritagli: Vec::new(),
            rit_scroll: Spring::molla(0.0, 0.36, 0.95).fine(),
            copiato: None,
            dentro: false,
            previsioni: false,
            proc_t: Spring::molla(0.0, 0.36, 0.95).fine(),
            per_ram: Spring::molla(0.0, 0.30, 0.8).fine(),
            ruota: Spring::molla(24.0, 0.34, 0.80).fine(),
            trascina: false,
            rilascio: Spring::molla(0.0, 0.30, 0.9).fine(),
            mixer_t: Spring::new(0.0, 380.0, 29.0).with_precision(0.003, 0.015),
            mixer_da: [0, 0],
            vol_bar: Spring::new(0.5, 480.0, 34.0).with_precision(0.001, 0.01),
            bright_bar: Spring::new(0.85, 480.0, 34.0).with_precision(0.001, 0.01),
            mic_bar: Spring::new(0.0, 480.0, 34.0).with_precision(0.001, 0.01),
            vol_swell: Spring::new(0.0, 420.0, 23.0).with_precision(0.003, 0.015),
            bright_swell: Spring::new(0.0, 420.0, 23.0).with_precision(0.003, 0.015),
            mic_swell: Spring::new(0.0, 420.0, 23.0).with_precision(0.003, 0.015),
            mic_peak: 0.0,
            media_bar: 0.0,
            cursor_x: Spring::new(CANVAS_W * 0.5, 280.0, 28.0),
            cursor_y: Spring::new(20.0, 280.0, 28.0),
            cursor_glow: Spring::new(0.0, 240.0, 26.0).with_precision(0.003, 0.015),
            accent_r: Spring::new(ACCENTO[0] as f32, 140.0, 22.0),
            accent_g: Spring::new(ACCENTO[1] as f32, 140.0, 22.0),
            accent_b: Spring::new(ACCENTO[2] as f32, 140.0, 22.0),
            backdrop_fade: 1.0,
            last_backdrop_id: 0,
            eq_bars: [0.15; 5],
            hover: [0.0; HIT_COUNT],
            press: [0.0; HIT_COUNT],
            ripples: [GlassRipple::default(); 4],
            next_ripple_idx: 0,
            phase: 0.0,
            hud_kind: TransientHudKind::None,
            hud_visto: TransientHudKind::None,
            piano: 0.0,
            hud_remaining: 0.0,
            hud_total: 1.85,
            hud_eta: 0.0,
            evento: None,
            coda: VecDeque::new(),
            attese: Vec::new(),
            scrive: None,
            scossa: 1.0,
            anello: Spring::molla(1.0, 0.45, 0.86).fine(),
            tiro: [Spring::molla(0.0, 0.42, 0.5).with_precision(0.05, 0.3); 3],
            ripreso: false,
            ultimo_evento: 0,
            raffica: 1,
            spie: [Spring::molla(0.0, 0.34, 0.6).fine(); 2],
            popup_notif: None,
            di_t3: None,
            notif_wave_t: 1.0,
            bell_ring_t: 1.0,
            drop_neck_t: 1.0,
            prev_expanded: false,
            last_audio_hud_seq: 0,
            last_bright_hud_seq: 0,
            last_toast_seq: 0,
            last_timer_done_seq: 0,
            last_notif_seq: 0,
            initialized_seqs: false,
            voce_t: Spring::molla(0.0, 0.34, 0.8).with_precision(0.002, 0.01),
            orbe: Default::default(),
            livello: 0.0,
            onde_voce: [0.0; 5],
            voce_prima: false,
        }
    }

    pub fn reset_clock(&mut self) {
        self.last_tick = Instant::now();
    }

    pub fn righe_aperte(&self) -> bool {
        self.hud_kind == TransientHudKind::Evento
            && self
                .evento
                .as_ref()
                .is_some_and(|e| e.tipo == Tipo::T3Aspetta)
    }

    /// Dalla bolla, quando aspettano in più di uno: le righe tornano fuori, così si sceglie.
    /// Se si sa di quale si parla, sta in cima.
    pub fn mostra_attese(&mut self, d: &AppData, prima: Option<&str>) {
        let Some(l) = crate::t3::in_attesa(d).find(|l| prima.is_none_or(|p| *l.thread == *p))
        else {
            return;
        };
        if prima.is_some() {
            self.attese = vec![Attesa {
                lavoro: l.clone(),
                eta: 0.0,
                y: Spring::molla(0.0, 0.34, 0.9).with_precision(0.05, 0.3),
                scheda: None,
                pronta: 0.0,
            }];
        }
        let e = Evento {
            id: 0,
            tipo: Tipo::T3Aspetta,
            titolo: l.titolo.to_string(),
            sotto: String::new(),
            apri: l.thread.to_string(),
            quando: Instant::now(),
            mini: None,
            altro: None,
        };
        self.mostra_evento(e, d.config.durata.fattore());
    }

    /// Una riga per ogni agente che aspetta. Chi ha avuto risposta esce, chi arriva si mette in fondo.
    fn sincronizza_attese(&mut self, d: &AppData) {
        if !self.righe_aperte() {
            if self.hud_t.pos < 0.01 {
                self.attese.clear();
            }
            return;
        }
        let ora: Vec<_> = crate::t3::in_attesa(d).collect();
        if ora.is_empty() {
            // Risposto a tutti: le righe svaniscono così come sono
            self.dismiss_hud();
            return;
        }
        self.attese
            .retain(|a| ora.iter().any(|l| l.thread == a.lavoro.thread));
        for l in ora {
            match self.attese.iter_mut().find(|a| a.lavoro.thread == l.thread) {
                Some(a) => a.lavoro = l.clone(),
                None => {
                    let y = self
                        .attese
                        .iter()
                        .take(self.attese_in_vista())
                        .map(Attesa::alta)
                        .sum();
                    self.attese.push(Attesa {
                        lavoro: l.clone(),
                        eta: 0.0,
                        y: Spring::molla(y, 0.34, 0.9).with_precision(0.05, 0.3),
                        scheda: None,
                        pronta: 0.0,
                    });
                }
            }
        }
        // Una alla volta si legge cosa chiede: quella già aperta resta, poi la prima che lo dice. Mai sopra a un gioco
        let chiede = |a: &Attesa| crate::t3::chiede(d, &a.lavoro).filter(|_| !self.in_partita());
        let aperta = self
            .attese
            .iter()
            .position(|a| a.scheda.is_some() && chiede(a).is_some())
            .or_else(|| self.attese.iter().position(|a| chiede(a).is_some()));
        let richiesta = aperta.and_then(|i| chiede(&self.attese[i]));
        if let Some(i) = aperta {
            self.attese[..=i].rotate_right(1);
        }
        let spazio = SPAZIO_ATTESE - RIGA_ATTESA * if self.attese.len() > 1 { 2.0 } else { 1.0 };
        let mut y = 0.0;
        for (i, a) in self.attese.iter_mut().enumerate() {
            let nuova = richiesta
                .as_ref()
                .filter(|_| i == 0)
                .map(|r| (r.clone(), r.scheda(spazio)));
            if a.scheda != nuova {
                // È cambiato quello che si legge: i pulsanti ripartono da spenti, un clic già in volo non conta
                (a.scheda, a.pronta) = (nuova, 0.0);
            }
            a.y.set_target(y);
            y += a.alta();
        }
    }

    /// Quante righe si vedono: con una scheda aperta ce ne stanno meno.
    pub fn attese_in_vista(&self) -> usize {
        let scheda = self.attese.first().map_or(0.0, |a| a.alta() - RIGA_ATTESA);
        righe_attesa(
            self.attese.len(),
            (((SPAZIO_ATTESE - scheda) / RIGA_ATTESA) as usize).min(RIGHE_ATTESA),
        )
    }

    /// La conversazione e il gancio a cui va la risposta, se i pulsanti si possono già premere.
    pub fn a_chi_rispondere(&self) -> Option<(std::sync::Arc<str>, std::sync::Arc<str>)> {
        let a = self
            .attese
            .first()
            .filter(|a| a.pronta >= PRONTA && self.hud_remaining > 0.0)?;
        Some((
            a.lavoro.thread.clone(),
            a.scheda.as_ref()?.0.ascolta.clone()?,
        ))
    }

    /// Quanto sono larghe e alte le righe tutte insieme.
    fn misura_attese(&self) -> (f32, f32) {
        use crate::richiesta::Che;
        let n = self.attese_in_vista();
        let lunga = self
            .attese
            .iter()
            .take(n)
            .map(|a| {
                let (t, c) = (
                    crate::t3::in_riga(&a.lavoro).chars().count(),
                    a.lavoro.chi.chars().count(),
                );
                let Some((r, s)) = &a.scheda else {
                    return (150.0 + (t + c) as f32 * 7.4).min(440.0);
                };
                let testo =
                    s.colonne() as f32 * if r.che == Che::Domanda { 7.4 } else { 6.4 } + 58.0;
                (90.0 + (t + c + r.cosa().chars().count()) as f32 * 7.4)
                    .max(testo)
                    .clamp(340.0, 520.0)
            })
            .fold(0.0, f32::max);
        let alte: f32 = self.attese.iter().take(n).map(Attesa::alta).sum();
        (
            lunga.max(236.0),
            alte + if n < self.attese.len() {
                RIGA_ATTESA
            } else {
                0.0
            },
        )
    }

    pub fn trigger_hud(&mut self, kind: TransientHudKind, duration_secs: f32) {
        // Il volume o un messaggio passano davanti, ma chi aspettava una risposta poi si deve rivedere
        if kind != TransientHudKind::Evento
            && self.hud_kind == TransientHudKind::Evento
            && self.hud_remaining > 1.0
            && let Some(e) = self.evento.clone().filter(|e| e.tipo.proprio())
        {
            self.coda.push_front(e);
            self.ripreso = true;
        }
        self.hud_kind = kind;
        self.hud_visto = kind;
        self.hud_remaining = duration_secs;
        self.hud_total = duration_secs.max(0.2);
        self.hud_eta = 0.0;
        self.w.impulse(90.0);
    }

    fn sincronizza_ripiano(&mut self, data: &AppData, avvio: bool) {
        let ids: Vec<u64> = data.ripiano.iter().map(|v| v.id).collect();
        let nuovi = disponi(&mut self.tessere, &ids, avvio);
        let max = data.ripiano.len().saturating_sub(POSTI) as f32;
        let dove = if nuovi {
            0.0
        } else {
            self.rip_scroll.target.clamp(0.0, max)
        };
        self.rip_scroll.set_target(dove);
        self.rilascio
            .set_target(if self.trascina { 1.0 } else { 0.0 });
        let ids: Vec<u64> = data.appunti.iter().map(|v| v.id).collect();
        if disponi(&mut self.ritagli, &ids, avvio || !self.prev_expanded) {
            self.rit_scroll.set_target(0.0);
        }
        let max = data.appunti.len().saturating_sub(RITAGLI) as f32;
        self.rit_scroll
            .set_target(self.rit_scroll.target.clamp(0.0, max));
    }

    /// Qualcosa di nuovo da valutare mentre si è nascosti dietro a un gioco.
    pub fn novita(&self, d: &AppData) -> bool {
        d.notifications.latest_seq != self.last_notif_seq
            || d.eventi_seq != self.ultimo_evento
            || d.timer.finished_seq != self.last_timer_done_seq && !self.in_partita()
            || d.audio.hud_seq != self.last_audio_hud_seq
            || d.brightness.hud_seq != self.last_bright_hud_seq
            || d.toast_seq != self.last_toast_seq
            || self.di_t3.as_ref().is_some_and(|x| x.1 <= 0.0)
    }

    /// Hidden, nothing is drawn, but time passes: the notification held back must still drop down.
    pub fn passa(&mut self, dt: f32) {
        if let Some((_, resta)) = &mut self.di_t3 {
            *resta -= dt;
        }
    }

    /// Behind something full screen, not merely stepped aside.
    fn in_partita(&self) -> bool {
        self.gioco && !self.via
    }

    /// A window came where it is: it rises out of the way, after the alert being read.
    pub fn da_parte(&mut self) {
        (self.gioco, self.via) = (true, true);
    }

    /// Entra o esce da un gioco: nessun avviso resta a metà.
    pub fn cambia_gioco(&mut self, gioco: bool) {
        self.gioco = gioco;
        self.dismiss_hud();
        self.coda.clear();
        self.ripreso = false;
        self.su.snap(if gioco { 1.0 } else { 0.0 });
    }

    /// Chiamato mentre era nascosto: scende e si usa come sempre.
    pub fn scendi(&mut self) {
        self.gioco = false;
    }

    /// Finito di usarlo: torna su da dove si trova.
    pub fn risali(&mut self) {
        self.gioco = true;
        self.dismiss_hud();
        self.coda.clear();
        self.ripreso = false;
    }

    /// In gioco e senza niente da dire: la finestra si può togliere.
    pub fn rientrata(&self) -> bool {
        self.gioco
            && self.hud_remaining <= 0.0
            && self.su.target > 0.5
            && self.su.pos > 0.98
            && self.expand_t.pos < 0.05
    }

    fn mostra_banner(&mut self, n: NotificationItem, expanded: bool, fattore: f32) {
        let di_fila = self.hud_kind == TransientHudKind::Notification
            && self.hud_remaining > 0.0
            && self
                .popup_notif
                .as_ref()
                .is_some_and(|p| p.app_id == n.app_id);
        self.raffica = if di_fila { self.raffica + 1 } else { 1 };
        self.popup_notif = Some(n);
        self.notif_wave_t = 0.0;
        self.bell_ring_t = 0.0;
        self.drop_neck_t = 0.0;
        self.w.impulse(160.0);
        self.h.impulse(120.0);
        self.top_y.impulse(110.0);
        self.onda_da(CANVAS_W * 0.5, 0.0, 0.9);
        if !expanded {
            self.trigger_hud(TransientHudKind::Notification, 5.0 * fattore);
        }
    }

    fn mostra_evento(&mut self, e: Evento, fattore: f32) {
        // La goccia cade dal bordo solo per le cose che si collegano o arrivano
        if matches!(
            e.tipo,
            Tipo::Audio
                | Tipo::Controller
                | Tipo::Disco
                | Tipo::Scaricato
                | Tipo::Sblocco
                | Tipo::T3Finito
                | Tipo::T3Aspetta
                | Tipo::Partita
                | Tipo::Allarme
        ) {
            self.notif_wave_t = 0.0;
            self.drop_neck_t = 0.0;
            self.top_y.impulse(70.0);
            self.onda_da(CANVAS_W * 0.5, 0.0, 0.6);
        }
        let durata = e.durata(fattore);
        self.evento = Some(e);
        self.trigger_hud(TransientHudKind::Evento, durata);
    }

    fn accogli_eventi(&mut self, expanded: bool, data: &AppData) {
        for e in data.eventi.iter().filter(|e| e.id > self.ultimo_evento) {
            // Vecchio (es. eravamo nascosti dietro a un gioco) o pannello già aperto: non serve più
            let zitto = data.silenzio
                && !matches!(
                    e.tipo,
                    Tipo::Allarme
                        | Tipo::MicAcceso
                        | Tipo::MicSpento
                        | Tipo::Maiusc
                        | Tipo::MaiuscVia
                );
            if expanded
                || zitto
                || (self.in_partita() && !e.tipo.in_gioco())
                || superato(e, data)
                || e.quando.elapsed().as_secs() >= e.tipo.scade()
            {
                continue;
            }
            if e.tipo == Tipo::T3Aspetta && self.righe_aperte() && self.hud_remaining > 0.0 {
                // Le righe sono già fuori: la sua si aggiunge alle altre
                let durata = e.durata(data.config.durata.fattore());
                (self.hud_remaining, self.hud_total) = (durata, durata);
                continue;
            }
            self.coda.retain(|x| !stesso(x, e));
            self.coda.push_back(e.clone());
        }
        self.coda.retain(|e| !superato(e, data));
        self.ultimo_evento = self.ultimo_evento.max(data.eventi_seq);
        while self.coda.len() > 3 {
            self.coda.pop_front();
        }
        if expanded {
            self.coda.clear();
        }
        let Some(primo) = self.coda.front() else {
            self.ripreso = false;
            return;
        };
        let libero = self.hud_remaining <= 0.0
            || !self.ripreso
                && match self.hud_kind {
                    TransientHudKind::Notification | TransientHudKind::TimerDone => false,
                    TransientHudKind::Evento => {
                        self.evento.as_ref().is_some_and(|e| stesso(e, primo))
                    }
                    _ => true,
                };
        if libero {
            let e = self.coda.pop_front().unwrap();
            self.ripreso = false;
            self.mostra_evento(e, data.config.durata.fattore());
        }
    }

    /// Avvisi su cui si può cliccare: il cursore sopra li tiene fermi invece di aprire il pannello.
    pub fn avviso_cliccabile(&self) -> bool {
        self.hud_remaining > 0.0
            && match self.hud_kind {
                TransientHudKind::Notification => true,
                // Sotto la pillola intera conta solo la sua riga: sul resto si apre il pannello come sempre
                TransientHudKind::Evento => {
                    self.evento
                        .as_ref()
                        .is_some_and(|e| e.tipo == Tipo::T3Aspetta || e.dove() != Dove::Niente)
                        && (self.piano <= 0.0
                            || self.cursor_y.target > self.top_y.target + self.piano)
                }
                _ => false,
            }
    }

    /// L'avviso appena rientrato da solo: chi stava andando a cliccarlo arriva comunque.
    pub fn appena_finito(&self) -> Option<TransientHudKind> {
        self.finito
            .filter(|f| f.1.elapsed().as_millis() < 700 && self.hud_remaining <= 0.0)
            .map(|f| f.0)
    }

    /// Mette in fila le bolle. `fuori` = la pillola è a riposo; `spazio` = quanto ce n'è per parte, `passo` = da una all'altra.
    fn sincronizza_bolle(&mut self, d: &AppData, fuori: bool, spazio: f32, passo: f32) {
        let per_parte = (((spazio - STACCO) / passo).max(0.0) as usize).min(BOLLE_FUORI);
        let volute = if fuori {
            satelliti(d, (per_parte * 2).min(BOLLE_FUORI))
        } else {
            Vec::new()
        };
        for b in &mut self.bolle {
            let ora = volute.iter().find(|v| v.stessa(&b.cosa));
            b.t.verso(if ora.is_some() { 1.0 } else { 0.0 }, FUORI, DENTRO);
            if let Some(o) = ora {
                b.cosa = o.clone();
            }
        }
        self.bolle.retain(|b| b.t.target > 0.5 || b.t.pos > 0.02);
        for v in volute {
            if self.bolle.len() < BOLLE_MAX && !self.bolle.iter().any(|b| b.cosa.stessa(&v)) {
                self.bolle.push(Bolla {
                    cosa: v,
                    lato: 0.0,
                    t: Spring::molla(0.0, 0.46, 0.68).fine(),
                    posto: Spring::molla(0.0, 0.40, 0.82).fine(),
                    agente: None,
                });
                self.bolle.last_mut().unwrap().t.verso(1.0, FUORI, DENTRO);
            }
        }
        // Prima a destra, poi a sinistra. Quelle in più stanno sempre in fondo.
        // Col mouse lì vicino nessuna cambia posto: si stava per cliccarla
        self.bolle
            .sort_by_key(|b| matches!(b.cosa, Satellite::Altri(_)));
        let posti = |i: usize| {
            if i < per_parte {
                (1.0, i)
            } else {
                (-1.0, i - per_parte)
            }
        };
        let presi: Vec<_> = self
            .bolle
            .iter()
            .filter(|b| b.t.target > 0.5 && b.lato != 0.0)
            .map(|b| (b.lato, b.posto.target as usize))
            .collect();
        let mut i = 0;
        for b in &mut self.bolle {
            if let Satellite::T3(t) = &b.cosa {
                b.agente = agente(d, t).or(b.agente.take());
            }
            if b.t.target < 0.5 {
                continue;
            }
            if self.cursore_dentro && b.lato != 0.0 {
                continue;
            }
            // Una nuova, col mouse lì, prende il primo posto rimasto libero
            while self.cursore_dentro && i < BOLLE_FUORI && presi.contains(&posti(i)) {
                i += 1;
            }
            let (lato, posto) = posti(i);
            i += 1;
            if b.lato == 0.0 || b.t.pos < 0.05 {
                b.lato = lato;
                b.posto.snap(posto as f32);
            } else if b.lato != lato {
                // Cambia parte: rientra e rispunta di là
                b.t.verso(0.0, FUORI, DENTRO);
            } else {
                b.posto.set_target(posto as f32);
            }
        }
    }

    /// Fin dove arrivano le bolle, a sinistra e a destra della pillola.
    pub fn ingombro_bolle(&self, passo: f32) -> [f32; 2] {
        [-1.0, 1.0].map(|lato| {
            self.bolle
                .iter()
                .filter(|b| b.t.target > 0.5 && b.lato == lato)
                .map(|b| STACCO + (b.posto.target + 1.0) * passo)
                .fold(0.0, f32::max)
        })
    }

    pub fn dismiss_hud(&mut self) {
        self.hud_remaining = 0.0;
        self.hud_kind = TransientHudKind::None;
    }

    pub fn trigger_press(&mut self, id: HitId, x: f32, y: f32) {
        self.press[id as usize] = 1.0;
        self.onda_da(x, y, 1.0);
    }

    /// Un'onda nel vetro che parte da un punto.
    pub fn onda_da(&mut self, x: f32, y: f32, forza: f32) {
        if ferme() {
            return;
        }
        self.ripples[self.next_ripple_idx] = GlassRipple {
            x,
            y,
            t: 0.0,
            active: true,
            forza,
        };
        self.next_ripple_idx = (self.next_ripple_idx + 1) % self.ripples.len();
    }

    pub fn set_cursor(&mut self, x: f32, y: f32, inside: bool) {
        self.cursore_dentro = inside;
        if inside {
            self.cursor_x.set_target(x);
            self.cursor_y.set_target(y);
            self.cursor_glow.set_target(1.0);
        } else {
            self.cursor_glow.set_target(0.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync_targets(
        &mut self,
        expanded: bool,
        tab: ActiveTab,
        notif_panel_open: bool,
        mixer_open: bool,
        dragging_vol: bool,
        dragging_bright: bool,
        dragging_mic: bool,
        data: &AppData,
        scrub_override: Option<f32>,
        vol_override: Option<f32>,
        bright_override: Option<f32>,
        mic_override: Option<f32>,
    ) {
        let avvio = !self.initialized_seqs;
        // Track live backdrop frame revision for silky 90ms crossfade
        let cur_bd_id = data.backdrop.frame.as_ref().map(|f| f.id).unwrap_or(0);
        if cur_bd_id != 0 && cur_bd_id != self.last_backdrop_id {
            // Da chiusa la zona è minuscola: niente dissolvenza, un fotogramma e basta.
            if self.last_backdrop_id != 0 && expanded {
                self.backdrop_fade = 0.0;
            }
            self.last_backdrop_id = cur_bd_id;
        }

        if !self.initialized_seqs {
            self.last_audio_hud_seq = data.audio.hud_seq;
            self.last_bright_hud_seq = data.brightness.hud_seq;
            self.last_toast_seq = data.toast_seq;
            self.last_timer_done_seq = data.timer.finished_seq;
            self.last_notif_seq = data.notifications.latest_seq;
            self.vol_bar.snap(data.audio.volume.clamp(0.0, 1.0));
            self.bright_bar.snap(if data.brightness.available {
                data.brightness.level.clamp(0.0, 1.0)
            } else {
                0.0
            });
            self.mic_bar.snap(if data.mic.available && !data.mic.muted {
                data.mic.volume.clamp(0.0, 1.0)
            } else {
                0.0
            });
            self.initialized_seqs = true;
            // An alert that came before the first frame is news all the same: the app says "Updated to…" as it starts.
            self.accogli_eventi(expanded, data);
        } else {
            // Real-time Windows Notification arrival!
            if data.notifications.latest_seq != self.last_notif_seq {
                self.last_notif_seq = data.notifications.latest_seq;
                if let Some(newest) = data.notifications.items.first().filter(|n| {
                    !data.silenzio
                        && data.config.banner
                        && !(data.config.avvisi
                            && data.config.avvisa.schermate
                            && n.app_id.contains("ScreenSketch"))
                }) {
                    // T3 Code avvisa anche per conto suo delle stesse cose: se il notch ha già il suo avviso, con i pulsanti, basta quello
                    if data.config.t3 && newest.app_id == T3 {
                        self.di_t3 = Some((newest.clone(), ATTESA_T3));
                    } else {
                        self.mostra_banner(newest.clone(), expanded, data.config.durata.fattore());
                    }
                }
            }
            if data.audio.hud_seq != self.last_audio_hud_seq {
                self.last_audio_hud_seq = data.audio.hud_seq;
                if !expanded
                    && !self.in_partita()
                    && self.hud_kind != TransientHudKind::Notification
                {
                    self.trigger_hud(TransientHudKind::Volume, 1.85);
                }
            }
            if data.brightness.hud_seq != self.last_bright_hud_seq {
                self.last_bright_hud_seq = data.brightness.hud_seq;
                if !expanded
                    && !self.in_partita()
                    && self.hud_kind != TransientHudKind::Notification
                {
                    self.trigger_hud(TransientHudKind::Brightness, 1.85);
                }
            }
            if data.toast_seq != self.last_toast_seq {
                self.last_toast_seq = data.toast_seq;
                if !data.action_toast.is_empty()
                    && !self.in_partita()
                    && !expanded
                    && self.hud_kind != TransientHudKind::Notification
                {
                    self.trigger_hud(TransientHudKind::Toast, 2.1);
                }
            }
            // Over a game it waits for the game to end (the sound still says it)
            if data.timer.finished_seq != self.last_timer_done_seq && !self.in_partita() {
                self.last_timer_done_seq = data.timer.finished_seq;
                // Its icon swings, also when no banner came before
                self.bell_ring_t = 0.0;
                // Con un nome c'è da leggere: resta di più
                self.trigger_hud(
                    TransientHudKind::TimerDone,
                    if data.timer.etichetta.is_empty() {
                        3.5
                    } else {
                        7.0
                    },
                );
            }
            self.accogli_eventi(expanded, data);
            if let Some((n, resta)) = self.di_t3.take() {
                let suo = |e: &Evento| e.tipo.gruppo() == Tipo::T3Aspetta.gruppo();
                let gia_detto = self.coda.iter().any(suo)
                    || (self.hud_remaining > 0.0
                        && self.hud_kind == TransientHudKind::Evento
                        && self.evento.as_ref().is_some_and(suo));
                if !gia_detto && resta > 0.0 {
                    self.di_t3 = Some((n, resta));
                } else if !gia_detto {
                    self.mostra_banner(n, expanded, data.config.durata.fattore());
                }
            }
        }
        self.sincronizza_attese(data);

        self.sincronizza_ripiano(data, avvio);

        if expanded != self.prev_expanded {
            if expanded {
                self.rivela.regola(0.46, 1.0);
                self.drop_neck_t = 0.0;
            } else {
                self.rivela.regola(0.24, 1.0);
            }
        }
        let si_chiude = self.prev_expanded && !expanded;
        self.prev_expanded = expanded;
        self.rivela.set_target(if expanded { 1.0 } else { 0.0 });

        self.orologio.imposta(&data.clock_hhmm);
        // Il tempo va solo avanti, anche a mezzanotte
        self.orologio.giu = false;
        let viste = expanded && tab == ActiveTab::Casa && !notif_panel_open;
        if viste {
            for (c, v) in self.carte.iter_mut().zip(crate::casa::valori(data)) {
                if self.carte_viste {
                    c.imposta(&v)
                } else {
                    c.ferma(&v)
                }
            }
        }
        self.carte_viste = viste;
        self.ruota
            .set_target(posto_durata(data.timer.total_secs) as f32);
        let r = data.timer.remaining_secs;
        self.conto.imposta(&crate::monitors::timer::orologio(r));
        self.play
            .set_target(if data.media.playing { 1.0 } else { 0.0 });
        self.mic_on
            .set_target(if data.mic.available && !data.mic.muted {
                1.0
            } else {
                0.0
            });
        let sw = [data.notturna == Some(true), data.silenzio, data.sveglio];
        for (m, v) in self.interruttori.iter_mut().zip(sw) {
            m.verso(if v { 1.0 } else { 0.0 }, (0.32, 0.78), (0.24, 1.0));
        }
        let t = &data.timer;
        let a_meta = t.running || t.remaining_secs < t.total_secs;
        self.anello.set_target(if a_meta {
            t.remaining_secs as f32 / t.total_secs.max(1) as f32
        } else {
            (t.total_secs as f32 / 3600.0).min(1.0)
        });
        if avvio {
            // Alla partenza tutto è già al suo posto
            for m in self.interruttori.iter_mut().chain([
                &mut self.play,
                &mut self.mic_on,
                &mut self.ruota,
                &mut self.anello,
            ]) {
                m.snap(m.target);
            }
        }

        // Smooth directional tab transitions
        if tab != self.active_tab_cached {
            let old_idx = tab_index(self.active_tab_cached);
            let new_idx = tab_index(tab);
            self.prev_tab = self.active_tab_cached;
            self.active_tab_cached = tab;
            self.tab_dir = if new_idx >= old_idx { 1.0 } else { -1.0 };
            self.tab_trans_t.snap(0.0);
            self.tab_trans_t.set_target(1.0);
        }
        self.tab_x.set_target(tab_index(tab));
        // A pannello chiuso si cambia pagina senza farlo vedere
        if !expanded && self.expand_t.pos < 0.02 {
            self.tab_trans_t.snap(1.0);
            self.tab_x.snap(self.tab_x.target);
        }
        if !expanded {
            self.dentro = false;
        }
        self.proc_t.set_target(if self.dentro { 1.0 } else { 0.0 });
        self.per_ram.set_target(
            if crate::processi::PER_RAM.load(std::sync::atomic::Ordering::Relaxed) {
                1.0
            } else {
                0.0
            },
        );
        self.notif_panel_t.verso(
            if notif_panel_open { 1.0 } else { 0.0 },
            (0.33, 0.75),
            (0.26, 1.0),
        );
        self.pile.sincronizza(
            notif_panel_open && expanded,
            self.notif_panel_t.pos > 0.01 && self.rivela.pos > 0.02,
            data,
        );
        let max = self.pile.scorrimento_massimo();
        if std::mem::take(&mut self.pile.in_cima)
            && let Some(t) = &self.pile.testata
        {
            self.notif_scroll.set_target(t.y.target);
        }
        self.notif_scroll
            .set_target(self.notif_scroll.target.clamp(0.0, max));
        self.mixer_t.verso(
            if mixer_open { 1.0 } else { 0.0 },
            (0.32, 0.75),
            (0.26, 1.0),
        );

        let luce = data.config.avvisa.attesa && !data.silenzio;
        let attesa: Vec<_> = data
            .t3
            .iter()
            .filter(|l| l.aspetta && luce)
            .map(|l| l.thread.clone())
            .collect();
        if attesa.iter().any(|t| !self.in_attesa.contains(t)) {
            self.chiama_eta = 0.0;
        }
        self.chiama
            .set_target(if attesa.is_empty() { 0.0 } else { 1.0 });
        self.in_attesa = attesa;

        let show_hud =
            !expanded && self.hud_remaining > 0.0 && self.hud_kind != TransientHudKind::None;

        let a_riposo = if data.media.playing && data.config.musica_davanti {
            // Alle parole serve più posto
            (
                COMPACT_MEDIA_W
                    + if crate::parole::adesso(data).is_some() {
                        84.0
                    } else {
                        0.0
                    },
                COMPACT_MEDIA_H,
            )
        } else {
            (crate::voci::larga_pillola(data), COMPACT_IDLE_H)
        };
        // The voice takes the glass for itself: its shape over the HUD and the compact pill, and a splash when it comes.
        let voce = crate::voice::attiva(data);
        if voce && !self.voce_prima {
            self.onda_da(CANVAS_W * 0.5, self.h.pos, 1.0);
        }
        self.voce_prima = voce;
        self.voce_t.set_target(if voce { 1.0 } else { 0.0 });

        let (tw, th) = if voce {
            let s = crate::voice::disponi(&data.voce);
            (s.w, s.h)
        } else if expanded {
            (EXPANDED_W, EXPANDED_H)
        } else if show_hud && self.hud_kind == TransientHudKind::Notification {
            (NOTIF_BANNER_W, NOTIF_BANNER_H)
        } else if let (true, TransientHudKind::Evento, Some(e)) =
            (show_hud, self.hud_kind, &self.evento)
        {
            if e.tipo == Tipo::T3Aspetta {
                let (w, h) = self.misura_attese();
                (a_riposo.0.max(w), a_riposo.1 + h)
            } else {
                e.misura()
            }
        } else if show_hud {
            (HUD_PILL_W, HUD_PILL_H)
        } else {
            let (w, h) = a_riposo;
            // Si gonfia appena il cursore la tocca, prima di aprirsi. Con una bolla accanto no: le si sposterebbe da sotto al mouse
            if self.cursore_dentro && self.bolle.is_empty() {
                (w + 12.0, h + 4.0)
            } else {
                (w, h)
            }
        };
        if show_hud {
            self.piano = if self.righe_aperte() { a_riposo.1 } else { 0.0 };
        } else if self.hud_t.pos < 0.01 {
            self.piano = 0.0;
        }
        self.sincronizza_bolle(
            data,
            !expanded && !show_hud && !self.gioco && !voce,
            (CANVAS_W - a_riposo.0) * 0.5,
            a_riposo.1.min(48.0) + FRA_BOLLE,
        );
        for (s, u) in self.spie.iter_mut().zip(&data.in_uso) {
            s.set_target(if u.is_some() { 1.0 } else { 0.0 });
        }
        self.lean.set_target(
            if self.cursore_dentro && !expanded && !voce && self.bolle.is_empty() {
                ((self.cursor_x.target - CANVAS_W * 0.5) * 0.035).clamp(-5.0, 5.0)
            } else {
                0.0
            },
        );

        // Elastico quando si allarga, con l'altezza che insegue; quando si richiude va dritto al suo posto
        let (su_w, su_h) = if voce {
            ((0.40, 0.68), (0.42, 0.72))
        } else if expanded {
            ((0.38, 0.74), (0.44, 0.70))
        } else {
            ((0.36, 0.72), (0.36, 0.74))
        };
        let (giu_w, giu_h) = if si_chiude {
            ((0.36, 1.0), (0.31, 1.0))
        } else {
            ((0.30, 1.0), (0.30, 1.0))
        };
        self.w.verso(tw, su_w, giu_w);
        self.h.verso(th, su_h, giu_h);
        self.expand_t.verso(
            if expanded && !voce { 1.0 } else { 0.0 },
            (0.366, 0.71),
            (0.29, 1.0),
        );
        self.hud_t
            .verso(if show_hud { 1.0 } else { 0.0 }, (0.32, 0.68), (0.25, 1.0));
        // Qui 1 vuol dire rientrato
        self.su.verso(
            if self.gioco && !show_hud && !voce {
                1.0
            } else {
                0.0
            },
            (0.30, 1.0),
            (0.42, 0.84),
        );

        let is_notif_hud = show_hud && self.hud_kind == TransientHudKind::Notification;
        let due_piani = show_hud && self.piano > 0.0;
        match data.config.style {
            NotchStyle::BezelNotch => {
                self.top_y.set_target(0.0);
                self.ear_r.set_target(if expanded || voce {
                    16.5
                } else if is_notif_hud {
                    14.5
                } else {
                    11.5
                });
                self.bottom_r.set_target(if voce {
                    if data.voce.answer.is_some() {
                        30.0
                    } else {
                        26.0
                    }
                } else if expanded {
                    34.0
                } else if is_notif_hud || due_piani {
                    24.0
                } else {
                    15.0
                });
            }
            NotchStyle::FloatingPill => {
                self.top_y.set_target(7.0);
                self.ear_r.set_target(0.0);
                self.bottom_r.set_target(if voce {
                    (th * 0.5).min(30.0)
                } else if expanded {
                    36.0
                } else if is_notif_hud || due_piani {
                    28.0
                } else {
                    th * 0.5
                });
            }
        }

        if avvio {
            for m in [
                &mut self.w,
                &mut self.h,
                &mut self.top_y,
                &mut self.ear_r,
                &mut self.bottom_r,
            ] {
                m.snap(m.target);
            }
        }

        // Slider value springs + iOS 26 elastic swell springs
        let target_vol = vol_override.unwrap_or(if data.audio.muted {
            0.0
        } else {
            data.audio.volume.clamp(0.0, 1.0)
        });
        self.vol_bar.set_target(target_vol);
        self.vol_swell
            .set_target(if dragging_vol { 1.0 } else { 0.0 });

        let target_bright = bright_override.unwrap_or(if data.brightness.available {
            data.brightness.level.clamp(0.0, 1.0)
        } else {
            0.0
        });
        self.bright_bar.set_target(target_bright);
        self.bright_swell
            .set_target(if dragging_bright { 1.0 } else { 0.0 });

        let target_mic = mic_override.unwrap_or(if data.mic.muted {
            0.0
        } else if data.mic.available {
            data.mic.volume.clamp(0.0, 1.0)
        } else {
            0.0
        });
        self.mic_bar.set_target(target_mic);
        self.mic_swell
            .set_target(if dragging_mic { 1.0 } else { 0.0 });

        if let Some(s) = scrub_override {
            self.media_bar = s.clamp(0.0, 1.0);
        } else if data.media.duration_secs > 0.5 {
            let target_prog = (data.media.position_secs / data.media.duration_secs).clamp(0.0, 1.0);
            if (target_prog - self.media_bar).abs() > 0.18 {
                self.media_bar = target_prog;
            } else {
                self.media_bar += (target_prog - self.media_bar) * 0.25;
            }
        } else {
            self.media_bar = 0.0;
        }

        let [ar, ag, ab] = if voce {
            crate::voice::tinta(&data.voce)
        } else if is_notif_hud {
            self.popup_notif
                .as_ref()
                .map(|n| n.app_accent_rgb)
                .unwrap_or(ACCENTO)
        } else if let (true, TransientHudKind::Evento, Some(c)) = (
            show_hud,
            self.hud_kind,
            self.evento.as_ref().and_then(|e| e.tinta()),
        ) {
            c
        } else if data.media.has_session {
            data.media.accent_rgb
        } else {
            ACCENTO
        };
        self.accent_r.set_target(ar as f32);
        self.accent_g.set_target(ag as f32);
        self.accent_b.set_target(ab as f32);
    }

    pub fn step(&mut self, hovered: Option<HitId>, pause_notif_countdown: bool, data: &AppData) {
        let now = Instant::now();
        let trascorso = now.duration_since(self.last_tick).as_secs_f32();
        let dt = regolare(trascorso).clamp(0.001, 0.050);
        self.last_tick = now;
        // Times keep to the clock: on slow frames the springs still take short steps, but a 2 s drop-down stays 2 s
        // (the original's stretched on a busy PC)
        self.indietro = (trascorso - dt).clamp(0.0, 1.0);
        self.step_dt(dt, hovered, pause_notif_countdown, data);
    }

    pub fn step_dt(
        &mut self,
        dt: f32,
        hovered: Option<HitId>,
        pause_notif_countdown: bool,
        data: &AppData,
    ) {
        let dt = dt.clamp(0.0005, 0.050);
        let indietro = std::mem::take(&mut self.indietro);
        // What just came is not charged for the time before it
        let tempo = |gia: f32| dt + if gia > 0.0 { indietro } else { 0.0 };
        if let Some((_, resta)) = &mut self.di_t3 {
            *resta -= dt;
        }
        self.phase = (self.phase + dt * 2.6) % (std::f32::consts::TAU * 64.0);

        if self.hud_remaining > 0.0 {
            let freeze = pause_notif_countdown && self.avviso_cliccabile();
            let passati = tempo(self.hud_eta);
            self.hud_eta += passati;
            if !freeze {
                self.hud_remaining = (self.hud_remaining - passati).max(0.0);
                if self.hud_remaining == 0.0 {
                    self.finito = Some((self.hud_kind, Instant::now()));
                    self.hud_kind = TransientHudKind::None;
                }
            }
        }

        for b in &mut self.bolle {
            b.t.step(dt);
            b.posto.step(dt);
        }
        for a in &mut self.attese {
            let passati = tempo(a.eta);
            a.eta += passati;
            a.pronta += passati;
            a.y.step(dt);
        }

        if self.backdrop_fade < 1.0 {
            self.backdrop_fade = (self.backdrop_fade + dt / 0.050).min(1.0);
        }
        if self.notif_wave_t < 1.0 {
            self.notif_wave_t = (self.notif_wave_t + dt * 1.45).min(1.0);
        }
        if self.bell_ring_t < 1.0 {
            self.bell_ring_t = (self.bell_ring_t + dt * 1.35).min(1.0);
        }
        if self.drop_neck_t < 1.0 {
            self.drop_neck_t = (self.drop_neck_t + dt * 2.05).min(1.0);
        }

        for r in &mut self.ripples {
            if r.active {
                r.t += dt * 1.55;
                if r.t >= 1.0 {
                    r.t = 1.0;
                    r.active = false;
                }
            }
        }

        for m in [
            &mut self.rivela,
            &mut self.lean,
            &mut self.orologio.t,
            &mut self.conto.t,
            &mut self.play,
            &mut self.mic_on,
            &mut self.anello,
        ] {
            m.step(dt);
        }
        for m in self
            .tiro
            .iter_mut()
            .chain(self.carte.iter_mut().map(|c| &mut c.t))
        {
            m.step(dt);
        }
        self.scossa = if ferme() {
            1.0
        } else {
            (self.scossa + dt).min(1.0)
        };
        for m in self.spie.iter_mut().chain([
            &mut self.rip_scroll,
            &mut self.rilascio,
            &mut self.rit_scroll,
            &mut self.proc_t,
            &mut self.per_ram,
            &mut self.ruota,
        ]) {
            m.step(dt);
        }
        self.copiato = self.copiato.map(|(i, t)| (i, t + dt)).filter(|c| c.1 < 1.4);
        for t in self.tessere.iter_mut().chain(&mut self.ritagli) {
            t.x.step(dt);
            if t.eta < 0.8 {
                t.eta += dt;
            }
        }
        for m in &mut self.interruttori {
            m.step(dt);
        }
        let onda = if data.media.playing { 1.0 } else { 0.0 };
        self.chiama.step(dt);
        self.chiama_eta = (self.chiama_eta + dt).min(RESPIRO + 1.0);
        self.onda += (onda - self.onda) * (dt * 5.0).min(1.0);
        self.w.step(dt);
        self.h.step(dt);
        self.top_y.step(dt);
        self.su.step(dt);
        self.ear_r.step(dt);
        self.bottom_r.step(dt);
        self.expand_t.step(dt);
        self.hud_t.step(dt);
        self.tab_x.step(dt);
        self.tab_trans_t.step(dt);
        self.notif_panel_t.step(dt);
        self.notif_scroll.step(dt);
        self.pile.passo(dt, self.sopra);
        self.mixer_t.step(dt);
        self.vol_bar.step(dt);
        self.bright_bar.step(dt);
        self.mic_bar.step(dt);
        self.vol_swell.step(dt);
        self.bright_swell.step(dt);
        self.mic_swell.step(dt);
        self.cursor_x.step(dt);
        self.cursor_y.step(dt);
        self.cursor_glow.step(dt);
        self.accent_r.step(dt);
        self.accent_g.step(dt);
        self.accent_b.step(dt);

        let target_mic_pk = if data.mic.available && !data.mic.muted {
            data.mic.peak.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pk_rate = if target_mic_pk > self.mic_peak {
            20.0
        } else {
            8.0
        };
        self.mic_peak += (target_mic_pk - self.mic_peak) * (dt * pk_rate).min(1.0);

        let hov_speed = (dt * 16.0).min(1.0);
        let press_decay = (dt * 10.5).min(1.0);
        for i in 0..HIT_COUNT {
            let target_h = if hovered.map(|h| h as usize) == Some(i) {
                1.0
            } else {
                0.0
            };
            let diff = target_h - self.hover[i];
            if diff.abs() < 0.005 {
                self.hover[i] = target_h;
            } else {
                self.hover[i] += diff * hov_speed;
            }

            if self.press[i] > 0.005 {
                self.press[i] = (self.press[i] - press_decay).max(0.0);
            } else {
                self.press[i] = 0.0;
            }
        }

        // The voice: its loudness rises fast and falls slowly; the edge ripples with the last levels, and keeps a slow
        // wave while it thinks or speaks.
        use crate::view::VoiceState;
        let heard = data.livello.clamp(0.0, 1.0);
        let rate = if heard > self.livello { 30.0 } else { 9.0 };
        self.livello += (heard - self.livello) * (dt * rate).min(1.0);
        let state = data.voce.state;
        self.voce_t.step(dt);
        self.orbe.passo(
            dt,
            state,
            if state == VoiceState::Speaking {
                0.35 + 0.35 * (self.phase * 2.3).sin().abs()
            } else {
                self.livello
            },
        );
        for (i, wave) in self.onde_voce.iter_mut().enumerate() {
            let k = i as f32;
            let sway = 0.5 + 0.5 * (self.phase * (1.6 + k * 0.37) + k * 1.3).sin();
            let target = match state {
                VoiceState::Listening => self.livello * (0.55 + 0.75 * sway) + 0.08 * sway,
                VoiceState::Speaking => 0.25 + 0.35 * sway,
                VoiceState::Thinking => 0.06 + 0.16 * sway,
                VoiceState::Idle | VoiceState::Open => 0.0,
            };
            *wave += (target.min(1.0) - *wave) * (dt * 18.0).min(1.0);
        }

        let playing = data.media.playing;
        let peak = data.audio.peak;
        for (i, bar) in self.eq_bars.iter_mut().enumerate() {
            let band_in = data.audio.bands[i].clamp(0.0, 1.0);
            let organic = if playing {
                let wave =
                    (self.phase * (2.1 + i as f32 * 0.43) + i as f32 * 1.15).sin() * 0.5 + 0.5;
                0.16 + wave * 0.18
            } else {
                0.10
            };
            let target = if playing || peak > 0.02 {
                (band_in * 0.88 + peak * 0.18).max(organic).clamp(0.10, 1.0)
            } else {
                0.10
            };
            let rate = if target > *bar { 22.0 } else { 8.5 };
            *bar += (target - *bar) * (dt * rate).min(1.0);
        }
    }

    pub fn current_accent(&self) -> [u8; 3] {
        [
            self.accent_r.pos.round().clamp(0.0, 255.0) as u8,
            self.accent_g.pos.round().clamp(0.0, 255.0) as u8,
            self.accent_b.pos.round().clamp(0.0, 255.0) as u8,
        ]
    }

    pub fn bell_swing_angle(&self) -> f32 {
        if self.bell_ring_t >= 1.0 {
            0.0
        } else {
            let decay = (1.0 - self.bell_ring_t).powi(2);
            (self.bell_ring_t * 24.0).sin() * 0.55 * decay
        }
    }

    fn forme_in_moto(&self) -> bool {
        [
            &self.chiama,
            &self.rivela,
            &self.lean,
            &self.orologio.t,
            &self.conto.t,
            &self.play,
            &self.mic_on,
        ]
        .iter()
        .any(|m| !m.is_at_rest())
            || self
                .interruttori
                .iter()
                .chain(&self.spie)
                .any(|m| !m.is_at_rest())
            || self.carte_viste && self.carte.iter().any(|c| !c.t.is_at_rest())
            || !self.rip_scroll.is_at_rest()
            || self.trascina
            || self
                .bolle
                .iter()
                .any(|b| !b.t.is_at_rest() || !b.posto.is_at_rest())
            || !self.rilascio.is_at_rest()
            || self
                .tessere
                .iter()
                .any(|t| t.eta < 0.8 || !t.x.is_at_rest())
            || self
                .ritagli
                .iter()
                .any(|t| t.eta < 0.8 || !t.x.is_at_rest())
            || self.copiato.is_some()
            || [&self.rit_scroll, &self.proc_t, &self.per_ram, &self.ruota]
                .iter()
                .any(|m| !m.is_at_rest())
    }

    /// Un agente gira o pulsa nella sua bolla. Se ha finito sta fermo.
    fn bolla_viva(&self) -> bool {
        self.bolle.iter().any(|b| {
            b.t.target > 0.5
                && (b.cosa == Satellite::Scarichi
                    || b.agente
                        .as_ref()
                        .is_some_and(|a| matches!(a.1, Come::Lavora | Come::Aspetta)))
        })
    }

    /// Respira solo all'inizio: poi resta accesa e ferma, così un'attesa di ore non costa fotogrammi.
    fn respira(&self) -> bool {
        self.chiama.target > 0.5 && self.chiama_eta < RESPIRO && !ferme()
    }

    /// Quanto è acceso il bordo, da 0 a 1.
    pub fn luce_attesa(&self) -> f32 {
        const FERMA: f32 = 0.72;
        let resta = if self.respira() {
            ((RESPIRO - self.chiama_eta) / 2.0).min(1.0)
        } else {
            0.0
        };
        let onda = (self.chiama_eta * std::f32::consts::TAU / 3.2).sin() * 0.28;
        self.chiama.pos.clamp(0.0, 1.0) * (FERMA + onda * resta)
    }

    /// Quanti aggiornamenti del monitor si possono saltare. Se si muovono solo barre della musica, conto alla
    /// rovescia, microfono o la luce di chi aspetta ne bastano pochi; per la sola bolla di T3, che gira per ore, ancora meno.
    /// Contano i fotogrammi al secondo: un monitor da 60 e uno da 360 Hz si muovono uguale.
    pub fn da_saltare(&self, data: &AppData) -> u8 {
        self.quanti(data).map_or(0, |q| {
            salti(
                q,
                f32::from_bits(PERIODO.load(std::sync::atomic::Ordering::Relaxed)),
            )
        })
    }

    /// Fotogrammi al secondo che bastano adesso; `None` = tutti.
    fn quanti(&self, data: &AppData) -> Option<f32> {
        if !self.solo_ambiente() {
            None
        } else if self.respira()
            || data.media.playing
            || data.timer.running
            || data.audio.peak > 0.025
            || (data.mic.available && !data.mic.muted && data.mic.peak > 0.03)
        {
            Some(PIANO)
        } else {
            Some(PIANISSIMO)
        }
    }

    fn solo_ambiente(&self) -> bool {
        // Senza copiare i dati: succede a ogni fotogramma
        self.hud_remaining <= 0.0 && !self.forme_o_effetti()
    }

    /// What moves it, as bits, for the app's Windows test (`WM_CONTA`): 0 a live bubble, 1 breathing, 2 a song, 3 the
    /// voice, 4 a timer, 5 sound, 6 the microphone, 7 a shape or an effect; of the bubbles up, 8 downloads, 9 an agent at
    /// work, 10 an agent waiting.
    pub fn perche(&self, data: &AppData) -> u32 {
        let up = || self.bolle.iter().filter(|b| b.t.target > 0.5);
        let come = |c: Come| up().any(|b| b.agente.as_ref().is_some_and(|a| a.1 == c));
        let voce = matches!(
            data.voce.state,
            crate::view::VoiceState::Listening
                | crate::view::VoiceState::Thinking
                | crate::view::VoiceState::Speaking
        );
        [
            self.bolla_viva(),
            self.respira(),
            data.media.playing,
            voce,
            data.timer.running,
            data.audio.peak > 0.025,
            data.mic.available && !data.mic.muted && data.mic.peak > 0.03,
            self.forme_o_effetti(),
            up().any(|b| b.cosa == Satellite::Scarichi),
            come(Come::Lavora),
            come(Come::Aspetta),
        ]
        .iter()
        .enumerate()
        .fold(0, |bits, (i, &on)| bits | (u32::from(on) << i))
    }

    pub fn is_animating(&self, data: &AppData) -> bool {
        self.bolla_viva() || self.respira() || self.si_muove(data)
    }

    fn si_muove(&self, data: &AppData) -> bool {
        data.media.playing
            || matches!(
                data.voce.state,
                crate::view::VoiceState::Listening
                    | crate::view::VoiceState::Thinking
                    | crate::view::VoiceState::Speaking
            )
            || data.timer.running
            || data.audio.peak > 0.025
            || (data.mic.available && !data.mic.muted && data.mic.peak > 0.03)
            || self.forme_o_effetti()
    }

    /// Tutto quello che si muove, tolto ciò che va avanti da solo per ore.
    fn forme_o_effetti(&self) -> bool {
        if self.hud_remaining > 0.0
            // Timed out in the step, after that frame's targets were set: without one more frame it stays up
            || self.hud_t.target > 0.5
            || self.di_t3.is_some()
            || self.backdrop_fade < 0.999
            || self.notif_wave_t < 0.999
            || self.bell_ring_t < 0.999
            || self.drop_neck_t < 0.999
            || self.ripples.iter().any(|r| r.active)
        {
            return true;
        }
        if self.forme_in_moto()
            || !self.voce_t.is_at_rest()
            || !self.orbe.ferma()
            || self.onde_voce.iter().any(|w| *w > 0.005 && *w < 0.995)
            || !self.w.is_at_rest()
            || !self.h.is_at_rest()
            || !self.top_y.is_at_rest()
            || !self.su.is_at_rest()
            || !self.ear_r.is_at_rest()
            || !self.bottom_r.is_at_rest()
            || !self.expand_t.is_at_rest()
            || !self.hud_t.is_at_rest()
            || !self.tab_x.is_at_rest()
            || !self.tab_trans_t.is_at_rest()
            || !self.notif_panel_t.is_at_rest()
            || !self.notif_scroll.is_at_rest()
            || !self.pile.ferme()
            || !self.mixer_t.is_at_rest()
            || !self.vol_bar.is_at_rest()
            || !self.bright_bar.is_at_rest()
            || !self.mic_bar.is_at_rest()
            || !self.vol_swell.is_at_rest()
            || !self.bright_swell.is_at_rest()
            || !self.mic_swell.is_at_rest()
            || self.scossa < 0.5
            || !self.anello.is_at_rest()
            || self.tiro.iter().any(|t| !t.is_at_rest())
            || !self.cursor_x.is_at_rest()
            || !self.cursor_y.is_at_rest()
            || !self.cursor_glow.is_at_rest()
        {
            return true;
        }
        for i in 0..HIT_COUNT {
            if (self.hover[i] > 0.005 && self.hover[i] < 0.995) || self.press[i] > 0.005 {
                return true;
            }
        }
        false
    }
}

/// Cosa merita una bolla, in ordine: chi chiede qualcosa, quello che scorre, quello che c'è da vedere, poi il resto.
fn satelliti(d: &AppData, posti: usize) -> Vec<Satellite> {
    let b = d.config.bolla;
    let agente = |t: &Arc<str>| Satellite::T3(t.clone());
    let mut v: Vec<Satellite> = Vec::new();
    if b.t3 {
        v.extend(crate::t3::in_attesa(d).map(|l| agente(&l.thread)));
    }
    if b.timer && d.timer.running {
        v.push(Satellite::Timer);
    }
    if b.scarichi && !d.scarichi.is_empty() {
        v.push(Satellite::Scarichi);
    }
    if b.notifiche && crate::t3::da_leggere(d).next().is_some() {
        v.push(Satellite::Notifiche);
    }
    if b.t3 {
        v.extend(crate::t3::da_vedere(d).map(|f| agente(&f.lavoro.thread)));
        v.extend(
            d.t3.iter()
                .rev()
                .filter(|l| !l.aspetta)
                .map(|l| agente(&l.thread)),
        );
    }
    if b.ripiano && !d.ripiano.is_empty() {
        v.push(Satellite::File);
    }
    if v.len() > posti {
        // Con un posto solo conta quello che c'è dentro, non quanti sono gli altri
        let resta = v.len() + 1 - posti.max(1);
        v.truncate(posti);
        if posti > 1 {
            v[posti - 1] = Satellite::Altri(resta);
        }
    }
    v
}

/// Il campo del timer, o della città delle previsioni, mentre ci si scrive.
#[derive(Clone, Default, Debug)]
pub struct Scrive {
    pub testo: String,
    /// Invio su qualcosa che non si capisce: lo si dice finché non si cambia
    pub no: bool,
    /// The forecast's city rather than the timer.
    pub citta: bool,
}

/// Una riga sotto la pillola: chi aspetta.
pub struct Attesa {
    pub lavoro: crate::t3::Lavoro,
    pub eta: f32,
    pub y: Spring,
    /// Aperta sotto alla riga: cosa chiede, e come sta sullo schermo
    pub scheda: Option<(
        std::sync::Arc<crate::richiesta::Richiesta>,
        crate::richiesta::Scheda,
    )>,
    /// Secondi da quando si legge questa richiesta
    pub pronta: f32,
}

impl Attesa {
    fn alta(&self) -> f32 {
        RIGA_ATTESA + self.scheda.as_ref().map_or(0.0, |s| s.1.alta)
    }
}

/// Aspettava una risposta e l'ha già avuta. Il titolo può cambiare o essere uguale a un altro: conta la conversazione.
fn superato(e: &Evento, d: &AppData) -> bool {
    e.tipo == Tipo::T3Aspetta && !crate::t3::in_attesa(d).any(|l| *l.thread == *e.apri)
}

/// Stesso argomento: il nuovo prende il posto del vecchio. Due conversazioni diverse invece si dicono tutt'e due.
fn stesso(a: &Evento, b: &Evento) -> bool {
    a.tipo.gruppo() == b.tipo.gruppo()
        && (!matches!(
            a.tipo,
            Tipo::T3Finito | Tipo::T3Errore | Tipo::T3Aspetta | Tipo::Avviso
        ) || a.apri == b.apri
            || (a.tipo == Tipo::T3Aspetta && b.tipo == Tipo::T3Aspetta))
}

#[inline]
pub fn tab_index(tab: ActiveTab) -> f32 {
    match tab {
        ActiveTab::Casa => 0.0,
        ActiveTab::ControlCenter => 1.0,
        ActiveTab::Media => 2.0,
        ActiveTab::Monitor => 3.0,
        ActiveTab::Timer => 4.0,
        ActiveTab::File => 5.0,
        ActiveTab::Appunti => 6.0,
        ActiveTab::Agenti => 7.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buoyant_spring_overshoots_and_converges() {
        let mut s = Spring::new(246.0, 345.0, 22.8);
        s.set_target(552.0);
        let mut max_pos = 246.0_f32;
        for _ in 0..140 {
            s.step(1.0 / 120.0);
            max_pos = max_pos.max(s.pos);
        }
        // Under-damped liquid spring exhibits gentle elastic overshoot before settling cleanly
        assert!(max_pos > 553.0);
        assert!(s.is_at_rest());
        assert!((s.pos - 552.0).abs() < 0.02);
    }

    #[test]
    fn i_numeri_scorrono_dalla_parte_giusta() {
        let mut r = Rullo::default();
        let mut va = |s: &str| {
            r.imposta(s);
            (r.giu, r.t.pos, r.coppie())
        };
        assert_eq!(va("9°").1, 1.0, "la prima volta compare e basta");
        let (giu, t, c) = va("10°");
        assert!(!giu && t == 0.0);
        assert_eq!(
            c,
            [
                (None, Some('1')),
                (Some('9'), Some('0')),
                (Some('°'), Some('°'))
            ]
        );
        let (giu, _, c) = va("9°");
        assert!(giu && c[0] == (Some('1'), None));
        assert!(va("-2°").0 && va("-5°").0 && !va("1°").0);
        assert!(!va("9,8").0 && !va("10").0 && !va("1:00:00").0 && va("59:59").0);
        println!(
            "notch seen T40: only the changed digits roll, up when rising; the first show does not roll"
        );
    }

    #[test]
    fn si_richiude_senza_rimbalzo() {
        let prova = |da: f32, a: f32| {
            let mut s = Spring::molla(da, 0.4, 0.9).fine();
            s.verso(a, FUORI, DENTRO);
            let (mut oltre, mut passi) = (0.0f32, 0);
            while !s.is_at_rest() {
                s.step(1.0 / 240.0);
                oltre = oltre.max((s.pos - a) * (a - da).signum());
                passi += 1;
            }
            (oltre, passi)
        };
        let ((esce, lenta), (rientra, svelta)) = (prova(0.0, 1.0), prova(1.0, 0.0));
        assert!(esce > 0.02 && rientra < 0.003, "{esce} {rientra}");
        assert!(svelta < lenta);
    }

    #[test]
    fn l_anello_si_gira_come_una_manopola() {
        let a = |m: f32| m / 60.0 * std::f32::consts::TAU;
        assert_eq!(
            [a(1.0), a(25.2), a(0.0), a(-5.0)].map(|x| giro(None, x)),
            [1, 25, 60, 55]
        );
        assert_eq!(giro(None, a(37.0)), 35, "gli stessi passi del selettore");
        // Passando dalla cima ci si ferma, da una parte e dall'altra
        assert_eq!(
            [
                giro(Some(58), a(3.0)),
                giro(Some(60), a(10.0)),
                giro(Some(60), a(50.0))
            ],
            [60, 60, 50]
        );
        assert_eq!([giro(Some(2), a(58.0)), giro(Some(1), a(4.0))], [1, 4]);
        println!(
            "notch seen T107: one turn of the ring is 60 minutes, in the drum's steps, stopping at both ends"
        );
    }

    #[test]
    fn selettore_dei_minuti() {
        assert_eq!([0, 29, 30, DURATE - 1].map(minuti), [1, 30, 35, 180]);
        assert!((0..DURATE).all(|i| posto_durata(minuti(i) * 60) == i));
        assert_eq!(minuti(posto_durata(37 * 60)), 35);
        println!("notch seen T110: the drum runs 1 to 30 minutes, then in 5-minute steps to 180");
    }

    #[test]
    fn in_gioco_scende_solo_per_gli_avvisi() {
        use crate::eventi::Evento;
        let passo = |m: &mut MotionState, d: &AppData, n: usize| {
            for _ in 0..n {
                m.sync_targets(
                    false,
                    ActiveTab::ControlCenter,
                    false,
                    false,
                    false,
                    false,
                    false,
                    d,
                    None,
                    None,
                    None,
                    None,
                );
                m.step_dt(1.0 / 120.0, None, false, d);
            }
        };
        let evento = |d: &mut AppData, tipo| {
            d.eventi_seq += 1;
            d.eventi = vec![Evento {
                id: d.eventi_seq,
                tipo,
                titolo: "a".into(),
                sotto: String::new(),
                apri: String::new(),
                quando: Instant::now(),
                mini: None,
                altro: None,
            }];
        };
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        passo(&mut m, &d, 10);
        m.cambia_gioco(true);
        passo(&mut m, &d, 10);
        assert!(m.rientrata() && !m.novita(&d));
        // Volume e cambio brano non disturbano
        d.audio.hud_seq += 1;
        evento(&mut d, Tipo::Brano);
        assert!(m.novita(&d));
        passo(&mut m, &d, 10);
        assert!(m.rientrata() && !m.novita(&d));
        // T3 che ha finito sì, e poi si torna su da soli
        evento(&mut d, Tipo::T3Finito);
        passo(&mut m, &d, 120);
        assert!(!m.rientrata() && m.su.pos < 0.05);
        passo(&mut m, &d, 120 * 8);
        assert!(m.rientrata());
        // Chiamato apposta scende e resta; mandato via torna su
        m.scendi();
        passo(&mut m, &d, 120 * 3);
        assert!(m.su.pos < 0.05 && !m.rientrata());
        m.risali();
        assert!(!m.rientrata(), "risale, non sparisce di colpo");
        passo(&mut m, &d, 120 * 2);
        assert!(m.rientrata());
        // Finito il gioco è già al suo posto
        m.cambia_gioco(false);
        assert!(m.su.pos == 0.0 && !m.rientrata());
        // Behind a window instead, it is seen rising, and every alert comes down
        m.da_parte();
        assert!(!m.rientrata());
        passo(&mut m, &d, 120 * 2);
        assert!(m.rientrata());
        d.audio.hud_seq += 1;
        assert!(m.novita(&d));
        passo(&mut m, &d, 60);
        assert!(!m.rientrata() && m.hud_kind == TransientHudKind::Volume && m.su.pos < 0.3);
        passo(&mut m, &d, 120 * 4);
        assert!(m.rientrata());
        // A window that arrives while an alert is read does not send it away
        m.scendi();
        d.audio.hud_seq += 1;
        passo(&mut m, &d, 80);
        m.da_parte();
        passo(&mut m, &d, 10);
        assert!(m.hud_remaining > 0.0 && m.su.pos < 0.1);
    }

    fn lavoro_di(t: &str, aspetta: bool) -> crate::t3::Lavoro {
        crate::t3::Lavoro {
            thread: t.into(),
            titolo: t.into(),
            chi: "".into(),
            inizio: 0,
            aspetta,
        }
    }

    fn passa(m: &mut MotionState, d: &AppData, fotogrammi: usize) {
        for _ in 0..fotogrammi {
            m.sync_targets(
                false,
                ActiveTab::ControlCenter,
                false,
                false,
                false,
                false,
                false,
                d,
                None,
                None,
                None,
                None,
            );
            m.step_dt(1.0 / 120.0, None, false, d);
        }
    }

    /// Le bolle fuori: di chi sono, da che parte e in che posto.
    fn in_fila(m: &MotionState) -> Vec<(String, i32, usize)> {
        m.bolle
            .iter()
            .filter(|b| b.t.target > 0.5)
            .map(|b| {
                (
                    match &b.cosa {
                        Satellite::T3(t) => t.to_string(),
                        altro => format!("{altro:?}"),
                    },
                    b.lato as i32,
                    b.posto.target as usize,
                )
            })
            .collect()
    }

    #[test]
    fn le_bolle_scelgono_cosa_mostrare() {
        let t3 = |t: &str| Satellite::T3(t.into());
        let mut d = AppData::default();
        assert!(satelliti(&d, 4).is_empty());
        d.t3 = vec![lavoro_di("a", false)];
        d.finite = vec![crate::t3::Finita {
            lavoro: lavoro_di("b", false),
            fine: 9,
            errore: false,
        }];
        assert_eq!(satelliti(&d, 4), [t3("b"), t3("a")]);
        // Le notifiche stanno insieme in una sola. Quelle di T3 Code no: i suoi agenti hanno già la loro bolla
        d.notifications.items = vec![crate::t3::elenco(&d).remove(0)];
        d.notifications.items[0].read = false;
        d.notifications.items[0].app_id = "posta".into();
        assert_eq!(satelliti(&d, 4), [Satellite::Notifiche, t3("b"), t3("a")]);
        d.notifications.items[0].app_id = T3.into();
        assert_eq!(satelliti(&d, 4).len(), 2);
        // Prima chi aspetta. Se è ripartita non è più finita
        d.t3 = vec![
            lavoro_di("a", false),
            lavoro_di("c", true),
            lavoro_di("b", false),
        ];
        assert_eq!(satelliti(&d, 4), [t3("c"), t3("b"), t3("a")]);
        // Quelle che non ci stanno finiscono insieme nell'ultima; con un posto solo conta chi viene prima
        assert_eq!(satelliti(&d, 2), [t3("c"), Satellite::Altri(2)]);
        assert_eq!(satelliti(&d, 1), [t3("c")]);
        assert!(satelliti(&d, 0).is_empty());
        d.scarichi = vec![crate::eventi::Scarico {
            nome: "a.zip".into(),
            percorso: String::new(),
            byte: 9,
            al_secondo: 1.0,
        }];
        assert_eq!(satelliti(&d, 2), [t3("c"), Satellite::Altri(3)]);
        d.config.bolla.t3 = false;
        assert_eq!(
            satelliti(&d, 4),
            [Satellite::Scarichi, Satellite::Notifiche]
        );
        d.config.bolla.scarichi = false;
        assert_eq!(
            satelliti(&d, 4),
            [Satellite::Notifiche],
            "senza bolle degli agenti vale il suo avviso"
        );
        d.config.bolla.notifiche = false;
        assert!(satelliti(&d, 4).is_empty());
    }

    #[test]
    fn ogni_monitor_si_muove_uguale() {
        let ne_salta = |hz: f32| [salti(PIANO, 1.0 / hz), salti(PIANISSIMO, 1.0 / hz)];
        assert_eq!(ne_salta(60.0), [0, 3]);
        assert_eq!(ne_salta(165.0), [2, 11]);
        assert_eq!(ne_salta(360.0), [6, 25]);
        assert_eq!(salti(PIANO, 0.0), 0, "monitor sconosciuto");
    }

    #[test]
    fn un_agente_finito_resta_fermo_dove_era() {
        let (mut m, mut d) = (
            MotionState::new(),
            AppData {
                t3: vec![lavoro_di("a", false), lavoro_di("b", true)],
                ..Default::default()
            },
        );
        passa(&mut m, &d, 400);
        assert_eq!(in_fila(&m), [("b".into(), 1, 0), ("a".into(), 1, 1)]);
        assert!(m.is_animating(&d), "la bolla gira");
        assert_eq!(m.quanti(&d), Some(PIANO), "la luce respira");
        for _ in 0..120 * 32 {
            m.step_dt(1.0 / 120.0, None, false, &d);
        }
        assert_eq!(m.quanti(&d), Some(PIANISSIMO), "restano solo le bolle");
        // Finiscono tutte e due: stesso posto, e da ferme non costano niente
        let finita = |t| crate::t3::Finita {
            lavoro: lavoro_di(t, false),
            fine: 9,
            errore: t == "a",
        };
        d.t3.clear();
        d.finite = vec![finita("a"), finita("b")];
        passa(&mut m, &d, 400);
        assert_eq!(in_fila(&m), [("b".into(), 1, 0), ("a".into(), 1, 1)]);
        assert_eq!(
            m.bolle
                .iter()
                .map(|b| b.agente.as_ref().unwrap().1)
                .collect::<Vec<_>>(),
            [Come::Finito, Come::Errore]
        );
        assert!(!m.is_animating(&d));
        d.finite.clear();
        passa(&mut m, &d, 400);
        assert!(m.bolle.is_empty() && !m.is_animating(&d));
    }

    #[test]
    fn col_mouse_vicino_le_bolle_non_cambiano_posto() {
        let (mut m, mut d) = (
            MotionState::new(),
            AppData {
                t3: ["c", "b", "a"].map(|t| lavoro_di(t, false)).to_vec(),
                ..Default::default()
            },
        );
        passa(&mut m, &d, 300);
        assert_eq!(
            in_fila(&m),
            [("a".into(), 1, 0), ("b".into(), 1, 1), ("c".into(), 1, 2)]
        );
        let larga = m.w.target;
        m.set_cursor(500.0, 20.0, true);
        d.t3.remove(2);
        passa(&mut m, &d, 300);
        assert_eq!(in_fila(&m), [("b".into(), 1, 1), ("c".into(), 1, 2)]);
        assert_eq!(
            (m.w.target, m.lean.target),
            (larga, 0.0),
            "la pillola non le sposta"
        );
        // Una nuova va nel posto libero
        d.t3.push(lavoro_di("n", false));
        passa(&mut m, &d, 300);
        assert!(in_fila(&m).contains(&("n".into(), 1, 0)));
        m.set_cursor(0.0, 0.0, false);
        d.t3.pop();
        passa(&mut m, &d, 300);
        assert_eq!(in_fila(&m), [("b".into(), 1, 0), ("c".into(), 1, 1)]);
    }

    #[test]
    fn le_bolle_stanno_sempre_dentro_lo_spazio() {
        let mut d = AppData {
            t3: (0..9).map(|i| lavoro_di(&i.to_string(), i == 8)).collect(),
            ..Default::default()
        };
        d.config.avvisa.attesa = false;
        for musica in [false, true] {
            d.media.playing = musica;
            let mut m = MotionState::new();
            passa(&mut m, &d, 500);
            let passo = m.h.target.min(48.0) + FRA_BOLLE;
            let mut fuori = in_fila(&m);
            assert_eq!(fuori.len(), BOLLE_FUORI, "{musica}");
            assert_eq!(fuori[0].0, "8");
            assert_eq!(fuori.last().unwrap().0, "Altri(6)");
            fuori.sort_by_key(|f| (f.1, f.2));
            fuori.dedup_by_key(|f| (f.1, f.2));
            assert_eq!(fuori.len(), BOLLE_FUORI, "ognuna ha il suo posto");
            for lato in m.ingombro_bolle(passo) {
                assert!(m.w.target * 0.5 + lato <= CANVAS_W * 0.5, "{musica} {lato}");
            }
        }
    }

    #[test]
    fn chi_aspetta_non_copre_la_pillola() {
        let passo = |m: &mut MotionState, d: &AppData, secondi: usize| {
            for _ in 0..120 * secondi {
                m.sync_targets(
                    false,
                    ActiveTab::ControlCenter,
                    false,
                    false,
                    false,
                    false,
                    false,
                    d,
                    None,
                    None,
                    None,
                    None,
                );
                m.step_dt(1.0 / 120.0, None, false, d);
            }
        };
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        passo(&mut m, &d, 1);
        let (w, h) = (m.w.target, m.h.target);
        d.t3 = vec![crate::t3::Lavoro {
            thread: "a".into(),
            titolo: "a".into(),
            chi: "".into(),
            inizio: 0,
            aspetta: true,
        }];
        d.eventi_seq = 1;
        d.eventi = vec![Evento {
            id: 1,
            tipo: Tipo::T3Aspetta,
            titolo: "vecchio titolo".into(),
            sotto: String::new(),
            apri: "a".into(),
            quando: Instant::now(),
            mini: None,
            altro: None,
        }];
        passo(&mut m, &d, 2);
        // La pillola è alta come prima e la riga sta sotto
        assert_eq!((m.piano, m.h.target), (h, h + RIGA_ATTESA));
        assert!(m.w.target >= w);
        // Il clic sulla riga porta all'agente, sopra si apre il pannello
        m.set_cursor(300.0, m.top_y.target + h + 10.0, true);
        assert!(m.avviso_cliccabile());
        m.set_cursor(300.0, m.top_y.target + 10.0, true);
        assert!(!m.avviso_cliccabile());
        // Risposto: torna com'era
        m.set_cursor(0.0, 0.0, false);
        d.t3.clear();
        passo(&mut m, &d, 3);
        assert_eq!((m.piano, m.h.target, m.w.target), (0.0, h, w));
    }

    #[test]
    fn ogni_agente_che_aspetta_ha_la_sua_riga() {
        let passo = |m: &mut MotionState, d: &AppData, secondi: f32| {
            for _ in 0..(120.0 * secondi) as usize {
                m.sync_targets(
                    false,
                    ActiveTab::ControlCenter,
                    false,
                    false,
                    false,
                    false,
                    false,
                    d,
                    None,
                    None,
                    None,
                    None,
                );
                m.step_dt(1.0 / 120.0, None, false, d);
            }
        };
        let lavoro = |t: &str, aspetta| crate::t3::Lavoro {
            thread: t.into(),
            titolo: "stesso titolo".into(),
            chi: "Claude".into(),
            inizio: 0,
            aspetta,
        };
        let evento = |d: &mut AppData, tipo, thread: &str| {
            d.eventi_seq += 1;
            d.eventi.push(Evento {
                id: d.eventi_seq,
                tipo,
                titolo: "stesso titolo".into(),
                sotto: String::new(),
                apri: thread.into(),
                quando: Instant::now(),
                mini: None,
                altro: None,
            });
        };
        let chi = |m: &MotionState| {
            m.attese
                .iter()
                .map(|a| a.lavoro.thread.to_string())
                .collect::<Vec<_>>()
        };
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        passo(&mut m, &d, 0.1);
        let h = m.h.target;
        d.t3 = vec![lavoro("a", true), lavoro("z", false)];
        evento(&mut d, Tipo::T3Aspetta, "a");
        passo(&mut m, &d, 1.0);
        assert_eq!(
            (chi(&m), m.h.target),
            (vec!["a".to_string()], h + RIGA_ATTESA)
        );
        // Un altro, di un altro agente: due righe, e la prima resta al suo posto
        d.t3.push(lavoro("b", true));
        evento(&mut d, Tipo::T3Aspetta, "b");
        passo(&mut m, &d, 1.0);
        assert_eq!(
            (chi(&m), m.h.target),
            (
                vec!["a".to_string(), "b".to_string()],
                h + 2.0 * RIGA_ATTESA
            )
        );
        // Un lavoro finito non le caccia via; il volume passa davanti, poi tornano
        evento(&mut d, Tipo::T3Finito, "t3code://z");
        passo(&mut m, &d, 0.5);
        assert_eq!(m.attese.len(), 2);
        d.audio.hud_seq += 1;
        passo(&mut m, &d, 1.0);
        assert_eq!((m.hud_kind, m.piano), (TransientHudKind::Volume, 0.0));
        passo(&mut m, &d, 2.0);
        assert_eq!((chi(&m).len(), m.piano), (2, h));
        // Risposto al primo, che ha lo stesso titolo dell'altro: esce solo la sua
        d.t3[0].aspetta = false;
        passo(&mut m, &d, 0.5);
        assert_eq!(
            (chi(&m), m.h.target),
            (vec!["b".to_string()], h + RIGA_ATTESA)
        );
        // Risposto anche al secondo: tocca al lavoro finito, che era rimasto in coda
        d.t3[2].aspetta = false;
        passo(&mut m, &d, 0.5);
        assert!(
            m.evento.as_ref().unwrap().tipo == Tipo::T3Finito
                && m.piano == 0.0
                && m.hud_remaining > 0.0
        );
        // In cinque: tre righe e una per gli altri, e dalla bolla si riaprono
        d.t3 = ["a", "b", "c", "d", "e"].map(|t| lavoro(t, true)).to_vec();
        passo(&mut m, &d, 20.0);
        assert_eq!((m.hud_remaining, m.attese.len()), (0.0, 0));
        m.mostra_attese(&d, None);
        passo(&mut m, &d, 0.5);
        assert_eq!((m.attese.len(), m.h.target), (5, h + 4.0 * RIGA_ATTESA));
    }

    #[test]
    fn la_notifica_di_t3_non_copre_l_avviso() {
        let lavoro = |t: &str, aspetta| crate::t3::Lavoro {
            thread: t.into(),
            titolo: "x".into(),
            chi: "Claude".into(),
            inizio: 0,
            aspetta,
        };
        let passo = |m: &mut MotionState, d: &AppData, s: f32| {
            for _ in 0..(s * 120.0) as usize {
                m.sync_targets(
                    false,
                    ActiveTab::ControlCenter,
                    false,
                    false,
                    false,
                    false,
                    false,
                    d,
                    None,
                    None,
                    None,
                    None,
                );
                m.step_dt(1.0 / 120.0, None, false, d);
            }
        };
        let evento = |d: &mut AppData, tipo, apri: &str| {
            d.eventi_seq += 1;
            d.eventi = vec![Evento {
                id: d.eventi_seq,
                tipo,
                titolo: "x".into(),
                sotto: String::new(),
                apri: apri.into(),
                quando: Instant::now(),
                mini: None,
                altro: None,
            }];
        };
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        let arriva = |d: &mut AppData, app: &str| {
            d.notifications.latest_seq += 1;
            d.notifications.items.insert(
                0,
                NotificationItem {
                    id: d.notifications.latest_seq,
                    app_id: app.into(),
                    app_name: app.into(),
                    app_accent_rgb: [0; 3],
                    title: "t".into(),
                    body: "b".into(),
                    time_hhmm: String::new(),
                    arrival_unix: 0,
                    read: false,
                    attiva: String::new(),
                    protocollo: false,
                },
            );
        };
        passo(&mut m, &d, 1.0);
        // La sua arriva per prima, poi il notch: si vede subito la riga con i pulsanti
        arriva(&mut d, T3);
        passo(&mut m, &d, 0.8);
        assert!(m.hud_remaining <= 0.0 && m.is_animating(&d));
        d.t3.push(lavoro("a", true));
        evento(&mut d, Tipo::T3Aspetta, "a");
        passo(&mut m, &d, 0.2);
        assert!(m.hud_kind == TransientHudKind::Evento && m.di_t3.is_none());
        // Arriva dopo: la riga resta dov'è
        arriva(&mut d, T3);
        passo(&mut m, &d, 2.0);
        assert!(m.hud_kind == TransientHudKind::Evento && m.popup_notif.is_none());
        // Quelle delle altre app passano come sempre
        arriva(&mut d, "WhatsApp");
        passo(&mut m, &d, 0.2);
        assert!(m.hud_kind == TransientHudKind::Notification);
        // Una notizia che il notch non dà: si mostra la sua
        d.t3.clear();
        passo(&mut m, &d, 15.0);
        arriva(&mut d, T3);
        passo(&mut m, &d, 1.0);
        assert!(m.hud_remaining <= 0.0);
        passo(&mut m, &d, 1.0);
        assert!(
            m.hud_kind == TransientHudKind::Notification
                && m.popup_notif.as_ref().is_some_and(|n| n.app_id == T3)
        );
        // Avvisi di T3 Code spenti: niente attesa
        d.config.t3 = false;
        passo(&mut m, &d, 15.0);
        arriva(&mut d, T3);
        passo(&mut m, &d, 0.1);
        assert!(m.hud_kind == TransientHudKind::Notification && m.hud_remaining > 0.0);
    }

    #[test]
    fn si_risponde_a_una_richiesta_alla_volta() {
        use crate::richiesta::{Che, Modo, Richiesta};
        let passo = |m: &mut MotionState, d: &AppData, secondi: f32| {
            for _ in 0..(120.0 * secondi) as usize {
                m.sync_targets(
                    false,
                    ActiveTab::ControlCenter,
                    false,
                    false,
                    false,
                    false,
                    false,
                    d,
                    None,
                    None,
                    None,
                    None,
                );
                m.step_dt(1.0 / 120.0, None, false, d);
            }
        };
        let lavoro = |t: &str| crate::t3::Lavoro {
            thread: t.into(),
            titolo: t.into(),
            chi: "Claude".into(),
            inizio: 0,
            aspetta: true,
        };
        let chiede = |t: &str, c: &str| {
            (
                std::sync::Arc::from(t),
                std::sync::Arc::new(Richiesta {
                    ascolta: Some(format!("cli:{t}-{c}:1").into()),
                    ..Richiesta::nuova(Che::Comando, c)
                }),
            )
        };
        let a_chi = |m: &MotionState| m.a_chi_rispondere().map(|(t, a)| format!("{t} {a}"));
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        passo(&mut m, &d, 0.1);
        let h = m.h.target;
        // La prima non dice cosa vuole, la seconda sì: si apre quella, e sta in cima
        d.t3 = vec![lavoro("a"), lavoro("b"), lavoro("c")];
        d.richieste = vec![chiede("b", "uno"), chiede("c", "due")];
        m.mostra_attese(&d, None);
        passo(&mut m, &d, 0.4);
        assert_eq!(
            m.attese
                .iter()
                .map(|a| (&*a.lavoro.thread, a.scheda.is_some()))
                .collect::<Vec<_>>(),
            [("b", true), ("a", false), ("c", false)]
        );
        assert_eq!(
            m.h.target,
            h + 3.0 * RIGA_ATTESA + m.attese[0].scheda.as_ref().unwrap().1.alta
        );
        // I pulsanti non si premono appena compaiono
        assert_eq!(a_chi(&m), None);
        passo(&mut m, &d, 0.4);
        assert_eq!(a_chi(&m).as_deref(), Some("b cli:b-uno:1"));
        // La stessa conversazione chiede un'altra cosa: si ricomincia da capo
        d.richieste[0] = chiede("b", "tre");
        passo(&mut m, &d, 0.4);
        assert_eq!(a_chi(&m), None);
        passo(&mut m, &d, 0.4);
        assert_eq!(a_chi(&m).as_deref(), Some("b cli:b-tre:1"));
        // Risposto: tocca a un'altra, e un doppio clic non la prende
        d.t3.remove(1);
        d.richieste.remove(0);
        passo(&mut m, &d, 0.3);
        assert!(&*m.attese[0].lavoro.thread == "c" && a_chi(&m).is_none());
        passo(&mut m, &d, 0.5);
        assert_eq!(a_chi(&m).as_deref(), Some("c cli:c-due:1"));
        // Spente dalle impostazioni, o sopra a un gioco: solo le righe
        d.config.rispondi = false;
        passo(&mut m, &d, 1.0);
        assert!(a_chi(&m).is_none() && m.attese[0].scheda.as_ref().unwrap().1.modo == Modo::Guarda);
        (d.config.rispondi, d.config.chiedono) = (true, false);
        passo(&mut m, &d, 1.0);
        assert!(m.attese.iter().all(|a| a.scheda.is_none()));
        d.config.chiedono = true;
        m.gioco = true;
        passo(&mut m, &d, 1.0);
        assert!(m.attese.iter().all(|a| a.scheda.is_none()));
    }

    #[test]
    fn le_richieste_ci_stanno_sempre_nel_vetro() {
        use crate::richiesta::{Che, Richiesta};
        for quanti in 1..7 {
            for scelte in 0..=crate::richiesta::SCELTE {
                for testo in ["corto", &"x ".repeat(300), &"riga\n".repeat(50)] {
                    let (mut m, mut d) = (MotionState::new(), AppData::default());
                    d.config.style = NotchStyle::FloatingPill;
                    d.media.playing = true;
                    let mut r = Richiesta::nuova(
                        if scelte > 0 {
                            Che::Domanda
                        } else {
                            Che::Comando
                        },
                        testo,
                    );
                    (r.scelte, r.id_si, r.ascolta) = (
                        vec!["x".into(); scelte],
                        (scelte == 0).then(|| "si".into()),
                        Some("cli:x:1".into()),
                    );
                    let r = std::sync::Arc::new(r);
                    d.t3 = (0..quanti)
                        .map(|i| crate::t3::Lavoro {
                            thread: i.to_string().into(),
                            titolo: "t".into(),
                            chi: "Claude".into(),
                            inizio: 0,
                            aspetta: true,
                        })
                        .collect();
                    d.richieste = d.t3.iter().map(|l| (l.thread.clone(), r.clone())).collect();
                    m.mostra_attese(&d, None);
                    for _ in 0..3 {
                        m.sync_targets(
                            false,
                            ActiveTab::ControlCenter,
                            false,
                            false,
                            false,
                            false,
                            false,
                            &d,
                            None,
                            None,
                            None,
                            None,
                        );
                        m.step_dt(1.0 / 120.0, None, false, &d);
                    }
                    assert!(
                        m.h.target <= crate::theme::CANVAS_H - 22.0,
                        "{quanti} {scelte} {}: {}",
                        testo.len(),
                        m.h.target
                    );
                    assert!(m.w.target <= CANVAS_W - 12.0);
                }
            }
        }
    }

    #[test]
    fn il_bordo_resta_acceso_finche_non_si_risponde() {
        let passo = |m: &mut MotionState, d: &AppData, secondi: usize| {
            for _ in 0..120 * secondi {
                m.sync_targets(
                    false,
                    ActiveTab::ControlCenter,
                    false,
                    false,
                    false,
                    false,
                    false,
                    d,
                    None,
                    None,
                    None,
                    None,
                );
                m.step_dt(1.0 / 120.0, None, false, d);
            }
        };
        let lavoro = |t: &str, aspetta| crate::t3::Lavoro {
            thread: t.into(),
            titolo: t.into(),
            chi: "".into(),
            inizio: 0,
            aspetta,
        };
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        d.config.bolla.t3 = false;
        d.t3 = vec![lavoro("a", false)];
        passo(&mut m, &d, 3);
        assert_eq!(m.luce_attesa(), 0.0, "chi lavora non chiama");
        d.t3[0].aspetta = true;
        passo(&mut m, &d, 3);
        assert!(m.luce_attesa() > 0.4 && m.respira());
        // Anche dopo un'ora è accesa, ma ferma
        passo(&mut m, &d, 40);
        assert!(m.luce_attesa() > 0.6 && !m.respira() && !m.is_animating(&d));
        // Un'altra che aspetta richiama l'attenzione
        d.t3.push(lavoro("b", true));
        passo(&mut m, &d, 1);
        assert!(m.respira());
        // Non disturbare la spegne, e così l'interruttore
        d.silenzio = true;
        passo(&mut m, &d, 3);
        assert_eq!(m.luce_attesa(), 0.0);
        (d.silenzio, d.config.avvisa.attesa) = (false, false);
        passo(&mut m, &d, 3);
        assert_eq!(m.luce_attesa(), 0.0);
        d.config.avvisa.attesa = true;
        passo(&mut m, &d, 3);
        assert!(m.luce_attesa() > 0.4);
        // Risposto a tutte: si spegne
        d.t3.iter_mut().for_each(|l| l.aspetta = false);
        passo(&mut m, &d, 3);
        assert!(m.luce_attesa() == 0.0 && !m.is_animating(&d));
    }

    #[test]
    fn motion_state_settles_at_idle() {
        let mut m = MotionState::new();
        let data = AppData::default();
        m.sync_targets(
            false,
            ActiveTab::ControlCenter,
            false,
            false,
            false,
            false,
            false,
            &data,
            None,
            None,
            None,
            None,
        );
        assert!(!m.is_animating(&data));
        m.sync_targets(
            true,
            ActiveTab::Monitor,
            false,
            false,
            false,
            false,
            false,
            &data,
            None,
            None,
            None,
            None,
        );
        assert!(m.is_animating(&data));
        for _ in 0..150 {
            m.step_dt(1.0 / 120.0, None, false, &data);
        }
        assert!(!m.is_animating(&data));
    }

    /// Moves the glass for `secs` at 120 steps a second, the panel closed or open on `tab`.
    fn corri(m: &mut MotionState, d: &AppData, aperto: bool, tab: ActiveTab, secs: f32) {
        for _ in 0..(secs * 120.0).round() as usize {
            m.sync_targets(
                aperto, tab, false, false, false, false, false, d, None, None, None, None,
            );
            m.step_dt(1.0 / 120.0, None, false, d);
        }
    }

    /// One look at what the app says, without moving.
    fn guarda(m: &mut MotionState, d: &AppData) {
        m.sync_targets(
            false,
            ActiveTab::Casa,
            false,
            false,
            false,
            false,
            false,
            d,
            None,
            None,
            None,
            None,
        );
    }

    fn avvisa(d: &mut AppData, avvisi: &[(Tipo, &str)]) {
        for (tipo, apri) in avvisi {
            d.eventi_seq += 1;
            d.eventi.push(Evento {
                id: d.eventi_seq,
                tipo: *tipo,
                titolo: "a".into(),
                sotto: String::new(),
                apri: apri.to_string(),
                quando: Instant::now(),
                mini: None,
                altro: None,
            });
        }
    }

    fn notifica(d: &mut AppData, tinta: [u8; 3]) {
        d.notifications.latest_seq += 1;
        d.notifications.items.insert(
            0,
            NotificationItem {
                id: d.notifications.latest_seq,
                app_id: "posta".into(),
                app_name: "Posta".into(),
                app_accent_rgb: tinta,
                title: "t".into(),
                body: "b".into(),
                time_hhmm: "12:00".into(),
                arrival_unix: 0,
                read: false,
                attiva: String::new(),
                protocollo: false,
            },
        );
    }

    #[test]
    fn la_forma_di_ogni_stato_e_quella_dell_originale() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        let forma = |m: &MotionState| (m.w.target, m.h.target);
        let orecchie = |m: &MotionState| (m.top_y.target, m.ear_r.target, m.bottom_r.target);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        let pillola = crate::voci::larga_pillola(&d);
        assert_eq!(forma(&m), (pillola, 36.0));
        assert_eq!(orecchie(&m), (7.0, 0.0, 18.0));
        // Under the pointer it swells a little and leans to it, by 5 at most
        m.set_cursor(CANVAS_W * 0.5 + 100.0, 25.0, true);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        assert_eq!(forma(&m), (pillola + 12.0, 40.0));
        assert!((m.lean.target - 3.5).abs() < 0.01);
        m.set_cursor(CANVAS_W * 0.5 - 300.0, 25.0, true);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        assert_eq!(m.lean.target, -5.0);
        // Not with a bubble beside it, which would move from under the mouse
        d.t3 = vec![lavoro_di("a", false)];
        corri(&mut m, &d, false, ActiveTab::Casa, 1.0);
        assert_eq!(forma(&m), (crate::voci::larga_pillola(&d), 36.0));
        assert_eq!(m.lean.target, 0.0);
        m.set_cursor(0.0, 0.0, false);
        d.t3.clear();

        d.media.playing = true;
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        assert_eq!(forma(&m), (392.0, 44.0), "music");
        // 84 wider while a line of the song shows
        let words = crate::parole::Parole::nuove(&d.media, vec![(0.0, "la la".into())]);
        d.parole = Some(std::sync::Arc::new(words));
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        assert_eq!(forma(&m), (476.0, 44.0), "a lyric");
        d.parole = None;
        d.audio.hud_seq += 1;
        corri(&mut m, &d, false, ActiveTab::Casa, 0.2);
        assert_eq!(forma(&m), (300.0, 42.0), "the volume bar");
        notifica(&mut d, [200, 10, 10]);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.2);
        assert_eq!(forma(&m), (408.0, 74.0), "a banner");
        assert_eq!(orecchie(&m), (7.0, 0.0, 28.0));
        corri(&mut m, &d, true, ActiveTab::Casa, 0.2);
        assert_eq!(forma(&m), (552.0, 238.0), "the panel");
        assert_eq!(orecchie(&m), (7.0, 0.0, 36.0));

        // Attached to the screen's edge: no gap, ears, squarer corners
        d.config.style = NotchStyle::BezelNotch;
        d.media.playing = false;
        corri(&mut m, &d, true, ActiveTab::Casa, 0.1);
        assert_eq!(orecchie(&m), (0.0, 16.5, 34.0));
        corri(&mut m, &d, false, ActiveTab::Casa, 6.0);
        assert_eq!(orecchie(&m), (0.0, 11.5, 15.0));
        notifica(&mut d, [200, 10, 10]);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.2);
        assert_eq!(orecchie(&m), (0.0, 14.5, 24.0));
    }

    #[test]
    fn la_larghezza_precede_l_altezza_e_chiudendo_non_rimbalza() {
        let (mut m, d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        // Width, height, the panel's content and the opening: the step each is 90% there, and how far past it goes
        let moto = |m: &mut MotionState, aperto: bool| {
            let da = [m.w.pos, m.h.pos, m.rivela.pos, m.expand_t.pos];
            let mut arrivo = [usize::MAX; 4];
            let mut oltre = [0.0f32; 4];
            for passo in 0..240 {
                corri(m, &d, aperto, ActiveTab::Casa, 1.0 / 120.0);
                let ora = [&m.w, &m.h, &m.rivela, &m.expand_t].map(|s| (s.pos, s.target));
                for (i, (pos, a)) in ora.into_iter().enumerate() {
                    let verso = (a - da[i]).signum();
                    if (pos - da[i]) * verso >= 0.9 * (a - da[i]).abs() {
                        arrivo[i] = arrivo[i].min(passo);
                    }
                    oltre[i] = oltre[i].max((pos - a) * verso);
                }
            }
            (arrivo, oltre)
        };
        let (apre, su) = moto(&mut m, true);
        assert!(apre[0] < apre[1], "the width leads: {apre:?}");
        assert!(
            su[0] > 1.0 && su[1] > 1.0 && su[3] > 0.005,
            "opening bounces: {su:?}"
        );
        let (chiude, giu) = moto(&mut m, false);
        assert!(
            giu[0] < 0.5 && giu[1] < 0.5 && giu[3] < 0.003,
            "closing does not: {giu:?}"
        );
        assert!(chiude[2] < apre[2], "and the content goes at once");
    }

    /// Seconds until the bar or drop-down shown now goes, within a twentieth of `secondi`.
    fn dura(m: &mut MotionState, d: &AppData, secondi: f32) {
        let mut passi = 0;
        loop {
            corri(m, d, false, ActiveTab::Casa, 1.0 / 120.0);
            passi += 1;
            if m.hud_remaining <= 0.0 || passi > 120 * 30 {
                break;
            }
        }
        let t = passi as f32 / 120.0;
        assert!((t - secondi).abs() < 0.05, "{t} s, not {secondi}");
        corri(m, d, false, ActiveTab::Casa, 0.5);
    }

    #[test]
    fn ogni_avviso_resta_il_suo_tempo_e_rimbalza_solo_entrando() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        d.audio.hud_seq += 1;
        let (mut su, mut giu) = (0.0f32, 0.0f32);
        for _ in 0..360 {
            corri(&mut m, &d, false, ActiveTab::Casa, 1.0 / 120.0);
            su = su.max(m.hud_t.pos);
            giu = giu.min(m.hud_t.pos);
        }
        assert!(su > 1.005 && giu > -0.003, "in and out: {su} {giu}");

        d.audio.hud_seq += 1;
        dura(&mut m, &d, 1.85);
        d.brightness.hud_seq += 1;
        dura(&mut m, &d, 1.85);
        (d.toast_seq, d.action_toast) = (d.toast_seq + 1, "Done".into());
        dura(&mut m, &d, 2.1);
        d.timer.finished_seq += 1;
        dura(&mut m, &d, 3.5);
        (d.timer.finished_seq, d.timer.etichetta) = (d.timer.finished_seq + 1, "pizza".into());
        dura(&mut m, &d, 7.0);
        for (durata, fattore) in [
            (crate::state::Durata::Normale, 1.0),
            (crate::state::Durata::Lunga, 1.8),
            (crate::state::Durata::Breve, 0.65),
        ] {
            d.config.durata = durata;
            notifica(&mut d, [1, 2, 3]);
            dura(&mut m, &d, 5.0 * fattore);
        }
        d.config.durata = crate::state::Durata::Normale;
        for (tipo, secondi) in [
            (Tipo::MicAcceso, 1.5),
            (Tipo::Disco, 3.0),
            (Tipo::T3Finito, 7.0),
            (Tipo::Partita, 12.0),
        ] {
            avvisa(&mut d, &[(tipo, "x")]);
            dura(&mut m, &d, secondi);
        }
        d.config.durata = crate::state::Durata::Lunga;
        avvisa(&mut d, &[(Tipo::Disco, "x")]);
        dura(&mut m, &d, 5.4);
    }

    #[test]
    fn un_avviso_arrivato_prima_del_primo_fotogramma_si_vede() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        avvisa(&mut d, &[(Tipo::Disco, "E:")]);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        assert_eq!(m.evento.as_ref().map(|e| e.tipo), Some(Tipo::Disco));
        assert!(m.hud_remaining > 0.0);
    }

    #[test]
    fn il_timer_finito_fa_dondolare_la_sua_icona() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        assert_eq!(m.bell_swing_angle(), 0.0);
        d.timer.finished_seq += 1;
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        assert_eq!(m.hud_kind, TransientHudKind::TimerDone);
        assert!(m.bell_swing_angle() != 0.0);
    }

    #[test]
    fn dal_bordo_cade_solo_cio_che_si_collega_o_arriva() {
        use Tipo::*;
        let scendono = [
            Audio, Controller, Disco, Scaricato, Sblocco, T3Finito, T3Aspetta, Partita, Allarme,
        ];
        let altri = [
            Brano,
            ControllerVia,
            DiscoVia,
            MicAcceso,
            MicSpento,
            Maiusc,
            Schermata,
            Testo,
            InCarica,
        ];
        for tipo in scendono.into_iter().chain(altri) {
            let (mut m, mut d) = (MotionState::new(), AppData::default());
            corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
            // An agent's wait is only said while it still waits
            d.t3 = vec![lavoro_di("x", tipo == T3Aspetta)];
            avvisa(&mut d, &[(tipo, "x")]);
            guarda(&mut m, &d);
            let cade = m.drop_neck_t == 0.0
                && m.notif_wave_t == 0.0
                && m.top_y.vel >= 70.0
                && m.ripples.iter().any(|r| r.active && r.forza == 0.6);
            assert_eq!(cade, scendono.contains(&tipo), "{tipo:?}");
        }
        // The volume bar knocks the glass too, less
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        d.audio.hud_seq += 1;
        guarda(&mut m, &d);
        assert!(m.w.vel >= 90.0, "{}", m.w.vel);
    }

    #[test]
    fn i_puntini_di_microfono_e_camera_saltano_fuori() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        d.in_uso = [Some("Discord".into()), Some("Camera".into())];
        let mut oltre = [0.0f32; 2];
        for _ in 0..180 {
            corri(&mut m, &d, false, ActiveTab::Casa, 1.0 / 120.0);
            for (o, s) in oltre.iter_mut().zip(&m.spie) {
                *o = o.max(s.pos);
            }
        }
        let fine = m.spie.each_ref().map(|s| s.pos);
        assert!(oltre.iter().all(|&o| o > 1.05), "a pop: {oltre:?}");
        assert_eq!(fine, [1.0, 1.0]);
    }

    #[test]
    fn l_anello_del_timer_scivola_al_suo_posto() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        (d.timer.total_secs, d.timer.remaining_secs) = (900, 900);
        corri(&mut m, &d, true, ActiveTab::Timer, 2.0);
        assert!((m.anello.pos - 0.25).abs() < 0.001, "{}", m.anello.pos);
        (d.timer.total_secs, d.timer.remaining_secs) = (1800, 1800);
        corri(&mut m, &d, true, ActiveTab::Timer, 0.05);
        assert!(
            m.anello.pos > 0.25 && m.anello.pos < 0.45,
            "{}",
            m.anello.pos
        );
        corri(&mut m, &d, true, ActiveTab::Timer, 2.0);
        assert!((m.anello.pos - 0.5).abs() < 0.001, "{}", m.anello.pos);
    }

    #[test]
    fn un_avviso_scaduto_si_ritira_anche_con_tutto_fermo() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        avvisa(&mut d, &[(Tipo::Disco, "E:"), (Tipo::Controller, "")]);
        // Like the window: a frame at a time, until nothing asks for another
        for _ in 0..120 * 20 {
            corri(&mut m, &d, false, ActiveTab::Casa, 1.0 / 120.0);
            if !m.is_animating(&d) {
                break;
            }
        }
        assert!(m.coda.is_empty(), "the next one in the queue had its turn");
        assert!(m.hud_t.pos < 0.01, "still up: {}", m.hud_t.pos);
    }

    #[test]
    fn in_coda_ne_restano_tre_e_di_un_argomento_l_ultimo() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        avvisa(&mut d, &[(Tipo::Disco, "E:")]);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        avvisa(
            &mut d,
            &[
                (Tipo::Audio, ""),
                (Tipo::Controller, ""),
                (Tipo::Scaricato, "f"),
                (Tipo::Sblocco, ""),
                (Tipo::MicAcceso, ""),
                (Tipo::MicSpento, ""),
            ],
        );
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        assert_eq!(m.evento.as_ref().map(|e| e.tipo), Some(Tipo::Disco));
        let coda: Vec<Tipo> = m.coda.iter().map(|e| e.tipo).collect();
        assert_eq!(coda, [Tipo::Scaricato, Tipo::Sblocco, Tipo::MicSpento]);
    }

    #[test]
    fn una_notifica_dura_quanto_scelto_e_a_pannello_aperto_non_scende() {
        use crate::state::Durata::*;
        for (durata, secondi) in [(Breve, 3.25), (Normale, 5.0), (Lunga, 9.0)] {
            let (mut m, mut d) = (MotionState::new(), AppData::default());
            d.config.durata = durata;
            corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
            notifica(&mut d, [1, 2, 3]);
            guarda(&mut m, &d);
            assert_eq!(m.hud_kind, TransientHudKind::Notification);
            assert!((m.hud_total - secondi).abs() < 0.01, "{}", m.hud_total);
            let onda = m
                .ripples
                .iter()
                .any(|r| r.active && r.forza == 0.9 && r.x == CANVAS_W * 0.5 && r.y == 0.0);
            assert!(onda, "a ripple from the top centre");
        }
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        // Opening lets the drop go from the edge too
        corri(&mut m, &d, true, ActiveTab::Casa, 1.0 / 120.0);
        assert!(m.drop_neck_t < 0.02, "{}", m.drop_neck_t);
        corri(&mut m, &d, true, ActiveTab::Casa, 1.5);
        notifica(&mut d, [1, 2, 3]);
        corri(&mut m, &d, true, ActiveTab::Casa, 1.0 / 120.0);
        assert!(m.bell_ring_t < 0.05, "the bell rings");
        assert!(m.hud_kind != TransientHudKind::Notification && m.hud_remaining <= 0.0);
        // The Snipping Tool's toast says what the screenshot alert already says
        for (alerts, drops) in [(true, false), (false, true)] {
            let (mut m, mut d) = (MotionState::new(), AppData::default());
            (d.config.avvisi, d.config.avvisa.schermate) = (true, alerts);
            corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
            notifica(&mut d, [1, 2, 3]);
            d.notifications.items[0].app_id = "Microsoft.ScreenSketch_8wekyb3d8bbwe!App".into();
            guarda(&mut m, &d);
            assert_eq!(
                m.hud_kind == TransientHudKind::Notification,
                drops,
                "{alerts}"
            );
        }
        // The timer's end waits out a full screen game
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        m.cambia_gioco(true);
        d.timer.finished_seq += 1;
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        assert!(m.hud_kind != TransientHudKind::TimerDone);
        m.cambia_gioco(false);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        assert_eq!(m.hud_kind, TransientHudKind::TimerDone);
    }

    #[test]
    fn chi_arriva_da_un_colpo_al_vetro() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        notifica(&mut d, [1, 2, 3]);
        guarda(&mut m, &d);
        assert!(m.w.vel >= 160.0 && m.h.vel >= 120.0 && m.top_y.vel >= 110.0);
        assert!(m.ripples.iter().any(|r| r.active));
        assert!(m.drop_neck_t == 0.0 && m.notif_wave_t == 0.0);
        // The wave of its arrival lasts about 0.69 s
        corri(&mut m, &d, false, ActiveTab::Casa, 0.6);
        assert!(m.notif_wave_t < 1.0);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        assert_eq!(m.notif_wave_t, 1.0);
        corri(&mut m, &d, false, ActiveTab::Casa, 6.0);
        // A device drops from the edge; Caps Lock does not
        avvisa(&mut d, &[(Tipo::Disco, "E:")]);
        guarda(&mut m, &d);
        assert!(m.top_y.vel >= 70.0 && m.drop_neck_t == 0.0);
        corri(&mut m, &d, false, ActiveTab::Casa, 6.0);
        avvisa(&mut d, &[(Tipo::Maiusc, "")]);
        guarda(&mut m, &d);
        assert!(m.top_y.vel.abs() < 1.0 && m.drop_neck_t == 1.0);
    }

    #[test]
    fn le_piccole_cose_durano_quanto_nell_originale() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        m.onda_da(100.0, 20.0, 1.0);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.6);
        assert!(m.ripples.iter().any(|r| r.active));
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        assert!(!m.ripples.iter().any(|r| r.active));
        notifica(&mut d, [1, 2, 3]);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.3);
        assert!(m.bell_swing_angle().abs() > 0.01, "the bell swings");
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        assert_eq!(m.bell_swing_angle(), 0.0);

        // The music bars jump up fast and fall back slowly
        d.media.playing = true;
        (d.audio.peak, d.audio.bands) = (1.0, [1.0; 5]);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        assert!(m.eq_bars.iter().all(|&b| b > 0.8), "{:?}", m.eq_bars);
        d.media.playing = false;
        (d.audio.peak, d.audio.bands) = (0.0, [0.0; 5]);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        assert!(
            m.eq_bars.iter().all(|&b| b > 0.4 && b < 0.8),
            "{:?}",
            m.eq_bars
        );
    }

    #[test]
    fn il_vetro_prende_il_colore_di_chi_parla() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        let vicino = |m: &MotionState, c: [u8; 3]| {
            let ora = m.current_accent();
            assert!(
                (0..3).all(|i| ora[i].abs_diff(c[i]) <= 2),
                "{ora:?}, not {c:?}"
            );
        };
        corri(&mut m, &d, false, ActiveTab::Casa, 1.0);
        vicino(&m, ACCENTO);
        (d.media.has_session, d.media.accent_rgb) = (true, [200, 100, 10]);
        corri(&mut m, &d, false, ActiveTab::Casa, 1.0);
        vicino(&m, [200, 100, 10]);
        avvisa(&mut d, &[(Tipo::Disco, "E:")]);
        corri(&mut m, &d, false, ActiveTab::Casa, 1.0);
        vicino(&m, crate::theme::VERDE);
        notifica(&mut d, [10, 10, 200]);
        corri(&mut m, &d, false, ActiveTab::Casa, 1.0);
        vicino(&m, [10, 10, 200]);
    }

    #[test]
    fn senza_animazioni_tutto_e_subito_al_suo_posto() {
        animazioni(false);
        let (mut m, d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 1.0 / 120.0);
        corri(&mut m, &d, true, ActiveTab::Casa, 1.0 / 120.0);
        let ora = (m.w.pos, m.h.pos, m.expand_t.pos);
        m.onda_da(0.0, 0.0, 1.0);
        let onde = m.ripples.iter().any(|r| r.active);
        animazioni(true);
        assert_eq!(ora, (552.0, 238.0, 1.0));
        assert!(!onde);
    }

    #[test]
    fn le_tessere_entrano_una_dopo_l_altra_e_copiato_dura_poco() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::File, 0.1);
        d.ripiano = (1..=3)
            .map(|id| crate::ripiano::Voce {
                id,
                percorso: format!("C:\\{id}.txt"),
                nome: format!("{id}.txt"),
            })
            .collect();
        corri(&mut m, &d, false, ActiveTab::File, 1.0 / 120.0);
        let eta: Vec<f32> = m.tessere.iter().map(|t| t.eta).collect();
        assert!(
            eta.windows(2).all(|w| (w[0] - w[1] - 0.055).abs() < 0.001),
            "{eta:?}"
        );
        m.copiato = Some((1, 0.0));
        corri(&mut m, &d, false, ActiveTab::File, 1.3);
        assert!(m.copiato.is_some());
        corri(&mut m, &d, false, ActiveTab::File, 0.2);
        assert!(m.copiato.is_none());
    }

    #[test]
    fn le_bolle_escono_rimbalzando_e_cambiano_lato_passando_da_dentro() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        // A wide pill, with room for two bubbles a side
        d.media.playing = true;
        corri(&mut m, &d, false, ActiveTab::Casa, 0.5);
        d.t3 = vec![lavoro_di("a", false)];
        let mut su = 0.0f32;
        for _ in 0..120 {
            corri(&mut m, &d, false, ActiveTab::Casa, 1.0 / 120.0);
            su = su.max(m.bolle[0].t.pos);
        }
        assert!(su > 1.02, "out with a bounce: {su}");
        for t in ["b", "c"] {
            d.t3.push(lavoro_di(t, false));
            corri(&mut m, &d, false, ActiveTab::Casa, 0.8);
        }
        let fila: [(String, i32, usize); 3] =
            [("a", 1, 0), ("b", 1, 1), ("c", -1, 0)].map(|(t, l, p)| (t.into(), l, p));
        assert_eq!(in_fila(&m), fila);
        // "a" goes, and "c" crosses to its side by going back into the pill first
        d.t3.remove(0);
        let c = Satellite::T3("c".into());
        let mut rientrata = false;
        for _ in 0..240 {
            corri(&mut m, &d, false, ActiveTab::Casa, 1.0 / 120.0);
            rientrata |= m
                .bolle
                .iter()
                .any(|b| b.cosa.stessa(&c) && b.lato < 0.0 && b.t.pos < 0.1);
        }
        assert!(rientrata);
        let fila: [(String, i32, usize); 2] =
            [("b", 1, 0), ("c", 1, 1)].map(|(t, l, p)| (t.into(), l, p));
        assert_eq!(in_fila(&m), fila);
        assert_eq!(m.bolle.len(), 2, "and \"a\" is gone");
    }

    #[test]
    fn le_viste_entrano_con_un_rimbalzo_ed_escono_senza() {
        let (mut m, d) = (MotionState::new(), AppData::default());
        // How far past its end each view goes in a second, the way it moves
        let segui = |m: &mut MotionState, elenco: bool, mixer: bool| {
            let mut oltre = [0.0f32; 2];
            for _ in 0..120 {
                m.sync_targets(
                    true,
                    ActiveTab::ControlCenter,
                    elenco,
                    mixer,
                    false,
                    false,
                    false,
                    &d,
                    None,
                    None,
                    None,
                    None,
                );
                m.step_dt(1.0 / 120.0, None, false, &d);
                for (o, s) in oltre.iter_mut().zip([&m.notif_panel_t, &m.mixer_t]) {
                    let past = s.pos - s.target;
                    *o = o.max(if s.target > 0.5 { past } else { -past });
                }
            }
            oltre
        };
        segui(&mut m, false, false);
        let (su, giu) = (segui(&mut m, true, false), segui(&mut m, false, false));
        assert!(
            su[0] > 0.005 && giu[0] < 0.002,
            "notifications: {su:?} {giu:?}"
        );
        let (su, giu) = (segui(&mut m, false, true), segui(&mut m, false, false));
        assert!(su[1] > 0.005 && giu[1] < 0.002, "mixer: {su:?} {giu:?}");

        // The selected tab's pill runs past its place, its page does not
        let da = m.tab_x.pos;
        let (mut pill, mut pagina) = (0.0f32, 0.0f32);
        for _ in 0..120 {
            corri(&mut m, &d, true, ActiveTab::Media, 1.0 / 120.0);
            pill = pill.max(m.tab_x.pos - m.tab_x.target);
            pagina = pagina.max(m.tab_trans_t.pos - 1.0);
        }
        assert!(
            m.tab_x.target > da && pill > 0.02 && pagina < 0.002,
            "{pill} {pagina}"
        );
    }

    #[test]
    fn le_barre_la_luce_e_il_colore_scivolano() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        (d.media.has_session, d.media.accent_rgb, d.audio.volume) = (true, [200, 100, 10], 0.2);
        corri(&mut m, &d, true, ActiveTab::ControlCenter, 2.0);
        (d.media.accent_rgb, d.audio.volume) = ([10, 200, 100], 0.8);
        m.set_cursor(100.0, 100.0, true);
        corri(&mut m, &d, true, ActiveTab::ControlCenter, 0.05);
        let [r, ..] = m.current_accent();
        assert!(
            m.vol_bar.pos > 0.2 && m.vol_bar.pos < 0.7,
            "{}",
            m.vol_bar.pos
        );
        assert!(r < 200 && r > 60, "{r}");
        assert!(
            m.cursor_glow.pos > 0.0 && m.cursor_glow.pos < 0.8 && m.cursor_x.pos > 100.0,
            "{} {}",
            m.cursor_glow.pos,
            m.cursor_x.pos
        );
        corri(&mut m, &d, true, ActiveTab::ControlCenter, 1.5);
        let [r, g, _] = m.current_accent();
        assert!((m.vol_bar.pos - 0.8).abs() < 0.01 && r < 15 && g > 195);
    }

    #[test]
    fn a_new_live_picture_crossfades_in_50_ms_only_while_the_panel_is_open() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        let picture = |d: &mut AppData, id: u64| {
            d.backdrop.frame = Some(crate::state::BackdropFrame {
                id,
                origin_x: 0,
                origin_y: 0,
                phys_w: 4,
                phys_h: 4,
                width: 1,
                height: 1,
                bgra_premul: Default::default(),
                sharp_w: 1,
                sharp_h: 1,
                sharp_bgra: Default::default(),
                avg_luma: 0.5,
            });
        };
        picture(&mut d, 1);
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        picture(&mut d, 2);
        corri(&mut m, &d, false, ActiveTab::Casa, 1.0 / 120.0);
        assert_eq!(m.backdrop_fade, 1.0, "closed: at once");
        corri(&mut m, &d, true, ActiveTab::Casa, 0.5);
        picture(&mut d, 3);
        corri(&mut m, &d, true, ActiveTab::Casa, 0.025);
        assert!(
            m.backdrop_fade > 0.2 && m.backdrop_fade < 0.8,
            "{}",
            m.backdrop_fade
        );
        corri(&mut m, &d, true, ActiveTab::Casa, 0.035);
        assert_eq!(m.backdrop_fade, 1.0);
    }

    #[test]
    fn gli_interruttori_e_la_ruota_rimbalzano_e_il_mouse_accende_quel_che_tocca() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, true, ActiveTab::ControlCenter, 1.0);
        d.silenzio = true;
        let mut su = 0.0f32;
        for _ in 0..120 {
            corri(&mut m, &d, true, ActiveTab::ControlCenter, 1.0 / 120.0);
            su = su.max(m.interruttori[1].pos);
        }
        d.silenzio = false;
        let mut giu = 1.0f32;
        for _ in 0..120 {
            corri(&mut m, &d, true, ActiveTab::ControlCenter, 1.0 / 120.0);
            giu = giu.min(m.interruttori[1].pos);
        }
        assert!(
            su > 1.005 && giu > -0.002,
            "on with a bounce, off without: {su} {giu}"
        );
        println!("notch seen T43: a switch turns on with a small bounce, and off without one");

        // From 25 to 30 minutes, the drum springs a little past
        corri(&mut m, &d, true, ActiveTab::Timer, 1.0);
        (d.timer.total_secs, d.timer.remaining_secs) = (1800, 1800);
        let mut oltre = 0.0f32;
        for _ in 0..120 {
            corri(&mut m, &d, true, ActiveTab::Timer, 1.0 / 120.0);
            oltre = oltre.max(m.ruota.pos - m.ruota.target);
        }
        assert!(oltre > 0.02, "{oltre}");
        println!("notch seen T110: the drum springs to the new minutes");

        for _ in 0..60 {
            m.step_dt(1.0 / 120.0, Some(HitId::Casa0), false, &d);
        }
        assert!(m.hover[HitId::Casa0 as usize] > 0.9);
        assert_eq!(m.hover[HitId::Casa1 as usize], 0.0);
        for _ in 0..60 {
            m.step_dt(1.0 / 120.0, None, false, &d);
        }
        assert!(m.hover[HitId::Casa0 as usize] < 0.1);
        println!(
            "notch seen T26 T81 T107: what the pointer is on lights up and lifts, and lets go"
        );
    }

    #[test]
    fn un_file_arrivato_e_chi_usa_il_microfono_restano_il_loro_tempo() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        for (tipo, secondi) in [(Tipo::Scaricato, 4.5), (Tipo::UsaMic, 2.4)] {
            avvisa(&mut d, &[(tipo, "x")]);
            dura(&mut m, &d, secondi);
        }
        println!(
            "notch seen T70 T122: a finished download shows 4.5 s, who uses the microphone 2.4 s"
        );
    }

    #[test]
    fn le_spie_di_microfono_e_webcam_saltano_fuori_e_rientrano() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, false, ActiveTab::Casa, 0.1);
        d.in_uso = [Some("Discord".into()), None];
        let mut su = 0.0f32;
        for _ in 0..120 {
            corri(&mut m, &d, false, ActiveTab::Casa, 1.0 / 120.0);
            su = su.max(m.spie[0].pos);
        }
        assert!(su > 1.05 && m.spie[1].pos == 0.0, "out with a bounce: {su}");
        d.in_uso = [None, None];
        corri(&mut m, &d, false, ActiveTab::Casa, 1.0);
        assert!(m.spie[0].pos.abs() < 0.01);
        println!("notch seen T17: the microphone's dot pops out with a bounce and goes back");
    }

    #[test]
    fn a_risparmio_circa_sessanta_al_secondo() {
        for (hz, salta) in [(60.0, 0), (120.0, 1), (144.0, 1), (240.0, 3), (360.0, 5)] {
            assert_eq!(salti(60.0, 1.0 / hz), salta, "{hz} Hz");
        }
    }

    #[test]
    fn la_barra_del_brano_scivola_e_l_anello_del_timer_si_svuota() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        (d.media.has_session, d.media.duration_secs) = (true, 200.0);
        d.media.position_secs = 100.0;
        guarda(&mut m, &d);
        assert_eq!(m.media_bar, 0.5, "far off: there at once");
        d.media.position_secs = 110.0;
        guarda(&mut m, &d);
        assert!((m.media_bar - 0.5125).abs() < 1e-5, "{}", m.media_bar);
        d.media.position_secs = 20.0;
        guarda(&mut m, &d);
        assert_eq!(m.media_bar, 0.1);
        println!(
            "notch seen T80: the seek bar eases a quarter of the way a frame, and jumps when off by over 18%"
        );

        // Running or paused the ring shows what is left, ready the minutes as a share of an hour
        d.timer = crate::state::TimerState {
            running: true,
            remaining_secs: 750,
            total_secs: 1500,
            ..Default::default()
        };
        guarda(&mut m, &d);
        assert_eq!(m.anello.target, 0.5);
        (d.timer.running, d.timer.remaining_secs, d.timer.total_secs) = (false, 900, 900);
        guarda(&mut m, &d);
        assert_eq!(m.anello.target, 0.25);
        corri(&mut m, &d, true, ActiveTab::Timer, 0.1);
        assert!(
            m.anello.pos > 0.25 && m.anello.pos < 0.4,
            "{}",
            m.anello.pos
        );
        println!(
            "notch seen T106: the timer's ring drains with the time left, else shows the minutes, springing there"
        );
    }

    #[test]
    fn i_programmi_scivolano_dentro_e_la_copertina_rimbalza() {
        let (mut m, mut d) = (MotionState::new(), AppData::default());
        corri(&mut m, &d, true, ActiveTab::Monitor, 1.0);
        m.dentro = true;
        crate::processi::PER_RAM.store(true, std::sync::atomic::Ordering::Relaxed);
        let (mut pagina, mut pollice) = (0.0f32, 0.0f32);
        for _ in 0..120 {
            corri(&mut m, &d, true, ActiveTab::Monitor, 1.0 / 120.0);
            pagina = pagina.max(m.proc_t.pos);
            pollice = pollice.max(m.per_ram.pos);
        }
        crate::processi::PER_RAM.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(
            pagina > 0.99 && pagina <= 1.001,
            "in without a bounce: {pagina}"
        );
        assert!(
            pollice > 1.005,
            "the switch's thumb bounces a little: {pollice}"
        );
        corri(&mut m, &d, false, ActiveTab::Monitor, 1.0 / 120.0);
        assert!(!m.dentro, "closing the panel leaves Programs");
        println!(
            "notch seen T93: Programs slides in without a bounce, the CPU/RAM thumb with a small one"
        );

        d.media.playing = true;
        let mut su = 0.0f32;
        for _ in 0..120 {
            corri(&mut m, &d, true, ActiveTab::Media, 1.0 / 120.0);
            su = su.max(m.play.pos);
        }
        assert!(su > 1.01, "the cover springs out past its size: {su}");
        println!("notch seen T76: playing again, the cover springs back to full size");
    }
}
