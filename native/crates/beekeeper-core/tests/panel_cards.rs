use beekeeper_core::panel::cards::{
    History, Weather, WeatherNow, cards, drive_text, heat, hour_label, memory_text, share_text,
    speed_text,
};
use beekeeper_core::panel::{Card, Disk, Gpu, Pick, Sensors, tint};
use chrono::NaiveDate;

fn sensors() -> Sensors {
    Sensors {
        cpu_load: 0.45,
        cpu_temp_c: Some(62.0),
        ram_used: 8_482_560_410,
        ram_total: 16 << 30,
        gpu: Some(Gpu {
            name: "RTX 4070".into(),
            temp_c: 52.0,
            load: 0.34,
            watts: 120.4,
            vram_used: 3 << 30,
            vram_total: 12 << 30,
        }),
        gpu_asleep: false,
        net_down: 1_500_000,
        net_up: 150_000,
        battery: Some((15, false)),
    }
}

fn weather() -> WeatherNow {
    WeatherNow {
        temp_c: 8.0,
        low_c: 4.0,
        high_c: 12.0,
        code: 61,
        is_day: true,
        stale: false,
    }
}

fn sunday() -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 1, 3).unwrap()
}

fn shown(picks: &[Pick], sensors: &Sensors, fahrenheit: bool) -> Vec<Card> {
    let history = History::default();
    let weather = Some(weather());
    cards(
        picks,
        sensors,
        &history,
        weather.as_ref(),
        sunday(),
        fahrenheit,
    )
}

fn texts(cards: &[Card]) -> Vec<(&str, &str, &str)> {
    cards
        .iter()
        .map(|card| (card.value.as_str(), card.unit, card.detail.as_str()))
        .collect()
}

#[test]
fn a_chips_temperature_and_load_make_one_card_that_the_first_pick_leads() {
    let picks = [Pick::CpuTemp, Pick::CpuLoad, Pick::GpuLoad, Pick::GpuTemp];
    let cards = shown(&picks, &sensors(), false);
    assert_eq!(
        cards.iter().map(|card| card.pick).collect::<Vec<_>>(),
        [Pick::CpuTemp, Pick::GpuLoad]
    );
    assert_eq!(
        texts(&cards),
        [("62°", "", "Usage 45%"), ("34%", "", "52°")]
    );
    // The graphics card also says its watts, unless they have a card of their own.
    assert_eq!(cards[1].extra, " · 120 W");
    let cards = shown(&[Pick::GpuTemp, Pick::GpuWatts], &sensors(), false);
    assert_eq!(cards[0].extra, "");
}

#[test]
fn each_pick_is_written_as_its_card_shows_it() {
    let picks = [Pick::Ram, Pick::Vram, Pick::GpuWatts, Pick::Network];
    assert_eq!(
        texts(&shown(&picks, &sensors(), false)),
        [
            ("49%", "", "7.9 of 16 GB"),
            ("25%", "", "3.0 of 12 GB"),
            ("120", "W", "RTX 4070"),
            ("12", "Mb/s", "↑ 1.2 Mb/s"),
        ]
    );
    let cards = shown(
        &[Pick::Weather, Pick::Date, Pick::Battery],
        &sensors(),
        false,
    );
    assert_eq!(
        texts(&cards),
        [
            ("8°", "", "Rain"),
            ("3", "", "Sun · Jan"),
            ("15%", "", "On battery"),
        ]
    );
    let weather = &cards[0];
    assert_eq!(weather.sky.map(|(icon, _)| icon), Some("cloud-rain"));
    assert_eq!(weather.range, Some(("4°".into(), "12°".into())));
    assert_eq!(weather.bar, Some(0.5));
    let battery = &cards[2];
    assert_eq!((battery.icon, battery.tint), ("battery-low", tint::ORANGE));
}

#[test]
fn fahrenheit_is_shown_in_every_temperature() {
    let picks = [Pick::CpuTemp, Pick::GpuLoad, Pick::Weather];
    let cards = shown(&picks, &sensors(), true);
    assert_eq!(
        texts(&cards),
        [
            ("144°", "", "Usage 45%"),
            ("34%", "", "126°"),
            ("46°", "", "Rain"),
        ]
    );
    assert_eq!(cards[2].range, Some(("39°".into(), "54°".into())));
}

#[test]
fn what_cannot_be_read_is_left_out_and_a_cpu_without_temperature_shows_its_load() {
    let bare = Sensors {
        cpu_load: 0.12,
        ..Sensors::default()
    };
    let picks = [
        Pick::GpuTemp,
        Pick::Vram,
        Pick::GpuWatts,
        Pick::Ram,
        Pick::Battery,
        Pick::AiUsage,
        Pick::CpuTemp,
    ];
    assert_eq!(
        texts(&shown(&picks, &bare, false)),
        [("12%", "", "CPU load")]
    );
}

#[test]
fn weather_that_is_missing_says_why_and_old_weather_says_so() {
    let card = |weather: Weather| {
        let history = History::default();
        let picks = [Pick::Weather];
        cards(&picks, &sensors(), &history, weather, sunday(), false).remove(0)
    };
    let no_city = card(Weather::NoCity);
    assert_eq!(
        (no_city.detail.as_str(), no_city.ask_city),
        ("Choose\na city", true)
    );
    let unread = card(Weather::Unknown);
    assert_eq!(
        (unread.detail.as_str(), unread.ask_city),
        ("No\nweather", false)
    );
    let old = WeatherNow {
        stale: true,
        ..weather()
    };
    let old = card(Weather::Known(&old));
    assert_eq!(old.detail, "Rain · old");
    assert_eq!(old.tint, tint::GREY);
    assert_eq!(old.sky.map(|(_, colour)| colour), Some(tint::GREY));
}

#[test]
fn warnings_come_from_temperature_load_and_a_low_battery() {
    let mut busy = sensors();
    busy.cpu_load = 0.95;
    busy.cpu_temp_c = Some(89.0);
    busy.gpu.as_mut().unwrap().temp_c = 85.0;
    let picks = [Pick::CpuTemp, Pick::GpuTemp, Pick::Battery];
    let hot: Vec<bool> = shown(&picks, &busy, false)
        .iter()
        .map(|card| card.hot)
        .collect();
    assert_eq!(hot, [false, true, true]);
    // The load's own card warns by the load, and a battery that charges does not warn.
    busy.battery = Some((15, true));
    let cards = shown(&[Pick::CpuLoad, Pick::Battery], &busy, false);
    let seen: Vec<(bool, [u8; 3])> = cards.iter().map(|card| (card.hot, card.tint)).collect();
    assert_eq!(seen, [(true, tint::ORANGE), (false, tint::GREEN)]);
}

#[test]
fn graphs_keep_the_last_samples_and_grow_their_top_with_them() {
    let mut history = History::default();
    let mut sample = sensors();
    for i in 0..40 {
        sample.cpu_load = i as f32 / 100.0;
        // 16 Mb/s in the last sample, above the network graph's usual top of 8.
        sample.net_down = if i == 39 { 2_000_000 } else { 1_000_000 };
        sample.net_up = 0;
        history.push(&sample);
    }
    let picks = [Pick::CpuLoad, Pick::Network];
    let cards = cards(&picks, &sample, &history, None, sunday(), false);
    let (cpu, network) = (&cards[0].graph, &cards[1].graph);
    assert_eq!(cpu.len(), History::SAMPLES);
    assert_eq!((cpu[0], cpu[31]), (0.08, 0.39));
    assert_eq!(network[30..], [0.5, 1.0]);
    assert_eq!(history.network_graph()[30..], [0.5, 1.0]);
}

#[test]
fn the_header_shows_both_temperatures_or_what_stands_in_for_them() {
    let written = |sensors: &Sensors| heat(sensors, false).map(|heat| heat.value);
    assert_eq!(written(&sensors()), ["52°", "62°"]);
    let bare = Sensors {
        cpu_load: 0.45,
        ..Sensors::default()
    };
    assert_eq!(written(&bare), ["--", "45%"]);
    assert_eq!(heat(&bare, false)[0].tint, tint::GREY);
    // A laptop's card that sleeps is not woken: it says so instead.
    let asleep = Sensors {
        gpu_asleep: true,
        ..bare
    };
    assert_eq!(written(&asleep), ["off", "45%"]);
    let card = shown(&[Pick::GpuTemp], &asleep, false).remove(0);
    assert_eq!(
        (card.value.as_str(), card.detail.as_str()),
        ("off", "Asleep to save battery")
    );
    // Processors run hotter than graphics cards.
    assert_eq!(tint::cpu(92), tint::gpu(84));
}

#[test]
fn the_system_page_writes_shares_memory_speed_and_free_space() {
    assert_eq!([share_text(0.0454), share_text(0.0996)], ["4.5%", "10%"]);
    assert_eq!(
        [memory_text(640 << 20), memory_text(1536 << 20)],
        ["640 MB", "1.5 GB"]
    );
    assert_eq!(
        [speed_text(1_537_500), speed_text(12_500_000)],
        ["12.3 Mb", "100 Mb"]
    );
    let disk = Disk {
        name: "C:".into(),
        free: 412 << 30,
        total: 1000 << 30,
    };
    assert_eq!(drive_text(&disk), "C: 412 GB");
}

#[test]
fn forecast_hours_follow_the_clock() {
    assert_eq!(
        [
            hour_label(0, true),
            hour_label(14, true),
            hour_label(14, false)
        ],
        ["12 AM", "2 PM", "14:00"]
    );
}
