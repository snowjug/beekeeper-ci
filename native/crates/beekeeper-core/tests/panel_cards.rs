use beekeeper_core::panel::cards::{History, WeatherNow, cards};
use beekeeper_core::panel::{Card, Gpu, Pick, Sensors};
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
    }
}

fn shown(picks: &[Pick], sensors: &Sensors, fahrenheit: bool) -> Vec<Card> {
    let sunday = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
    cards(
        picks,
        sensors,
        &History::default(),
        Some(&weather()),
        sunday,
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
            ("8°", "", "Rain · 4° / 12°"),
            ("3", "", "Sun · Jan"),
            ("15%", "", "On battery"),
        ]
    );
    assert_eq!(cards[0].bar, Some(0.5));
}

#[test]
fn fahrenheit_is_shown_in_every_temperature() {
    let picks = [Pick::CpuTemp, Pick::GpuLoad, Pick::Weather];
    assert_eq!(
        texts(&shown(&picks, &sensors(), true)),
        [
            ("144°", "", "Usage 45%"),
            ("34%", "", "126°"),
            ("46°", "", "Rain · 39° / 54°"),
        ]
    );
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
    let picks = [Pick::CpuLoad, Pick::Battery];
    let hot: Vec<bool> = shown(&picks, &busy, false)
        .iter()
        .map(|card| card.hot)
        .collect();
    assert_eq!(hot, [true, false]);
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
    let today = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
    let picks = [Pick::CpuLoad, Pick::Network];
    let cards = cards(&picks, &sample, &history, None, today, false);
    let (cpu, network) = (&cards[0].graph, &cards[1].graph);
    assert_eq!(cpu.len(), History::SAMPLES);
    assert_eq!((cpu[0], cpu[31]), (0.08, 0.39));
    assert_eq!(network[30..], [0.5, 1.0]);
}
