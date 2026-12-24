//! Reading the text in a picture with Windows' own OCR (`Windows.Media.Ocr`), which needs no download.

use beekeeper_core::actions::SystemError;
use beekeeper_core::circle::{Crop, Line};

use crate::screen;

/// What is read in the part `crop` of a PNG picture enlarged `factor` times, in the pixels of that enlarged part; and the
/// factor that was used, which the largest picture that the reader takes may bring down.
#[cfg(windows)]
pub fn read_text(png: &[u8], crop: Crop, factor: f64) -> Result<(Vec<Line>, f64), SystemError> {
    let largest = windows::Media::Ocr::OcrEngine::MaxImageDimension().unwrap_or(2600);
    let side = f64::from(crop.width.max(crop.height).max(1));
    let factor = factor.min(f64::from(largest) / side);
    let (width, height, mut pixels) = screen::part_of(png, crop, factor)
        .ok_or_else(|| screen::failed("That part of the screen could not be read."))?;
    // The reader takes blue first.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let lines = in_apartment(|| recognize(&pixels, width, height)).map_err(|error| {
        eprintln!("The text could not be read: {error}");
        screen::failed("Windows could not read the text here.")
    })?;
    Ok((beekeeper_core::circle::joined(lines), factor))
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

#[cfg(windows)]
fn recognize(bgra: &[u8], width: u32, height: u32) -> windows::core::Result<Vec<Line>> {
    use beekeeper_core::bar::Rect;
    use beekeeper_core::circle::Word;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;
    use windows::core::HSTRING;

    let bytes = CryptographicBuffer::CreateFromByteArray(bgra)?;
    let side = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &bytes,
        BitmapPixelFormat::Bgra8,
        side(width),
        side(height),
    )?;
    // The user's languages; English where none of them can be read.
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| {
        OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from("en-US"))?)
    })?;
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
