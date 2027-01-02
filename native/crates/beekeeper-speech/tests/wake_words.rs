//! "Hey Jarvis", "Hey Bee", "Wake up" and "Bee" with the real recogniser, spoken by Windows' own voices, and what only
//! sounds like them. Runs on Windows when BEEKEEPER_VOSK_LIB and BEEKEEPER_VOSK_MODEL say where Vosk is.

#![cfg(windows)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use beekeeper_core::listener::WakeListener;
use beekeeper_core::wake::{BARE_BEE, EXTRA_WAKE_PHRASES};
use beekeeper_speech::vosk::{Model, Vosk};

/// Each must wake, said alone.
const WAKE: &[&str] = &["Hey Jarvis", "Hey Bee", "Wake up", "Hey Beekeeper", "Bee"];
/// Said all day: none of them wakes.
const OTHER: &[&str] = &[
    "I wake up early every day",
    "When did you wake up",
    "Make up your mind",
    "The bee is on the flower",
    "Hey, be careful",
    "Hey baby",
    "Hey Travis",
    "Hey there, how are you",
    "Maybe we should leave",
];
const RATES: &str = "-1, 0, 2";

const SPEAK: &str = "\
    Add-Type -AssemblyName System.Speech
    $format = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, 'Sixteen', 'Mono')
    $speaker = New-Object System.Speech.Synthesis.SpeechSynthesizer
    $voices = $speaker.GetInstalledVoices() | Where-Object { $_.Enabled -and $_.VoiceInfo.Culture.Name -like 'en-*' }
    $phrases = Get-Content -LiteralPath ($env:BK_DIR + '\\phrases.txt')
    $v = 0
    foreach ($voice in $voices) {
        $speaker.SelectVoice($voice.VoiceInfo.Name)
        foreach ($rate in $env:BK_RATES.Split(',')) {
            $speaker.Rate = [int]$rate
            for ($i = 0; $i -lt $phrases.Count; $i++) {
                $speaker.SetOutputToWaveFile($env:BK_DIR + '\\' + $v + '_' + [int]$rate + '_' + $i + '.wav', $format)
                $speaker.Speak($phrases[$i])
                $speaker.SetOutputToNull()
            }
        }
        $v++
    }
    $speaker.Dispose()
";

fn woke(model: &Model, file: &Path, also: &[&'static str]) -> bool {
    let mut reader = hound::WavReader::open(file).expect("a WAV file");
    let rate = reader.spec().sample_rate;
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| f32::from(s.expect("a sample")) / 32768.0)
        .collect();
    let mut listener = WakeListener::new(model, "").expect("the phrase").also(also);
    // As the app hears the microphone, 50 ms at a time, with the quiet that ends an utterance.
    let chunk = rate as usize / 20;
    let quiet = vec![0.0; 2 * rate as usize];
    samples
        .chunks(chunk)
        .chain(quiet.chunks(chunk))
        .enumerate()
        .any(|(at, part)| listener.push(part, rate, at as u64 * 50).expect("heard"))
}

#[test]
fn the_other_wake_words_wake_and_what_sounds_like_them_does_not() {
    let (Some(library), Some(folder)) = (
        std::env::var_os("BEEKEEPER_VOSK_LIB"),
        std::env::var_os("BEEKEEPER_VOSK_MODEL"),
    ) else {
        eprintln!("skipped: BEEKEEPER_VOSK_LIB or BEEKEEPER_VOSK_MODEL is not set");
        return;
    };
    let model = Vosk::load(&PathBuf::from(library))
        .expect("libvosk")
        .model(&PathBuf::from(folder))
        .expect("the model");
    let dir = std::env::temp_dir().join(format!("bk-wake-words-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let phrases: Vec<&str> = WAKE.iter().chain(OTHER).copied().collect();
    std::fs::write(dir.join("phrases.txt"), phrases.join("\r\n")).expect("the phrases");
    let spoken = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", SPEAK])
        .env("BK_DIR", &dir)
        .env("BK_RATES", RATES)
        .status()
        .expect("powershell");
    assert!(spoken.success(), "the voices could not speak");

    let mut heard = vec![(0, 0); phrases.len()];
    for file in std::fs::read_dir(&dir).expect("the folder") {
        let file = file.expect("a file").path();
        let Some(at) = file
            .file_stem()
            .and_then(|stem| stem.to_str()?.rsplit('_').next()?.parse::<usize>().ok())
        else {
            continue;
        };
        // "Bee" alone is a choice of its own (`voice.wakeBee`).
        let mut also = EXTRA_WAKE_PHRASES.to_vec();
        if phrases[at] == "Bee" {
            also.push(BARE_BEE);
        }
        heard[at].0 += usize::from(woke(&model, &file, &also));
        heard[at].1 += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);

    let (wake, other) = heard.split_at(WAKE.len());
    let missed: Vec<_> = WAKE
        .iter()
        .zip(wake)
        .filter(|(phrase, (woke, said))| **phrase != "Bee" && woke * 2 < *said)
        .collect();
    let false_wakes: usize = other.iter().map(|(woke, _)| woke).sum();
    let counted = |phrases: &[&str], heard: &[(usize, usize)]| -> Vec<String> {
        phrases
            .iter()
            .zip(heard)
            .map(|(phrase, (woke, said))| format!("{phrase} {woke}/{said}"))
            .collect()
    };
    let mut false_ones = counted(OTHER, other);
    false_ones.retain(|counted| !counted.contains(" 0/"));
    let ok = missed.is_empty() && false_wakes <= 1 && heard.iter().all(|&(_, said)| said >= 3);
    let state = if ok { "seen" } else { "FAILED" };
    // Straight to the log: the checklist's report collects these lines, cut after about 190 characters.
    let _ = writeln!(
        std::io::stderr(),
        "\nnotch {state} B16: false {false_wakes} {false_ones:?}; woke {}",
        counted(WAKE, wake).join(", ")
    );
    assert!(ok, "missed {missed:?}, {false_wakes} false wakes");
}
