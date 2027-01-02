//! What the app pushes (`view`, `beekeeper_core::panel::Snapshot`) put into the drawing model (`AppData`). Counters
//! that the motion watches go up when something new comes, so that it drops down or pops once.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use beekeeper_core::panel::{self, Pick, Snapshot};

use crate::agenti::{Agente, Limite, Uso};
use crate::appunti::{self, Cosa, Miniatura, Ritaglio};
use crate::eventi::{Evento, Scarico, Tipo, aggiungi};
use crate::lingua::tr;
use crate::processi::Fase;
use crate::richiesta::{Che, Richiesta, SCELTE};
use crate::state::{
    AlbumArt, AppAudioSession, AppConfig, AppData, AudioDeviceInfo, DiskInfo, GlassTheme, GpuStats,
    MediaInfo, MicState, NotchStyle, NotificationItem,
};
use crate::t3::{Finita, Lavoro};
use crate::view::{self, AgentState, AlertKind, AskKind, Reply};
use crate::voci::Voce;

/// Samples that a graph keeps.
const HISTORY: usize = 32;
const GB: f64 = 1024.0 * 1024.0 * 1024.0;

fn keep(history: &mut Vec<f32>, value: f32) {
    history.push(value);
    if history.len() > HISTORY {
        history.remove(0);
    }
}

pub fn voice(d: &mut AppData, voice: view::Voice) {
    if voice.state != view::VoiceState::Listening {
        d.livello = 0.0;
    }
    d.detta = detta(d.voce.state, d.detta.take(), &voice);
    d.voce = voice;
}

/// The answer that has been said aloud, by its id, while nothing new has come: the glass is the pill again, even while it
/// still listens for what comes next. A question that waits for a yes or a no stays up.
fn detta(prima: view::VoiceState, detta: Option<String>, v: &view::Voice) -> Option<String> {
    use view::VoiceState::{Idle, Listening, Open, Speaking, Thinking};
    let answer = v.answer.as_ref();
    if matches!(v.state, Thinking | Speaking)
        || v.state == Listening && !v.words.is_empty()
        || !v.input.is_empty()
        || matches!(v.state, Idle | Open) && answer.is_none()
        || answer.is_some_and(|a| {
            a.buttons
                .iter()
                .any(|b| b.id == "confirm" || b.id == "deny")
        })
    {
        return None;
    }
    if prima == Speaking {
        return Some(answer.map(|a| a.id.clone()).unwrap_or_default());
    }
    detta.filter(|said| answer.is_none_or(|a| a.id == *said))
}

pub fn level(d: &mut AppData, level: f32) {
    d.livello = level.clamp(0.0, 1.0);
}

pub fn panel(d: &mut AppData, s: Snapshot) {
    weather(d, &s.cards, s.forecast, s.no_city);
    d.picks = s.cards;
    d.heat = s.heat;
    // A new notice is said in the pill, as the original's toast
    if let Some(notice) = s.notice
        && notice.id != d.notice_id
    {
        d.notice_id = notice.id;
        d.action_toast = notice.text;
        d.toast_seq = d.toast_seq.wrapping_add(1);
    }
    d.citta_problema = s.city_problem;
    d.pillola = s
        .pill
        .iter()
        .map(Vec::as_slice)
        .map(crate::voci::dall_app)
        .collect();
    d.timer.running = s.timer.running;
    d.timer.remaining_secs = s.timer.remaining_secs;
    d.timer.total_secs = s.timer.total_secs;
    d.timer.finished_seq = s.timer.done;
    d.timer.etichetta = s.timer.label;
    d.scarichi = s
        .downloads
        .into_iter()
        .map(|file| Scarico {
            nome: file.name,
            percorso: file.path.display().to_string(),
            byte: file.bytes,
            al_secondo: file.speed as f32,
        })
        .collect();
    media(d, s.media);
    if let Some(c) = s.controls {
        controls(d, c);
    }
    if let Some(sys) = s.system {
        system(d, sys);
    }
}

/// The System page's weather card and forecast; with no forecast read, the card shows what the weather pick says, asks
/// for a city while none is saved, or says there is no weather.
fn weather(
    d: &mut AppData,
    cards: &[panel::Card],
    forecast: Option<panel::Forecast>,
    no_city: bool,
) {
    if let Some(f) = forecast {
        let w = &mut d.weather;
        (w.available, w.is_day, w.city, w.stale) = (true, f.day, f.city, f.stale);
        (w.temp_c, w.feels_like_c, w.min_c, w.max_c) = (
            f.temp.into(),
            f.feels_like.into(),
            f.low.into(),
            f.high.into(),
        );
        (w.humidity, w.wind_kmh, w.wmo_code) =
            (f.humidity.into(), f.wind_kmh.into(), f.code.into());
        w.desc = crate::monitors::wmo_desc(w.wmo_code).into();
        w.ore = f
            .hours
            .iter()
            .map(|h| (h.hour, h.code.into(), h.day, h.temp.into()))
            .collect();
        w.giorni = f
            .days
            .iter()
            .map(|x| (x.weekday, x.code.into(), x.low.into(), x.high.into()))
            .collect();
        return;
    }
    (d.weather.ore, d.weather.giorni) = Default::default();
    let Some(card) = cards
        .iter()
        .find(|c| c.pick == Pick::Weather && !c.value.is_empty())
    else {
        d.weather.available = false;
        d.weather.desc = if no_city {
            crate::state::SENZA_CITTA.into()
        } else {
            String::new()
        };
        return;
    };
    let number: String = card
        .value
        .chars()
        .take_while(|c| *c == '-' || c.is_ascii_digit())
        .collect();
    d.weather.available = true;
    d.weather.temp_c = number.parse().unwrap_or_default();
    d.weather.desc = card.detail.clone();
}

fn media(d: &mut AppData, media: Option<panel::Media>) {
    let Some(m) = media else {
        d.media = MediaInfo::default();
        d.parole = None;
        return;
    };
    // The cover is copied only when it changes.
    let art = m.art.map(|a| match d.media.album_art.take() {
        Some(old) if old.id == a.id => old,
        _ => AlbumArt {
            id: a.id,
            width: a.width,
            height: a.height,
            bgra_premul: Arc::new(a.bgra.to_vec()),
        },
    });
    d.media = MediaInfo {
        has_session: true,
        playing: m.playing,
        title: m.title,
        artist: m.artist,
        album: m.album,
        source_app: m.app.clone(),
        app: m.app,
        position_secs: m.position_secs,
        duration_secs: m.duration_secs,
        can_seek: m.can_seek,
        album_art: art,
        accent_rgb: if m.accent == [0; 3] {
            MediaInfo::default().accent_rgb
        } else {
            m.accent
        },
    };
    d.parole = m
        .lyrics
        .map(|lines| Arc::new(crate::parole::Parole::nuove(&d.media, lines.to_vec())));
}

fn controls(d: &mut AppData, c: panel::Controls) {
    // A change of the volume shows its bar, from wherever it comes; the first levels heard do not. The brightness bar
    // shows only for changes made from the notch (`rifletti`).
    if d.audio.known
        && ((d.audio.volume - c.volume.level).abs() > 0.004 || d.audio.muted != c.volume.muted)
    {
        d.audio.hud_seq += 1;
    }
    d.audio.known = true;
    d.audio.volume = c.volume.level;
    d.audio.muted = c.volume.muted;
    d.audio.bands = c.bands;
    d.audio.peak = c.peak;
    d.audio.active_device_name = c
        .outputs
        .iter()
        .find(|o| o.current)
        .map(|o| o.name.clone())
        .unwrap_or_default();
    d.audio.devices = c
        .outputs
        .into_iter()
        .map(|o| AudioDeviceInfo {
            id: o.id,
            name: o.name,
            is_default: o.current,
        })
        .collect();
    d.audio.sessions = c
        .apps
        .into_iter()
        .map(|a| AppAudioSession {
            pid: a.pid,
            name: a.name,
            volume: a.sound.level,
            muted: a.sound.muted,
            active: a.active,
        })
        .collect();
    d.mic = c.mic.map_or_else(MicState::default, |m| MicState {
        available: true,
        name: m.name,
        volume: m.sound.level,
        muted: m.sound.muted,
        peak: m.peak,
    });
    d.brightness.available = c.brightness.is_some();
    d.brightness.level = c.brightness.unwrap_or(d.brightness.level);
    d.notturna = c.night_light;
    d.silenzio = c.do_not_disturb;
    d.sveglio = c.stay_awake;
}

fn system(d: &mut AppData, s: panel::System) {
    let x = s.sensors;
    d.cpu_pct = (x.cpu_load * 100.0).round() as i32;
    d.cpu_temp = x.cpu_temp_c.map(|t| t.round() as i32);
    d.ram_used_gb = (x.ram_used as f64 / GB) as f32;
    d.ram_total_gb = (x.ram_total as f64 / GB) as f32;
    d.ram_pct = (x.ram_used * 100)
        .checked_div(x.ram_total)
        .map_or(0, |p| p as i32);
    d.gpu = x.gpu.map_or_else(GpuStats::default, |g| GpuStats {
        available: true,
        name: g.name,
        temp_c: g.temp_c.round() as i32,
        util_pct: (g.load * 100.0).round() as i32,
        power_w: g.watts.round() as i32,
        fan_pct: 0,
        vram_used_gb: (g.vram_used as f64 / GB) as f32,
        vram_total_gb: (g.vram_total as f64 / GB) as f32,
    });
    d.net_down_mbps = (x.net_down as f64 * 8.0 / 1e6) as f32;
    d.net_up_mbps = (x.net_up as f64 * 8.0 / 1e6) as f32;
    keep(&mut d.cpu_history, d.cpu_pct as f32);
    keep(&mut d.gpu_history, d.gpu.util_pct as f32);
    keep(&mut d.watt_history, d.gpu.power_w as f32);
    // The app's history is sampled every 1.5 s, closed too; its values are parts of the top of the graph.
    if s.network.is_empty() {
        keep(&mut d.net_history, d.net_down_mbps + d.net_up_mbps);
    } else {
        d.net_history = s.network;
    }
    d.batteria = x
        .battery
        .map(|(pct, in_carica)| crate::batteria::Batteria { pct, in_carica });
    d.disks = s
        .disks
        .into_iter()
        .map(|k| DiskInfo {
            mount: k.name,
            free_gb: (k.free as f64 / GB) as f32,
            total_gb: (k.total as f64 / GB) as f32,
        })
        .collect();
    let programs: Vec<crate::processi::Processo> = s
        .programs
        .into_iter()
        .map(|p| crate::processi::Processo {
            nome: p.name.into(),
            pid: p.pid,
            cpu: p.cpu * 100.0,
            mb: (p.memory as f64 / (1024.0 * 1024.0)) as f32,
            protetto: p.protected,
            proprio: p.own,
            finestra: p.window,
            fase: match p.closing {
                panel::Closing::No => Fase::Niente,
                panel::Closing::Asked => Fase::Chiede,
                panel::Closing::Stuck => Fase::Forza,
            },
        })
        .collect();
    d.primo_processo = programs
        .iter()
        .filter(|p| !p.protetto)
        .max_by(|a, b| a.cpu.total_cmp(&b.cpu))
        .cloned();
    d.processi = crate::processi::in_cima(&programs);
    d.processi_tutti = programs;
}

pub fn config(d: &mut AppData, c: view::Config) {
    let p = c.pages;
    let b = c.bubbles;
    crate::monitors::ORE12.store(c.clock_12h, Ordering::Relaxed);
    crate::PRESTAZIONI.store(c.performance as u8, Ordering::Relaxed);
    let monitor = if c.monitor == "pointer" {
        crate::schermi::MOUSE.to_string()
    } else {
        c.monitor
    };
    let before = std::mem::take(&mut d.config);
    let mut in_vista = before.in_vista.clone();
    if !c.ai_in_view {
        in_vista.retain(|v| *v != Voce::Agente);
    } else if !in_vista.contains(&Voce::Agente) {
        in_vista.truncate(crate::voci::MASSIME - 1);
        in_vista.push(Voce::Agente);
    }
    d.config = AppConfig {
        in_vista,
        agente: c.agent,
        quota_rimasta: c.ai_left,
        musica_davanti: c.music_in_pill,
        luminosita: c.brightness_slider,
        style: match c.style {
            view::Style::Attached => NotchStyle::BezelNotch,
            view::Style::Floating => NotchStyle::FloatingPill,
        },
        glass_theme: match c.theme {
            view::Theme::Crystal => GlassTheme::Crystal,
            view::Theme::Smoked => GlassTheme::Smoked,
        },
        pinned: c.pinned,
        hide_in_fullscreen: c.hide_in_fullscreen,
        finestre: c.other_windows,
        chiama_dal_bordo: c.call_from_edge,
        capturable: c.capturable,
        ore12: c.clock_12h,
        apri_con_clic: c.open_on_click,
        scala: c.panel_size.clamp(70, 160),
        scala_pillola: c.pill_size.clamp(70, 160),
        schermo: monitor,
        appunti: p.clipboard,
        t3: p.agents || b.agents,
        schede: crate::state::Schede {
            casa: p.home,
            media: p.media,
            sistema: p.system,
            timer: p.timer,
            ripiano: p.shelf,
            // The AI limits' tab shows whenever there are limits to show, as the original's does by default:
            // `notch.agents` is for the terminal agents' hooks.
            agenti: true,
        },
        bolla: crate::state::Bolla {
            timer: b.timer,
            notifiche: b.notifications,
            t3: b.agents,
            finiti: b.agents && b.finished,
            ripiano: b.shelf,
            scarichi: b.downloads,
        },
        vetro_vivo: c.live_glass,
        animazioni: c.animations,
        banner: c.notification_banners,
        testo: c.copy_text,
        chiedono: c.agent_cards,
        avvisa: crate::state::Avvisa {
            attesa: c.waiting_glow,
            schermate: c.screenshot_alerts,
            ..before.avvisa
        },
        durata: match c.lasting {
            view::Lasting::Short => crate::state::Durata::Breve,
            view::Lasting::Normal => crate::state::Durata::Normale,
            view::Lasting::Long => crate::state::Durata::Lunga,
        },
        ..before
    };
}

pub fn alert(d: &mut AppData, alert: view::Alert) {
    // The card of a waiting agent says it already
    if alert.kind == AlertKind::AgentWaiting && d.t3.iter().any(|l| l.aspetta) {
        return;
    }
    d.eventi_seq += 1;
    // The bit keeps its bitmap apart from the clipboard's.
    let mini = alert.picture.as_ref().map(|p| {
        let mini = Miniatura {
            w: p.width,
            h: p.height,
            px: p.bgra.to_vec(),
        };
        (1 << 63 | d.eventi_seq, Arc::new(mini))
    });
    d.eventi.push(Evento {
        id: d.eventi_seq,
        tipo: tipo(alert.kind),
        titolo: alert.title.clone(),
        sotto: alert.detail.clone(),
        apri: alert.id.to_string(),
        quando: Instant::now(),
        mini,
        altro: Some(Arc::new(alert)),
    });
    let extra = d.eventi.len().saturating_sub(6);
    d.eventi.drain(..extra);
}

/// The gesture of the drop-down; a click on it still goes back to the app (`Evento::dove`).
fn tipo(kind: AlertKind) -> Tipo {
    match kind {
        AlertKind::Other => Tipo::Avviso,
        AlertKind::Track => Tipo::Brano,
        AlertKind::AudioOutput => Tipo::Audio,
        AlertKind::Download => Tipo::Scaricato,
        AlertKind::Screenshot => Tipo::Schermata,
        AlertKind::TextCopied => Tipo::Testo,
        AlertKind::NoText => Tipo::TestoNo,
        AlertKind::Drive => Tipo::Disco,
        AlertKind::DriveGone => Tipo::DiscoVia,
        AlertKind::Controller => Tipo::Controller,
        AlertKind::ControllerGone => Tipo::ControllerVia,
        AlertKind::Microphone => Tipo::UsaMic,
        AlertKind::Camera => Tipo::UsaCam,
        AlertKind::MicOn => Tipo::MicAcceso,
        AlertKind::MicOff => Tipo::MicSpento,
        AlertKind::CapsOn => Tipo::Maiusc,
        AlertKind::CapsOff => Tipo::MaiuscVia,
        AlertKind::Unlock => Tipo::Sblocco,
        AlertKind::Charging => Tipo::InCarica,
        AlertKind::OnBattery => Tipo::Staccata,
        AlertKind::BatteryLow => Tipo::Scarica,
        AlertKind::Hot => Tipo::Allarme,
        AlertKind::Playtime => Tipo::Partita,
        AlertKind::Quota => Tipo::Quota,
        AlertKind::Update => Tipo::Aggiorna,
        AlertKind::Updated => Tipo::Aggiornato,
        AlertKind::AgentDone => Tipo::T3Finito,
        AlertKind::AgentFailed => Tipo::T3Errore,
        // Not the rows' kind, which takes its rows from the agents
        AlertKind::AgentWaiting => Tipo::Avviso,
    }
}

pub fn usage(d: &mut AppData, agents: Vec<view::Usage>) {
    let now = crate::t3::adesso();
    d.usati.clear();
    d.agenti = agents
        .into_iter()
        .map(|a| {
            let instance = format!("{}\n{}", a.name, a.group);
            if a.active {
                d.usati.push(Uso {
                    istanza: instance.clone(),
                    modello: a.group.clone(),
                    fine: None,
                });
            }
            Agente {
                nome: a.name,
                gruppo: a.group,
                istanza: instance,
                letto: now,
                limiti: a
                    .windows
                    .into_iter()
                    .map(|w| Limite {
                        minuti: w.minutes.into(),
                        usato: w.used_percent,
                        azzera: w.resets,
                    })
                    .collect(),
            }
        })
        .collect();
}

/// Newest first. One that was not there before and is unread drops down as a banner.
pub fn notifications(d: &mut AppData, items: Vec<view::Notification>) {
    let known: HashSet<u64> = d.notifications.items.iter().map(|n| n.id).collect();
    if d.notifications.available && items.iter().any(|n| !n.read && !known.contains(&n.id)) {
        d.notifications.latest_seq += 1;
    }
    d.notifications.available = true;
    d.notifications.unread_count = items.iter().filter(|n| !n.read).count() as u32;
    d.notifications.items = items
        .into_iter()
        .map(|n| NotificationItem {
            id: n.id,
            app_id: n.app_id,
            app_name: n.app,
            app_accent_rgb: n.accent,
            title: n.title,
            body: n.body,
            time_hhmm: n.time,
            arrival_unix: n.arrived,
            read: n.read,
            attiva: String::new(),
            protocollo: false,
        })
        .collect();
}

pub fn shelf(d: &mut AppData, items: Vec<view::ShelfItem>) {
    d.ripiano = items
        .into_iter()
        .map(|i| crate::ripiano::Voce {
            id: i.id,
            percorso: i.path.display().to_string(),
            nome: i.name,
        })
        .collect();
}

pub fn clipboard(d: &mut AppData, items: Vec<view::Clip>) {
    let now = crate::t3::adesso();
    d.appunti = items
        .into_iter()
        .map(|c| {
            let age = c.copied.map_or(0, |at| (now - at).max(0));
            let (anteprima, cosa) = match c.picture {
                Some(p) => {
                    let size = if c.text.is_empty() {
                        format!("{} × {}", p.width, p.height)
                    } else {
                        c.text
                    };
                    let mini = Miniatura {
                        w: p.width,
                        h: p.height,
                        px: p.bgra.to_vec(),
                    };
                    (
                        size,
                        Cosa::Immagine {
                            mini: Arc::new(mini),
                        },
                    )
                }
                None => (
                    appunti::anteprima(&c.text),
                    Cosa::Testo(c.text.as_str().into()),
                ),
            };
            Ritaglio {
                id: c.id,
                anteprima: anteprima.into(),
                cosa,
                quando: crate::fa(std::time::Duration::from_secs(age.unsigned_abs())),
            }
        })
        .collect();
}

/// Working and waiting ones have a bubble; a finished one keeps it until it is looked at; a waiting one with a
/// question gets its card. What changed since the last push drops down, as the original announces it.
pub fn agents(d: &mut AppData, agents: Vec<view::Agent>) {
    let now = crate::t3::adesso();
    let working = std::mem::take(&mut d.t3);
    let asked = std::mem::take(&mut d.richieste);
    let mut quiet = Vec::new();
    d.finite.clear();
    for a in agents {
        let thread: Arc<str> = a.id.as_str().into();
        let work = Lavoro {
            thread: thread.clone(),
            titolo: if a.detail.is_empty() {
                a.name.as_str().into()
            } else {
                a.detail.as_str().into()
            },
            chi: a.name.as_str().into(),
            inizio: now - i64::from(a.seconds),
            aspetta: a.state == AgentState::Waiting,
        };
        if a.quiet {
            quiet.push(thread.clone());
        }
        match a.state {
            AgentState::Working | AgentState::Waiting => {
                if let Some(ask) = a.ask.filter(|_| a.state == AgentState::Waiting) {
                    d.richieste
                        .push((thread.clone(), Arc::new(request(ask, thread))));
                }
                d.t3.push(work);
            }
            AgentState::Done | AgentState::Failed => d.finite.push(Finita {
                lavoro: Lavoro {
                    // When it started, from how long it worked; 0 when not known, and no time is said
                    inizio: a.took.map_or(0, |took| work.inizio - i64::from(took)),
                    ..work
                },
                fine: now - i64::from(a.seconds),
                errore: a.state == AgentState::Failed,
            }),
        }
    }
    let question = |list: &[crate::t3::Chiesta], thread: &str| {
        list.iter()
            .find(|(t, _)| **t == *thread)
            .map(|(_, r)| r.testo.clone())
    };
    // A wait drops its card; finished and failed runs drop as the app's own alerts (`AlertKind::AgentDone`...)
    let news: Vec<_> =
        d.t3.iter()
            .filter(|l| l.aspetta && !quiet.contains(&l.thread))
            .filter(|l| {
                let waited = working.iter().any(|w| w.thread == l.thread && w.aspetta);
                !waited || question(&asked, &l.thread) != question(&d.richieste, &l.thread)
            })
            .map(|l| (l.titolo.clone(), l.thread.clone()))
            .collect();
    for (title, thread) in news {
        let waiting = tr("Aspetta una tua risposta").to_string();
        aggiungi(
            d,
            Tipo::T3Aspetta,
            title.to_string(),
            waiting,
            thread.to_string(),
            None,
        );
    }
}

fn request(ask: view::Ask, thread: Arc<str>) -> Richiesta {
    let che = match ask.kind {
        AskKind::Command => Che::Comando,
        AskKind::File => Che::File,
        AskKind::Other => Che::Altro,
        AskKind::Question => Che::Domanda,
    };
    let mut r = Richiesta::nuova(che, &ask.body);
    for c in ask.choices {
        match c.reply {
            Reply::Allow => r.id_si = Some(c.id),
            Reply::Deny => r.id_no = Some(c.id),
            Reply::Pick if r.scelte.len() < SCELTE => {
                r.scelte.push(c.label);
                r.id_scelte.push(c.id);
            }
            // Not all the answers would show
            Reply::Pick => r.intera = false,
        }
    }
    if r.id_si.is_some() || r.id_no.is_some() || !r.scelte.is_empty() {
        r.ascolta = Some(thread);
    }
    r
}

pub fn in_use(d: &mut AppData, in_use: view::InUse) {
    d.in_uso = [in_use.microphone, in_use.camera];
}

pub fn update(d: &mut AppData, version: Option<String>) {
    d.novita.uscita = version.map(|versione| crate::aggiorna::Uscita { versione });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::richiesta::Modo;

    #[test]
    fn a_snapshot_fills_what_the_pages_draw() {
        let mut d = AppData::default();
        let card = panel::Card {
            pick: Pick::Weather,
            title: "Weather",
            icon: "",
            value: "-3°".into(),
            unit: "",
            tint: [255, 255, 255],
            detail: "Snow".into(),
            extra: String::new(),
            hot: false,
            graph: Vec::new(),
            bar: None,
            sky: None,
            range: None,
            ask_city: false,
        };
        let sensors = panel::Sensors {
            cpu_load: 0.25,
            ram_used: 1 << 30,
            ram_total: 1 << 32,
            net_down: 1_000_000,
            ..Default::default()
        };
        let programs = (0..9)
            .map(|i| panel::Program {
                name: format!("p{i}"),
                cpu: i as f32 / 10.0,
                memory: (9 - i) << 20,
                pid: 0,
                protected: false,
                own: false,
                window: false,
                closing: panel::Closing::No,
            })
            .collect();
        panel(
            &mut d,
            Snapshot {
                cards: vec![card],
                system: Some(panel::System {
                    sensors,
                    programs,
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        assert_eq!(
            (
                d.weather.temp_c,
                d.weather.desc.as_str(),
                d.cpu_pct,
                d.ram_pct,
                d.net_down_mbps
            ),
            (-3, "Snow", 25, 25, 8.0)
        );
        assert_eq!(
            d.processi.iter().map(|p| &*p.nome).collect::<Vec<_>>(),
            ["p8", "p7", "p6", "p5"]
        );
        assert_eq!(d.cpu_history, [25.0]);
    }

    #[test]
    fn with_no_city_the_system_page_asks_for_one() {
        let mut d = AppData::default();
        let snapshot = |no_city| Snapshot {
            no_city,
            ..Default::default()
        };
        panel(&mut d, snapshot(true));
        assert_eq!(d.weather.desc, crate::state::SENZA_CITTA);
        panel(&mut d, snapshot(false));
        assert_ne!(d.weather.desc, crate::state::SENZA_CITTA);
    }

    #[test]
    fn a_new_unread_notification_drops_down_but_not_the_first_push() {
        let mut d = AppData::default();
        let note = |id, read| view::Notification {
            id,
            read,
            ..Default::default()
        };
        notifications(&mut d, vec![note(1, false)]);
        assert_eq!(
            (d.notifications.latest_seq, d.notifications.unread_count),
            (0, 1)
        );
        notifications(&mut d, vec![note(2, false), note(1, false)]);
        assert_eq!(d.notifications.latest_seq, 1);
        notifications(&mut d, vec![note(3, true), note(2, false)]);
        assert_eq!(d.notifications.latest_seq, 1);

        // Its age is told from when it arrived
        let _english = crate::lingua::prova(crate::lingua::Lingua::English);
        let arrived = view::Notification {
            arrived: crate::t3::adesso() - 400,
            time: "14:05".into(),
            ..note(4, true)
        };
        notifications(&mut d, vec![arrived]);
        assert_eq!(crate::pile::quando(&d.notifications.items[0]), "6 min");
    }

    #[test]
    fn a_new_wait_drops_its_card_once_and_the_app_says_the_rest() {
        let agent = |state, ask: Option<&str>| view::Agent {
            id: "a".into(),
            name: "Claude".into(),
            detail: "Landing page".into(),
            state,
            ask: ask.map(|body| view::Ask {
                body: body.into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let says = |kind| view::Alert {
            kind,
            ..Default::default()
        };
        let kinds = |d: &AppData| d.eventi.iter().map(|e| e.tipo).collect::<Vec<_>>();
        let mut d = AppData::default();
        agents(&mut d, vec![agent(AgentState::Working, None)]);
        assert!(kinds(&d).is_empty());
        agents(&mut d, vec![agent(AgentState::Waiting, Some("q1"))]);
        assert_eq!(kinds(&d), [Tipo::T3Aspetta]);
        // The same wait again says nothing; another question does
        agents(&mut d, vec![agent(AgentState::Waiting, Some("q1"))]);
        assert_eq!(kinds(&d), [Tipo::T3Aspetta]);
        agents(&mut d, vec![agent(AgentState::Waiting, Some("q2"))]);
        assert_eq!(kinds(&d).len(), 2);
        // The card says it waits, so the app's own drop-down for that is left out
        alert(&mut d, says(AlertKind::AgentWaiting));
        assert_eq!(kinds(&d).len(), 2);
        // A finished run is the app's to say; its row tells how long it took
        let done = view::Agent {
            took: Some(660),
            ..agent(AgentState::Done, None)
        };
        agents(&mut d, vec![done]);
        assert_eq!(kinds(&d).len(), 2);
        alert(&mut d, says(AlertKind::AgentDone));
        assert_eq!(kinds(&d).last(), Some(&Tipo::T3Finito));
        let _english = crate::lingua::prova(crate::lingua::Lingua::English);
        assert_eq!(crate::t3::elenco(&d)[0].body, "Claude · Finished · 11 min");
        // With its window in front, no card drops
        let mut d = AppData::default();
        let quiet = view::Agent {
            quiet: true,
            ..agent(AgentState::Waiting, Some("q"))
        };
        agents(&mut d, vec![quiet]);
        assert!(kinds(&d).is_empty());
    }

    #[test]
    fn once_the_answer_is_said_the_glass_is_the_pill_until_something_new() {
        use view::VoiceState::{Idle, Listening, Open, Speaking, Thinking};
        let card = |id: &str, button: &str| view::Answer {
            id: id.into(),
            buttons: vec![view::Button {
                id: button.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut d = AppData::default();
        let mut say = |state, words: &str, answer: Option<view::Answer>| {
            let said = view::Voice {
                state,
                words: words.into(),
                answer,
                ..Default::default()
            };
            voice(&mut d, said);
            d.detta.is_some()
        };
        let one = || Some(card("1", "copy"));
        assert!(!say(Listening, "what time is it", None));
        assert!(!say(Thinking, "what time is it", None));
        assert!(!say(Speaking, "what time is it", one()));
        // Said: the pill, also while it listens for what comes next
        assert!(say(Idle, "", one()));
        assert!(say(Listening, "", one()));
        assert!(say(Listening, "", None));
        // New words, a new answer or the bar opened to type bring the glass back
        assert!(!say(Listening, "and in London", one()));
        assert!(!say(Speaking, "", one()));
        assert!(say(Idle, "", one()));
        assert!(!say(Idle, "", Some(card("2", "copy"))));
        assert!(!say(Speaking, "", Some(card("2", "copy"))));
        assert!(say(Open, "", Some(card("2", "copy"))));
        assert!(!say(Open, "", None));
        // A question waiting for a yes or a no stays up after it is said
        assert!(!say(Speaking, "", Some(card("3", "confirm"))));
        assert!(!say(Idle, "", Some(card("3", "confirm"))));
    }

    #[test]
    fn agents_and_settings_map_onto_the_drawing() {
        let choice = |id: &str, reply| view::Choice {
            id: id.into(),
            label: id.into(),
            reply,
        };
        let waiting = |id: &str, kind, body: &str, choices| view::Agent {
            id: id.into(),
            name: "Claude".into(),
            state: AgentState::Waiting,
            ask: Some(view::Ask {
                kind,
                body: body.into(),
                choices,
            }),
            ..Default::default()
        };
        let mut d = AppData::default();
        agents(
            &mut d,
            vec![
                waiting(
                    "a",
                    view::AskKind::Command,
                    "npm test",
                    vec![
                        choice("1#allow", view::Reply::Allow),
                        choice("1#deny", view::Reply::Deny),
                    ],
                ),
                waiting(
                    "q",
                    view::AskKind::Question,
                    "Which?",
                    (0..5)
                        .map(|i| choice(&i.to_string(), view::Reply::Pick))
                        .collect(),
                ),
                view::Agent {
                    id: "b".into(),
                    name: "Codex".into(),
                    state: AgentState::Failed,
                    ..Default::default()
                },
            ],
        );
        assert_eq!((d.t3.len(), d.finite.len(), d.richieste.len()), (2, 1, 2));
        assert!(d.t3[0].aspetta && d.finite[0].errore);
        let (command, question) = (&d.richieste[0].1, &d.richieste[1].1);
        assert_eq!(command.scheda(182.0).modo, Modo::Consenti);
        assert_eq!(
            (command.id_si.as_deref(), command.id_no.as_deref()),
            (Some("1#allow"), Some("1#deny"))
        );
        // Not all five answers show: it is answered in the chat
        assert_eq!(question.scheda(182.0).modo, Modo::Leggi);
        config(
            &mut d,
            view::Config {
                style: view::Style::Floating,
                monitor: "pointer".into(),
                panel_size: 500,
                ..Default::default()
            },
        );
        assert_eq!(
            (d.config.style, d.config.schermo.as_str(), d.config.scala),
            (NotchStyle::FloatingPill, crate::schermi::MOUSE, 160)
        );
        config(
            &mut d,
            view::Config {
                ai_in_view: true,
                agent: "Claude".into(),
                ai_left: false,
                ..Default::default()
            },
        );
        assert!(d.config.in_vista.contains(&Voce::Agente));
        assert_eq!(
            (d.config.agente.as_str(), d.config.quota_rimasta),
            ("Claude", false)
        );
    }
}
