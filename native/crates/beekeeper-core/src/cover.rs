//! Guardian's "Black out sensitive programs" (GU-06, `src/main/capture/exclude.ts`): in a picture of the screen that the
//! user takes, each window of a program that is never touched, or that cannot be named, is painted black as far as it is
//! in it, also where another window lies over it: a window can be see-through in ways that Windows does not tell, and
//! one that lies over it can go while the picture is taken.

use serde_json::Value;

use crate::actions::{ErrorKind, Picture, Platform, SystemError};
use crate::guardian::off_limits;
use crate::scroll::engine::Area;
use crate::scroll::service::{Screen, UNKNOWN_HOST};

/// Whether the switch is on.
pub fn on(settings: &Value) -> bool {
    settings["guardian"]["coverInCaptures"] == true
}

/// What the windows to be covered take up of `frame` (a picture's place on the screen), in its own pixels.
pub fn boxes(settings: &Value, screen: &Screen, frame: Area) -> Vec<Area> {
    screen
        .windows
        .iter()
        .filter(|window| {
            // The desktop or a panel that cannot be named (on Linux) shows no program of its own.
            (window.app.is_empty() && !window.shell)
                || window.app.eq_ignore_ascii_case(UNKNOWN_HOST)
                || off_limits(settings, &window.app, &window.title, window.title_cut)
        })
        .filter_map(|window| {
            let bounds = window.bounds;
            let x = bounds.x.max(frame.x);
            let y = bounds.y.max(frame.y);
            let right = (bounds.x + bounds.width).min(frame.x + frame.width);
            let bottom = (bounds.y + bounds.height).min(frame.y + frame.height);
            (right > x && bottom > y).then(|| Area {
                x: x - frame.x,
                y: y - frame.y,
                width: right - x,
                height: bottom - y,
            })
        })
        .collect()
}

/// Paints `boxes` black in `pixels`, four opaque bytes each, `width` to a row.
pub fn paint(pixels: &mut [u8], width: usize, boxes: &[Area]) {
    if width == 0 {
        return;
    }
    for area in boxes {
        let side = |at: i32| usize::try_from(at).unwrap_or_default().min(width);
        let (left, right) = (side(area.x), side(area.x.saturating_add(area.width)));
        let top = usize::try_from(area.y).unwrap_or_default();
        let bottom = usize::try_from(area.y.saturating_add(area.height)).unwrap_or_default();
        for row in pixels.chunks_exact_mut(width * 4).take(bottom).skip(top) {
            for pixel in row[left * 4..right.max(left) * 4].as_chunks_mut::<4>().0 {
                *pixel = [0, 0, 0, 255];
            }
        }
    }
}

/// The boxes of a frame of `frame` pixels in those of a picture of `width` × `height`, rounded outwards.
fn scaled(boxes: &[Area], frame: Area, width: u32, height: u32) -> Vec<Area> {
    let sx = f64::from(width) / f64::from(frame.width);
    let sy = f64::from(height) / f64::from(frame.height);
    boxes
        .iter()
        .map(|area| {
            let x = (f64::from(area.x) * sx).floor() as i32;
            let y = (f64::from(area.y) * sy).floor() as i32;
            Area {
                x,
                y,
                width: (f64::from(area.x + area.width) * sx).ceil() as i32 - x,
                height: (f64::from(area.y + area.height) * sy).ceil() as i32 - y,
            }
        })
        .collect()
}

/// A picture of the screen under the pointer; while the switch is on in `settings`, with what it covers painted black.
/// The windows are told right before and right after it, as one there at either may be in it. None of it where they
/// cannot be told.
pub fn take(settings: &Value, platform: &dyn Platform) -> Result<Picture, SystemError> {
    if !on(settings) {
        return platform.capture_screen();
    }
    let unchecked = || {
        SystemError::new(
            ErrorKind::Failed,
            "Could not check which programs are on the screen, so nothing was taken.",
        )
    };
    let before = platform.visible_windows().ok_or_else(unchecked)?;
    let mut picture = platform.capture_screen()?;
    let after = platform.visible_windows().ok_or_else(unchecked)?;
    let frame = picture
        .shows
        .as_ref()
        .map(|shows| shows.screen)
        .filter(|frame| frame.width > 0 && frame.height > 0)
        .ok_or_else(unchecked)?;
    let mut covered = boxes(settings, &before, frame);
    covered.extend(boxes(settings, &after, frame));
    if !covered.is_empty() {
        let covered = scaled(&covered, frame, picture.width, picture.height);
        picture.png = platform.black_out(&picture.png, &covered)?;
    }
    Ok(picture)
}
