//! Pinned screenshots are placed and zoomed as the Electron app does: the cases of `gen/pin-cases.ts`, computed there by
//! `src/main/studio/pinMath.ts`.

use beekeeper_core::bar::Rect;
use beekeeper_core::pin::{
    Display, cascaded, clamp_scale, initial_scale, kept_on_screen, moved, window_size, zoomed,
};
use serde_json::Value;

const CASES: &str = include_str!("../generated/pin-cases.json");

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
