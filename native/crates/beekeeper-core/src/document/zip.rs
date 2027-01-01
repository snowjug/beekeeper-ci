//! Parts of a ZIP (a .docx, .pptx or .odt is one) read from its central directory (`zip.ts`): only those asked for,
//! stored or deflated, with a bound on every size. What is not understood (ZIP64, encryption, another method, sizes that
//! do not agree) is not read, never guessed.

use std::io::Read;

use flate2::read::DeflateDecoder;

/// The most entries of a directory that are read.
pub const MAX_ENTRIES: usize = 10_000;
const END: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;
const END_BYTES: usize = 22;
const CENTRAL_BYTES: usize = 46;
const LOCAL_BYTES: usize = 30;
/// A comment may follow the end record, of at most this many bytes.
const MAX_COMMENT: usize = 0xffff;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    method: u16,
    compressed: usize,
    size: usize,
    /// Where its local header begins.
    offset: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn end_record(bytes: &[u8]) -> Option<usize> {
    let from = bytes.len().checked_sub(END_BYTES)?;
    (from.saturating_sub(MAX_COMMENT)..=from)
        .rev()
        .find(|&at| u32_at(bytes, at) == Some(END))
}

/// The entries of the central directory, or None when the bytes are no ZIP that can be read here. An entry that is
/// encrypted is left out.
pub fn entries(bytes: &[u8]) -> Option<Vec<Entry>> {
    let end = end_record(bytes)?;
    let count = usize::from(u16_at(bytes, end + 10)?);
    let mut at = usize::try_from(u32_at(bytes, end + 16)?).ok()?;
    // The numbers that say "look elsewhere" (ZIP64), and more entries than are read.
    if count == 0xffff || at == 0xffff_ffff || count > MAX_ENTRIES {
        return None;
    }
    let mut entries = Vec::new();
    for _ in 0..count {
        if u32_at(bytes, at)? != CENTRAL {
            return None;
        }
        let flags = u16_at(bytes, at + 8)?;
        let method = u16_at(bytes, at + 10)?;
        let compressed = usize::try_from(u32_at(bytes, at + 20)?).ok()?;
        let size = usize::try_from(u32_at(bytes, at + 24)?).ok()?;
        let name_length = usize::from(u16_at(bytes, at + 28)?);
        let extra = usize::from(u16_at(bytes, at + 30)?);
        let comment = usize::from(u16_at(bytes, at + 32)?);
        let offset = usize::try_from(u32_at(bytes, at + 42)?).ok()?;
        let name_end = at.checked_add(CENTRAL_BYTES + name_length)?;
        let name = bytes.get(at + CENTRAL_BYTES..name_end)?;
        if flags & 1 == 0 {
            entries.push(Entry {
                name: String::from_utf8_lossy(name).into_owned(),
                method,
                compressed,
                size,
                offset,
            });
        }
        at = name_end + extra + comment;
    }
    Some(entries)
}

/// The bytes of an entry, or None when they are not as the directory says or are more than `max`.
pub fn read(bytes: &[u8], entry: &Entry, max: usize) -> Option<Vec<u8>> {
    if entry.size > max {
        return None;
    }
    let at = entry.offset;
    if u32_at(bytes, at)? != LOCAL {
        return None;
    }
    let start = at
        + LOCAL_BYTES
        + usize::from(u16_at(bytes, at + 26)?)
        + usize::from(u16_at(bytes, at + 28)?);
    let data = bytes.get(start..start.checked_add(entry.compressed)?)?;
    let out = match entry.method {
        0 if data.len() == entry.size => data.to_vec(),
        8 => {
            let mut out = Vec::new();
            // One byte more than the directory says, to tell a part that is longer.
            DeflateDecoder::new(data)
                .take(entry.size as u64 + 1)
                .read_to_end(&mut out)
                .ok()?;
            out
        }
        _ => return None,
    };
    (out.len() == entry.size).then_some(out)
}
