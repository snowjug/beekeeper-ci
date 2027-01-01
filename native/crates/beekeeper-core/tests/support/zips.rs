//! A ZIP as Office writes one: local headers and data, the central directory and the end record.

#![allow(dead_code)]

use std::io::Write as _;

use flate2::Compression;
use flate2::write::DeflateEncoder;

pub struct Part<'a> {
    pub name: &'a str,
    pub content: &'a [u8],
    /// What the directory says the size is, when it lies.
    pub claimed: Option<u32>,
}

pub fn part<'a>(name: &'a str, content: &'a str) -> Part<'a> {
    Part {
        name,
        content: content.as_bytes(),
        claimed: None,
    }
}

pub fn zipped(parts: &[Part]) -> Vec<u8> {
    let (mut local, mut central) = (Vec::new(), Vec::new());
    for part in parts {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(part.content).unwrap();
        let data = encoder.finish().unwrap();
        let size = part.claimed.unwrap_or(part.content.len() as u32);
        // The fields that both headers share: flags, method, time, date, checksum, sizes, length of the name.
        let mut shared = [0_u8; 2].to_vec();
        shared.extend(8_u16.to_le_bytes());
        shared.extend([0; 8]);
        shared.extend((data.len() as u32).to_le_bytes());
        shared.extend(size.to_le_bytes());
        shared.extend((part.name.len() as u16).to_le_bytes());

        central.extend(0x0201_4b50_u32.to_le_bytes());
        central.extend([0; 4]);
        central.extend(&shared);
        central.extend([0; 12]);
        central.extend((local.len() as u32).to_le_bytes());
        central.extend(part.name.as_bytes());

        local.extend(0x0403_4b50_u32.to_le_bytes());
        local.extend([0; 2]);
        local.extend(&shared);
        local.extend([0; 2]);
        local.extend(part.name.as_bytes());
        local.extend(data);
    }
    let mut end = 0x0605_4b50_u32.to_le_bytes().to_vec();
    end.extend([0; 4]);
    end.extend((parts.len() as u16).to_le_bytes());
    end.extend((parts.len() as u16).to_le_bytes());
    end.extend((central.len() as u32).to_le_bytes());
    end.extend((local.len() as u32).to_le_bytes());
    end.extend([0; 2]);
    [local, central, end].concat()
}
