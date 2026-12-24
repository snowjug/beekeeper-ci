//! Pictures of the screen: made into PNG files and kept in Pictures/Beekeeper.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind as IoKind, Write};
use std::path::{Component, Path, PathBuf};

use beekeeper_core::actions::{ErrorKind, Picture, SystemError};
use beekeeper_core::circle::Crop;
use beekeeper_core::cover;
use beekeeper_core::scroll::engine::Area;
#[cfg(any(windows, target_os = "linux"))]
use beekeeper_core::scroll::service::Shown;

use crate::process::Gate;

/// Names that are tried for one picture ("… (2).png").
const NAME_ATTEMPTS: u32 = 50;

pub(crate) fn failed(message: &str) -> SystemError {
    SystemError::new(ErrorKind::Failed, message)
}

pub(crate) fn not_captured() -> SystemError {
    failed("Could not capture the screen.")
}

/// A picture of rows of four bytes a pixel, blue first, as Windows and X11 give them. It is encoded for speed: the
/// preview waits for it, and files are only a few times larger than the slowest encoding would make them.
pub fn from_bgrx(width: u32, height: u32, pixels: &[u8]) -> Result<Picture, SystemError> {
    let count = u64::from(width) * u64::from(height);
    if count == 0 || pixels.len() as u64 != count * 4 {
        return Err(not_captured());
    }
    let mut rgb = vec![0u8; pixels.len() / 4 * 3];
    let from = pixels.as_chunks::<4>().0;
    for (to, from) in rgb.as_chunks_mut::<3>().0.iter_mut().zip(from) {
        *to = [from[2], from[1], from[0]];
    }
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&rgb))
        .map_err(|_| not_captured())?;
    Ok(Picture {
        png,
        width,
        height,
        shows: None,
        asked: 0,
    })
}

/// A picture of the whole of `screen`, which it notes: the Studio opens on it wherever the pointer goes meanwhile.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn of_screen(screen: Area, pixels: &[u8]) -> Result<Picture, SystemError> {
    let width = u32::try_from(screen.width).map_err(|_| not_captured())?;
    let height = u32::try_from(screen.height).map_err(|_| not_captured())?;
    let picture = from_bgrx(width, height, pixels)?;
    Ok(Picture {
        shows: Some(Shown {
            screen,
            target: None,
        }),
        ..picture
    })
}

/// The width and height that a PNG's header says.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let header = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    if header.get(4..8)? != b"IHDR" {
        return None;
    }
    let number = |at: usize| Some(u32::from_be_bytes(header.get(at..at + 4)?.try_into().ok()?));
    Some((number(8)?, number(12)?))
}

/// Writes `png` to a new file "`stem`.png" in `folder`, with a number after the name when it is taken. A file that is
/// there is never written over, and no half of a picture is left. Inside `guarded`, its gate is asked before each change:
/// a folder on a share that hangs may answer, or fail so that the next one is tried, long after a stop.
pub fn save(folder: &Path, stem: &str, png: &[u8]) -> Result<PathBuf, SystemError> {
    let gate = Gate::current();
    gate.check()?;
    fs::create_dir_all(folder)
        .map_err(|_| failed("Could not make the Pictures/Beekeeper folder."))?;
    for attempt in 1..=NAME_ATTEMPTS {
        let name = if attempt == 1 {
            format!("{stem}.png")
        } else {
            format!("{stem} ({attempt}).png")
        };
        let path = folder.join(name);
        gate.check()?;
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Err(error) if error.kind() == IoKind::AlreadyExists => continue,
            Err(_) => break,
            Ok(mut file) => {
                if let Err(why) = gate.check() {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(why);
                }
                if file.write_all(png).and_then(|()| file.sync_all()).is_ok() {
                    return Ok(path);
                }
                drop(file);
                let _ = fs::remove_file(&path);
                break;
            }
        }
    }
    Err(failed("Could not save the screenshot."))
}

/// The pixels of a PNG of a screen, four bytes each, as the clipboard takes them.
pub fn rgba(png: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut data = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut data).ok()?;
    data.truncate(frame.buffer_size());
    let data = match frame.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255])
            .collect(),
        _ => return None,
    };
    Some((
        usize::try_from(frame.width).ok()?,
        usize::try_from(frame.height).ok()?,
        data,
    ))
}

/// The PNG with `boxes`, in its pixels, painted black; none for what is no picture.
pub fn black_out(png: &[u8], boxes: &[Area]) -> Option<Vec<u8>> {
    let (width, height, mut pixels) = rgba(png)?;
    cover::paint(&mut pixels, width, boxes);
    let mut painted = Vec::new();
    let mut encoder = png::Encoder::new(
        &mut painted,
        u32::try_from(width).ok()?,
        u32::try_from(height).ok()?,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .ok()?
        .write_image_data(&pixels)
        .ok()?;
    Some(painted)
}

/// The part `crop` of a PNG picture enlarged `factor` times (bilinear), as rows of RGBA; none for what is no picture or
/// a part that is not in it.
pub fn part_of(png: &[u8], crop: Crop, factor: f64) -> Option<(u32, u32, Vec<u8>)> {
    let (width, height, pixels) = rgba(png)?;
    let [x, y, across, down] =
        [crop.x, crop.y, crop.width, crop.height].map(|side| usize::try_from(side).unwrap_or(0));
    if across == 0 || down == 0 || x.checked_add(across)? > width || y.checked_add(down)? > height {
        return None;
    }
    let cut: Vec<u8> = pixels
        .chunks_exact(width * 4)
        .skip(y)
        .take(down)
        .flat_map(|row| &row[x * 4..(x + across) * 4])
        .copied()
        .collect();
    let scaled = |side: usize| ((side as f64 * factor).round() as usize).max(1);
    let (to_across, to_down) = (scaled(across), scaled(down));
    if to_across == across && to_down == down {
        return Some((crop.width, crop.height, cut));
    }
    // Where each pixel of the larger copy is taken from: the two nearest and how far between them.
    let places = |to: usize, from: usize| -> Vec<(usize, usize, f64)> {
        (0..to)
            .map(|at| {
                let place = ((at as f64 + 0.5) * from as f64 / to as f64 - 0.5)
                    .clamp(0.0, (from - 1) as f64);
                let first = place.floor() as usize;
                (first, (first + 1).min(from - 1), place - first as f64)
            })
            .collect()
    };
    let columns = places(to_across, across);
    let mut enlarged = Vec::with_capacity(to_across * to_down * 4);
    for (top, bottom, down_by) in places(to_down, down) {
        for &(left, right, along) in &columns {
            for channel in 0..4 {
                let at = |row: usize, column: usize| {
                    f64::from(cut[(row * across + column) * 4 + channel])
                };
                let upper = at(top, left) * (1.0 - along) + at(top, right) * along;
                let lower = at(bottom, left) * (1.0 - along) + at(bottom, right) * along;
                enlarged.push((upper * (1.0 - down_by) + lower * down_by).round() as u8);
            }
        }
    }
    Some((
        u32::try_from(to_across).ok()?,
        u32::try_from(to_down).ok()?,
        enlarged,
    ))
}

/// Rows of RGBA as a PNG.
pub fn png_of(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(rgba))
        .ok()?;
    Some(png)
}

/// Replaces the content of a file of `folder` by `png`, never leaving half of it. Inside `guarded`, its gate is asked
/// before each change.
pub fn overwrite(folder: &Path, path: &Path, png: &[u8]) -> Result<(), SystemError> {
    let not_saved = || failed("Could not save the screenshot.");
    if !inside(folder, path) {
        return Err(not_saved());
    }
    let gate = Gate::current();
    gate.check()?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let written = fs::write(&temporary, png);
    if let Err(why) = gate.check() {
        let _ = fs::remove_file(&temporary);
        return Err(why);
    }
    let written = written.and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written.map_err(|_| not_saved())
}

/// Whether `path` is a file inside `folder`, links followed. What is not written under `folder` is refused before the
/// disk is looked at: only resolving `\\host\share` already signs in to that host.
pub fn inside(folder: &Path, path: &Path) -> bool {
    if !path.starts_with(folder) || path.components().any(|part| part == Component::ParentDir) {
        return false;
    }
    let (Ok(folder), Ok(path)) = (fs::canonicalize(folder), fs::canonicalize(path)) else {
        return false;
    };
    path != folder && path.starts_with(folder) && path.is_file()
}
