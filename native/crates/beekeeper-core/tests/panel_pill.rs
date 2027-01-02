use beekeeper_core::panel::cards::WeatherNow;
use beekeeper_core::panel::limits::{AgentUsage, UsageWindow};
use beekeeper_core::panel::pill::{Glyph, MAX_PICKS, Piece, pill, saved, tidy, toggle};
use beekeeper_core::panel::{Gpu, Pick, Sensors, tint};
use chrono::NaiveDate;

/// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
#[allow(clippy::explicit_write)]
fn proven(rows: &str, what: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
}

/// What the pieces say, as `voci.rs` writes them out in its tests.
fn written(groups: &[Vec<Piece>]) -> String {
    groups
        .iter()
        .flatten()
        .map(|piece| match &piece.glyph {
            Glyph::Icon(name) => format!("{name};"),
            Glyph::Text(text) => format!("{text};"),
            Glyph::Ring { outer, inner, .. } => {
                let inner =
                    inner.map_or(String::new(), |inner| format!("/{}", rounded(inner.fill)));
                format!("ring {}{inner};", rounded(outer.fill))
            }
        })
        .collect()
}

fn rounded(fill: f32) -> f32 {
    (fill * 100.0).round() / 100.0
}

fn sensors() -> Sensors {
    Sensors {
        cpu_load: 0.12,
        cpu_temp_c: Some(56.0),
        ram_used: 44,
        ram_total: 100,
        gpu: Some(Gpu {
            temp_c: 52.0,
            load: 0.34,
            ..Gpu::default()
        }),
        net_down: 1_500_000,
        net_up: 150_000,
        ..Sensors::default()
    }
}

fn sunday() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 27).unwrap()
}

fn shown(picks: &[Pick], sensors: &Sensors) -> String {
    written(&pill(picks, sensors, None, &[], sunday(), false))
}

#[test]
fn the_ai_pick_names_its_agents_when_there_are_two_and_tints_a_spent_one() {
    let window = |used: f32| UsageWindow {
        label: "5 hours".to_string(),
        fill: 1.0 - used,
        used,
        number: format!("{}%", ((1.0 - used) * 100.0).round()),
        resets: String::new(),
    };
    let agent = |name: &str, used: f32, shown: bool| AgentUsage {
        name: name.to_string(),
        group: String::new(),
        key: name.to_string(),
        shown,
        left: true,
        windows: vec![window(used), window(0.5)],
        counting: 0,
    };
    let picks = [Pick::Ram, Pick::AiUsage];
    let groups =
        |agents: &[AgentUsage]| written(&pill(&picks, &sensors(), None, agents, sunday(), false));
    assert_eq!(groups(&[]), "RAM;44%;");
    let one = [agent("Claude", 0.25, true), agent("Codex", 0.5, false)];
    assert_eq!(groups(&one), "RAM;44%;ring 0.75/0.5;75%;");
    let two = [agent("Claude", 0.25, true), agent("Codex", 0.9, true)];
    assert_eq!(
        groups(&two),
        "RAM;44%;Claude;ring 0.75/0.5;75%;Codex;ring 0.1/0.5;10%;"
    );
    let pieces = pill(&picks, &sensors(), None, &two, sunday(), false);
    assert_eq!(pieces[1][2].tint, tint::WHITE);
    assert_eq!(pieces[2][2].tint, tint::quota(90));
    proven(
        "T13",
        "the AI pick: each shown agent's ring and session %, names with two, a spent one tinted",
    );
}

#[test]
fn the_picks_keep_their_order_and_name_a_chip_once() {
    assert_eq!(
        shown(&[Pick::Ram, Pick::GpuTemp, Pick::GpuLoad], &sensors()),
        "RAM;44%;GPU;52°;34%;"
    );
    assert_eq!(
        shown(&[Pick::GpuLoad, Pick::Ram, Pick::GpuTemp], &sensors()),
        "GPU;34%;RAM;44%;GPU;52°;"
    );
    proven(
        "T5",
        "a chip's two picks side by side are named once, in the person's order",
    );
}

#[test]
fn what_is_missing_leaves_no_gap() {
    let picks = [Pick::GpuTemp, Pick::CpuTemp, Pick::Weather, Pick::Battery];
    // Without a city there is the RAM, and without a battery nothing.
    assert_eq!(shown(&picks, &sensors()), "GPU;52°;CPU;56°;RAM;44%;");
    let mut bare = sensors();
    bare.gpu = None;
    bare.cpu_temp_c = None;
    assert_eq!(shown(&picks, &bare), "CPU;12%;RAM;44%;");
    assert_eq!(shown(&[Pick::CpuTemp, Pick::CpuLoad], &bare), "CPU;12%;");
    proven(
        "T8 T10 T11",
        "without a city RAM stands for the weather, nothing missing leaves a gap, CPU temp shows the load once",
    );
}

#[test]
fn the_network_and_date_are_written_short() {
    assert_eq!(
        shown(&[Pick::Network, Pick::Date], &sensors()),
        "arrow-down!;12;arrow-up!;1;Sun 27 Dec;"
    );
    proven(
        "T6 T9",
        "network: arrows and whole Mb/s without a unit; date \"Sun 27 Dec\"",
    );
}

#[test]
fn watts_and_battery_are_written_as_the_pill_shows_them() {
    let mut sensors = sensors();
    sensors.gpu.as_mut().unwrap().watts = 118.4;
    assert_eq!(shown(&[Pick::GpuWatts], &sensors), "118;W;");
    proven("T7", "GPU watts as \"118\" with a small \"W\"");
    for (battery, text, colour) in [
        ((15, false), "battery-low;15%;", tint::ORANGE),
        ((50, false), "battery-medium;50%;", tint::WHITE),
        ((88, false), "battery-high;88%;", tint::WHITE),
        ((97, false), "battery-full;97%;", tint::WHITE),
        ((40, true), "battery-charging;40%;", tint::GREEN),
    ] {
        sensors.battery = Some(battery);
        let groups = pill(&[Pick::Battery], &sensors, None, &[], sunday(), false);
        assert_eq!(written(&groups), text);
        assert_eq!(groups[0][0].tint, colour, "{text}");
    }
    proven(
        "T15",
        "the battery's icon by level, orange at 20% or less, green with a bolt while it charges",
    );
}

#[test]
fn the_weather_tints_its_icon_and_the_ram_stands_in_only_once() {
    for (code, is_day, icon, colour) in [
        (0, true, "sun", [255, 226, 156]),
        (0, false, "moon-stars", [196, 220, 255]),
        (2, true, "cloud-sun", [235, 240, 255]),
    ] {
        let now = WeatherNow {
            temp_c: 8.0,
            low_c: 4.0,
            high_c: 12.0,
            code,
            is_day,
            stale: false,
        };
        let groups = pill(
            &[Pick::Weather],
            &sensors(),
            Some(&now),
            &[],
            sunday(),
            false,
        );
        assert_eq!(written(&groups), format!("{icon};8°;"));
        assert_eq!(groups[0][0].tint, colour, "{icon}");
    }
    assert_eq!(shown(&[Pick::Ram, Pick::Weather], &sensors()), "RAM;44%;");
    let mut bare = sensors();
    bare.gpu = None;
    assert_eq!(
        shown(&[Pick::Vram, Pick::GpuWatts, Pick::Date], &bare),
        "Sun 27 Dec;"
    );
    proven(
        "T8 T11",
        "sun, moon and cloud tinted; without a city the RAM once; no VRAM or watts without NVIDIA",
    );
}

#[test]
fn old_weather_is_greyed() {
    let old = WeatherNow {
        temp_c: 8.0,
        low_c: 4.0,
        high_c: 12.0,
        code: 2,
        is_day: true,
        stale: true,
    };
    let groups = pill(
        &[Pick::Weather],
        &sensors(),
        Some(&old),
        &[],
        sunday(),
        false,
    );
    assert_eq!(written(&groups), "cloud-sun;8°;");
    assert!(groups[0].iter().all(|piece| piece.tint == tint::GREY));
}

#[test]
fn no_more_than_four_picks_are_kept_and_a_new_one_goes_last() {
    let all = [
        Pick::GpuTemp,
        Pick::CpuTemp,
        Pick::GpuLoad,
        Pick::CpuLoad,
        Pick::Ram,
        Pick::Network,
    ];
    let mut picks = Vec::new();
    for pick in all {
        toggle(&mut picks, pick);
    }
    assert_eq!(picks, all[..MAX_PICKS]);
    toggle(&mut picks, Pick::CpuTemp);
    toggle(&mut picks, Pick::Network);
    assert_eq!(
        picks,
        [Pick::GpuTemp, Pick::GpuLoad, Pick::CpuLoad, Pick::Network]
    );
    assert_eq!(
        tidy(&[Pick::Ram, Pick::Ram, Pick::Date]),
        [Pick::Ram, Pick::Date]
    );
    assert_eq!(
        saved(&serde_json::Value::Null),
        [Pick::GpuTemp, Pick::CpuTemp, Pick::Weather]
    );
    proven(
        "T1",
        "four picks at most in the person's order, a new one last; by default GPU temp, CPU temp, weather",
    );
}
