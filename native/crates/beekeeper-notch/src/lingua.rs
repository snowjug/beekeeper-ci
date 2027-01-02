// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! The glass speaks simple English. The Italian texts of the drawing code are the keys.
use std::fmt::Display;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(not(test), allow(dead_code))]
pub enum Lingua {
    #[default]
    English,
}

/// A fixed text in English. One without a translation shows as written.
pub fn tr(it: &'static str) -> &'static str {
    inglese(it).unwrap_or(it)
}

/// A text with `{}` to fill in order.
pub fn tf(it: &'static str, valori: &[&dyn Display]) -> String {
    let mut s = String::new();
    let mut v = valori.iter();
    for (i, p) in tr(it).split("{}").enumerate() {
        if i > 0 {
            s.push_str(&v.next().map(|x| x.to_string()).unwrap_or_default());
        }
        s.push_str(p);
    }
    s
}

/// Temperatures show in Celsius.
pub fn gradi(c: i32) -> i32 {
    c
}

/// English writes decimals with a point.
pub fn decimale(s: String) -> String {
    s
}

fn inglese(it: &str) -> Option<&'static str> {
    Some(match it {
        // Pill, bubbles and alerts
        "In riproduzione" => "Now playing",
        "ha finito" => "finished",
        "errore" => "error",
        "aspetta te" => "needs you",
        "{} aspetta te" => "{} needs you",
        "Altri {} aspettano te" => "{} more need you",
        "Altre {} cose in corso" => "{} more things running",
        "{} file sul ripiano" => "{} files on the shelf",
        "{} nuove da {}" => "{} new from {}",
        "{} notifiche da leggere" => "{} new notifications",
        "Download in corso" => "Downloading",
        "{} download in corso" => "{} downloads in progress",
        "Timer terminato" => "Timer finished",
        "{} · tempo scaduto" => "{} · time's up",
        "L'agente" => "The agent",
        "Nega" => "Deny",
        "Consenti" => "Allow",
        "Leggi tutto nella chat" => "Read it in the chat",
        "Rispondi nella chat" => "Answer in the chat",
        // Panel
        "Grafica di Windows" => "Windows graphics",
        "Esplora risorse" => "File Explorer",
        "Centro" => "Controls",
        "Sistema" => "System",
        "Ripiano" => "Shelf",
        "Appunti" => "Clipboard",
        "Agenti" => "Agents",
        "Uscita audio" => "Audio output",
        "Non c'è" => "None",
        "Non supportata" => "Unsupported",
        "Spento" => "Off",
        "Acceso" => "On",
        "Microfono" => "Mic",
        "Notturna" => "Night light",
        "Accesa" => "On",
        "Spenta" => "Off",
        "Apri" => "Open",
        "Silenzio" => "Quiet",
        "Niente avvisi" => "No alerts",
        "Avvisi attivi" => "Alerts on",
        "Sveglio" => "Stay awake",
        "Sempre" => "Always",
        "Cattura" => "Snip",
        "Schermo" => "Screen",
        "Programmi" => "Programs",
        "Consumi" => "Usage",
        "Uscita" => "Output",
        "App" => "Apps",
        "Nessuna app sta suonando" => "No app is playing",
        "Niente in riproduzione" => "Nothing playing",
        "Avvia un brano e apparirà qui" => "Play something and it shows up here",
        "Scegli\nla città" => "Choose\na city",
        "Meteo\nassente" => "No\nweather",
        "Un attimo…" => "One moment…",
        "sono io" => "that's me",
        "Chiudi" => "Close",
        "Chiudo…" => "Closing…",
        "Forza" => "Force",
        "Cambia città" => "Change city",
        "La tua città, poi Invio" => "City (or City, Country), then Enter",
        "Città non trovata: prova il nome completo" => "City not found: try the full name",
        "Non riesco a collegarmi, riprova" => "Can't connect, try again",
        "Cerco..." => "Searching...",
        "Percepiti {}° · Umidità {}% · Vento {} km/h" => {
            "Feels like {}° · Humidity {}% · Wind {} km/h"
        }
        "dati vecchi" => "old data",
        "Previsioni in arrivo…" => "Forecast on its way…",
        "in corso" => "running",
        "in pausa" => "paused",
        "pronto" => "ready",
        "Scrivi: 20 pizza, oppure 18:30 riunione" => "Type: 20 pizza, or 18:30 call",
        "suona alle {}" => "ends at {}",
        "Prima i minuti o l'ora" => "Minutes or a time first",
        "Ancora niente" => "Nothing yet",
        "Le quote compaiono quando usi un agente in T3 Code" => {
            // Claude Code and Codex count too, without T3 Code
            "Limits show up once you use an AI agent"
        }
        "non usata" => "unused",
        "Quello che copi compare qui. Resta solo in memoria, mai su disco" => {
            "Things you copy show up here"
        }
        "Appunti spenti" => "Clipboard is off",
        "Si accendono dalle impostazioni" => "Turn it on in Settings",
        "un clic per ricopiare" => "click to copy again",
        "adesso" => "now",
        "ieri" => "yesterday",
        "{} giorni" => "{} days",
        "{} fa" => "{} ago",
        "Copiato" => "Copied",
        "1 elemento" => "1 item",
        "{} elementi" => "{} items",
        "Trascina tutti" => "Drag all",
        "Lascia qui" => "Drop here",
        "Trascina qui i file" => "Drag files here",
        "Restano a portata finché non li riprendi" => "They stay here until you take them",
        "Notifiche" => "Notifications",
        "Tutto tranquillo" => "All quiet",
        "Gli avvisi sono in silenzio" => "Alerts are muted",
        "Qui trovi le notifiche, divise per app" => "Notifications show here, by app",
        "Cancella" => "Clear",
        "Riduci" => "Less",
        // Home and the picks
        "Uso {}" => "Usage {}",
        "Uso CPU" => "CPU usage",
        "Uso GPU" => "GPU usage",
        "{} di {} GB" => "{} of {} GB",
        "Watt GPU" => "GPU power",
        "Watt della GPU" => "GPU watts",
        "Temperatura GPU" => "GPU temperature",
        "Temperatura CPU" => "CPU temperature",
        "Rete" => "Network",
        "Meteo" => "Weather",
        "Data" => "Date",
        "Agente IA" => "AI agent",
        "Agenti IA" => "AI agents",
        "Batteria" => "Battery",
        "In carica" => "Charging",
        "A batteria" => "On battery",
        "riparte tra {}" => "resets in {}",
        "Scegli cosa mettere qui" => "Choose what goes here",
        "Impostazioni, Primo piano" => "Settings, Notch",
        // Weather
        "Sereno" => "Clear",
        "Quasi sereno" => "Mostly clear",
        "Poco nuvoloso" => "Partly cloudy",
        "Nuvoloso" => "Cloudy",
        "Nebbia" => "Fog",
        "Pioviggine" => "Drizzle",
        "Pioviggine gelata" => "Freezing drizzle",
        "Pioggia" => "Rain",
        "Pioggia gelata" => "Freezing rain",
        "Neve" => "Snow",
        "Rovesci" => "Showers",
        "Rovesci di neve" => "Snow showers",
        "Temporale" => "Thunderstorm",
        "Variabile" => "Mixed",
        // AI agents
        "Aspetta una tua risposta" => "Waiting for your answer",
        "Al lavoro" => "Working",
        "Si è fermato per un errore" => "Stopped with an error",
        "Ha finito · {}" => "Finished · {}",
        "Ha finito" => "Finished",
        "rimasto" => "left",
        "usato" => "used",
        "Sessione" => "Session",
        "Settimana" => "Week",
        "Mese" => "Month",
        "{} ore" => "{} hours",
        "{} g {} h" => "{} d {} h",
        "vuole eseguire" => "wants to run",
        "vuole modificare un file" => "wants to change a file",
        "chiede un permesso" => "asks for permission",
        "ti fa una domanda" => "has a question",
        // Window
        "Nessun agente ti aspetta" => "No agent is waiting for you",
        "Nessun microfono" => "No microphone",
        "Microfono acceso" => "Mic on",
        "Microfono spento" => "Mic off",
        "Ciao di nuovo" => "Welcome back",
        "Notch fissato" => "Kept open",
        "Chiusura automatica attiva" => "Closes by itself",
        "Tieni aperto" => "Keep open",
        "Impostazioni..." => "Settings...",
        "Mostra LiquidNotch" => "Show Beekeeper",
        "Nascondi LiquidNotch" => "Hide Beekeeper",
        "Riavvia" => "Restart",
        "Esci" => "Quit",
        _ => return None,
    })
}

/// The drawing code's tests pick a language first; there is only English.
#[cfg(test)]
pub fn prova(_: Lingua) -> std::sync::MutexGuard<'static, ()> {
    static UNO: std::sync::Mutex<()> = std::sync::Mutex::new(());
    UNO.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Italian text of the drawing code has its English, with the same placeholders.
    #[test]
    fn niente_testi_senza_traduzione() {
        let mut mancano = Vec::new();
        for (f, s) in [
            ("agenti.rs", include_str!("agenti.rs")),
            ("animation.rs", include_str!("animation.rs")),
            ("casa.rs", include_str!("casa.rs")),
            ("monitors.rs", include_str!("monitors.rs")),
            ("pannelli.rs", include_str!("pannelli.rs")),
            ("pile.rs", include_str!("pile.rs")),
            ("richiesta.rs", include_str!("richiesta.rs")),
            ("t3.rs", include_str!("t3.rs")),
            ("voci.rs", include_str!("voci.rs")),
        ] {
            for (i, p) in s.match_indices("tr(\"").chain(s.match_indices("tf(\"")) {
                if i > 0
                    && (s.as_bytes()[i - 1].is_ascii_alphanumeric() || s.as_bytes()[i - 1] == b'_')
                {
                    continue;
                }
                let r = &s[i + p.len()..];
                let testo = r[..r.find('"').unwrap()].replace("\\n", "\n");
                match inglese(&testo) {
                    Some(en) => assert_eq!(
                        testo.matches("{}").count(),
                        en.matches("{}").count(),
                        "{testo}"
                    ),
                    None => mancano.push(format!("{f}: {testo}")),
                }
            }
        }
        assert!(mancano.is_empty(), "{mancano:#?}");
    }

    #[test]
    fn riempie_i_segnaposto() {
        assert_eq!(
            tf("{} nuove da {}", &[&3, &"Discord"]),
            "3 new from Discord"
        );
    }
}
