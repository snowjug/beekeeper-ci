//! The voice path timed, stage by stage, on recordings of requests: the wake (where libvosk and its model are given),
//! the listening with the streaming recogniser and hot words, the end of speech and what the command engine reads, all
//! as the app does them. The audio arrives in real time on a simulated clock: a chunk is read once it has arrived and
//! the one before is done.
//!
//! usage: cargo run --release --example listen_bench -- <sherpa library> <Kroko folder> [<libvosk> <Vosk model>] < list
//!
//! With libvosk and its model the listening also shows its words, as the app does (the first words' time).
//!
//! `list`: one 16-bit mono WAV file per line. With libvosk and its model each must say the wake phrase first, and a
//! missed one fails the run; requests without it are timed in a run without them, as after the hotkey.
//! BEEKEEPER_LATENCY_BUDGET_MS: fail when the median from the last word to the decision is more, over the requests that
//! are commands. BEEKEEPER_BENCH_THREADS: the recogniser's threads, BEEKEEPER_BENCH_HOTWORDS: more hot words, to
//! compare. BEEKEEPER_BENCH_OWN_WORDS: every recording is a search, a name or a question, and a run in which one would
//! be taken as heard, with no second hearing by a larger recogniser, fails.

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::time::Instant;

use beekeeper_core::apps::{AppKind, InstalledApp, site_names, windows_builtins};
use beekeeper_core::cloud_speech::worth_hearing_again;
use beekeeper_core::commands::{self, Context};
use beekeeper_core::hotwords::hotwords;
use beekeeper_core::listener::WakeListener;
use beekeeper_core::listening::{Event, Listening, Mode, judge};
use beekeeper_core::reflex::Habits;
use beekeeper_speech::engine::threads;
use beekeeper_speech::online::Online;
use beekeeper_speech::vosk::{Model, Vosk};
use chrono::{Local, Utc};

/// The audio the app keeps and the chunks it listens in.
const CHUNK: f64 = 0.02;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [library, folder, rest @ ..] = args.as_slice() else {
        return Err(
            "usage: listen_bench <sherpa library> <Kroko folder> [<libvosk> <Vosk model>]".into(),
        );
    };
    let loading = Instant::now();
    // To measure what more threads give.
    let threads = std::env::var("BEEKEEPER_BENCH_THREADS")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or_else(threads);
    let online = Online::load(Path::new(library), Path::new(folder), threads)?;
    let wake = match rest {
        [library, model] => Some(Vosk::load(Path::new(library))?.model(Path::new(model))?),
        _ => None,
    };
    commands::warm_up();
    eprintln!("loaded in {} ms", loading.elapsed().as_millis());

    let mut names: Vec<&str> = vec!["Brave", "Chrome", "Edge", "Firefox", "YouTube", "WhatsApp"];
    names.extend(site_names().map(|name| name as &str));
    let apps: Vec<InstalledApp> = windows_builtins()
        .into_iter()
        .map(|builtin| InstalledApp::new(builtin.name, AppKind::Builtin, builtin.target))
        .collect();
    names.extend(apps.iter().map(|app| app.name.as_str()));
    // To measure what more hot words give: phrases apart by commas.
    let more = std::env::var("BEEKEEPER_BENCH_HOTWORDS").unwrap_or_default();
    names.extend(more.split(',').filter(|phrase| !phrase.is_empty()));
    let hotwords = hotwords(names);
    let mut ends = Vec::new();
    let mut waits = Vec::new();
    let mut decodes = Vec::new();
    let mut missed = 0;
    let own_words = std::env::var_os("BEEKEEPER_BENCH_OWN_WORDS").is_some();
    let mut taken = Vec::new();
    println!("wake_ms\tpartial_ms\tlikely_ms\tend_ms\twait_ms\tdecode_ms\tcommand\twords\tfile");
    for line in std::io::stdin().lock().lines() {
        let file = PathBuf::from(line?);
        let (audio, rate) = read(&file)?;
        let timed = time(&audio, rate, &online, wake.as_ref(), &hotwords, &apps)?;
        let slept = wake.is_some() && timed.wake.is_none();
        missed += usize::from(slept);
        let id = command(&timed.words);
        if own_words && !worth_hearing_again(&timed.words, &context(), &apps) {
            taken.push(format!("{}: {}", file.display(), timed.words));
        }
        if let (Some(_), Some(end), Some(wait)) = (id, timed.end, timed.wait) {
            ends.push(end);
            waits.push(wait);
            decodes.push(timed.decode);
        }
        let ms = |value: Option<i64>| value.map_or("-".to_string(), |v| v.to_string());
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            if slept {
                "missed".to_string()
            } else {
                ms(timed.wake)
            },
            ms(timed.partial),
            ms(timed.likely),
            ms(timed.end),
            ms(timed.wait),
            timed.decode,
            id.unwrap_or("-"),
            timed.words,
            file.display()
        );
    }
    if ends.is_empty() {
        if missed > 0 {
            eprintln!("the wake word was missed {missed} times");
        } else {
            eprintln!("no command was heard");
        }
        std::process::exit(1);
    }
    let ends_count = ends.len();
    let [end, wait, decode] = [ends, waits, decodes].map(|mut times| {
        times.sort_unstable();
        (
            times[times.len() / 2],
            times[(times.len() * 9).div_ceil(10) - 1],
        )
    });
    println!(
        "{} commands, median and p90: last word to decision {} and {} ms; of it, silence waited for {} and {} ms; longest \
         decode {} and {} ms",
        ends_count, end.0, end.1, wait.0, wait.1, decode.0, decode.1
    );
    if missed > 0 {
        eprintln!("the wake word was missed {missed} times");
        std::process::exit(1);
    }
    if !taken.is_empty() {
        eprintln!("taken as heard, with no second hearing: {taken:?}");
        std::process::exit(1);
    }
    if let Some(budget) = std::env::var("BEEKEEPER_LATENCY_BUDGET_MS")
        .ok()
        .and_then(|b| b.parse::<i64>().ok())
        && end.0 > budget
    {
        eprintln!("over the budget of {budget} ms");
        std::process::exit(1);
    }
    Ok(())
}

fn context() -> Context<'static> {
    Context {
        now: Utc::now().timestamp_millis(),
        zone: &Local,
        heard: true,
        turns: &[],
    }
}

fn command(words: &str) -> Option<&'static str> {
    commands::parse(words, &context()).map(|intent| intent.id)
}

fn read(file: &Path) -> Result<(Vec<f32>, u32), Box<dyn std::error::Error>> {
    let mut reader = hound::WavReader::open(file)?;
    let spec = reader.spec();
    if (spec.channels, spec.bits_per_sample) != (1, 16) {
        return Err(format!("{}: not 16-bit mono", file.display()).into());
    }
    let samples = reader
        .samples::<i16>()
        .map(|s| s.map(|s| f32::from(s) / 32768.0))
        .collect::<Result<_, _>>()?;
    Ok((samples, spec.sample_rate))
}

/// Where the speech starts and ends, in seconds, by the loudness of 20 ms frames against the quietest.
fn speech(audio: &[f32], rate: u32) -> (f64, f64) {
    let frame = (rate / 50).max(1) as usize;
    let levels: Vec<f32> = audio
        .chunks(frame)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted.get(sorted.len() / 10).copied().unwrap_or(0.0);
    let loud = |level: &f32| *level > (floor * 4.0).max(0.02);
    let first = levels.iter().position(loud).unwrap_or(0);
    let last = levels
        .iter()
        .rposition(loud)
        .map_or(levels.len(), |i| i + 1);
    (first as f64 * CHUNK, last as f64 * CHUNK)
}

#[derive(Default)]
struct Timed {
    /// From the end of the wake phrase to the wake.
    wake: Option<i64>,
    /// From the start of the speech to the first words.
    partial: Option<i64>,
    /// From the last word to what could be got ready (negative: before it).
    likely: Option<i64>,
    /// From the last word to the decision.
    end: Option<i64>,
    /// The same without the time decoding took: the silence waited for.
    wait: Option<i64>,
    /// The longest time one chunk of audio took (a flush, mostly).
    decode: i64,
    words: String,
}

fn time(
    audio: &[f32],
    rate: u32,
    online: &Online,
    wake: Option<&Model>,
    hotwords: &str,
    apps: &[InstalledApp],
) -> Result<Timed, Box<dyn std::error::Error>> {
    let ms = |seconds: f64| (seconds * 1000.0).round() as i64;
    let mut timed = Timed::default();
    let (mut start, end) = speech(audio, rate);
    let mut padded = audio.to_vec();
    padded.resize(audio.len() + 3 * rate as usize, 0.0);
    let mut clock = 0.0;
    let mut from = 0;
    if let Some(model) = wake {
        let mut listener = WakeListener::new(model, "").ok_or("not a wake phrase")?;
        let size = rate as usize / 20;
        for (at, chunk) in padded.chunks(size).enumerate() {
            clock = f64::max(clock, ((at + 1) * size) as f64 / f64::from(rate));
            let reading = Instant::now();
            let woke = listener.push(chunk, rate, at as u64 * 50)?;
            clock += reading.elapsed().as_secs_f64();
            if woke {
                // The listening starts where the phrase ended, as the shared microphone gives it.
                let phrase_end = (((at + 1) * size) as f64 / f64::from(rate)
                    - f64::from(listener.ago_ms()) / 1000.0)
                    .max(0.0);
                timed.wake = Some(ms(clock - phrase_end));
                eprintln!(
                    "wake: {} ms of audio after the phrase, then {} ms of work",
                    ms(((at + 1) * size) as f64 / f64::from(rate) - phrase_end),
                    ms(clock - ((at + 1) * size) as f64 / f64::from(rate))
                );
                from = (phrase_end * f64::from(rate)) as usize;
                start = start.max(phrase_end);
                break;
            }
        }
        // The app would never start listening.
        if timed.wake.is_none() {
            return Ok(timed);
        }
    }
    let size = (rate / 50) as usize;
    let mut listening = Listening::new(Mode::Command, online.stream(hotwords)?);
    if let Some(model) = wake {
        listening = listening.previewed(model.preview(rate)?);
    }
    let habits = Habits::default();
    let judge = |words: &str| {
        judge(
            Mode::Command,
            words,
            Utc::now().timestamp_millis(),
            &Local,
            &habits,
            apps,
        )
    };
    for (at, chunk) in padded[from.min(padded.len())..].chunks(size).enumerate() {
        let arrived = (from + (at + 1) * size) as f64 / f64::from(rate);
        clock = f64::max(clock, arrived);
        let reading = Instant::now();
        let events = listening.push(chunk, rate, &judge);
        let took = reading.elapsed().as_secs_f64();
        clock += took;
        timed.decode = timed.decode.max(ms(took));
        for event in events {
            match event {
                Event::Partial(words) | Event::Preview(words)
                    if !words.is_empty() && timed.partial.is_none() =>
                {
                    timed.partial = Some(ms(clock - start));
                }
                Event::Likely(_) => timed.likely = Some(ms(clock - end)),
                Event::Final(words) => {
                    timed.end = Some(ms(clock - end));
                    timed.wait = Some(ms(arrived - end));
                    timed.words = words;
                }
                _ => {}
            }
        }
        if listening.is_over() {
            break;
        }
    }
    Ok(timed)
}
