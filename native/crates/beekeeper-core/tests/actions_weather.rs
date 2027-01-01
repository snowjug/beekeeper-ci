//! The weather answers, from canned Open-Meteo and location replies.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use beekeeper_core::actions::{
    Battery, FetchError, Machine, NoteBook, Outcome, Platform, Run, Stops, SystemError, TimerBook,
    TimerKind, Volume, WeatherCache, answer, prepare, submit,
};
use beekeeper_core::commands::{Context, Intent, normalize::normalize};
use beekeeper_core::memory::{Keep, Memory, Stored};
use chrono::Utc;
use serde_json::{Value, json};

/// Monday 15 June 2026, 10:30 UTC.
const NOW: i64 = 1_781_519_400_000;

#[derive(Default)]
struct Web {
    asked: Mutex<Vec<String>>,
    offline: bool,
    /// The day of the forecast that comes without its values (0 today, 1 tomorrow).
    gap: Option<usize>,
    /// "Stop" comes while a place is looked up.
    stop: Option<Stops>,
    /// "Stop" comes while the forecast is fetched.
    stop_at_forecast: Option<Stops>,
    /// The geocoding of Pune waits until it is let go.
    hold: Option<Hold>,
}

/// Says that it began, then waits to be let go (or for the sender to be dropped).
struct Hold {
    began: Sender<()>,
    release: Mutex<Receiver<()>>,
}

fn forecast() -> Value {
    let dates: Vec<String> = (15..22).map(|day| format!("2026-06-{day}")).collect();
    json!({
        "utc_offset_seconds": 7200,
        "current": {
            "temperature_2m": 18.5, "apparent_temperature": -0.4, "relative_humidity_2m": 60,
            "weather_code": 2, "is_day": 1, "wind_speed_10m": 11.2
        },
        "daily": {
            "time": dates,
            "weather_code": [1, 63, 3, 3, 3, 3, 3],
            "temperature_2m_max": [21.4, 17.5, 20, 20, 20, 20, 20],
            "temperature_2m_min": [12, 11, 12, 12, 12, 12, 12],
            "precipitation_probability_max": [10, 80, 0, 0, 0, 0, 0]
        }
    })
}

impl Platform for Web {
    fn open_url(&self, _: &str) -> bool {
        true
    }
    fn get_json(&self, url: &str, _: u64) -> Result<Value, FetchError> {
        self.asked.lock().unwrap().push(url.to_string());
        if url.starts_with("https://geocoding-api.open-meteo.com")
            && let Some(stops) = &self.stop
        {
            stops.stop();
        }
        if url.starts_with("https://api.open-meteo.com")
            && let Some(stops) = &self.stop_at_forecast
        {
            stops.stop();
        }
        if url.contains("name=Pune")
            && let Some(hold) = &self.hold
        {
            let _ = hold.began.send(());
            let _ = hold.release.lock().unwrap().recv();
        }
        if self.offline {
            return Err(FetchError::Network);
        }
        Ok(match url {
            _ if url
                .starts_with("https://geocoding-api.open-meteo.com/v1/search?name=atlantis") =>
            {
                json!({})
            }
            _ if url.starts_with("https://geocoding-api.open-meteo.com") => json!({ "results": [{
                "name": "Paris", "latitude": 48.85341, "longitude": 2.3488, "country": "France",
                "country_code": "FR", "admin1": "Île-de-France"
            }] }),
            "https://ipwho.is/" => json!({ "success": false }),
            "https://get.geojs.io/v1/ip/geo.json" => json!({
                "city": "Pune", "country": "India", "latitude": "18.52", "longitude": "73.86"
            }),
            _ if self.gap.is_some() => {
                let mut reply = forecast();
                reply["daily"]["temperature_2m_max"][self.gap.unwrap_or_default()] = Value::Null;
                reply
            }
            _ => forecast(),
        })
    }
    fn volume(&self) -> Result<Volume, SystemError> {
        unreachable!()
    }
    fn set_volume(&self, _: u8) -> Result<Volume, SystemError> {
        unreachable!()
    }
    fn adjust_volume(&self, _: i16) -> Result<Volume, SystemError> {
        unreachable!()
    }
    fn set_muted(&self, _: bool) -> Result<Volume, SystemError> {
        unreachable!()
    }
    fn brightness(&self) -> Result<Option<u8>, SystemError> {
        unreachable!()
    }
    fn set_brightness(&self, _: u8) -> Result<u8, SystemError> {
        unreachable!()
    }
    fn battery(&self) -> Result<Battery, SystemError> {
        unreachable!()
    }
    fn lock(&self) -> Result<(), SystemError> {
        unreachable!()
    }
}

fn ask(web: &Web, cache: &Mutex<WeatherCache>, slots: Value) -> Outcome {
    ask_about(
        "weather",
        web,
        cache,
        &Mutex::default(),
        &Mutex::default(),
        slots,
    )
}

fn ask_about(
    id: &'static str,
    web: &Web,
    cache: &Mutex<WeatherCache>,
    timers: &Mutex<TimerBook>,
    notes: &Mutex<NoteBook>,
    slots: Value,
) -> Outcome {
    let context = Context {
        now: NOW,
        zone: &Utc,
        heard: false,
        turns: &[],
    };
    let intent = Intent {
        id,
        score: 1.0,
        slots,
        input: normalize(id),
    };
    let general = json!({ "units": "metric", "weatherLocation": { "mode": "auto", "city": "" } });
    let run = Run {
        context: &context,
        zone_name: "UTC",
        read_only: &|| true,
        local_only: false,
        model_here: false,
        cover_captures: None,
        platform: web,
        notch: &Value::Null,
        new_id: &|| "1".to_string(),
        general: &general,
        weather: cache,
        timers,
        notes,
        confirms: &Mutex::default(),
        ticket: &Stops::default().request(),
        last_answer: None,
        recent: &Mutex::default(),
        conversation: 0,
        memory: &Mutex::default(),
        memory_on: false,
        arrange_on: false,
        tools: &Value::Null,
        focus: &Mutex::default(),
        routines: &Mutex::default(),
        files_on: false,
        files_denied: false,
        workspaces: &Mutex::default(),
        history: &Mutex::default(),
        private_now: &|| false,
        switch_on: &|_: &str| true,
        clipboard: &Mutex::default(),
        settings_now: &|| Value::Null,
        journal: &Mutex::default(),
    };
    answer(id, Some(&intent), &run)
}

/// A memory that keeps nothing.
struct NoMemory;

impl Keep for NoMemory {
    fn load(&mut self) -> Stored {
        Stored::Absent
    }
    fn save(&mut self, _: &[u8]) -> bool {
        true
    }
    fn set_aside(&mut self) -> bool {
        true
    }
}

/// Runs `act` with the app as it is, its forecasts kept in `cache`.
fn with_machine(web: &Web, cache: &Mutex<WeatherCache>, act: impl FnOnce(&Machine)) {
    with_machine_at(web, cache, NOW, &Stops::default(), act);
}

/// `with_machine` at `now`; `stops` ends what runs.
fn with_machine_at(
    web: &Web,
    cache: &Mutex<WeatherCache>,
    now: i64,
    stops: &Stops,
    act: impl FnOnce(&Machine),
) {
    act(&Machine {
        now,
        zone: &Utc,
        zone_name: "UTC",
        platform: web,
        new_id: &|| "1".to_string(),
        weather: cache,
        timers: &Mutex::default(),
        notes: &Mutex::default(),
        history: &Mutex::default(),
        keeps_history: &|| false,
        turns: &Mutex::default(),
        last_answer: &Mutex::default(),
        recent: &Mutex::default(),
        memory: &Mutex::new(Memory::new(Box::new(NoMemory))),
        private_now: &|| false,
        save: &|| true,
        read_only_now: &|| false,
        confirms: &Mutex::default(),
        focus: &Mutex::default(),
        routines: &Mutex::default(),
        ticket: &stops.confirmed(),
        workspaces: &Mutex::default(),
        switch_on: &|_: &str| true,
        clipboard: &Mutex::default(),
        settings_now: &|| Value::Null,
        journal: &Mutex::default(),
    });
}

#[test]
fn the_forecast_of_words_still_being_said_is_read_early_only_where_nothing_new_is_told() {
    let web = Web::default();
    let cache = Mutex::default();
    let settings = |mode: &str, city: &str| json!({ "general": { "weatherLocation": { "mode": mode, "city": city } } });
    let early = |words: &str, settings: &Value| {
        with_machine(&web, &cache, |machine| prepare(words, settings, machine));
        web.asked.lock().unwrap().len()
    };
    // Where the PC is is not asked of its address before the words end, nor a place that may still grow.
    assert_eq!(early("what's the weather", &settings("auto", "")), 0);
    assert_eq!(
        early("what's the weather in new", &settings("manual", "Pune")),
        0
    );
    assert_eq!(early("open notepad", &settings("manual", "Pune")), 0);
    let read = early("what's the weather", &settings("manual", "Pune"));
    assert!(read > 0);
    // What was read serves the words once they end.
    with_machine(&web, &cache, |machine| {
        let said = json!({ "text": "what's the weather today", "source": "voice" });
        submit(&said, &settings("manual", "Pune"), machine).unwrap();
    });
    assert_eq!(web.asked.lock().unwrap().len(), read);
}

#[test]
fn a_forecast_that_comes_after_a_stop_is_neither_shown_nor_said() {
    let stops = Stops::default();
    let web = Web {
        stop_at_forecast: Some(stops.clone()),
        ..Web::default()
    };
    let settings =
        json!({ "general": { "weatherLocation": { "mode": "manual", "city": "Paris" } } });
    for words in ["what's the weather", "good morning"] {
        with_machine_at(&web, &Mutex::default(), NOW, &stops, |machine| {
            let said = json!({ "text": words, "source": "voice" });
            let answer = submit(&said, &settings, machine).unwrap();
            assert_eq!(answer["cards"], json!([]), "{words}: {answer}");
            assert_eq!(answer["speech"], Value::Null, "{words}");
        });
    }
}

/// How many requests were made by the time `words` were got ready for, at `now`.
fn early_at(web: &Web, cache: &Mutex<WeatherCache>, now: i64, settings: &Value) -> usize {
    with_machine_at(web, cache, now, &Stops::default(), |machine| {
        prepare("what's the weather", settings, machine);
    });
    web.asked.lock().unwrap().len()
}

fn city(mode: &str, city: &str) -> Value {
    json!({ "general": { "weatherLocation": { "mode": mode, "city": city } } })
}

#[test]
fn an_address_found_six_hours_ago_is_not_asked_again_early() {
    let web = Web::default();
    let cache = Mutex::default();
    ask(&web, &cache, json!({ "day": 0, "question": "general" }));
    let found = web.asked.lock().unwrap().len();
    let six_hours = NOW + 6 * 3_600_000;
    assert_eq!(early_at(&web, &cache, six_hours, &city("auto", "")), found);
    // Within the six hours the forecast alone is read again, once it is stale.
    let an_hour = NOW + 3_600_000;
    assert_eq!(
        early_at(&web, &cache, an_hour, &city("auto", "")),
        found + 1
    );
}

#[test]
fn a_stop_ends_what_is_read_early_and_a_stopped_lookup_says_nothing() {
    let stops = Stops::default();
    let web = Web {
        stop: Some(stops.clone()),
        ..Web::default()
    };
    let cache = Mutex::default();
    with_machine_at(&web, &cache, NOW, &stops, |machine| {
        prepare("what's the weather", &city("manual", "Pune"), machine);
    });
    // The city was being looked up when the stop came: no forecast is asked for after it.
    assert_eq!(web.asked.lock().unwrap().len(), 1);
    with_machine_at(&web, &cache, NOW, &stops, |machine| {
        let said = json!({ "text": "weather in paris", "source": "voice" });
        let answer = submit(&said, &city("manual", "Pune"), machine).unwrap();
        assert_eq!(answer["cards"], json!([]), "{answer}");
        assert!(answer["speech"].is_null(), "{answer}");
    });
}

#[test]
fn what_is_read_early_serves_its_request_and_keeps_no_other_waiting() {
    let (began_sender, began) = channel();
    let (release, released) = channel();
    let web = Web {
        hold: Some(Hold {
            began: began_sender,
            release: Mutex::new(released),
        }),
        ..Web::default()
    };
    let cache = Mutex::default();
    let pune = city("manual", "Pune");
    let (done, answered) = channel();
    std::thread::scope(|scope| {
        scope.spawn(|| early_at(&web, &cache, NOW, &pune));
        began.recv_timeout(Duration::from_secs(10)).unwrap();
        scope.spawn(|| {
            with_machine(&web, &cache, |machine| {
                let said = json!({ "text": "what's the weather", "source": "voice" });
                submit(&said, &pune, machine).unwrap();
            });
        });
        scope.spawn(|| {
            let london = json!({ "place": "london", "day": 0, "question": "general" });
            ask(&web, &cache, london);
            done.send(()).unwrap();
        });
        let answered = answered.recv_timeout(Duration::from_secs(10)).is_ok();
        release.send(()).unwrap();
        drop(release);
        assert!(answered, "London waited for Pune");
    });
    // Pune was looked up once, for the early fetch and the request that followed it.
    let asked = web.asked.lock().unwrap();
    let pune = asked.iter().filter(|url| url.contains("name=Pune")).count();
    assert_eq!(pune, 1, "{asked:?}");
}

#[test]
fn the_briefing_says_the_day_the_weather_what_is_due_today_and_the_notes() {
    let timers = Mutex::new(TimerBook::default());
    {
        let mut book = timers.lock().unwrap();
        let in_an_hour = (NOW + 3_600_000) as f64;
        book.schedule("r".into(), TimerKind::Reminder, in_an_hour, "call mom", NOW);
        let tomorrow = (NOW + 86_400_000) as f64;
        book.schedule("a".into(), TimerKind::Alarm, tomorrow, "", NOW);
    }
    let notes = Mutex::new(NoteBook::default());
    notes.lock().unwrap().add("n".into(), "buy milk", NOW);
    let cache = Mutex::default();
    let briefing = ask_about(
        "briefing",
        &Web::default(),
        &cache,
        &timers,
        &notes,
        json!({}),
    );
    assert_eq!(
        briefing.cards[0]["markdown"],
        "**Monday, June 15**\n\n**Pune** — 19°C, partly cloudy (high 21°, low 12°)\n\n\
         **Today** — 1 reminder or timer\n- call mom at 11:30 AM\n\n**Notes** — 1 saved note"
    );
    assert_eq!(
        briefing.speech.as_deref(),
        Some(
            "Good morning! It's Monday, June 15. In Pune it's 19 degrees and partly cloudy, with a high of 21. \
             You have 1 reminder or timer today: call mom at 11:30 AM. You have 1 saved note. Have a great day!"
        )
    );
    // Offline and with nothing kept, it still says the day.
    let offline = Web {
        offline: true,
        ..Web::default()
    };
    let clear = ask_about(
        "briefing",
        &offline,
        &Mutex::default(),
        &Mutex::default(),
        &Mutex::default(),
        json!({}),
    );
    assert_eq!(
        clear.speech.as_deref(),
        Some("Good morning! It's Monday, June 15. Your day looks clear. Have a great day!")
    );
}

#[test]
fn the_briefing_takes_no_other_days_forecast_and_calls_no_unread_day_clear() {
    // Today came without its values: tomorrow's are not said for it.
    let gap = Web {
        gap: Some(0),
        ..Web::default()
    };
    let briefing = ask_about(
        "briefing",
        &gap,
        &Mutex::default(),
        &Mutex::default(),
        &Mutex::default(),
        json!({}),
    );
    let speech = briefing.speech.unwrap();
    assert!(speech.contains("it's 19 degrees"), "{speech}");
    assert!(!speech.contains("high of"), "{speech}");

    let offline = Web {
        offline: true,
        ..Web::default()
    };
    let unread = ask_about(
        "briefing",
        &offline,
        &Mutex::default(),
        &Mutex::new(TimerBook::unreadable()),
        &Mutex::default(),
        json!({}),
    );
    let speech = unread.speech.unwrap();
    assert!(!speech.contains("looks clear"), "{speech}");
    assert!(speech.contains("couldn't read your timers"), "{speech}");
}

#[test]
fn a_named_place_and_a_question_about_rain() {
    let web = Web::default();
    let cache = Mutex::new(WeatherCache::default());
    let rain = ask(
        &web,
        &cache,
        json!({ "place": "paris", "day": 1, "question": "rain" }),
    );
    let card = &rain.cards[0];
    assert_eq!(card["place"], "Paris, France");
    assert_eq!(card["verdict"], "Yes — rain is likely tomorrow (80%)");
    assert_eq!(
        rain.speech.as_deref(),
        Some("Yes: an 80 percent chance of rain tomorrow in Paris.")
    );
    let labels: Vec<&str> = (0..3)
        .filter_map(|i| card["days"][i]["label"].as_str())
        .collect();
    assert_eq!(labels, ["Today", "Tomorrow", "Wed"]);
    assert_eq!(card["current"]["feelsLike"], 0);
    assert_eq!(card["days"][1]["tempMax"], 18);
    assert_eq!(
        rain.context,
        Some(json!({ "place": "Paris, France", "focusDay": 1, "focusDate": "2026-06-16" }))
    );
}

#[test]
fn where_this_pc_is_asked_once_and_the_answer_is_kept() {
    let web = Web::default();
    let cache = Mutex::new(WeatherCache::default());
    let here = ask(&web, &cache, json!({ "day": 0, "question": "general" }));
    assert_eq!(here.cards[0]["place"], "Pune, India");
    assert_eq!(
        here.speech.as_deref(),
        Some("It's 19 degrees and partly cloudy in Pune.")
    );
    let asked = web.asked.lock().unwrap().len();
    ask(&web, &cache, json!({ "day": 0, "question": "general" }));
    assert_eq!(web.asked.lock().unwrap().len(), asked);
}

#[test]
fn a_day_without_values_is_not_another_days() {
    let web = Web {
        gap: Some(1),
        ..Web::default()
    };
    let cache = Mutex::new(WeatherCache::default());
    let tomorrow = ask(&web, &cache, json!({ "day": 1, "question": "general" }));
    assert_ne!(tomorrow.cards[0]["kind"], "weather", "{:?}", tomorrow.cards);
    let after = ask(&web, &cache, json!({ "day": 2, "question": "rain" }));
    assert_eq!(after.context.unwrap()["focusDate"], "2026-06-17");
    assert_eq!(
        after.speech.as_deref(),
        Some("No, rain isn't expected on Wednesday in Pune.")
    );
    // Without today, tomorrow is first in the list: it is still tomorrow, not what it is like now.
    let web = Web {
        gap: Some(0),
        ..Web::default()
    };
    let slots = json!({ "day": 1, "question": "temperature" });
    let tomorrow = ask(&web, &Mutex::default(), slots);
    assert_eq!(
        tomorrow.speech.as_deref(),
        Some("Tomorrow in Pune, the high is 18 and the low is 11.")
    );
}

#[test]
fn what_cannot_be_looked_up_is_said() {
    let cache = Mutex::new(WeatherCache::default());
    let unknown = ask(
        &Web::default(),
        &cache,
        json!({ "place": "atlantis", "day": 0, "question": "general" }),
    );
    assert_eq!(
        unknown.cards[0]["title"],
        "I couldn't find a place called Atlantis"
    );
    let offline = Web {
        offline: true,
        ..Web::default()
    };
    let unreachable = ask(&offline, &cache, json!({ "day": 0, "question": "general" }));
    // Offline, no provider says where this PC is.
    assert_eq!(
        unreachable.cards[0]["title"],
        "I couldn't work out where you are"
    );
    let named = ask(
        &offline,
        &cache,
        json!({ "place": "paris", "day": 0, "question": "general" }),
    );
    assert_eq!(
        named.cards[0]["title"],
        "I couldn't reach the weather service"
    );
}
