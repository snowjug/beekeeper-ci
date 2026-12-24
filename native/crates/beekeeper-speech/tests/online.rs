//! The streaming recogniser against the real library and model. Runs when the environment says where they are:
//! BEEKEEPER_SHERPA_LIB (the library file) and BEEKEEPER_KROKO_MODEL (the model folder, with test_wavs/0.wav).

use std::path::PathBuf;
use std::time::Instant;

use beekeeper_core::hotwords::hotwords;
use beekeeper_core::listening::Streaming;
use beekeeper_speech::online::Online;

#[test]
fn hears_words_as_the_audio_comes_and_at_once_at_its_end() {
    let (Some(library), Some(folder)) = (
        std::env::var_os("BEEKEEPER_SHERPA_LIB").map(PathBuf::from),
        std::env::var_os("BEEKEEPER_KROKO_MODEL").map(PathBuf::from),
    ) else {
        eprintln!("skipped: BEEKEEPER_SHERPA_LIB or BEEKEEPER_KROKO_MODEL is not set");
        return;
    };
    let mut reader = hound::WavReader::open(folder.join("test_wavs/0.wav")).expect("a WAV");
    let rate = reader.spec().sample_rate;
    let speech: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| f32::from(s.expect("a sample")) / 32768.0)
        .collect();

    let online = Online::load(&library, &folder, 2).expect("the recogniser");
    let hotwords = hotwords(["whatsapp", "youtube", "visual studio code"]);
    let mut stream = online.stream(&hotwords).expect("a stream");
    let mut early = String::new();
    let started = Instant::now();
    for chunk in speech.chunks(rate as usize / 50) {
        let words = stream.accept(chunk, rate);
        if early.is_empty() {
            early = words;
        }
    }
    let padded = Instant::now();
    let words = stream.accept(&vec![0.0; rate as usize * 2 / 5], rate);
    eprintln!(
        "{words:?} ({} ms of audio in {} ms, the end in {} ms)",
        speech.len() * 1000 / rate as usize,
        started.elapsed().as_millis(),
        padded.elapsed().as_millis()
    );
    assert!(words.split_whitespace().count() > 3, "{words:?}");
    assert!(
        !early.is_empty() && early != words,
        "words came as the audio did: {early:?}"
    );
    stream.reset();
    assert_eq!(stream.accept(&vec![0.0; rate as usize / 2], rate), "");
}
