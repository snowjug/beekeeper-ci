//! The weather answers, from canned Open-Meteo and location replies.

use std::cell::RefCell;
use std::sync::Mutex;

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
    asked: RefCell<Vec<String>>,
    offline: bool,
    /// The day of the forecast that comes without its values (0 today, 1 tomorrow).
    gap: Option<usize>,
    /// "Stop" comes while a place is looked up.
    stop: Option<Stops>,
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
        self.asked.borrow_mut().push(url.to_string());
        if url.starts_with("https://geocoding-api.open-meteo.com")
            && let Some(stops) = &self.stop
        {
            stops.stop();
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
        files_on: false,
        files_denied: false,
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
    act(&Machine {
        now: NOW,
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
        ticket: &Stops::default().request(),
    });
}

#[test]
fn the_forecast_of_words_still_being_said_is_read_early_only_where_nothing_new_is_told() {
    let web = Web::default();
    let cache = Mutex::default();
    let settings = |mode: &str, city: &str| json!({ "general": { "weatherLocation": { "mode": mode, "city": city } } });
    let early = |words: &str, settings: &Value| {
        with_machine(&web, &cache, |machine| prepare(words, settings, machine));
        web.asked.borrow().len()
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
    assert_eq!(web.asked.borrow().len(), read);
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
    let asked = web.asked.borrow().len();
    ask(&web, &cache, json!({ "day": 0, "question": "general" }));
    assert_eq!(web.asked.borrow().len(), asked);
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
