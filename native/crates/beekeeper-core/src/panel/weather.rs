// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The saved city's weather for the Home card and the forecast (`fetch_weather`, `leggi_meteo` of `monitors.rs`): asked
//! only for a city that the person saved, every quarter of an hour, and after a minute when it failed. Nothing asks
//! where this PC is.

use chrono::{Datelike, NaiveDate};
use serde_json::Value;

use super::cards::WeatherNow;
use super::{CityProblem, Day, Forecast, Hour};
use crate::actions::{encode_component, place_fits, split_place};

const REFRESH_MS: i64 = 15 * 60 * 1000;
const RETRY_MS: i64 = 60 * 1000;
/// Older than this is drawn as old.
const STALE_MS: i64 = 45 * 60 * 1000;
/// Two hours apart, from the next one.
const HOURS: usize = 8;
/// From tomorrow.
const DAYS: usize = 5;

#[derive(Debug, Clone, Default)]
struct Read {
    temp: f32,
    feels: f32,
    low: f32,
    high: f32,
    humidity: u8,
    wind_kmh: f32,
    code: u8,
    day: bool,
    /// Hour of the day, code, daylight, °C.
    hours: Vec<(u8, u8, bool, f32)>,
    /// Weekday from Sunday, code, low and high in °C.
    days: Vec<(u8, u8, f32, f32)>,
}

/// What was read for the saved city, kept between looks.
#[derive(Debug, Default)]
pub struct PanelWeather {
    city: String,
    /// Latitude, longitude and the name to show.
    place: Option<(f64, f64, String)>,
    read: Option<Read>,
    fetched: Option<i64>,
    failed: Option<i64>,
}

impl PanelWeather {
    /// Asks again when it is time: `city` is the saved one (None or empty: nothing is asked), `get` fetches a page's
    /// JSON. Blocks while it fetches. True when something that is shown changed.
    pub fn refresh(
        &mut self,
        city: Option<&str>,
        now: i64,
        get: &dyn Fn(&str) -> Option<Value>,
    ) -> bool {
        let city = city.map(str::trim).unwrap_or_default();
        if city != self.city {
            let shown = self.read.is_some();
            *self = PanelWeather {
                city: city.to_string(),
                ..PanelWeather::default()
            };
            if city.is_empty() {
                return shown;
            }
        }
        if self.city.is_empty() {
            return false;
        }
        let due = |at: Option<i64>, after: i64| at.is_none_or(|at| now - at >= after);
        if !due(self.fetched, REFRESH_MS) || !due(self.failed, RETRY_MS) {
            return false;
        }
        match self.fetch(get) {
            Some(read) => {
                self.read = Some(read);
                self.fetched = Some(now);
                self.failed = None;
                true
            }
            None => {
                self.failed = Some(now);
                false
            }
        }
    }

    fn fetch(&mut self, get: &dyn Fn(&str) -> Option<Value>) -> Option<Read> {
        if self.place.is_none() {
            self.place = Some(place_of(&get(&geocoding_url(&self.city))?, &self.city)?);
        }
        let (latitude, longitude, _) = self.place.as_ref()?;
        let url = format!(
            "https://api.open-meteo.com/v1/forecast?latitude={latitude:.4}&longitude={longitude:.4}&current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m&hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=6"
        );
        read(&get(&url)?)
    }

    /// For the Home card and the pill.
    pub fn now_weather(&self) -> Option<WeatherNow> {
        self.read.as_ref().map(|read| WeatherNow {
            temp_c: read.temp,
            low_c: read.low,
            high_c: read.high,
            code: read.code,
            is_day: read.day,
            // It could not be renewed for as long as makes the forecast old.
            stale: self
                .failed
                .zip(self.fetched)
                .is_some_and(|(failed, fetched)| failed - fetched >= STALE_MS),
        })
    }

    /// For the forecast, in the person's unit.
    pub fn forecast(&self, fahrenheit: bool, now: i64) -> Option<Forecast> {
        let read = self.read.as_ref()?;
        let degrees = |celsius: f32| {
            let shown = if fahrenheit {
                celsius * 1.8 + 32.0
            } else {
                celsius
            };
            shown.round() as i16
        };
        Some(Forecast {
            city: self.place.as_ref()?.2.clone(),
            temp: degrees(read.temp),
            feels_like: degrees(read.feels),
            low: degrees(read.low),
            high: degrees(read.high),
            humidity: read.humidity,
            wind_kmh: read.wind_kmh.round() as u16,
            code: read.code,
            day: read.day,
            hours: read
                .hours
                .iter()
                .map(|&(hour, code, day, temp)| Hour {
                    hour,
                    code,
                    day,
                    temp: degrees(temp),
                })
                .collect(),
            days: read
                .days
                .iter()
                .map(|&(weekday, code, low, high)| Day {
                    weekday,
                    code,
                    low: degrees(low),
                    high: degrees(high),
                })
                .collect(),
            stale: self.fetched.is_none_or(|at| now - at >= STALE_MS),
        })
    }
}

/// Whether Open-Meteo knows the city that the person typed, asked before it is saved.
pub fn lookup(city: &str, get: &dyn Fn(&str) -> Option<Value>) -> Result<(), CityProblem> {
    let city = city.trim();
    if split_place(city).0.chars().count() < 2 {
        return Err(CityProblem::NotFound);
    }
    let found = get(&geocoding_url(city)).ok_or(CityProblem::Offline)?;
    place_of(&found, city)
        .map(|_| ())
        .ok_or(CityProblem::NotFound)
}

fn geocoding_url(city: &str) -> String {
    let (name, qualifiers) = split_place(city);
    let count = if qualifiers.is_empty() { 1 } else { 10 };
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count={count}&language=en&format=json",
        encode_component(name)
    )
}

/// The first place that the search found where `city` says it is: latitude, longitude and its name.
fn place_of(found: &Value, city: &str) -> Option<(f64, f64, String)> {
    let (_, qualifiers) = split_place(city);
    let place = found.get("results")?.as_array()?.iter().find(|place| {
        let fields = ["admin1", "country", "country_code"].map(|key| place[key].as_str());
        place_fits(fields, &qualifiers)
    })?;
    Some((
        place.get("latitude")?.as_f64()?,
        place.get("longitude")?.as_f64()?,
        place.get("name")?.as_str()?.to_string(),
    ))
}

fn number(value: &Value) -> Option<f32> {
    value.as_f64().map(|number| number as f32)
}

fn code(value: &Value) -> Option<u8> {
    value.as_u64().and_then(|code| u8::try_from(code).ok())
}

fn weekday(date: &str) -> Option<u8> {
    let date = NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
    u8::try_from(date.weekday().num_days_from_sunday()).ok()
}

fn read(reply: &Value) -> Option<Read> {
    let current = reply.get("current")?;
    let daily = reply.get("daily")?;
    let temp = number(&current["temperature_2m"])?;
    let hourly = &reply["hourly"];
    // Every two hours from the next one.
    let hours = current["time"]
        .as_str()
        .and_then(|now| {
            let times = hourly["time"].as_array()?;
            times
                .iter()
                .position(|time| time.as_str().is_some_and(|time| time > now))
        })
        .map(|first| {
            (0..HOURS)
                .map_while(|step| {
                    let at = first + 2 * step;
                    Some((
                        hourly["time"][at].as_str()?.get(11..13)?.parse().ok()?,
                        code(&hourly["weather_code"][at])?,
                        hourly["is_day"][at].as_u64()? != 0,
                        number(&hourly["temperature_2m"][at])?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let days = (1..=DAYS)
        .map_while(|at| {
            Some((
                weekday(daily["time"][at].as_str()?)?,
                code(&daily["weather_code"][at])?,
                number(&daily["temperature_2m_min"][at])?,
                number(&daily["temperature_2m_max"][at])?,
            ))
        })
        .collect();
    Some(Read {
        temp,
        feels: number(&current["apparent_temperature"]).unwrap_or(temp),
        low: number(&daily["temperature_2m_min"][0])?,
        high: number(&daily["temperature_2m_max"][0])?,
        humidity: number(&current["relative_humidity_2m"])?.round() as u8,
        wind_kmh: number(&current["wind_speed_10m"])?,
        code: code(&current["weather_code"])?,
        day: current["is_day"].as_u64() != Some(0),
        hours,
        days,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use serde_json::json;

    use super::*;

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }

    fn reply() -> Value {
        let hours: Vec<String> = (0..48)
            .map(|i| format!("2026-12-{:02}T{:02}:00", 30 + i / 24, i % 24))
            .collect();
        json!({
            "current": { "time": "2026-12-30T09:15", "temperature_2m": 4.4, "relative_humidity_2m": 80,
                "wind_speed_10m": 7.0, "weather_code": 45, "is_day": 1 },
            "hourly": { "time": hours, "temperature_2m": (0..48).collect::<Vec<_>>(),
                "weather_code": vec![3; 48], "is_day": vec![1; 48] },
            "daily": { "time": ["2026-12-30", "2026-12-31", "2027-01-01"], "weather_code": [45, 61, 0],
                "temperature_2m_min": [1.0, 2.0, -3.4], "temperature_2m_max": [5.0, 6.0, 7.0] },
        })
    }

    #[test]
    fn the_saved_city_is_read_every_quarter_hour_and_retried_after_a_minute() {
        let asked = RefCell::new(Vec::new());
        let get = |url: &str| {
            asked.borrow_mut().push(url.to_string());
            if url.contains("geocoding") {
                Some(
                    json!({ "results": [{ "name": "Rome", "latitude": 41.9, "longitude": 12.5 }] }),
                )
            } else {
                Some(reply())
            }
        };
        let mut weather = PanelWeather::default();
        assert!(!weather.refresh(None, 0, &get) && !weather.refresh(Some(" "), 0, &get));
        assert!(asked.borrow().is_empty());
        assert!(weather.refresh(Some("rome"), 0, &get));
        let shown = weather.forecast(false, 0).unwrap();
        assert_eq!(
            (shown.city.as_str(), shown.temp, shown.low, shown.high),
            ("Rome", 4, 1, 5)
        );
        assert_eq!(shown.hours.len(), HOURS);
        assert_eq!(
            (
                shown.hours[0].hour,
                shown.hours[0].temp,
                shown.hours[7].hour
            ),
            (10, 10, 0)
        );
        // Wednesday the 30th: tomorrow is Thursday, then Friday.
        assert_eq!(
            shown.days.iter().map(|day| day.weekday).collect::<Vec<_>>(),
            [4, 5]
        );
        assert_eq!(weather.forecast(true, 0).unwrap().temp, 40);
        assert!(!shown.stale && weather.forecast(false, STALE_MS).unwrap().stale);

        assert!(!weather.refresh(Some("rome"), REFRESH_MS - 1, &get));
        let down = |_: &str| None;
        assert!(!weather.refresh(Some("rome"), REFRESH_MS, &down));
        assert!(!weather.refresh(Some("rome"), REFRESH_MS + RETRY_MS - 1, &get));
        assert!(weather.refresh(Some("rome"), REFRESH_MS + RETRY_MS, &get));
        // The city is looked up once.
        let geocodes = asked
            .borrow()
            .iter()
            .filter(|url| url.contains("geocoding"))
            .count();
        assert_eq!(geocodes, 1);
        // Another city is read at once, however fresh the last one.
        assert!(weather.refresh(Some("paris"), REFRESH_MS + RETRY_MS + 1, &get));
        // Taken away, it is forgotten.
        assert!(weather.refresh(None, REFRESH_MS + RETRY_MS, &get));
        assert!(weather.now_weather().is_none());
        assert_eq!(lookup("rome", &get), Ok(()));
        assert_eq!(lookup("rome", &down), Err(CityProblem::Offline));
        let none = |_: &str| Some(json!({}));
        assert_eq!(lookup("qqqq", &none), Err(CityProblem::NotFound));
        proven(
            "T104",
            "the saved city read every 15 min, retried after a minute, looked up once; °F; old data marked",
        );
    }

    #[test]
    fn a_region_or_country_tells_places_of_one_name_apart() {
        let found = json!({ "results": [
            { "name": "Hyderabad", "latitude": 17.4, "longitude": 78.5, "country": "India",
              "country_code": "IN", "admin1": "Telangana" },
            { "name": "Hyderabad", "latitude": 25.4, "longitude": 68.4, "country": "Pakistan",
              "country_code": "PK", "admin1": "Sindh" },
        ] });
        let place = |city| place_of(&found, city).map(|(latitude, ..)| latitude);
        assert_eq!(place("Hyderabad"), Some(17.4));
        assert_eq!(place("Hyderabad, Pakistan"), Some(25.4));
        assert_eq!(place("hyderabad, sindh, pk"), Some(25.4));
        assert_eq!(place("Hyderabad, France"), None);
        assert!(geocoding_url("Hyderabad, Pakistan").contains("name=Hyderabad&count=10&"));
        assert!(geocoding_url("New York").contains("name=New%20York&count=1&"));
        proven("T105", "a region or country tells cities of one name apart");
    }
}
