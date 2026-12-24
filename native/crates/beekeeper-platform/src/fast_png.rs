//! A screen's PNG made on several threads: a 4K one took 60 ms on one, and the preview waits for it. Each band of rows
//! is filtered (each row against the one above) and deflated on its own, and the streams are joined as one.

use std::io::Write;
use std::thread;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

/// The fewest rows worth a thread of their own: a 1080p screen takes four, as more of them only waited on a busy machine.
const ROWS_A_THREAD: usize = 270;
const MOST_THREADS: usize = 8;
const ADLER: u32 = 65521;

/// The RGB PNG of `width` x `height` pixels of four bytes, blue first, as Windows and X11 give them.
pub(crate) fn from_bgrx(width: u32, height: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let (across, down) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    if across == 0 || down == 0 || across.checked_mul(down)?.checked_mul(4)? != pixels.len() {
        return None;
    }
    let threads = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MOST_THREADS)
        .min(down / ROWS_A_THREAD)
        .max(1);
    let rows = down.div_ceil(threads);
    let bands: Vec<Option<Band>> = thread::scope(|scope| {
        let working: Vec<_> = (0..down)
            .step_by(rows)
            .map(|from| {
                let to = (from + rows).min(down);
                scope.spawn(move || band(across, pixels, from, to, to == down))
            })
            .collect();
        working
            .into_iter()
            .map(|thread| thread.join().ok().flatten())
            .collect()
    });
    // A zlib stream: its header, the bands' deflated data and the Adler-32 of all the filtered rows.
    let mut stream = vec![0x78, 0x01];
    let mut adler = 1;
    for band in bands {
        let band = band?;
        stream.extend_from_slice(&band.data);
        adler = combined(adler, band.adler, band.length);
    }
    stream.extend_from_slice(&adler.to_be_bytes());
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    // Eight bits a channel, RGB, deflate, adaptive filtering, no interlace.
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &header)?;
    chunk(&mut png, b"IDAT", &stream)?;
    chunk(&mut png, b"IEND", &[])?;
    Some(png)
}

struct Band {
    data: Vec<u8>,
    adler: u32,
    /// How many filtered bytes `data` holds.
    length: usize,
}

/// The rows `from..to`, filtered and deflated; the `last` band ends the stream, the others end on a whole byte.
fn band(width: usize, pixels: &[u8], from: usize, to: usize, last: bool) -> Option<Band> {
    let line = width * 4;
    let black = vec![0; line];
    let mut filtered = vec![0u8; 1 + width * 3];
    // The Up filter.
    filtered[0] = 2;
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
    let mut adler = 1;
    for row in from..to {
        let here = &pixels[row * line..(row + 1) * line];
        let above = match row.checked_sub(1) {
            Some(up) => &pixels[up * line..row * line],
            None => &black,
        };
        let to_rgb = filtered[1..].as_chunks_mut::<3>().0;
        let both = here.as_chunks::<4>().0.iter().zip(above.as_chunks::<4>().0);
        for (out, (pixel, up)) in to_rgb.iter_mut().zip(both) {
            *out = [
                pixel[2].wrapping_sub(up[2]),
                pixel[1].wrapping_sub(up[1]),
                pixel[0].wrapping_sub(up[0]),
            ];
        }
        adler = summed(adler, &filtered);
        encoder.write_all(&filtered).ok()?;
    }
    let data = if last {
        encoder.finish().ok()?
    } else {
        // A sync flush; what the encoder writes when it is dropped is not wanted.
        encoder.flush().ok()?;
        std::mem::take(encoder.get_mut())
    };
    Some(Band {
        data,
        adler,
        length: (to - from) * filtered.len(),
    })
}

fn summed(adler: u32, data: &[u8]) -> u32 {
    let (mut a, mut b) = (adler & 0xffff, adler >> 16);
    // The most bytes whose sums fit before the remainder is taken.
    for part in data.chunks(5552) {
        for &byte in part {
            a += u32::from(byte);
            b += a;
        }
        a %= ADLER;
        b %= ADLER;
    }
    b << 16 | a
}

/// The Adler-32 of two runs of bytes, from the sum of each and the length of the second (zlib's `adler32_combine`).
fn combined(first: u32, second: u32, length: usize) -> u32 {
    let rest = (length % ADLER as usize) as u32;
    let a = ((first & 0xffff) + (second & 0xffff) + ADLER - 1) % ADLER;
    let moved = (u64::from(rest) * u64::from(first & 0xffff)) % u64::from(ADLER);
    let b = (u64::from(first >> 16) + u64::from(second >> 16) + moved + u64::from(ADLER)
        - u64::from(rest))
        % u64::from(ADLER);
    (b as u32) << 16 | a
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) -> Option<()> {
    png.extend_from_slice(&u32::try_from(data.len()).ok()?.to_be_bytes());
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let mut crc = Crc::new();
    crc.update(kind);
    crc.update(data);
    png.extend_from_slice(&crc.sum().to_be_bytes());
    Some(())
}
