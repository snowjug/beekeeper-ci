//! Reading the text in a picture with Windows' own OCR (`Windows.Media.Ocr`), which needs no download.

use beekeeper_core::actions::SystemError;
use beekeeper_core::circle::{Crop, Line};

use crate::screen;

/// Room around what is read, in the colour of its corner: text that touches the edge is read badly (LiquidNotch's).
#[cfg(windows)]
const MARGIN: u32 = 24;

/// What is read in the part `crop` of a PNG picture enlarged `factor` times, in the pixels of that enlarged part; and the
/// factor that was used, which the largest picture that the reader takes may bring down. `NotFound` while Windows has
/// no language that it can read.
#[cfg(windows)]
pub fn read_text(png: &[u8], crop: Crop, factor: f64) -> Result<(Vec<Line>, f64), SystemError> {
    use beekeeper_core::actions::ErrorKind;

    let largest = windows::Media::Ocr::OcrEngine::MaxImageDimension().unwrap_or(2600);
    let side = f64::from(crop.width.max(crop.height).max(1));
    let factor = factor.min(f64::from(largest.saturating_sub(2 * MARGIN)) / side);
    let (width, height, pixels) = screen::part_of(png, crop, factor)
        .ok_or_else(|| screen::failed("That part of the screen could not be read."))?;
    let (width, height, mut pixels) = margined(width, height, &pixels);
    // The reader takes blue first.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let lines = in_apartment(|| match engine()? {
        Some(engine) => recognize(&engine, &pixels, width, height).map(Some),
        None => Ok(None),
    })
    .map_err(|error| {
        eprintln!("The text could not be read: {error}");
        screen::failed("Windows could not read the text here.")
    })?;
    let mut lines = lines.ok_or_else(|| {
        let message = "Windows can't read text yet: add a language in Settings > Time & language.";
        SystemError::new(ErrorKind::NotFound, message)
    })?;
    // Back into the part that was asked for.
    for word in lines.iter_mut().flat_map(|line| &mut line.words) {
        word.bbox.x -= f64::from(MARGIN);
        word.bbox.y -= f64::from(MARGIN);
    }
    Ok((beekeeper_core::circle::joined(lines), factor))
}

/// A picture of rows of four bytes a pixel with `MARGIN` around it, in the colour of its first pixel.
#[cfg(windows)]
fn margined(width: u32, height: u32, pixels: &[u8]) -> (u32, u32, Vec<u8>) {
    let (across, down) = (width + 2 * MARGIN, height + 2 * MARGIN);
    let corner = pixels.get(..4).unwrap_or(&[255; 4]);
    let mut around = corner.repeat(across as usize * down as usize);
    let (row, wide, margin) = (width as usize * 4, across as usize * 4, MARGIN as usize);
    for (at, line) in pixels.chunks_exact(row.max(4)).enumerate() {
        let from = (at + margin) * wide + margin * 4;
        around[from..from + line.len()].copy_from_slice(line);
    }
    (across, down, around)
}

/// `read` on a thread of its own in the multithreaded apartment: WinRT needs an apartment, and a worker that opened
/// something may be in a single-threaded one, where waiting for the answer could not return.
#[cfg(windows)]
fn in_apartment<T: Send>(
    read: impl FnOnce() -> windows::core::Result<T> + Send,
) -> windows::core::Result<T> {
    use windows::Win32::System::Com::COINIT_MULTITHREADED;

    std::thread::scope(|threads| {
        threads
            .spawn(|| {
                let _com = crate::windows_com::Com::new(COINIT_MULTITHREADED);
                read()
            })
            .join()
    })
    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// The user's languages; English where none of them can be read; none where Windows has no language to read with.
#[cfg(windows)]
fn engine() -> windows::core::Result<Option<windows::Media::Ocr::OcrEngine>> {
    use windows::Globalization::Language;
    use windows::Media::Ocr::OcrEngine;
    use windows::core::HSTRING;

    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(Some(engine));
    }
    let english = Language::CreateLanguage(&HSTRING::from("en-US"))?;
    Ok(OcrEngine::TryCreateFromLanguage(&english).ok())
}

#[cfg(windows)]
fn recognize(
    engine: &windows::Media::Ocr::OcrEngine,
    bgra: &[u8],
    width: u32,
    height: u32,
) -> windows::core::Result<Vec<Line>> {
    use beekeeper_core::bar::Rect;
    use beekeeper_core::circle::Word;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Security::Cryptography::CryptographicBuffer;

    let bytes = CryptographicBuffer::CreateFromByteArray(bgra)?;
    let side = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &bytes,
        BitmapPixelFormat::Bgra8,
        side(width),
        side(height),
    )?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let mut lines = Vec::new();
    for line in result.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let area = word.BoundingRect()?;
            words.push(Word {
                text: word.Text()?.to_string(),
                bbox: Rect {
                    x: area.X.into(),
                    y: area.Y.into(),
                    width: area.Width.into(),
                    height: area.Height.into(),
                },
            });
        }
        lines.push(Line { words });
    }
    Ok(lines)
}

/// Reading text needs Windows for now.
#[cfg(not(windows))]
pub fn read_text(_: &[u8], _: Crop, _: f64) -> Result<(Vec<Line>, f64), SystemError> {
    Err(crate::unsupported("Reading text needs Windows for now."))
}

/// The part `crop` of a PNG picture as a PNG of its own, to copy or save.
pub fn cut(png: &[u8], crop: Crop) -> Result<Vec<u8>, SystemError> {
    screen::part_of(png, crop, 1.0)
        .and_then(|(width, height, pixels)| screen::png_of(width, height, &pixels))
        .ok_or_else(|| screen::failed("That part of the screen could not be cut out."))
}
