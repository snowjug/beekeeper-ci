// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The cover's main colour, how a picture is fitted into the cover's square, and when a cover is read again.

use std::time::Duration;

/// Shown where a cover has no colour of its own.
pub const DEFAULT_ACCENT: [u8; 3] = [56, 189, 248];

/// The cover's main colour, from premultiplied BGRA, lifted so that it glows on dark glass.
pub fn accent(bgra: &[u8]) -> [u8; 3] {
    const BINS: usize = 24;
    // Of each hue: its weight, and its weighted red, green and blue.
    let mut bins = [[0.0_f32; 4]; BINS];
    // Every fourth pixel is enough for the colour.
    for &[blue, green, red, alpha] in bgra.as_chunks::<4>().0.iter().step_by(4) {
        let alpha = f32::from(alpha) / 255.0;
        if alpha < 0.5 {
            continue;
        }
        let channel = |value: u8| (f32::from(value) / 255.0 / alpha).clamp(0.0, 1.0);
        let (r, g, b) = (channel(red), channel(green), channel(blue));
        let (h, s, v) = hsv(r, g, b);
        if s < 0.22 || v < 0.18 || (v > 0.97 && s < 0.35) {
            continue;
        }
        // Vivid hues of middle brightness glow best on the dark glass.
        let brightness = 1.0 - (v - 0.65).abs() * 0.7;
        let weight = (s * s * brightness.max(0.15)).max(0.01);
        let bin = &mut bins[(h / 360.0 * BINS as f32) as usize % BINS];
        for (sum, value) in bin.iter_mut().zip([1.0, r, g, b]) {
            *sum += value * weight;
        }
    }
    // The first of the heaviest hues, as LiquidNotch.
    let [weight, r, g, b] =
        bins.into_iter().fold(
            [0.0; 4],
            |best, bin| {
                if bin[0] > best[0] { bin } else { best }
            },
        );
    if weight < 1.5 {
        return DEFAULT_ACCENT;
    }
    let channel = |sum: f32| (sum / weight).clamp(0.0, 1.0);
    let (h, s, v) = hsv(channel(r), channel(g), channel(b));
    rgb(h, s.clamp(0.55, 0.90), v.clamp(0.68, 0.95))
}

/// Hue in degrees, saturation and value.
fn hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let s = if max > 1e-4 { d / max } else { 0.0 };
    let h = if d <= 1e-4 {
        0.0
    } else if (max - r).abs() < 1e-4 {
        60.0 * (((g - b) / d) % 6.0)
    } else if (max - g).abs() < 1e-4 {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    (if h < 0.0 { h + 360.0 } else { h }, s, max)
}

fn rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r, g, b].map(|value| ((value + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// How a picture becomes a centred square: scaled to `scaled_width` by `scaled_height`, then the square of `side`
/// taken at `x`, `y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub scaled_width: u32,
    pub scaled_height: u32,
    pub x: u32,
    pub y: u32,
    pub side: u32,
}

/// A square of exactly `side` from the middle of a `width` by `height` picture, scaled to it (up too, as LiquidNotch);
/// None for an empty one.
pub fn fit(width: u32, height: u32, side: u32) -> Option<Fit> {
    let short = width.min(height);
    if short == 0 || side == 0 {
        return None;
    }
    // Rounded up, so that the long side covers the square.
    let scaled = |long: u32| (u64::from(long) * u64::from(side)).div_ceil(u64::from(short)) as u32;
    let (scaled_width, scaled_height) = (scaled(width), scaled(height));
    Some(Fit {
        scaled_width,
        scaled_height,
        x: (scaled_width - side) / 2,
        y: (scaled_height - side) / 2,
        side,
    })
}

/// When the cover is read again after `reads` reads found none (or only the song before's): at the poll's pace for the
/// first four, then ever less often. Players give it late, browsers sometimes seconds later; LiquidNotch gave up
/// after about a second.
pub fn retry_after(reads: u32) -> Duration {
    match reads {
        // Under the 250 ms between two polls, so that each of them reads.
        0..4 => Duration::from_millis(200),
        _ => Duration::from_millis(500) * (1 << (reads - 4).min(5)),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{DEFAULT_ACCENT, Fit, accent, fit, retry_after};

    #[test]
    fn a_late_cover_is_still_read() {
        let waits = [1, 3, 4, 5, 6, 30].map(|reads| retry_after(reads).as_millis());
        assert_eq!(waits, [200, 200, 500, 1000, 2000, 16000]);
        assert!(retry_after(u32::MAX) <= Duration::from_secs(16));
    }

    #[test]
    fn the_accent_is_the_vivid_colour_of_the_cover() {
        // Coral red in premultiplied BGRA.
        let red = [50_u8, 70, 235, 255].repeat(64 * 64);
        let [r, g, b] = accent(&red);
        assert!(r > 170 && r > g && r > b, "{r} {g} {b}");
        // Pure red is held to saturation .90 and value .95
        assert_eq!(accent(&[0_u8, 0, 255, 255].repeat(64 * 64)), [242, 24, 24]);
        // A muted one is lifted to saturation .55 and value .68
        assert_eq!(
            accent(&[71_u8, 71, 102, 255].repeat(64 * 64)),
            [173, 78, 78]
        );
        // Vivid red on a quarter of the cover outweighs the muted blue of the rest
        let mut mixed = [140_u8, 115, 98, 255].repeat(3 * 1024);
        mixed.extend([30_u8, 30, 220, 255].repeat(1024));
        assert_eq!(accent(&mixed), [220, 30, 30]);
        assert_eq!(
            accent(&[20_u8, 20, 20, 255].repeat(32 * 32)),
            DEFAULT_ACCENT
        );
        assert_eq!(accent(&[]), DEFAULT_ACCENT);
    }

    #[test]
    fn a_cover_is_the_centred_square_of_a_picture() {
        let square = |scaled_width, scaled_height, x, y, side| {
            Some(Fit {
                scaled_width,
                scaled_height,
                x,
                y,
                side,
            })
        };
        assert_eq!(fit(1280, 720, 160), square(285, 160, 62, 0, 160));
        assert_eq!(fit(100, 80, 160), square(200, 160, 20, 0, 160));
        assert_eq!(fit(600, 600, 160), square(160, 160, 0, 0, 160));
        assert_eq!(fit(0, 600, 160), None);
    }
}
