//! The geometry of pinned screenshots (`src/main/studio/pinMath.ts`, held to it by generated cases): the size of a new
//! pin, zooming around a point, and keeping a pin where it can be found. Sizes of windows are in logical pixels (DIPs).

use serde_json::Value;

use crate::bar::{Rect, pick_screen};

pub const MIN_PIN_SCALE: f64 = 0.1;
pub const MAX_PIN_SCALE: f64 = 8.0;
pub const MIN_OPACITY: f64 = 0.1;
/// Smallest window side: a smaller pin could not be seen or grabbed.
const MIN_PIN_SIDE: f64 = 48.0;
/// Largest window side.
const MAX_PIN_SIDE: f64 = 12_000.0;
/// A new pin is at most this share of the screen's work area, and never enlarged.
const INITIAL_PIN_SHARE: f64 = 0.4;
/// How much of a pin stays on a screen, so that it can always be dragged back.
const MIN_VISIBLE: f64 = 48.0;
/// Pins that open one after another are this far apart.
const CASCADE_STEP: f64 = 28.0;
const CASCADE_STEPS: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    pub bounds: Rect,
    pub work_area: Rect,
    pub scale_factor: f64,
}

/// `Math.round` of JavaScript.
fn round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn positive(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        1.0
    }
}

/// `Math.min(Math.max(value, min), max)`, also where `min` is over `max`.
fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

fn pick(displays: &[Display], x: f64, y: f64) -> Option<&Display> {
    let bounds: Vec<Rect> = displays.iter().map(|display| display.bounds).collect();
    pick_screen(&bounds, x, y).map(|at| &displays[at])
}

/// Window size of a picture shown at `scale` (1: one of its pixels per pixel of the screen).
pub fn window_size(width: f64, height: f64, scale: f64, scale_factor: f64) -> (f64, f64) {
    let factor = positive(scale_factor);
    (
        round(width * scale / factor).max(1.0),
        round(height * scale / factor).max(1.0),
    )
}

/// The zoom between 10 % and 800 %, with the window between 48 and 12000.
pub fn clamp_scale(scale: f64, width: f64, height: f64, scale_factor: f64) -> f64 {
    let factor = positive(scale_factor);
    let shortest = width.min(height).max(1.0);
    let longest = width.max(height).max(1.0);
    let floor = MIN_PIN_SCALE.max(MIN_PIN_SIDE * factor / shortest).min(1.0);
    let ceiling = MAX_PIN_SCALE
        .min(MAX_PIN_SIDE * factor / longest)
        .max(floor);
    clamp(if scale.is_finite() { scale } else { 1.0 }, floor, ceiling)
}

/// Zoom of a new pin: the whole picture, at most 40 % of the screen, never above 100 %.
pub fn initial_scale(width: f64, height: f64, display: &Display) -> f64 {
    let factor = positive(display.scale_factor);
    let fit = 1.0_f64
        .min(display.work_area.width * INITIAL_PIN_SHARE * factor / width.max(1.0))
        .min(display.work_area.height * INITIAL_PIN_SHARE * factor / height.max(1.0));
    clamp_scale(fit, width, height, factor)
}

/// The window after zooming to `next`, with the point `anchor` (in the window; its middle without one) staying where it
/// is on the screen.
pub fn zoomed(current: Rect, next: (f64, f64), anchor: Option<(f64, f64)>) -> Rect {
    let width = current.width.max(1.0);
    let height = current.height.max(1.0);
    let (x, y) = anchor.unwrap_or((width / 2.0, height / 2.0));
    let (x, y) = (clamp(x, 0.0, width), clamp(y, 0.0, height));
    Rect {
        x: round(current.x + x - x / width * next.0),
        y: round(current.y + y - y / height * next.1),
        width: next.0,
        height: next.1,
    }
}

/// A window that drifted off every screen, moved back until some of it shows.
pub fn kept_on_screen(window: Rect, displays: &[Display]) -> Rect {
    let (x, y) = (
        window.x + window.width / 2.0,
        window.y + window.height / 2.0,
    );
    let Some(area) = pick(displays, x, y).map(|display| display.work_area) else {
        return window;
    };
    let across = MIN_VISIBLE.min(window.width);
    let down = MIN_VISIBLE.min(window.height);
    Rect {
        x: round(clamp(
            window.x,
            area.x - window.width + across,
            area.x + area.width - across,
        )),
        y: round(clamp(
            window.y,
            area.y - window.height + down,
            area.y + area.height - down,
        )),
        ..window
    }
}

/// The window with its top left dragged to `target`; its size follows the screen it lands on.
pub fn moved(
    size: (f64, f64),
    target: (f64, f64),
    image: (f64, f64),
    scale: f64,
    displays: &[Display],
) -> Rect {
    let (x, y) = target;
    let Some(display) = pick(displays, x + size.0 / 2.0, y + size.1 / 2.0) else {
        return Rect {
            x: round(x),
            y: round(y),
            width: size.0,
            height: size.1,
        };
    };
    let (width, height) = window_size(image.0, image.1, scale, display.scale_factor);
    kept_on_screen(
        Rect {
            x,
            y,
            width,
            height,
        },
        displays,
    )
}

/// Where the `index`th pin opens: in the middle of the screen, each next one a little down and right.
pub fn cascaded(size: (f64, f64), display: &Display, index: u32) -> Rect {
    let step = f64::from(index % CASCADE_STEPS) * CASCADE_STEP;
    let area = display.work_area;
    let limit = (area.width.max(size.0), area.height.max(size.1));
    let (width, height) = (size.0.min(limit.0), size.1.min(limit.1));
    Rect {
        x: clamp(
            area.x + (area.width - size.0) / 2.0 + step,
            area.x,
            area.x + limit.0 - width,
        ),
        y: clamp(
            area.y + (area.height - size.1) / 2.0 + step,
            area.y,
            area.y + limit.1 - height,
        ),
        width,
        height,
    }
}

/// What a pin's page asks for (`pin:action`, with the bounds of the app's contract).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Close,
    Copy,
    Save,
    Opacity(f64),
    Scale {
        value: f64,
        anchor: Option<(f64, f64)>,
    },
    ResetScale,
    /// Letting clicks pass through the pin, or taking them again.
    ClickThrough(bool),
    /// The menu's entry, which turns it the other way round.
    ToggleClickThrough,
    /// The page's word that the pointer is over its lock; the Rust app watches the pointer itself.
    Interactive,
    Move {
        x: f64,
        y: f64,
    },
    Menu,
}

/// The positions that the contract takes.
const FARTHEST: f64 = 1_000_000.0;

fn position(value: &Value) -> Option<f64> {
    value.as_f64().filter(|value| value.abs() <= FARTHEST)
}

fn point(value: &Value) -> Option<(f64, f64)> {
    position(&value["x"]).zip(position(&value["y"]))
}

fn within(value: &Value, min: f64, max: f64) -> Option<f64> {
    value.as_f64().filter(|value| (min..=max).contains(value))
}

pub fn action(input: &Value) -> Option<Action> {
    Some(match input["type"].as_str()? {
        "close" => Action::Close,
        "copy" => Action::Copy,
        "save" => Action::Save,
        "opacity" => Action::Opacity(within(&input["value"], MIN_OPACITY, 1.0)?),
        "scale" => Action::Scale {
            value: within(&input["value"], MIN_PIN_SCALE, MAX_PIN_SCALE)?,
            anchor: match &input["anchor"] {
                Value::Null => None,
                anchor => Some(point(anchor)?),
            },
        },
        "resetScale" => Action::ResetScale,
        "clickThrough" => Action::ClickThrough(input["value"].as_bool()?),
        "interactive" => {
            input["value"].as_bool()?;
            Action::Interactive
        }
        "move" => {
            let (x, y) = point(input)?;
            Action::Move { x, y }
        }
        "menu" => Action::Menu,
        _ => return None,
    })
}

/// An entry of the right-click menu of a pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Item {
        id: &'static str,
        label: String,
    },
    Check {
        id: &'static str,
        label: String,
        checked: bool,
    },
    Submenu {
        label: String,
        entries: Vec<Entry>,
    },
    Separator,
}

/// The menu's opacities and sizes, with their ids.
const OPACITIES: [(&str, f64); 4] = [
    ("pin:opacity:100", 1.0),
    ("pin:opacity:75", 0.75),
    ("pin:opacity:50", 0.5),
    ("pin:opacity:25", 0.25),
];
const SIZES: [(&str, f64); 4] = [
    ("pin:size:25", 0.25),
    ("pin:size:50", 0.5),
    ("pin:size:100", 1.0),
    ("pin:size:200", 2.0),
];

fn percent(value: f64) -> String {
    format!("{}%", round(value * 100.0))
}

/// How far in from its top right corner a pin that lets clicks through takes them: its lock (`.bk-pin-unlock` in
/// pin.css) and a little around it.
const LOCK_REACH: f64 = 38.0;

/// Whether the pointer, in the window's logical pixels, is where the lock of a pin `width` wide is.
pub fn over_lock((x, y): (f64, f64), width: f64) -> bool {
    (0.0..=LOCK_REACH).contains(&y) && (width - LOCK_REACH).max(0.0) <= x && x <= width
}

/// The right-click menu of a pin (`pinMenu.ts`).
pub fn menu(scale: f64, opacity: f64, click_through: bool, pins: usize) -> Vec<Entry> {
    let item = |id, label: &str| Entry::Item {
        id,
        label: label.to_string(),
    };
    let choices = |of: [(&'static str, f64); 4], now: f64, near: f64, label: fn(f64) -> String| {
        of.map(|(id, value)| Entry::Check {
            id,
            label: label(value),
            checked: (now - value).abs() < near,
        })
        .to_vec()
    };
    let mut entries = vec![
        item("pin:copy", "Copy image"),
        item("pin:save", "Save image"),
        Entry::Separator,
        Entry::Submenu {
            label: "Opacity".to_string(),
            entries: choices(OPACITIES, opacity, 0.02, percent),
        },
        Entry::Submenu {
            label: format!("Size ({})", percent(scale)),
            entries: choices(SIZES, scale, 0.01, |value| match value == 1.0 {
                true => "Actual size (100%)".to_string(),
                false => percent(value),
            }),
        },
        Entry::Check {
            id: "pin:click-through",
            label: "Let clicks pass through".to_string(),
            checked: click_through,
        },
        Entry::Separator,
        item("pin:close", "Close pin"),
    ];
    if pins > 1 {
        entries.push(Entry::Item {
            id: "pin:close-all",
            label: format!("Close all {pins} pins"),
        });
    }
    entries
}

/// What the menu entry `id` asks for; `None` for "Close all" and for ids of other menus.
pub fn chosen(id: &str) -> Option<Action> {
    let of = |choices: [(&str, f64); 4]| {
        choices
            .into_iter()
            .find_map(|(each, value)| (each == id).then_some(value))
    };
    Some(match id {
        "pin:copy" => Action::Copy,
        "pin:save" => Action::Save,
        "pin:close" => Action::Close,
        "pin:click-through" => Action::ToggleClickThrough,
        _ => match (of(OPACITIES), of(SIZES)) {
            (Some(opacity), _) => Action::Opacity(opacity),
            (_, Some(value)) => Action::Scale {
                value,
                anchor: None,
            },
            _ => return None,
        },
    })
}
