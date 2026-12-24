//! "Hide sensitive info" finds what the Electron app finds: the cases of `gen/sensitive-cases.ts`, computed there by
//! `src/main/studio/sensitive.ts`.

use beekeeper_core::bar::Rect;
use beekeeper_core::circle::{Line, Word};
use beekeeper_core::sensitive;
use serde_json::Value;

const CASES: &str = include_str!("../generated/sensitive-cases.json");

/// The words of a case's line, 10 px a character and a 10 px gap, at `y`.
fn line(pieces: &Value, y: f64) -> Line {
    let text: String = pieces
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let mut x = 0.0;
    let words = text
        .split(' ')
        .filter(|word| !word.is_empty())
        .map(|text| {
            let width = text.encode_utf16().count() as f64 * 10.0;
            let bbox = Rect {
                x,
                y,
                width,
                height: 20.0,
            };
            x += width + 10.0;
            Word {
                text: text.to_string(),
                bbox,
            }
        })
        .collect();
    Line { words }
}

#[test]
fn the_boxes_are_those_that_the_electron_app_finds() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    assert!(cases.len() > 100, "{}", cases.len());
    for case in cases {
        let lines: Vec<Line> = case["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| line(&entry[0], entry[1].as_f64().unwrap()))
            .collect();
        let size = case["size"].as_array().map(|size| {
            let side = |at: usize| u32::try_from(size[at].as_u64().unwrap()).unwrap();
            (side(0), side(1))
        });
        let found = sensitive::regions(&lines, size, case["padding"].as_f64().unwrap());
        assert_eq!(Value::Array(found), case["regions"], "{}", case["lines"]);
    }
}
