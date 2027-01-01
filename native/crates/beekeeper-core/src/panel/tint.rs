// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The colours of what the panel writes (`theme.rs`): white, and soft tints only where they mean something.

pub const WHITE: [u8; 3] = [255, 255, 255];
pub const GREEN: [u8; 3] = [140, 224, 186];
pub const ORANGE: [u8; 3] = [255, 200, 128];
pub const YELLOW: [u8; 3] = [255, 226, 156];
/// What is not known or no longer current: a temperature of no graphics card, or a stale forecast.
pub const GREY: [u8; 3] = [200, 200, 210];

/// Almost white while cool, then sand, peach and coral.
const TEMPERATURES: [(i32, [u8; 3]); 5] = [
    (36, [196, 220, 240]),
    (52, [226, 232, 234]),
    (64, [240, 218, 176]),
    (74, [244, 182, 128]),
    (84, [246, 128, 114]),
];

/// Lifts a colour so that it reads on the glass.
pub fn lively(colour: [u8; 3]) -> [u8; 3] {
    let brightest = f32::from(colour.iter().copied().max().unwrap_or(0).max(20));
    let lift = (215.0 / brightest).max(1.0);
    colour.map(|value| {
        let value = (f32::from(value) * lift).min(255.0);
        (value + (255.0 - value) * 0.12) as u8
    })
}

/// The tint of a graphics card's temperature, in °C.
pub fn gpu(celsius: i32) -> [u8; 3] {
    lively(temperature(celsius))
}

/// The tint of a processor's: processors run hotter than graphics cards.
pub fn cpu(celsius: i32) -> [u8; 3] {
    lively(temperature(celsius.saturating_sub(8)))
}

/// The tint of a load or a share in percent, a warning from 90.
pub fn share(percent: u32) -> [u8; 3] {
    if percent >= 90 { ORANGE } else { WHITE }
}

/// The colour of an AI quota by the percent used (`theme.rs`): green, then yellow, then coral.
pub fn quota(used: i32) -> [u8; 3] {
    blend(
        used,
        &[
            (0, GREEN),
            (45, [206, 228, 170]),
            (65, YELLOW),
            (82, [255, 184, 122]),
            (96, [246, 128, 114]),
        ],
    )
}

fn temperature(celsius: i32) -> [u8; 3] {
    blend(celsius, &TEMPERATURES)
}

/// The colour at `at` of a scale of colours in the order of their points.
fn blend(at: i32, scale: &[(i32, [u8; 3])]) -> [u8; 3] {
    let (first, colour) = scale[0];
    if at <= first {
        return colour;
    }
    for pair in scale.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        if at <= to {
            let k = (at - from) as f32 / (to - from) as f32;
            return std::array::from_fn(|i| {
                (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * k).round() as u8
            });
        }
    }
    scale[scale.len() - 1].1
}
