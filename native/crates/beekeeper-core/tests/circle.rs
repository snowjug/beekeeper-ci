//! Circle to Search: the mapping of the app's `circle/mapping.ts` and the actions of its `circle/actions.ts`.

use beekeeper_core::bar::Rect;
use beekeeper_core::circle::{
    Crop, Geometry, Line, Smart, Word, joined, picked, placed, reading, smart_action, tap_band,
    tapped, text_link, upscale,
};
use chrono::Utc;

/// A 1920×1080 picture on an overlay of 1280×720 DIPs (150 % scaling).
const SCREEN: Geometry = Geometry {
    width: 1280.0,
    height: 720.0,
    image_width: 1920,
    image_height: 1080,
};

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_selection_covers_every_pixel_it_touches() {
    let crop = |x, y, width, height| SCREEN.crop(rect(x, y, width, height)).unwrap();
    let whole = |x, y, width, height| Crop {
        x,
        y,
        width,
        height,
    };
    assert_eq!(crop(10.0, 20.0, 100.0, 50.0), whole(15, 30, 150, 75));
    // Drawn from bottom right to top left, and past an edge.
    assert_eq!(crop(110.0, 70.0, -100.0, -50.0), whole(15, 30, 150, 75));
    assert_eq!(crop(1270.0, 700.0, 100.0, 100.0), whole(1905, 1050, 15, 30));
    // A tap or a thin stroke still gives 8 pixels, within the picture.
    assert_eq!(crop(100.0, 100.0, 0.0, 0.0), whole(146, 146, 8, 8));
    assert_eq!(crop(5000.0, -5.0, 0.0, 0.0), whole(1912, 0, 8, 8));
    assert_eq!(SCREEN.crop(rect(f64::NAN, 0.0, 1.0, 1.0)), None);
}

#[test]
fn small_text_is_enlarged_before_it_is_read() {
    let crop = |width, height| Crop {
        x: 0,
        y: 0,
        width,
        height,
    };
    assert_eq!(upscale(crop(400, 100), 1.0), 2.0);
    assert_eq!(upscale(crop(1000, 800), 1.0), 1.5);
    assert_eq!(upscale(crop(1920, 1080), 1.0), 1.0);
    assert_eq!(upscale(crop(400, 100), 2.0), 1.0);
}

fn word(text: &str, x: f64, y: f64, width: f64) -> Word {
    Word {
        text: text.to_string(),
        bbox: rect(x, y, width, 20.0),
    }
}

fn lines() -> Vec<Line> {
    vec![
        Line {
            words: vec![
                word("Hello", 0.0, 0.0, 50.0),
                word("there", 60.0, 0.0, 50.0),
            ],
        },
        Line {
            words: vec![word("world", 0.0, 30.0, 50.0)],
        },
    ]
}

#[test]
fn words_that_the_reader_split_into_columns_are_read_as_their_rows() {
    // As Windows read Notepad: a column at a time, and another column of the page far to the right.
    let columns = [
        ("row", 0.0),
        ("001", 40.0),
        ("cedar harbor", 100.0),
        ("Aside", 600.0),
    ];
    let one = |text: &str, x: f64, row: usize| Line {
        words: vec![word(text, x, 30.0 * row as f64, 50.0)],
    };
    let split: Vec<Line> = columns
        .iter()
        .flat_map(|&(text, x)| (0..2).map(move |row| one(text, x, row)))
        .collect();
    let read: Vec<String> = joined(split)
        .iter()
        .map(|line| {
            let words: Vec<&str> = line.words.iter().map(|word| word.text.as_str()).collect();
            words.join(" ")
        })
        .collect();
    assert_eq!(
        read,
        [
            "row 001 cedar harbor",
            "row 001 cedar harbor",
            "Aside",
            "Aside"
        ]
    );
}

#[test]
fn chinese_and_japanese_are_read_without_spaces_between_their_characters() {
    let words = |texts: &[&str]| Line {
        words: texts
            .iter()
            .enumerate()
            .map(|(at, text)| word(text, 30.0 * at as f64, 0.0, 25.0))
            .collect(),
    };
    let read = reading(
        &[
            words(&["日", "本", "語", "。"]),
            words(&["中", "文", "OCR", "is", "好"]),
        ],
        0,
    );
    assert_eq!(read["text"], "日本語。\n中文 OCR is 好");
}

#[test]
fn what_is_read_is_placed_in_the_overlay() {
    let crop = Crop {
        x: 150,
        y: 30,
        width: 300,
        height: 100,
    };
    let placed = placed(lines(), crop, 2.0, SCREEN);
    // (150 + 60 / 2) / 1.5 and (30 + 0) / 1.5.
    assert_eq!(
        placed[0].words[1].bbox,
        rect(120.0, 20.0, 50.0 / 3.0, 20.0 / 3.0)
    );
    let dto = reading(&lines(), 12);
    assert_eq!(dto["text"], "Hello there\nworld");
    assert_eq!(dto["durationMs"], 12);
    assert_eq!(dto["lines"][0]["bbox"]["width"], 110.0);
    assert_eq!(dto["words"].as_array().map(Vec::len), Some(3));
}

#[test]
fn a_tap_picks_the_word_under_it_or_near_it() {
    let lines = lines();
    assert_eq!(tapped(&lines, 70.0, 5.0), Some((0, 1)));
    assert_eq!(tapped(&lines, 20.0, 55.0), Some((1, 0)));
    assert_eq!(tapped(&lines, 300.0, 5.0), None);
    let (around, word) = picked(&lines, (0, 1), false, SCREEN).unwrap();
    assert_eq!(around, rect(54.0, 0.0, 62.0, 26.0));
    assert_eq!(reading(&word, 0)["text"], "there");
    let (around, line) = picked(&lines, (0, 1), true, SCREEN).unwrap();
    assert_eq!(around, rect(0.0, 0.0, 116.0, 26.0));
    assert_eq!(reading(&line, 0)["text"], "Hello there");
    assert_eq!(picked(&lines, (5, 0), false, SCREEN), None);
}

#[test]
fn the_band_around_a_tap_stays_on_the_screen() {
    assert_eq!(tap_band(10.0, 700.0, SCREEN), rect(0.0, 630.0, 350.0, 90.0));
    assert_eq!(
        tap_band(640.0, 360.0, SCREEN),
        rect(300.0, 290.0, 680.0, 140.0)
    );
}

#[test]
fn a_search_link_holds_the_text_cleaned_and_cut() {
    assert_eq!(
        text_link("search", "  two\n\twords & more ").as_deref(),
        Some("https://www.bing.com/search?q=two%20words%20%26%20more")
    );
    assert_eq!(
        text_link("translate", "hola").as_deref(),
        Some("https://www.bing.com/translator?text=hola&from=auto&to=en")
    );
    assert_eq!(text_link("search", " \n "), None);
    // Devanagari takes nine characters a letter once encoded.
    let long = text_link("search", &"क".repeat(1000)).unwrap();
    assert!(long.len() < 2048, "{}", long.len());
}

#[test]
fn smart_actions_open_copy_remind_and_calculate() {
    let now = 1_781_519_400_000; // 2026-06-15 10:30 UTC
    let act = |kind: &str, value: &str| smart_action(kind, value, now, &Utc);
    assert_eq!(
        act("url", "https://example.com/a?b=1"),
        Smart::Open("https://example.com/a?b=1".into())
    );
    for no in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://a:b@example.com",
        // A draft with headers that no one validated: only the "email" action makes a mailto:.
        "mailto:a@b.com?bcc=evil@example.com",
        "MAILTO:a@b.com%0d%0aBcc:evil@example.com",
        "mailto:a@b.com",
    ] {
        assert!(matches!(act("url", no), Smart::Refused(_)), "{no}");
    }
    assert_eq!(
        act("email", " a.b%c@example.co.uk "),
        Smart::Mail("mailto:a.b%25c@example.co.uk".into())
    );
    for no in ["a@b", "a..b@example.com", "a@-example.com", "x@example.c1"] {
        assert!(matches!(act("email", no), Smart::Refused(_)), "{no}");
    }
    assert_eq!(
        act("phone", "+91 98765 43210"),
        Smart::CopyPhone("+91 98765 43210".into())
    );
    assert_eq!(act("date", "2026-06-16"), Smart::Remind(1_781_600_400_000));
    assert_eq!(
        act("date", "2026-06-15T10:45"),
        Smart::Remind(1_781_520_300_000)
    );
    for past in ["2026-06-15", "2026-02-30", "soon"] {
        assert!(matches!(act("date", past), Smart::Refused(_)), "{past}");
    }
    // A zone that the text names is that instant, whatever the zone of this PC.
    let kolkata = chrono::FixedOffset::east_opt(19_800).unwrap();
    for (text, at) in [
        ("2030-01-02T15:30+05:30", "2030-01-02T10:00:00Z"),
        ("2030-01-02T15:30-0800", "2030-01-02T23:30:00Z"),
        ("2030-01-02T15:30:45Z", "2030-01-02T15:30:45Z"),
        ("2030-01-02T15:30:45", "2030-01-02T10:00:45Z"),
        ("2030-01-02T15:30z", "2030-01-02T15:30:00Z"),
    ] {
        let at = at
            .parse::<chrono::DateTime<Utc>>()
            .unwrap()
            .timestamp_millis();
        assert_eq!(
            smart_action("date", text, now, &kolkata),
            Smart::Remind(at),
            "{text}"
        );
    }
    for bad in [
        "2030-01-02T15:30+25:00",
        "2030-01-02T15:30+05:99",
        "2030-01-02T25:00",
        "2030-01-02x",
        "2030-01-02T15:30:45:99",
    ] {
        assert!(matches!(act("date", bad), Smart::Refused(_)), "{bad}");
    }
    assert_eq!(
        act("math", "1000 * 1.5"),
        Smart::Calculated {
            result: "1,500".into(),
            message: "1000 * 1.5 = 1,500".into()
        }
    );
    assert!(matches!(act("math", "hello"), Smart::Refused(_)));
}
