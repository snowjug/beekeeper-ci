// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! The drawing settings and the data that the app pushes in, as the glass draws them.
use std::sync::{Arc, Mutex};

use crate::voci::Voce;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ActiveTab {
    #[default]
    ControlCenter, // "Centro"
    Casa,    // la prima: le voci scelte per la pillola, in grande
    Media,   // "Media"
    Monitor, // "Sistema"
    Timer,   // "Timer"
    File,    // "Ripiano"
    Appunti,
    Agenti, // quanto resta agli agenti IA
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NotchStyle {
    #[default]
    BezelNotch, // Attached at y=0 with concave top-bezel ears
    FloatingPill, // Floating Dynamic Island capsule at y=+7 DIPs
}

/// Glass material preset. `Crystal` = clear bright refractive liquid glass (default);
/// `Smoked` = translucent smoked obsidian glass matching the dark Smooth taskbar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum GlassTheme {
    #[default]
    Crystal,
    Smoked,
}

#[derive(Clone, PartialEq, Debug)]
pub struct AppConfig {
    pub style: NotchStyle,
    pub glass_theme: GlassTheme,
    pub pinned: bool,
    pub hide_in_fullscreen: bool,
    /// When other windows come where the notch is (LiquidNotch 1.7.0).
    pub finestre: crate::view::OtherWindows,
    /// Over a full screen video, pushing at the top edge calls it down.
    pub chiama_dal_bordo: bool,
    /// When true the notch window is NOT excluded from screen capture (screenshots/OBS can see it);
    /// the live desktop backdrop then also sees the notch itself (slight self-reflection).
    pub capturable: bool,
    /// Attività dal vivo: brano nuovo, cuffie, controller, chiavette, download, microfono...
    pub avvisi: bool,
    /// Conversazioni di T3 Code
    pub t3: bool,
    pub appunti: bool,
    pub ore12: bool,
    /// Si apre solo con un clic invece che passandoci sopra
    pub apri_con_clic: bool,
    /// Dimensione del pannello, in percentuale
    pub scala: u32,
    /// Quella della pillola; 0 = come il pannello
    pub scala_pillola: u32,
    /// Vedi `schermi`
    pub schermo: String,
    /// Cosa mostra la pillola accanto all'ora, in quest'ordine
    pub in_vista: Vec<Voce>,
    /// Quale agente IA in primo piano; vuoto = quello più usato
    pub agente: String,
    /// Le quote si contano come in T3 Code: quanto resta. Se no, quanto si è usato
    pub quota_rimasta: bool,
    /// Mentre suona qualcosa la pillola mostra il brano
    pub musica_davanti: bool,
    pub bolla: Bolla,
    /// Nel Centro la barra della luminosità al posto di quella del microfono
    pub luminosita: bool,
    /// Schede in vista, nell'ordine del pannello dopo il Centro
    pub schede: Schede,
    /// Banner delle notifiche di Windows
    pub banner: bool,
    pub durata: Durata,
    pub avvisa: Avvisa,
    /// Il vetro mostra lo schermo che c'è dietro
    pub vetro_vivo: bool,
    pub animazioni: bool,
    /// Sotto a chi aspetta si legge cosa chiede
    pub chiedono: bool,
    /// E gli si può rispondere da lì
    pub rispondi: bool,
    /// Copiare il testo da una zona dello schermo
    pub testo: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Schede {
    /// Le voci della pillola in grande; se c'è, il pannello si apre sempre da qui
    pub casa: bool,
    pub media: bool,
    pub sistema: bool,
    pub timer: bool,
    pub ripiano: bool,
    /// Le quote degli agenti
    pub agenti: bool,
}

impl Default for Schede {
    fn default() -> Self {
        Self {
            casa: true,
            media: true,
            sistema: true,
            timer: true,
            ripiano: true,
            agenti: true,
        }
    }
}

/// Cosa può comparire nelle bolle accanto alla pillola.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bolla {
    pub timer: bool,
    pub notifiche: bool,
    pub t3: bool,
    /// Gli agenti che hanno finito, finché non se ne apre la chat
    pub finiti: bool,
    pub ripiano: bool,
    /// I download, finché crescono
    pub scarichi: bool,
}

impl Default for Bolla {
    fn default() -> Self {
        Self {
            timer: true,
            notifiche: true,
            t3: true,
            finiti: true,
            ripiano: true,
            scarichi: true,
        }
    }
}

/// Quali attività dal vivo mostrare.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Avvisa {
    pub brani: bool,
    pub dispositivi: bool,
    pub scaricati: bool,
    pub tasti: bool,
    pub privacy: bool,
    pub schermate: bool,
    pub saluto: bool,
    /// Il bordo si illumina finché un agente aspetta una risposta
    pub attesa: bool,
}

impl Default for Avvisa {
    fn default() -> Self {
        Self {
            brani: true,
            dispositivi: true,
            scaricati: true,
            tasti: true,
            privacy: true,
            schermate: true,
            saluto: true,
            attesa: true,
        }
    }
}

/// How long a drop-down stays (`view::Config::lasting`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Durata {
    Breve,
    #[default]
    Normale,
    Lunga,
}

impl Durata {
    pub fn fattore(self) -> f32 {
        match self {
            Durata::Breve => 0.65,
            Durata::Normale => 1.0,
            Durata::Lunga => 1.8,
        }
    }
}

impl AppConfig {
    /// La scheda si può aprire? Il Centro c'è sempre.
    pub fn mostra(&self, s: ActiveTab) -> bool {
        match s {
            ActiveTab::Casa => self.schede.casa,
            ActiveTab::Media => self.schede.media,
            ActiveTab::Monitor => self.schede.sistema,
            ActiveTab::Timer => self.schede.timer,
            ActiveTab::File => self.schede.ripiano,
            ActiveTab::Appunti => self.appunti,
            ActiveTab::Agenti => self.schede.agenti,
            ActiveTab::ControlCenter => true,
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            style: NotchStyle::FloatingPill,
            glass_theme: GlassTheme::Smoked,
            pinned: false,
            hide_in_fullscreen: true,
            finestre: Default::default(),
            chiama_dal_bordo: true,
            capturable: false,
            avvisi: true,
            t3: true,
            appunti: true,
            ore12: false,
            apri_con_clic: false,
            scala: 100,
            scala_pillola: 100,
            schermo: String::new(),
            in_vista: crate::voci::di_partenza(),
            agente: String::new(),
            quota_rimasta: true,
            musica_davanti: true,
            bolla: Bolla::default(),
            luminosita: false,
            schede: Schede::default(),
            banner: true,
            durata: Durata::Normale,
            avvisa: Avvisa::default(),
            vetro_vivo: true,
            animazioni: true,
            chiedono: true,
            rispondi: true,
            testo: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GpuStats {
    pub available: bool,
    // Fields the app fills that nothing draws, here and below, are kept as the original's model has them.
    #[allow(dead_code)]
    pub name: String, // e.g. "RTX 5070"
    pub temp_c: i32,
    pub util_pct: i32,
    pub power_w: i32,
    #[allow(dead_code)]
    pub fan_pct: i32,
    pub vram_used_gb: f32,
    pub vram_total_gb: f32,
}

#[derive(Clone, Debug)]
pub struct AlbumArt {
    pub id: u64, // Monotonic revision ID (renderer caches ID2D1Bitmap by id)
    pub width: u32,
    pub height: u32,
    pub bgra_premul: Arc<Vec<u8>>, // Premultiplied BGRA32 (width * height * 4)
}

#[derive(Clone, Debug)]
pub struct MediaInfo {
    pub has_session: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    #[allow(dead_code)]
    pub album: String,
    pub source_app: String,
    /// Lo stesso, come lo chiama Windows: serve a trovarne la finestra
    pub app: String,
    pub position_secs: f32,
    pub duration_secs: f32,
    pub can_seek: bool,
    pub album_art: Option<AlbumArt>,
    pub accent_rgb: [u8; 3], // Dominant vibrant RGB from cover art; default [56, 189, 248]
}

impl Default for MediaInfo {
    fn default() -> Self {
        Self {
            has_session: false,
            playing: false,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            source_app: String::new(),
            app: String::new(),
            position_secs: 0.0,
            duration_secs: 0.0,
            can_seek: false,
            album_art: None,
            accent_rgb: [56, 189, 248],
        }
    }
}

/// Live blurred desktop region behind the notch canvas (DXGI Desktop Duplication, notch window excluded
/// from capture). Opaque premultiplied BGRA (alpha = 255) at reduced resolution: draw it stretched to
/// `phys_w x phys_h` physical pixels at (`origin_x`, `origin_y`) with LINEAR interpolation.
#[derive(Clone, Debug)]
pub struct BackdropFrame {
    pub id: u64,       // Monotonic revision (renderer caches the ID2D1Bitmap by id)
    pub origin_x: i32, // Physical screen px of the region top-left (virtual-screen coordinates)
    pub origin_y: i32,
    pub phys_w: u32, // Region size in physical pixels (what the bitmap must be stretched to)
    pub phys_h: u32,
    pub width: u32, // Blurred bitmap size in texels (phys / 4, already blurred + saturated)
    pub height: u32,
    pub bgra_premul: Arc<Vec<u8>>,
    pub sharp_w: u32, // Crisp /2 unblurred desktop for Versailles liquid.h edge lens refraction
    pub sharp_h: u32,
    pub sharp_bgra: Arc<Vec<u8>>,
    pub avg_luma: f32, // 0.0 (dark) ..= 1.0 (bright) average luminance, for adaptive text contrast
}

#[derive(Clone, Debug, Default)]
pub struct BackdropState {
    pub available: bool, // true when a live frame has been produced recently
    pub frame: Option<BackdropFrame>,
    /// Incremented by the backdrop worker when Windows DWM corrupts `WDA_EXCLUDEFROMCAPTURE`
    /// into a solid-black capture mask (e.g. after a fullscreen game), requesting an affinity reset.
    pub affinity_reset_seq: u64,
    /// The screen's sides as they are now, while its glass is on.
    pub rim: Option<Arc<crate::rim::Behind>>,
}

#[derive(Clone, Debug)]
pub struct NotificationItem {
    pub id: u64,                 // Stable id (wpndatabase Notification.Id)
    pub app_id: String, // Raw AppUserModelId / PrimaryId (use ActivateNotificationApp to open)
    pub app_name: String, // Clean app name, e.g. "Discord", "WhatsApp", "Sistema"
    pub app_accent_rgb: [u8; 3], // Brand accent colour for the app
    pub title: String,
    pub body: String,
    pub time_hhmm: String, // Arrival time "HH:MM"
    pub arrival_unix: i64,
    pub read: bool,
    /// Cosa vuole ricevere il programma quando ci si clicca sopra
    #[allow(dead_code)]
    pub attiva: String,
    /// `attiva` è un indirizzo da aprire
    #[allow(dead_code)]
    pub protocollo: bool,
}

#[derive(Clone, Debug, Default)]
pub struct NotificationState {
    pub available: bool, // true once the notification database is readable
    pub latest_seq: u64, // Increments for every NEW notification (trigger popup when it changes)
    pub unread_count: u32,
    pub items: Vec<NotificationItem>, // Newest first, up to 15
}

#[derive(Clone, Debug)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String, // Cleaned short name, e.g. "PRO X 2 LIGHTSPEED", "Odyssey G5", "DualSense Edge"
    pub is_default: bool,
}

#[derive(Clone, Debug)]
pub struct AppAudioSession {
    pub pid: u32,
    pub name: String, // Cleaned app name, e.g. "Spotify", "Discord", "Brave"
    pub volume: f32,  // 0.0 ..= 1.0
    pub muted: bool,
    #[allow(dead_code)]
    pub active: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MicState {
    pub available: bool,
    #[allow(dead_code)]
    pub name: String,
    pub volume: f32, // 0.0 ..= 1.0
    pub muted: bool,
    pub peak: f32, // 0.0 ..= 1.0
}

#[derive(Clone, Debug, Default)]
pub struct BrightnessState {
    pub available: bool,
    pub level: f32, // 0.0 ..= 1.0 (normalized from monitor min..max)
    pub hud_seq: u64,
}

#[derive(Clone, Debug)]
pub struct AudioState {
    pub volume: f32, // 0.0 ..= 1.0
    pub muted: bool,
    pub peak: f32,       // 0.0 ..= 1.0 live output peak
    pub bands: [f32; 5], // 5 reactive EQ bar levels (0.0 ..= 1.0)
    pub hud_seq: u64,    // Increment on volume/mute change to trigger transient Volume HUD
    /// A level was heard from the app.
    pub known: bool,
    pub devices: Vec<AudioDeviceInfo>,
    pub active_device_name: String,
    pub sessions: Vec<AppAudioSession>,
}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            volume: 0.5,
            muted: false,
            peak: 0.0,
            bands: [0.0; 5],
            hud_seq: 0,
            known: false,
            devices: Vec::new(),
            active_device_name: String::new(),
            sessions: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct WeatherInfo {
    pub available: bool,
    pub city: String,
    pub temp_c: i32,
    pub feels_like_c: i32,
    pub min_c: i32,
    pub max_c: i32,
    pub humidity: i32,
    pub wind_kmh: i32,
    pub wmo_code: i32,
    pub is_day: bool,
    pub desc: String,
    /// Le prossime ore: ora, tempo, giorno o notte, gradi
    pub ore: Arc<[(u8, i32, bool, i32)]>,
    /// I prossimi giorni: della settimana (0 = domenica), tempo, minima e massima
    pub giorni: Arc<[(u8, i32, i32, i32)]>,
    /// Not read for a while (offline).
    pub stale: bool,
}

/// `WeatherInfo::desc` when no city is chosen: the weather tile then asks for one.
pub const SENZA_CITTA: &str = "No city";

impl Default for WeatherInfo {
    fn default() -> Self {
        Self {
            available: false,
            city: String::new(),
            temp_c: 0,
            feels_like_c: 0,
            min_c: 0,
            max_c: 0,
            humidity: 0,
            wind_kmh: 0,
            wmo_code: 0,
            is_day: true,
            desc: "Loading...".to_string(),
            ore: Arc::new([]),
            giorni: Arc::new([]),
            stale: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct DiskInfo {
    pub mount: String, // "C:", "D:"
    pub free_gb: f32,
    #[allow(dead_code)]
    pub total_gb: f32,
}

#[derive(Clone, Debug)]
pub struct TimerState {
    pub running: bool,
    pub remaining_secs: u32,
    pub total_secs: u32, // Default 1500 (25m)
    pub finished_seq: u64,
    /// A cosa serve, se lo si è scritto: "pizza"
    pub etichetta: String,
}

impl TimerState {
    /// Counting, or paused part way: that time is kept until it ends or is reset. A countdown that reached 0 is not.
    pub fn in_corso(&self) -> bool {
        self.running || (self.remaining_secs > 0 && self.remaining_secs < self.total_secs)
    }
}

impl Default for TimerState {
    fn default() -> Self {
        Self {
            running: false,
            remaining_secs: 1500,
            total_secs: 1500,
            finished_seq: 0,
            etichetta: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppData {
    pub config: AppConfig,
    pub gpu: GpuStats,
    pub cpu_pct: i32,
    /// Da MSI Afterburner, se è acceso
    pub cpu_temp: Option<i32>,
    pub cpu_history: Vec<f32>, // Up to 32 samples (0..100)
    pub gpu_history: Vec<f32>, // Up to 32 samples (0..100)
    pub watt_history: Vec<f32>,
    pub net_down_mbps: f32,
    pub net_up_mbps: f32,
    pub net_history: Vec<f32>, // Up to 32 samples (Mbps)
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_pct: i32,
    pub disks: Vec<DiskInfo>,
    pub media: MediaInfo,
    pub audio: AudioState,
    pub mic: MicState,
    pub brightness: BrightnessState,
    pub backdrop: BackdropState,
    pub notifications: NotificationState,
    pub weather: WeatherInfo,
    pub timer: TimerState,
    pub clock_hhmm: String,
    pub date_short: String,
    pub action_toast: String,
    pub toast_seq: u64,
    /// The last notice of the app's that became a toast.
    pub notice_id: u64,
    pub eventi: Vec<crate::eventi::Evento>,
    pub eventi_seq: u64,
    /// Chi usa adesso microfono e webcam
    pub in_uso: [Option<String>; 2],
    pub ripiano: Vec<crate::ripiano::Voce>,
    /// I download che stanno crescendo
    pub scarichi: Vec<crate::eventi::Scarico>,
    pub t3: Vec<crate::t3::Lavoro>,
    /// Quelle finite che in T3 Code non sono ancora state aperte
    pub finite: Vec<crate::t3::Finita>,
    /// Cosa chiede chi aspetta: dai biglietti dei ganci, a cui si può rispondere, e dall'archivio di T3 Code
    pub richieste: Vec<crate::t3::Chiesta>,
    pub chieste_t3: Vec<crate::t3::Chiesta>,
    /// Gli agenti che si stanno usando in T3 Code
    pub usati: Vec<crate::agenti::Uso>,
    pub agenti: Vec<crate::agenti::Agente>,
    pub parole: Option<Arc<crate::parole::Parole>>,
    pub novita: crate::aggiorna::Novita,
    pub batteria: Option<crate::batteria::Batteria>,
    pub appunti: Vec<crate::appunti::Ritaglio>,
    pub processi: Vec<crate::processi::Processo>,
    /// All that the app last sent, of which `processi` shows the first rows.
    pub processi_tutti: Vec<crate::processi::Processo>,
    /// The header's graphics card and processor temperatures (`panel::Snapshot::heat`).
    pub heat: Option<[beekeeper_core::panel::Heat; 2]>,
    /// Why the city typed on the forecast page was not saved.
    pub citta_problema: Option<beekeeper_core::panel::CityProblem>,
    /// The pill as the app builds it (`panel::Snapshot::pill`).
    pub pillola: Vec<Vec<crate::voci::Pezzo>>,
    pub primo_processo: Option<crate::processi::Processo>,
    /// Luce notturna; None = non si riesce a leggere
    pub notturna: Option<bool>,
    /// Niente banner finché è attivo
    pub silenzio: bool,
    /// Lo schermo non si spegne e il PC non va in sospensione
    pub sveglio: bool,
    /// The picks for the pill and the Home page, as the app formats them (`beekeeper_core::panel`).
    pub picks: Vec<beekeeper_core::panel::Card>,
    /// What Beekeeper is doing, shown in the glass; `livello` is how loud the microphone (or the voice) is, 0..=1.
    pub voce: crate::view::Voice,
    pub livello: f32,
    /// The answer that has been said aloud, while the glass is the pill again (`feed::voice`).
    pub detta: Option<String>,
}

impl Default for AppData {
    fn default() -> Self {
        Self {
            config: AppConfig::default(),
            gpu: GpuStats::default(),
            cpu_pct: 0,
            cpu_temp: None,
            cpu_history: Vec::with_capacity(32),
            gpu_history: Vec::with_capacity(32),
            watt_history: Vec::with_capacity(32),
            net_down_mbps: 0.0,
            net_up_mbps: 0.0,
            net_history: Vec::with_capacity(32),
            ram_used_gb: 0.0,
            ram_total_gb: 32.0,
            ram_pct: 0,
            disks: Vec::new(),
            media: MediaInfo::default(),
            audio: AudioState::default(),
            mic: MicState::default(),
            brightness: BrightnessState::default(),
            backdrop: BackdropState::default(),
            notifications: NotificationState::default(),
            weather: WeatherInfo::default(),
            timer: TimerState::default(),
            clock_hhmm: "--:--".to_string(),
            date_short: String::new(),
            action_toast: String::new(),
            toast_seq: 0,
            notice_id: 0,
            eventi: Vec::new(),
            eventi_seq: 0,
            in_uso: [None, None],
            ripiano: Vec::new(),
            scarichi: Vec::new(),
            finite: Vec::new(),
            richieste: Vec::new(),
            chieste_t3: Vec::new(),
            t3: Vec::new(),
            usati: Vec::new(),
            agenti: Vec::new(),
            parole: None,
            novita: Default::default(),
            batteria: None,
            appunti: Vec::new(),
            processi: Vec::new(),
            processi_tutti: Vec::new(),
            heat: None,
            citta_problema: None,
            pillola: Vec::new(),
            primo_processo: None,
            notturna: None,
            silenzio: false,
            sveglio: false,
            picks: Vec::new(),
            voce: Default::default(),
            livello: 0.0,
            detta: None,
        }
    }
}

pub type SharedData = Arc<Mutex<AppData>>;
