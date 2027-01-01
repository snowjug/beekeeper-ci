//! Pinned screenshots are placed and zoomed as the Electron app does: the cases of `gen/pin-cases.ts`, computed there by
//! `src/main/studio/pinMath.ts`.

use beekeeper_core::bar::Rect;
use beekeeper_core::pin::{
    Action, Display, Entry, action, cascaded, chosen, clamp_scale, initial_scale, kept_on_screen,
    menu, moved, over_lock, window_size, zoomed,
};
use serde_json::{Value, json};

const CASES: &str = include_str!("../generated/pin-cases.json");
/// The page's styles, where the lock that gives the clicks back is placed.
const STYLES: &str = include_str!("../../../../src/renderer/pin/pin.css");

#[test]
fn a_pin_that_lets_clicks_through_takes_them_over_its_lock_only() {
    let lock = STYLES.split(".bk-pin-unlock {").nth(1).unwrap();
    let lock = lock.split('}').next().unwrap();
    let px = |name: &str| -> f64 {
        lock.lines()
            .find_map(|line| {
                line.trim()
                    .strip_prefix(name)?
                    .strip_prefix(": ")?
                    .strip_suffix("px;")
            })
            .unwrap()
            .parse()
            .unwrap()
    };
    let (top, right, width, height) = (px("top"), px("right"), px("width"), px("height"));
    let window = 300.0;
    for (x, y) in [
        (window - right - width, top),
        (window - right - 1.0, top + height - 1.0),
    ] {
        assert!(over_lock((x, y), window), "{x} {y}");
    }
    for (x, y) in [
        (window / 2.0, 10.0),
        (window - 10.0, 60.0),
        (window + 1.0, 10.0),
        (window - 10.0, -1.0),
    ] {
        assert!(!over_lock((x, y), window), "{x} {y}");
    }
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

fn rect(value: &Value) -> Rect {
    Rect {
        x: number(&value["x"]),
        y: number(&value["y"]),
        width: number(&value["width"]),
        height: number(&value["height"]),
    }
}

fn size(value: &Value) -> (f64, f64) {
    (number(&value["width"]), number(&value["height"]))
}

fn point(value: &Value) -> (f64, f64) {
    (number(&value["x"]), number(&value["y"]))
}

/// Within a rounding of a floating point sum.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn assert_rect(found: Rect, expected: &Value, case: &Value) {
    let e = rect(expected);
    assert!(
        same(found.x, e.x)
            && same(found.y, e.y)
            && same(found.width, e.width)
            && same(found.height, e.height),
        "{found:?} {case}"
    );
}

#[test]
fn a_pin_takes_only_what_the_contract_lets_its_page_ask() {
    let asked = |input: Value| action(&input);
    assert_eq!(asked(json!({ "type": "close" })), Some(Action::Close));
    assert_eq!(
        asked(json!({ "type": "scale", "value": 2, "anchor": { "x": 1, "y": 2 } })),
        Some(Action::Scale {
            value: 2.0,
            anchor: Some((1.0, 2.0))
        })
    );
    assert_eq!(
        asked(json!({ "type": "move", "x": -5, "y": 7.5 })),
        Some(Action::Move { x: -5.0, y: 7.5 })
    );
    assert_eq!(
        asked(json!({ "type": "interactive", "value": true })),
        Some(Action::Interactive)
    );
    assert_eq!(
        asked(json!({ "type": "clickThrough", "value": true })),
        Some(Action::ClickThrough(true))
    );
    for refused in [
        json!({ "type": "opacity", "value": 0.05 }),
        json!({ "type": "opacity", "value": 1.5 }),
        json!({ "type": "scale", "value": 9 }),
        json!({ "type": "scale", "value": 1, "anchor": { "x": 1 } }),
        json!({ "type": "move", "x": 2e7, "y": 0 }),
        json!({ "type": "clickThrough" }),
        json!({ "type": "resize" }),
        json!({}),
    ] {
        assert_eq!(asked(refused.clone()), None, "{refused}");
    }
}

#[test]
fn the_menu_marks_what_is_so_and_asks_for_what_is_chosen() {
    let entries = menu(0.5, 0.75, false, 2);
    let checked: Vec<&str> = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Submenu { entries, .. } => Some(entries),
            _ => None,
        })
        .flatten()
        .filter_map(|entry| match entry {
            Entry::Check {
                id, checked: true, ..
            } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(checked, ["pin:opacity:75", "pin:size:50"]);
    assert!(
        entries
            .iter()
            .any(|entry| matches!(entry, Entry::Submenu { label, .. } if label == "Size (50%)"))
    );
    assert!(
        entries
            .iter()
            .any(|entry| matches!(entry, Entry::Item { label, .. } if label == "Close all 2 pins"))
    );
    assert!(!menu(1.0, 1.0, false, 1).iter().any(|entry| matches!(
        entry,
        Entry::Item {
            id: "pin:close-all",
            ..
        }
    )));
    let through = |on| {
        menu(1.0, 1.0, on, 1).contains(&Entry::Check {
            id: "pin:click-through",
            label: "Let clicks pass through".to_string(),
            checked: on,
        })
    };
    assert!(through(false) && through(true));
    assert_eq!(
        chosen("pin:click-through"),
        Some(Action::ToggleClickThrough)
    );
    assert_eq!(chosen("pin:opacity:25"), Some(Action::Opacity(0.25)));
    assert_eq!(
        chosen("pin:size:200"),
        Some(Action::Scale {
            value: 2.0,
            anchor: None
        })
    );
    assert_eq!(chosen("pin:close-all"), None);
    assert_eq!(chosen("open"), None);
}

#[test]
fn pins_are_sized_placed_and_zoomed_as_the_electron_app_does() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let displays: Vec<Display> = cases["displays"]
        .as_array()
        .unwrap()
        .iter()
        .map(|display| Display {
            bounds: rect(&display["bounds"]),
            work_area: rect(&display["workArea"]),
            scale_factor: number(&display["scaleFactor"]),
        })
        .collect();
    let each = |name: &str| cases[name].as_array().unwrap().clone();
    let at = |case: &Value| &displays[usize::try_from(case["at"].as_u64().unwrap()).unwrap()];
    for case in each("sizes") {
        let (width, height) = size(&case["image"]);
        let factor = number(&case["factor"]);
        let scale = clamp_scale(number(&case["scale"]), width, height, factor);
        assert!(same(scale, number(&case["clamped"])), "{scale} {case}");
        assert_eq!(
            window_size(width, height, scale, factor),
            size(&case["size"]),
            "{case}"
        );
    }
    for case in each("initial") {
        let (width, height) = size(&case["image"]);
        let scale = initial_scale(width, height, at(&case));
        assert!(same(scale, number(&case["scale"])), "{scale} {case}");
    }
    for case in each("zoomed") {
        let anchor = (!case["anchor"].is_null()).then(|| point(&case["anchor"]));
        let found = zoomed(rect(&case["current"]), size(&case["next"]), anchor);
        assert_rect(found, &case["bounds"], &case);
    }
    for case in each("kept") {
        let found = kept_on_screen(rect(&case["window"]), &displays);
        assert_rect(found, &case["bounds"], &case);
    }
    for case in each("moved") {
        let found = moved(
            size(&case["current"]),
            point(&case["target"]),
            size(&case["image"]),
            number(&case["scale"]),
            &displays,
        );
        assert_rect(found, &case["bounds"], &case);
    }
    for case in each("cascaded") {
        let index = u32::try_from(case["index"].as_u64().unwrap()).unwrap();
        let found = cascaded(size(&case["size"]), at(&case), index);
        assert_rect(found, &case["bounds"], &case);
    }
}
