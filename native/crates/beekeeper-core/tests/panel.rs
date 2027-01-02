//! The notch panel's features by voice and as a model's tools: how they are read, done and judged.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use beekeeper_core::actions::{
    Battery, Confirmations, ErrorKind, FetchError, HistoryBook, Machine, NoteBook, Platform,
    SettingsPage, Stops, SystemError, TimerBook, Volume, WeatherCache, submit,
};
use beekeeper_core::commands::{self, Context, Turn, natural, panel};
use beekeeper_core::context::Recent;
use beekeeper_core::memory::{Keep, Memory, Stored};
use beekeeper_core::panel::limits::{self, Agent};
use beekeeper_core::panel::{
    AppSound, Device, Download, Gpu, Level, Media, Mic, Pick, Program, Sensors, pill,
};
use beekeeper_core::routines::Routines;
use beekeeper_core::smart::guard::{self, Say};
use beekeeper_core::smart::tools;
use chrono::Utc;
use serde_json::{Value, json};

/// 2026-06-15 10:30 UTC, a Monday.
const NOW: i64 = 1_781_519_400_000;

fn context() -> Context<'static> {
    Context {
        now: NOW,
        zone: &Utc,
        heard: false,
        turns: &[],
    }
}

#[test]
fn the_panel_is_asked_in_english_hindi_and_hinglish() {
    for (said, id, slots) in [
        (
            "how hot is my GPU",
            "pc-stats",
            json!({ "stat": "gpu-temp" }),
        ),
        (
            "mera GPU kitna garam hai",
            "pc-stats",
            json!({ "stat": "gpu-temp" }),
        ),
        ("कंप्यूटर कितना गर्म है", "pc-stats", json!({ "stat": "temps" })),
        (
            "how much VRAM am I using",
            "pc-stats",
            json!({ "stat": "vram" }),
        ),
        (
            "what's my network speed",
            "pc-stats",
            json!({ "stat": "network" }),
        ),
        (
            "sabse heavy app kaunsa hai",
            "pc-stats",
            json!({ "stat": "busiest-cpu" }),
        ),
        (
            "कौन सा ऐप सबसे ज़्यादा रैम ले रहा है",
            "pc-stats",
            json!({ "stat": "busiest-memory" }),
        ),
        (
            "show system monitor",
            "show-panel",
            json!({ "page": "system" }),
        ),
        ("सिस्टम खोलो", "show-panel", json!({ "page": "system" })),
        ("open the timer", "show-panel", json!({ "page": "timer" })),
        ("show my music", "show-panel", json!({ "page": "media" })),
        ("pin the notch", "show-panel", json!({ "action": "pin" })),
        ("पैनल बंद करो", "show-panel", json!({ "action": "close" })),
        (
            "spotify mute karo",
            "app-volume",
            json!({ "action": "mute", "app": "spotify" }),
        ),
        (
            "set Spotify volume to 30",
            "app-volume",
            json!({ "action": "set", "percent": 30, "app": "spotify" }),
        ),
        (
            "turn Chrome down",
            "app-volume",
            json!({ "action": "step", "direction": "down", "amount": 10, "app": "chrome" }),
        ),
        (
            "use the speakers",
            "audio-output",
            json!({ "action": "switch", "device": "speakers" }),
        ),
        ("स्पीकर बदलो", "audio-output", json!({ "action": "next" })),
        (
            "mic mute kar do",
            "quiet-toggle",
            json!({ "what": "mic", "on": false }),
        ),
        (
            "माइक की आवाज़ बढ़ाओ",
            "mic-volume",
            json!({ "action": "step", "direction": "up", "amount": 10 }),
        ),
        (
            "let my PC sleep again",
            "quiet-toggle",
            json!({ "what": "stay-awake", "on": false }),
        ),
        (
            "is night light on",
            "quiet-toggle",
            json!({ "what": "night-light", "action": "get" }),
        ),
        (
            "परेशान मत करो",
            "focus",
            json!({ "action": "start", "doNotDisturb": true }),
        ),
        ("कौन सा गाना है", "song", json!({ "action": "name" })),
        ("lyrics dikhao", "song", json!({ "action": "lyrics" })),
        (
            "skip to 1:30",
            "song",
            json!({ "action": "seek", "seconds": 90 }),
        ),
        (
            "टाइमर पॉज़ करो",
            "timer-control",
            json!({ "action": "pause" }),
        ),
        (
            "ek minute aur",
            "timer-control",
            json!({ "action": "add", "ms": 60_000 }),
        ),
        (
            "डाउनलोड कितना हुआ",
            "download-status",
            json!({ "action": "status" }),
        ),
        ("snip karo", "snip", json!({})),
    ] {
        let intent = panel::read(said);
        let read = intent.as_ref().map(|intent| (intent.id, &intent.slots));
        assert_eq!(read, Some((id, &slots)), "{said}");
    }
}

/// B2, the tools half: every button and page of the panel by voice in English, Hindi and Hinglish. Closing a program,
/// forced or not, is the close command's, which offers the force when the program stays.
#[test]
fn every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish() {
    let on = |what: &str| json!({ "what": what, "on": what != "mic" });
    let action = |action: &str| json!({ "action": action });
    let page = |page: &str| json!({ "page": page });
    let cases: Vec<([&str; 3], &str, Value)> = vec![
        (
            ["volume 40", "आवाज़ 50 करो", "volume 40 karo"],
            "volume",
            action("set"),
        ),
        (
            ["louder", "आवाज़ बढ़ाओ", "awaz badhao"],
            "volume",
            action("step"),
        ),
        (["mute", "मूट करो", "mute karo"], "volume", action("mute")),
        (
            [
                "brightness 70",
                "ब्राइटनेस 70 प्रतिशत करो",
                "brightness 50 percent kar do",
            ],
            "brightness",
            action("set"),
        ),
        (
            [
                "use the speakers",
                "स्पीकर बदलो",
                "headphones pe switch karo",
            ],
            "audio-output",
            json!({}),
        ),
        (
            ["turn up my mic", "माइक की आवाज़ बढ़ाओ", "mic ki awaaz badhao"],
            "mic-volume",
            action("step"),
        ),
        (
            ["mute my mic", "माइक बंद करो", "mic mute kar do"],
            "quiet-toggle",
            on("mic"),
        ),
        (
            [
                "set Spotify volume to 30",
                "स्पॉटिफ़ाई की आवाज़ कम करो",
                "chrome ki awaaz badhao",
            ],
            "app-volume",
            json!({}),
        ),
        (
            ["mute Spotify", "स्पॉटिफ़ाई म्यूट करो", "spotify mute karo"],
            "app-volume",
            json!({ "action": "mute", "app": "spotify" }),
        ),
        (
            [
                "turn on night light",
                "नाइट लाइट चालू करो",
                "night light on karo",
            ],
            "settings-pages",
            json!({ "nightLight": "on" }),
        ),
        (
            ["turn on do not disturb", "परेशान मत करो", "dnd on karo"],
            "focus",
            json!({ "doNotDisturb": true }),
        ),
        (
            [
                "keep my PC awake",
                "पीसी को जागते रखो",
                "laptop ko sone mat do",
            ],
            "quiet-toggle",
            on("stay-awake"),
        ),
        (["snip", "स्निप करो", "snip karo"], "snip", json!({})),
        (
            ["pause the music", "गाना रोको", "gaana roko"],
            "media",
            action("pause"),
        ),
        (
            ["next song", "अगला गाना", "next gaana"],
            "media",
            action("next"),
        ),
        (
            ["previous song", "पिछला गाना", "previous gaana please"],
            "media",
            action("previous"),
        ),
        (
            [
                "skip to 1:30",
                "गाना 1:30 पर ले जाओ",
                "gaane ko 1:30 pe le jao",
            ],
            "song",
            action("seek"),
        ),
        (
            [
                "go to the middle of the song",
                "गाना बीच से चलाओ",
                "gaana beech se bajao",
            ],
            "song",
            action("seek"),
        ),
        (
            [
                "play this song again",
                "गाना शुरू से चलाओ",
                "gaana shuru se bajao",
            ],
            "song",
            action("restart"),
        ),
        (
            ["show the player", "प्लेयर दिखाओ", "music player dikhao"],
            "song",
            action("player"),
        ),
        (
            ["force close Chrome", "क्रोम बंद", "chrome band karo"],
            "close-app",
            json!({ "query": "chrome" }),
        ),
        (
            [
                "switch to Chrome",
                "क्रोम पर स्विच करो",
                "chrome pe switch karo",
            ],
            "window-control",
            action("switch"),
        ),
        (
            ["open task manager", "टास्क मैनेजर खोलो", "task manager kholo"],
            "open-app",
            json!({}),
        ),
        (
            [
                "set a timer for 5 minutes",
                "5 मिनट का टाइमर",
                "5 minute ka timer lagao",
            ],
            "timer",
            action("start"),
        ),
        (
            ["pause the timer", "टाइमर पॉज़ करो", "timer pause karo"],
            "timer-control",
            action("pause"),
        ),
        (
            ["reset the timer", "टाइमर रीसेट करो", "timer reset karo"],
            "timer-control",
            action("reset"),
        ),
        (
            ["add a minute", "एक मिनट और", "ek minute aur"],
            "timer-control",
            json!({ "action": "add", "ms": 60_000 }),
        ),
        (
            [
                "show my download",
                "डाउनलोड वाली फ़ाइल दिखाओ",
                "download wali file dikhao",
            ],
            "download-status",
            action("show"),
        ),
        (
            [
                "set my weather city to Pune",
                "weather city pune set karo",
                "mausam ka shehar pune karo",
            ],
            "weather-city",
            json!({ "city": "pune" }),
        ),
        (
            [
                "open notch settings",
                "नॉच की सेटिंग खोलो",
                "notch ki settings kholo",
            ],
            "show-panel",
            action("settings"),
        ),
        (
            [
                "pin Claude in the pill",
                "क्लॉड को पिल में पिन करो",
                "codex pill mein pin karo",
            ],
            "agent-pin",
            json!({ "on": true }),
        ),
        (
            ["show my home panel", "होम दिखाओ", "home page kholo"],
            "show-panel",
            page("home"),
        ),
        (
            ["show my controls", "कंट्रोल दिखाओ", "controls kholo"],
            "show-panel",
            page("controls"),
        ),
        (
            ["show my music", "म्यूज़िक दिखाओ", "gaana dikhao"],
            "show-panel",
            page("media"),
        ),
        (
            ["show system monitor", "सिस्टम खोलो", "system monitor dikhao"],
            "show-panel",
            page("system"),
        ),
        (
            ["open the timer", "टाइमर खोलो", "timer kholo"],
            "show-panel",
            page("timer"),
        ),
        (
            [
                "show ai agents page",
                "एआई एजेंट पेज दिखाओ",
                "ai agents page dikhao",
            ],
            "show-panel",
            page("agents"),
        ),
        (
            ["close the panel", "पैनल बंद करो", "notch band karo"],
            "show-panel",
            action("close"),
        ),
        (
            ["pin the notch", "नॉच पिन करो", "notch pin karo"],
            "show-panel",
            action("pin"),
        ),
    ];
    let mut unread = Vec::new();
    for (said, id, slots) in &cases {
        for said in said {
            let read = natural::understand_naturally(said, &context()).0;
            let fits = read.as_ref().is_some_and(|read| {
                read.id == *id
                    && slots.as_object().is_some_and(|slots| {
                        slots
                            .iter()
                            .all(|(key, value)| read.slots.get(key) == Some(value))
                    })
            });
            if !fits {
                let read = read.map(|read| format!("{} {}", read.id, read.slots));
                unread.push(format!("{said}: {read:?}, not {id} {slots}"));
            }
        }
    }
    assert!(unread.is_empty(), "{unread:#?}");
    // Past the test harness, for the Windows CI's report of the checklist rows.
    #[allow(clippy::explicit_write)]
    {
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stdout(),
            "\nnotch seen B2 (tools half): every button and page of the panel by voice in English, Hindi and Hinglish"
        );
    }
}

#[test]
fn what_other_commands_read_is_left_to_them() {
    for said in [
        "volume 40",
        "mujhe mute karo",
        "awaaz band karo",
        "volume thoda kam karo",
        "cpu usage",
        "RAM kitni use ho rahi hai",
        "show my downloads",
        "show my timers",
        "stop the timer",
        "timer roko",
        "timer chalu karo",
        "close Chrome",
        "mute the music",
        "gaana roko",
        "snip the screen",
    ] {
        assert!(panel::read(said).is_none(), "{said}");
    }
}

#[test]
fn no_command_that_the_app_reads_is_taken_but_open_timer() {
    let app: Value = serde_json::from_str(include_str!("../generated/command-cases.json")).unwrap();
    let hindi: Value = serde_json::from_str(include_str!("../generated/hindi-cases.json")).unwrap();
    let cases = app["cases"].as_array().unwrap().iter();
    let unchanged = hindi["unchanged"].as_object().unwrap().values();
    let sentences = cases
        .map(|case| &case[0])
        .chain(unchanged.flat_map(|list| list.as_array().unwrap()))
        .filter_map(Value::as_str)
        .chain(
            ["changed", "heard"]
                .into_iter()
                .flat_map(|key| hindi[key].as_object().unwrap().keys())
                .map(String::as_str),
        );
    let taken: Vec<&str> = sentences
        .filter(|&said| said != "open timer" && panel::read(said).is_some())
        .filter(|said| commands::understand(said, &context()).0.is_some())
        .collect();
    assert!(taken.is_empty(), "{taken:?}");
}

#[test]
fn a_named_timer_is_said_in_either_order() {
    for (said, label, ms) in [
        ("10 minute tea timer", "Tea", 600_000.0),
        ("a 5 minute egg timer", "Egg", 300_000.0),
    ] {
        let intent = natural::understand_naturally(said, &context()).0.unwrap();
        assert_eq!(intent.id, "timer", "{said}");
        assert_eq!(intent.slots["label"], label);
        assert_eq!(intent.slots["durationMs"].as_f64(), Some(ms));
    }
}

#[derive(Default)]
struct Pc {
    log: RefCell<Vec<String>>,
    apps: Vec<AppSound>,
    outputs: Vec<Device>,
    media: Option<Media>,
    programs: Vec<Program>,
    downloads: Vec<Download>,
    /// Night light can't be switched here.
    no_night_light: bool,
    locked: bool,
    /// Settings > Notch.
    notch: Value,
}

impl Pc {
    fn note(&self, what: impl Into<String>) {
        self.log.borrow_mut().push(what.into());
    }

    fn done(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

fn share(level: f32) -> i32 {
    (level * 100.0).round() as i32
}

impl Platform for Pc {
    fn open_url(&self, _: &str) -> bool {
        false
    }
    fn volume(&self) -> Result<Volume, SystemError> {
        Ok(Volume {
            percent: 40,
            muted: false,
        })
    }
    fn set_volume(&self, _: u8) -> Result<Volume, SystemError> {
        self.volume()
    }
    fn adjust_volume(&self, _: i16) -> Result<Volume, SystemError> {
        self.volume()
    }
    fn set_muted(&self, _: bool) -> Result<Volume, SystemError> {
        self.volume()
    }
    fn brightness(&self) -> Result<Option<u8>, SystemError> {
        Ok(None)
    }
    fn set_brightness(&self, percent: u8) -> Result<u8, SystemError> {
        Ok(percent)
    }
    fn battery(&self) -> Result<Battery, SystemError> {
        Err(SystemError::new(ErrorKind::Unsupported, "no"))
    }
    fn lock(&self) -> Result<(), SystemError> {
        Ok(())
    }
    fn open_settings_page(&self, page: SettingsPage) -> Result<(), SystemError> {
        self.note(format!("settings {page:?}"));
        Ok(())
    }
    fn reveal_found(&self, path: &Path) -> bool {
        self.note(format!("reveal {}", path.display()));
        true
    }
    fn sensors(&self) -> Result<Sensors, SystemError> {
        Ok(Sensors {
            gpu: Some(Gpu {
                temp_c: 61.6,
                load: 0.4,
                watts: 120.0,
                ..Gpu::default()
            }),
            net_down: 1_500_000,
            net_up: 250_000,
            ..Sensors::default()
        })
    }
    fn busiest_programs(&self) -> Result<Vec<Program>, SystemError> {
        Ok(self.programs.clone())
    }
    fn downloads(&self) -> Result<Vec<Download>, SystemError> {
        Ok(self.downloads.clone())
    }
    fn app_sounds(&self) -> Result<Vec<AppSound>, SystemError> {
        Ok(self.apps.clone())
    }
    fn set_app_volume(&self, pid: u32, level: f32) -> Result<(), SystemError> {
        self.note(format!("app {pid} volume {}", share(level)));
        Ok(())
    }
    fn set_app_level(&self, pid: u32, level: f32) -> Result<(), SystemError> {
        self.note(format!("app {pid} level {}", share(level)));
        Ok(())
    }
    fn set_app_muted(&self, pid: u32, muted: bool) -> Result<(), SystemError> {
        self.note(format!("app {pid} muted {muted}"));
        Ok(())
    }
    fn audio_outputs(&self) -> Result<Vec<Device>, SystemError> {
        Ok(self.outputs.clone())
    }
    fn set_audio_output(&self, id: &str) -> Result<(), SystemError> {
        self.note(format!("output {id}"));
        Ok(())
    }
    fn mic(&self) -> Result<Mic, SystemError> {
        Ok(Mic {
            name: "Microphone".into(),
            sound: Level {
                level: 0.6,
                muted: true,
            },
            peak: 0.0,
        })
    }
    fn set_mic_volume(&self, level: f32) -> Result<(), SystemError> {
        self.note(format!("mic {}", share(level)));
        Ok(())
    }
    fn set_mic_level(&self, level: f32) -> Result<(), SystemError> {
        self.note(format!("mic level {}", share(level)));
        Ok(())
    }
    fn set_mic_muted(&self, muted: bool) -> Result<(), SystemError> {
        self.note(format!("mic muted {muted}"));
        Ok(())
    }
    fn media(&self) -> Result<Option<Media>, SystemError> {
        Ok(self.media.clone())
    }
    fn seek_media(&self, to: f32) -> Result<(), SystemError> {
        self.note(format!("seek {}", share(to)));
        Ok(())
    }
    fn set_stay_awake(&self, on: bool) -> Result<(), SystemError> {
        self.note(format!("awake {on}"));
        Ok(())
    }
    fn night_light(&self) -> Result<Option<bool>, SystemError> {
        if self.no_night_light {
            return Err(SystemError::new(ErrorKind::Unsupported, "no"));
        }
        Ok(Some(false))
    }
    fn set_night_light(&self, on: bool) -> Result<(), SystemError> {
        self.note(format!("night light {on}"));
        Ok(())
    }
    fn do_not_disturb(&self) -> Result<bool, SystemError> {
        Ok(false)
    }
    fn set_do_not_disturb(&self, on: bool) -> Result<(), SystemError> {
        self.note(format!("quiet {on}"));
        Ok(())
    }
    fn set_pick(&self, pick: Pick, on: bool) -> bool {
        self.note(format!("pick {} {on}", pick.name()));
        true
    }
    fn pin_agent(&self, agent: &str) -> bool {
        self.note(format!("agent {agent}"));
        // No file of this PC tells of Gemini.
        agent != "gemini"
    }
    /// Open-Meteo's geocoder, which knows Pune only.
    fn get_json(&self, url: &str, _timeout_ms: u64) -> Result<Value, FetchError> {
        let results = if url.contains("name=pune&") {
            json!([{ "name": "Pune", "latitude": 18.52, "longitude": 73.85 }])
        } else {
            json!([])
        };
        Ok(json!({ "results": results }))
    }
    fn set_weather_city(&self, city: &str) -> bool {
        self.note(format!("city {city}"));
        true
    }
    fn open_panel_settings(&self) -> bool {
        self.note("settings");
        true
    }
}

fn pc() -> Pc {
    let app = |pid, name: &str, muted| AppSound {
        pid,
        name: name.into(),
        sound: Level { level: 0.5, muted },
        active: true,
    };
    let output = |id: &str, name: &str, current| Device {
        id: id.into(),
        name: name.into(),
        current,
    };
    let program = |name: &str, cpu, memory| Program {
        name: name.into(),
        cpu,
        memory,
        ..Program::default()
    };
    Pc {
        apps: vec![app(7, "Spotify", false), app(9, "Chrome", true)],
        outputs: vec![
            output("a", "Speakers (Realtek(R) Audio)", true),
            output("b", "Headphones (PRO X 2)", false),
        ],
        media: Some(Media {
            playing: true,
            title: "Tum Hi Ho".into(),
            artist: "Arijit Singh".into(),
            app: "Spotify".into(),
            duration_secs: 180.0,
            can_seek: true,
            ..Media::default()
        }),
        programs: vec![
            program("Chrome", 0.3, 2 << 30),
            program("Code", 0.1, 3 << 30),
        ],
        downloads: vec![Download {
            name: "movie.mp4".into(),
            bytes: 120 << 20,
            speed: 2 << 20,
            path: PathBuf::from("movie.mp4.crdownload"),
        }],
        ..Pc::default()
    }
}

/// A PC with nothing of the panel.
struct Bare;

impl Platform for Bare {
    fn open_url(&self, _: &str) -> bool {
        false
    }
    fn volume(&self) -> Result<Volume, SystemError> {
        Err(SystemError::new(ErrorKind::Unsupported, "no"))
    }
    fn set_volume(&self, _: u8) -> Result<Volume, SystemError> {
        self.volume()
    }
    fn adjust_volume(&self, _: i16) -> Result<Volume, SystemError> {
        self.volume()
    }
    fn set_muted(&self, _: bool) -> Result<Volume, SystemError> {
        self.volume()
    }
    fn brightness(&self) -> Result<Option<u8>, SystemError> {
        Ok(None)
    }
    fn set_brightness(&self, percent: u8) -> Result<u8, SystemError> {
        Ok(percent)
    }
    fn battery(&self) -> Result<Battery, SystemError> {
        Err(SystemError::new(ErrorKind::Unsupported, "no"))
    }
    fn lock(&self) -> Result<(), SystemError> {
        Ok(())
    }
}

#[derive(Default)]
struct Held(Option<Vec<u8>>);

impl Keep for Held {
    fn load(&mut self) -> Stored {
        self.0.clone().map_or(Stored::Absent, Stored::File)
    }
    fn save(&mut self, file: &[u8]) -> bool {
        self.0 = Some(file.to_vec());
        true
    }
    fn set_aside(&mut self) -> bool {
        self.0 = None;
        true
    }
}

/// What the app keeps from one request to the next.
struct Session {
    stops: Stops,
    confirms: Mutex<Confirmations>,
    turns: Mutex<Vec<Turn>>,
    notes: Mutex<NoteBook>,
    timers: Mutex<TimerBook>,
    routines: Mutex<Routines>,
    recent: Mutex<Recent>,
    memory: Mutex<Memory>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            stops: Stops::default(),
            confirms: Mutex::default(),
            turns: Mutex::default(),
            notes: Mutex::default(),
            timers: Mutex::default(),
            routines: Mutex::default(),
            recent: Mutex::default(),
            memory: Mutex::new(Memory::new(Box::new(Held::default()))),
        }
    }
}

fn ask_of(
    platform: &dyn Platform,
    locked: bool,
    settings: &Value,
    session: &Session,
    text: &str,
) -> Value {
    let ids = Cell::new(0);
    let (weather, history) = (
        Mutex::new(WeatherCache::default()),
        Mutex::new(HistoryBook::default()),
    );
    let last_answer = Mutex::default();
    let ticket = session.stops.request();
    let machine = Machine {
        now: NOW,
        zone: &Utc,
        zone_name: "UTC",
        platform,
        new_id: &|| {
            ids.set(ids.get() + 1);
            ids.get().to_string()
        },
        weather: &weather,
        timers: &session.timers,
        notes: &session.notes,
        history: &history,
        keeps_history: &|| false,
        turns: &session.turns,
        last_answer: &last_answer,
        recent: &session.recent,
        memory: &session.memory,
        private_now: &|| false,
        save: &|| true,
        read_only_now: &|| locked,
        confirms: &session.confirms,
        focus: &Mutex::default(),
        routines: &session.routines,
        ticket: &ticket,
        workspaces: &Mutex::default(),
        switch_on: &|_: &str| true,
        clipboard: &Mutex::default(),
        settings_now: &|| Value::Null,
        journal: &Mutex::default(),
    };
    submit(
        &json!({ "text": text, "source": "text" }),
        settings,
        &machine,
    )
    .unwrap()
}

fn ask(pc: &Pc, session: &Session, text: &str) -> Value {
    let settings = json!({ "notch": pc.notch });
    ask_of(pc, pc.locked, &settings, session, text)
}

fn title(answer: &Value) -> &str {
    answer["cards"][0]["title"].as_str().unwrap_or_default()
}

#[test]
fn figures_and_busy_programs_are_answered_and_stay_on_this_pc() {
    let (mut pc, session) = (pc(), Session::default());
    // Windows' own is never named as the app to close, however much it uses.
    pc.programs.push(Program {
        name: "Windows graphics".into(),
        memory: 8 << 30,
        protected: true,
        ..Program::default()
    });
    assert_eq!(title(&ask(&pc, &session, "how hot is my GPU")), "GPU 62°C");
    // The card tells no memory: no VRAM is made up.
    let card = ask(&pc, &session, "my GPU stats");
    assert_eq!(title(&card), "GPU 40% · 62°C");
    assert_eq!(card["cards"][0]["detail"], "120 W");
    let network = ask(&pc, &session, "what's my network speed");
    assert_eq!(title(&network), "↓ 12 Mb/s · ↑ 2 Mb/s");
    let busiest = ask(&pc, &session, "which app is using the most memory");
    assert_eq!(title(&busiest), "Code · 3 GB");
    assert_eq!(busiest["cards"][0]["actions"][0]["text"], "close Code");
    let exchanges = session.recent.lock().unwrap().exchanges();
    assert!(exchanges.iter().all(|exchange| exchange.keeps_here));
    assert!(pc.done().is_empty());
}

#[test]
fn one_program_is_muted_and_turned_down_on_its_own() {
    let (pc, session) = (pc(), Session::default());
    assert_eq!(title(&ask(&pc, &session, "mute Spotify")), "Spotify muted");
    // Chrome is muted: turning it down leaves it so, setting it a level does not.
    assert_eq!(
        title(&ask(&pc, &session, "turn Chrome down")),
        "Chrome muted"
    );
    assert_eq!(
        title(&ask(&pc, &session, "set Chrome volume to 30")),
        "Chrome 30%"
    );
    assert_eq!(
        pc.done(),
        ["app 7 muted true", "app 9 level 40", "app 9 volume 30",]
    );
}

#[test]
fn the_sound_moves_to_another_output() {
    let (pc, session) = (pc(), Session::default());
    assert_eq!(
        title(&ask(&pc, &session, "next audio device")),
        "Sound on Headphones (PRO X 2)"
    );
    assert_eq!(
        title(&ask(&pc, &session, "use the speakers")),
        "Already on Speakers (Realtek(R) Audio)"
    );
    assert_eq!(pc.done(), ["output b"]);
}

#[test]
fn the_microphone_stays_muted_when_it_is_turned_down() {
    let (pc, session) = (pc(), Session::default());
    assert_eq!(title(&ask(&pc, &session, "turn down the mic")), "Mic muted");
    assert_eq!(
        title(&ask(&pc, &session, "set mic volume to 70")),
        "Mic 70%"
    );
    assert_eq!(title(&ask(&pc, &session, "is my mic muted")), "Mic muted");
    // Never unmuted on the way down.
    assert_eq!(pc.done(), ["mic level 50", "mic 70"]);
}

#[test]
fn the_switches_are_set_and_told() {
    let (pc, session) = (pc(), Session::default());
    assert_eq!(
        title(&ask(&pc, &session, "keep my PC awake")),
        "Staying awake"
    );
    assert_eq!(
        title(&ask(&pc, &session, "is night light on")),
        "Night light off"
    );
    assert_eq!(
        title(&ask(&pc, &session, "turn on night light")),
        "Night light on"
    );
    assert_eq!(title(&ask(&pc, &session, "don't disturb")), "Notch quiet");
    assert_eq!(pc.done(), ["awake true", "night light true", "quiet true"]);

    // Where night light has no switch, its settings are opened.
    let pc = Pc {
        no_night_light: true,
        ..Pc::default()
    };
    ask(&pc, &session, "night light on karo");
    assert_eq!(pc.done(), ["settings Display"]);
}

#[test]
fn the_song_is_named_and_moved_in() {
    let (pc, session) = (pc(), Session::default());
    assert_eq!(title(&ask(&pc, &session, "what song is this")), "Tum Hi Ho");
    let moved = ask(&pc, &session, "skip to 1:30");
    assert_eq!(title(&moved), "At 1:30");
    // Nothing is said over the song.
    assert!(moved.get("speech").is_none());
    assert_eq!(
        title(&ask(&pc, &session, "skip to 4:00")),
        "The song is only 3:00"
    );
    assert_eq!(pc.done(), ["seek 50"]);
}

#[test]
fn downloads_are_told_and_shown() {
    let (pc, session) = (pc(), Session::default());
    let status = ask(&pc, &session, "file download ho gayi kya");
    assert_eq!(title(&status), "movie.mp4 · 120 MB");
    assert_eq!(status["cards"][0]["detail"], "2 MB/s");
    assert_eq!(ask(&pc, &session, "show the download")["closeNow"], true);
    assert_eq!(pc.done(), ["reveal movie.mp4.crdownload"]);
}

#[test]
fn the_panels_timer_buttons_work_by_voice() {
    let (pc, session) = (pc(), Session::default());
    let left = || {
        let mut book = session.timers.lock().unwrap();
        let running = book.list(NOW);
        let paused = book.paused();
        let records = running.into_iter().chain(paused);
        records
            .map(|record| {
                (
                    record.label.clone(),
                    record.paused_ms.is_some(),
                    record.left_ms(NOW),
                )
            })
            .collect::<Vec<_>>()
    };
    let tea = |paused, ms| [("Tea".to_string(), paused, ms)];
    ask(&pc, &session, "10 minute tea timer");
    ask(&pc, &session, "pause the timer");
    assert_eq!(left(), tea(true, 600_000.0));
    ask(&pc, &session, "add a minute");
    assert_eq!(left(), tea(true, 660_000.0));
    ask(&pc, &session, "timer resume karo");
    assert_eq!(left(), tea(false, 660_000.0));
    ask(&pc, &session, "reset the timer");
    assert!(left().is_empty());
    assert_eq!(
        title(&ask(&pc, &session, "pause the timer")),
        "No timer running"
    );
}

#[test]
fn read_only_mode_lets_the_panel_be_asked_not_changed() {
    let pc = Pc {
        locked: true,
        ..pc()
    };
    let session = Session::default();
    for said in ["mute Spotify", "next audio device", "pause the timer"] {
        assert_eq!(title(&ask(&pc, &session, said)), "Read-only mode is on");
    }
    assert_eq!(title(&ask(&pc, &session, "how hot is my GPU")), "GPU 62°C");
    assert!(pc.done().is_empty());
    // The pill's picks are the person's settings, as a click on the notch changes them.
    assert_eq!(
        title(&ask(&pc, &session, "show RAM in the pill")),
        "RAM in the pill"
    );
}

#[test]
fn where_the_panel_is_not_there_it_is_said() {
    let session = Session::default();
    let bare = |text: &str| ask_of(&Bare, false, &json!({}), &session, text);
    assert_eq!(title(&bare("show system monitor")), "No panel here");
    assert_eq!(
        title(&bare("mute Spotify")),
        "I couldn't change the volume of Spotify"
    );
    assert_eq!(
        title(&bare("show RAM in the pill")),
        "Couldn't change the pill"
    );
}

#[test]
fn the_weather_city_and_the_notch_settings_are_set_by_voice() {
    let session = Session::default();
    let pc = Pc::default();
    let saved = ask(&pc, &session, "set my weather city to Pune");
    assert_eq!(title(&saved), "Weather city: Pune", "{saved}");
    let unknown = ask(&pc, &session, "set my weather city to Qwzzx");
    assert_eq!(title(&unknown), "City not found", "{unknown}");
    let opened = ask(&pc, &session, "open notch settings");
    assert_eq!(title(&opened), "Notch settings", "{opened}");
    assert_eq!(pc.done(), ["city Pune", "settings"]);
}

#[test]
fn the_pill_and_its_agent_are_asked_by_voice() {
    let pick = |name: &str, on: bool| ("pill-pick", json!({ "pick": name, "on": on }));
    let agent = |name: &str, on: bool| ("agent-pin", json!({ "agent": name, "on": on }));
    for (said, (id, slots)) in [
        ("show RAM in the pill", pick("ram", true)),
        ("add the weather to the notch", pick("weather", true)),
        (
            "remove the network speed from the pill",
            pick("network", false),
        ),
        ("show the date next to the clock", pick("date", true)),
        ("take the GPU temperature off the pill", pick("gpu", false)),
        ("pill mein battery dikhao", pick("battery", true)),
        ("pill me cpu usage add karo", pick("cpu-load", true)),
        ("mausam pill mein dikhao", pick("weather", true)),
        ("pill se date hatao", pick("date", false)),
        ("पिल से तारीख हटाओ", pick("date", false)),
        ("नॉच में मौसम जोड़ो", pick("weather", true)),
        ("पिल में बैटरी दिखाओ", pick("battery", true)),
        ("pin Claude in the pill", agent("claude", true)),
        ("pin the codex agent", agent("codex", true)),
        ("pill mein Codex pin karo", agent("codex", true)),
        ("क्लॉड को पिल में पिन करो", agent("claude", true)),
        ("unpin the agent", agent("", false)),
        ("एजेंट अनपिन करो", agent("", false)),
        ("unpin Claude", agent("claude", false)),
        ("remove codex from the pill", agent("codex", false)),
    ] {
        let intent = panel::read(said);
        let read = intent.as_ref().map(|intent| (intent.id, &intent.slots));
        assert_eq!(read, Some((id, &slots)), "{said}");
    }
    // Every pick by the name that the picker gives it, which the full pill's buttons say.
    for name in [
        "gpu", "cpu", "gpu-load", "cpu-load", "ram", "vram", "watts", "network", "weather", "date",
        "battery", "ai-usage",
    ] {
        let (offered, _) = pill::offered(Pick::named(name).unwrap());
        for (said, on) in [
            (format!("add {offered} to the pill"), true),
            (format!("remove {offered} from the pill"), false),
        ] {
            let read = panel::read(&said).map(|intent| (intent.id, intent.slots));
            assert_eq!(read, Some(pick(name, on)), "{said}");
        }
    }
    // Pill is a place, and other pins are not the pill's.
    for said in [
        "show weather in pill",
        "weather in the pill",
        "take the pill",
        "pin this window",
        "unpin",
        "unpin clipboard item 4",
        "show my battery",
    ] {
        assert!(panel::read(said).is_none(), "{said}");
    }
}

#[test]
fn the_pill_keeps_four_picks_and_says_so() {
    let session = Session::default();
    let full = Pc {
        notch: json!({ "picks": ["gpu", "cpu", "weather", "date"] }),
        ..pc()
    };
    let answer = ask(&full, &session, "show RAM in the pill");
    assert_eq!(title(&answer), "The pill is full");
    assert_eq!(
        answer["cards"][0]["actions"][0]["text"],
        "remove GPU temperature from the pill"
    );
    for (said, answered) in [
        ("add the date to the notch", "Date is in the pill already"),
        (
            "remove the network speed from the pill",
            "Network isn't in the pill",
        ),
        ("pill se date hatao", "Date off the pill"),
    ] {
        assert_eq!(title(&ask(&full, &session, said)), answered);
    }
    assert_eq!(full.done(), ["pick date false"]);
    // The picks of a new install, on a PC without a battery.
    let new = pc();
    assert_eq!(
        title(&ask(&new, &session, "pill mein battery dikhao")),
        "No battery here"
    );
    assert_eq!(
        title(&ask(&new, &session, "show RAM in the pill")),
        "RAM in the pill"
    );
    assert_eq!(new.done(), ["pick ram true"]);
}

#[test]
fn an_ai_agent_is_pinned_and_unpinned() {
    let session = Session::default();
    let pc = Pc {
        notch: json!({ "picks": ["gpu", "cpu", "weather", "battery"] }),
        ..Pc::default()
    };
    let pinned = ask(&pc, &session, "pin Claude in the pill");
    assert_eq!(title(&pinned), "Claude pinned");
    assert_eq!(
        pinned["cards"][0]["detail"],
        "It took Battery's place in the pill."
    );
    for (said, answered) in [
        ("pill mein Gemini pin karo", "Couldn't pin Gemini"),
        ("unpin the agent", "No agent is pinned"),
    ] {
        assert_eq!(title(&ask(&pc, &session, said)), answered);
    }
    assert_eq!(pc.done(), ["agent claude", "agent gemini"]);
    let pc = Pc {
        notch: json!({ "picks": ["ai-usage"], "aiAgent": "Claude" }),
        ..Pc::default()
    };
    for (said, answered) in [
        ("pin Claude in the pill", "Claude is pinned already"),
        ("unpin codex", "Codex isn't pinned"),
        ("unpin Claude", "Agent unpinned"),
    ] {
        assert_eq!(title(&ask(&pc, &session, said)), answered);
    }
    assert_eq!(pc.done(), ["agent "]);
}

#[test]
fn an_agent_is_found_by_its_name_or_its_models() {
    let agent = |name: &str, group: &str| Agent {
        name: name.into(),
        group: group.into(),
        windows: Vec::new(),
        provider: String::new(),
        read: 0,
    };
    let agents = [agent("Antigravity", "Claude + GPT"), agent("Claude", "")];
    let found = |said| limits::key_named(&agents, said);
    assert_eq!(found("claude").as_deref(), Some("Claude"));
    assert_eq!(found("gpt").as_deref(), Some("Antigravity · Claude + GPT"));
    assert_eq!(found("codex"), None);
}

fn tool(name: &str, args: Value) -> Option<(&'static str, Value)> {
    tools::intent(name, &args, &context()).map(|intent| (intent.id, intent.slots))
}

#[test]
fn a_model_reaches_the_panel_by_its_tools() {
    for (name, args, id, slots) in [
        (
            "pc_stats",
            json!({ "what": "busiest_memory" }),
            "pc-stats",
            json!({ "stat": "busiest-memory" }),
        ),
        (
            "show_panel",
            json!({ "page": "unpin" }),
            "show-panel",
            json!({ "action": "unpin" }),
        ),
        (
            "audio_output",
            json!({ "device": "Headphones" }),
            "audio-output",
            json!({ "action": "switch", "device": "headphones" }),
        ),
        (
            "quiet_toggle",
            json!({ "what": "do_not_disturb", "on": "off" }),
            "quiet-toggle",
            json!({ "what": "do-not-disturb", "on": false }),
        ),
        (
            "timer_control",
            json!({ "action": "add", "seconds": 90 }),
            "timer-control",
            json!({ "action": "add", "ms": 90_000 }),
        ),
        (
            "media",
            json!({ "action": "lyrics" }),
            "song",
            json!({ "action": "lyrics" }),
        ),
        ("screenshot", json!({}), "screenshot", json!({})),
    ] {
        assert_eq!(tool(name, args), Some((id, slots)), "{name}");
    }
    // The PC's own sound is the volume tool's.
    let system = json!({ "app": "system", "action": "mute" });
    assert_eq!(tool("app_volume", system), None);
}

#[test]
fn a_models_small_steps_run_and_those_that_may_be_heard_ask() {
    let settings = json!({ "guardian": { "autonomy": "ask-risky" } });
    let intent = |name: &str, args: Value| tools::intent(name, &args, &context()).expect(name);
    for (name, args, expected) in [
        (
            "app_volume",
            json!({ "app": "Spotify", "action": "mute" }),
            Say::Run,
        ),
        ("audio_output", json!({ "device": "next" }), Say::Run),
        ("timer_control", json!({ "action": "pause" }), Say::Run),
        (
            "app_volume",
            json!({ "app": "mic", "action": "down" }),
            Say::Run,
        ),
        (
            "app_volume",
            json!({ "app": "mic", "action": "up" }),
            Say::Ask,
        ),
        (
            "app_volume",
            json!({ "app": "microphone", "action": "unmute" }),
            Say::Ask,
        ),
        (
            "quiet_toggle",
            json!({ "what": "microphone", "on": false }),
            Say::Run,
        ),
        ("quiet_toggle", json!({ "what": "night_light" }), Say::Run),
        ("screenshot", json!({ "region": true }), Say::Ask),
        ("pc_stats", json!({ "what": "downloads" }), Say::Run),
    ] {
        let step = intent(name, args);
        assert_eq!(
            guard::say(&settings, &step, &[]),
            expected,
            "{:?}",
            step.slots
        );
    }
    let denied = json!({ "guardian": { "autonomy": "ask-risky", "screenAccess": "deny" } });
    let snip = intent("screenshot", json!({ "region": true }));
    assert_eq!(guard::say(&denied, &snip, &[]), Say::Refuse);
    let louder = intent(
        "app_volume",
        json!({ "app": "mic", "action": "set", "level": 60 }),
    );
    assert_eq!(
        guard::describe(&louder, |_| String::new()),
        "set the microphone to 60%, unmuting it"
    );
}
