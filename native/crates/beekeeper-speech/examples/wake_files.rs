//! Runs the wake listener over recordings (16-bit mono WAV), 50 ms at a time as the app hears the microphone, and says
//! which ones woke it, and when: one line per file, "1" or "0", a tab, the time of the wake after the end of the
//! recording in milliseconds, a tab and the path.
//!
//! usage: cargo run --release --example wake_files -- <libvosk> <model folder> [phrase] [extras] [bee] < list-of-files
//! "extras" wakes on the extra words too (`EXTRA_WAKE_PHRASES`), "bee" on "bee" as well.

use std::io::BufRead;
use std::path::PathBuf;

use beekeeper_core::listener::WakeListener;
use beekeeper_core::wake::{BARE_BEE, EXTRA_WAKE_PHRASES};
use beekeeper_speech::vosk::Vosk;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let library = PathBuf::from(args.next().ok_or("where is libvosk?")?);
    let folder = PathBuf::from(args.next().ok_or("where is the model?")?);
    let phrase = args.next().unwrap_or_default();
    let also: Vec<&str> = args
        .flat_map(|word| match word.as_str() {
            "extras" => EXTRA_WAKE_PHRASES.to_vec(),
            "bee" => vec![BARE_BEE],
            _ => Vec::new(),
        })
        .collect();
    let model = Vosk::load(&library)?.model(&folder)?;
    for file in std::io::stdin().lock().lines() {
        let file = file?;
        let mut reader = hound::WavReader::open(&file)?;
        let spec = reader.spec();
        if (spec.channels, spec.bits_per_sample) != (1, 16) {
            return Err(format!("{file}: not 16-bit mono").into());
        }
        let samples = reader
            .samples::<i16>()
            .map(|s| s.map(|s| f32::from(s) / 32768.0))
            .collect::<Result<Vec<_>, _>>()?;
        let rate = spec.sample_rate;
        let mut listener = WakeListener::new(&model, &phrase)
            .ok_or("not a wake phrase")?
            .also(&also);
        // A tail of silence closes the speech gate, so that the last utterance ends.
        let tail = vec![0.0; 2 * rate as usize];
        let chunk = rate as usize / 20;
        let mut woke = None;
        for (at, part) in samples.chunks(chunk).chain(tail.chunks(chunk)).enumerate() {
            if listener.push(part, rate, at as u64 * 50)? && woke.is_none() {
                // How long after the end of the recording the wake came, in milliseconds (negative: before it).
                let heard = (at * chunk + part.len()) as i64 - samples.len() as i64;
                woke = Some(heard * 1000 / i64::from(rate));
            }
        }
        println!(
            "{}\t{}\t{file}",
            u8::from(woke.is_some()),
            woke.unwrap_or_default()
        );
    }
    Ok(())
}
