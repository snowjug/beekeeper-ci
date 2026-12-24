//! One listening: the words as a streaming recogniser gives them, when the speaker is done (which depends on what was
//! said, see `pace`), and what may be got ready before. No audio device and no model here: the app gives both.

use serde_json::Value;

use crate::commands::{self, Context, Zone};
use crate::pace::{Pace, pace};

/// A recogniser that takes audio as it comes.
pub trait Streaming {
    /// Audio (-1.0 to 1.0, one channel); the words of the utterance so far.
    fn accept(&mut self, samples: &[f32], rate: u32) -> String;
    /// Starts a new utterance: what was said before is forgotten.
    fn reset(&mut self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// A request, which ends when it is complete.
    Command,
    /// The answer to a question.
    Answer,
    /// Push-to-talk: only `finish` ends it.
    Held,
    /// Text to be typed: each phrase ends at a short pause, and the listening goes on.
    Dictation,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The loudness of the last moment, 0..1.
    Level(f32),
    /// The speaker went quiet: the last words are being read.
    Quiet,
    /// All the words so far.
    Partial(String),
    /// Words that already make a command: what can't do harm may be got ready.
    Likely(String),
    /// The words of the request, or of a phrase of a dictation.
    Final(String),
    /// Nobody said anything. The listening is over.
    Nothing,
}

/// What the words so far are: how long their end is waited for, and whether they make a command.
pub type Judge<'a> = dyn Fn(&str) -> (Pace, bool) + 'a;

/// The quiet after which the recogniser is given silence, so that it says the last words at once.
const PAD_AFTER_MS: u32 = 100;
const PAD_MS: u32 = 400;
/// Words that stand this long are stable enough to get ready for.
const STABLE_MS: u32 = 200;
/// After this much speech a pause may be a breath in a long sentence.
const LONG_MS: u32 = 5000;
const LONG_QUIET_MS: u32 = 1000;
const PHRASE_QUIET_MS: u32 = 500;
const NO_SPEECH_MS: u32 = 8000;
const LONGEST_MS: u32 = 15_000;
const LONGEST_HELD_MS: u32 = 60_000;

/// Whether someone speaks, told by loudness against a noise floor that follows the room (`EndpointDetector`).
#[derive(Debug)]
struct Voice {
    floor: f32,
    candidate_ms: u32,
    spoke: bool,
    speech_ms: u32,
    quiet_ms: u32,
}

const LEAST_THRESHOLD: f32 = 0.012;
const FLOOR_MARGIN: f32 = 3.2;
/// Speech shorter than this is a knock or a click.
const LEAST_SPEECH_MS: u32 = 120;

impl Voice {
    fn new() -> Self {
        Voice {
            floor: 0.004,
            candidate_ms: 0,
            spoke: false,
            speech_ms: 0,
            quiet_ms: 0,
        }
    }

    fn push(&mut self, rms: f32, ms: u32) {
        self.floor = if rms < self.floor {
            rms
        } else {
            self.floor + (rms - self.floor) * (0.000_09 * ms as f32).min(1.0)
        };
        if rms > LEAST_THRESHOLD.max(self.floor * FLOOR_MARGIN) {
            self.quiet_ms = 0;
            self.candidate_ms += ms;
            if self.spoke {
                self.speech_ms += ms;
            } else if self.candidate_ms >= LEAST_SPEECH_MS {
                self.spoke = true;
                self.speech_ms = self.candidate_ms;
            }
        } else {
            self.candidate_ms = 0;
            self.quiet_ms = self.quiet_ms.saturating_add(ms);
        }
    }
}

/// What the words so far are, as the command engine reads them now: how long their end is waited for, and whether they
/// make a command. `zone` is the user's time zone.
pub fn judge(mode: Mode, words: &str, now: i64, zone: &dyn Zone) -> (Pace, bool) {
    if mode == Mode::Answer {
        // Whatever answers is short: it waits as a command that may go on.
        return match pace(words, None, &Value::Null) {
            Pace::Unfinished => (Pace::Unfinished, false),
            _ => (Pace::Soon, false),
        };
    }
    let context = Context {
        now,
        zone,
        heard: true,
        turns: &[],
    };
    match commands::parse(words, &context) {
        Some(intent) => (pace(words, Some(intent.id), &intent.slots), true),
        None => (pace(words, None, &Value::Null), false),
    }
}

/// Audio at `rate` as 16 kHz, which Whisper takes: each sample the mean of the ones it stands for.
pub fn to_16k(samples: &[f32], rate: u32) -> Vec<f32> {
    if rate == 16_000 || rate == 0 {
        return samples.to_vec();
    }
    let step = f64::from(rate) / 16_000.0;
    let length = (samples.len() as f64 / step) as usize;
    (0..length)
        .map(|at| {
            let (from, to) = (at as f64 * step, (at + 1) as f64 * step);
            let mut sum = 0.0;
            let mut index = from as usize;
            while (index as f64) < to && index < samples.len() {
                let share = to.min(index as f64 + 1.0) - from.max(index as f64);
                sum += f64::from(samples[index]) * share;
                index += 1;
            }
            (sum / (to - from)) as f32
        })
        .collect()
}

fn rms(samples: &[f32]) -> f32 {
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len().max(1) as f32).sqrt()
}

pub struct Listening<R> {
    mode: Mode,
    recognizer: R,
    voice: Voice,
    words: String,
    padded: bool,
    stable_ms: u32,
    likely: String,
    /// The words last judged, and how.
    judged: (String, Pace, bool),
    elapsed_ms: u32,
    over: bool,
}

impl<R: Streaming> Listening<R> {
    pub fn new(mode: Mode, recognizer: R) -> Self {
        Listening {
            mode,
            recognizer,
            voice: Voice::new(),
            words: String::new(),
            padded: false,
            stable_ms: 0,
            likely: String::new(),
            judged: (String::new(), Pace::Unfinished, false),
            elapsed_ms: 0,
            over: false,
        }
    }

    /// Whether it has ended: no more audio is wanted.
    pub fn is_over(&self) -> bool {
        self.over
    }

    /// Takes a chunk of audio, a few tens of milliseconds long.
    pub fn push(&mut self, samples: &[f32], rate: u32, judge: &Judge) -> Vec<Event> {
        let mut events = Vec::new();
        if self.over || samples.is_empty() || rate == 0 {
            return events;
        }
        let ms = u32::try_from(samples.len() as u64 * 1000 / u64::from(rate)).unwrap_or(u32::MAX);
        self.elapsed_ms = self.elapsed_ms.saturating_add(ms);
        let level = rms(samples);
        events.push(Event::Level(level.min(1.0)));
        self.voice.push(level, ms);
        if self.voice.quiet_ms == 0 {
            self.padded = false;
        }
        let words = self.recognizer.accept(samples, rate);
        self.heard(words, ms, &mut events);

        if self.voice.spoke && !self.padded && self.voice.quiet_ms >= PAD_AFTER_MS {
            self.padded = true;
            events.push(Event::Quiet);
            let pad = vec![0.0; (u64::from(rate) * u64::from(PAD_MS) / 1000) as usize];
            let words = self.recognizer.accept(&pad, rate);
            self.heard(words, 0, &mut events);
        }

        // Judged once for the same words: a command's parse is not free.
        if self.words != self.judged.0 {
            let (pace, command) = match self.words.as_str() {
                "" => (Pace::Unfinished, false),
                words => judge(words),
            };
            self.judged = (self.words.clone(), pace, command);
        }
        let (_, pace, command) = self.judged;
        if command && self.words != self.likely && (self.padded || self.stable_ms >= STABLE_MS) {
            self.likely.clone_from(&self.words);
            events.push(Event::Likely(self.words.clone()));
        }
        self.ends(pace, &mut events);
        events
    }

    /// Ends it now (push-to-talk let go, the microphone button): what was said is read.
    pub fn finish(&mut self, rate: u32) -> Vec<Event> {
        let mut events = Vec::new();
        if self.over {
            return events;
        }
        let pad = vec![0.0; (u64::from(rate) * u64::from(PAD_MS) / 1000) as usize];
        let words = self.recognizer.accept(&pad, rate);
        self.heard(words, 0, &mut events);
        self.over = true;
        events.push(match self.words.is_empty() {
            true => Event::Nothing,
            false => Event::Final(std::mem::take(&mut self.words)),
        });
        events
    }

    fn heard(&mut self, words: String, ms: u32, events: &mut Vec<Event>) {
        if words == self.words {
            self.stable_ms = self.stable_ms.saturating_add(ms);
        } else {
            self.words = words;
            self.stable_ms = 0;
            events.push(Event::Partial(self.words.clone()));
        }
    }

    fn ends(&mut self, pace: Pace, events: &mut Vec<Event>) {
        let quiet = self.voice.quiet_ms;
        match self.mode {
            Mode::Held => {
                if self.elapsed_ms >= LONGEST_HELD_MS {
                    self.over = true;
                    events.push(match self.words.is_empty() {
                        true => Event::Nothing,
                        false => Event::Final(std::mem::take(&mut self.words)),
                    });
                }
            }
            Mode::Dictation => {
                let paused = self.padded && quiet >= PHRASE_QUIET_MS;
                if !self.words.is_empty() && (paused || self.stable_ms >= Pace::Later.standing_ms())
                {
                    events.push(Event::Final(std::mem::take(&mut self.words)));
                    self.recognizer.reset();
                    self.voice = Voice::new();
                    self.padded = false;
                }
            }
            Mode::Command | Mode::Answer => {
                let mut needed = pace.quiet_ms();
                if self.voice.speech_ms >= LONG_MS {
                    needed = needed.max(LONG_QUIET_MS);
                }
                let said = !self.words.is_empty() && self.voice.spoke;
                let quiet_enough = self.padded && quiet >= needed;
                let standing = self.stable_ms >= pace.standing_ms();
                if said && (quiet_enough || standing || self.elapsed_ms >= LONGEST_MS) {
                    self.over = true;
                    events.push(Event::Final(std::mem::take(&mut self.words)));
                } else if self.words.is_empty() && self.elapsed_ms >= NO_SPEECH_MS && quiet > 0 {
                    self.over = true;
                    events.push(Event::Nothing);
                }
            }
        }
    }
}
