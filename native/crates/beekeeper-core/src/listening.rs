//! One listening: the words as a streaming recogniser gives them, when the speaker is done (which depends on what was
//! said, see `pace`), and what may be got ready before. No audio device and no model here: the app gives both.

use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use chrono::Utc;
use serde_json::Value;

use crate::apps::InstalledApp;
use crate::commands::productivity::{CANCEL_VERBS, DELETE_VERBS};
use crate::commands::system::EMPTY_VERBS;
use crate::commands::time::unit_ms;
use crate::commands::web::apps::CLOSE_VERBS;
use crate::commands::{self, Context, Zone};
use crate::listener::Audio;
use crate::pace::{Pace, names_one_app, pace};
use crate::reflex::Habits;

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
    /// All the words so far, as the recogniser read them.
    Partial(String),
    /// The words to show while they say more than those read so far, with the preview's after them. Nothing else is to
    /// come of them: noise may be in them.
    Preview(String),
    /// Words that already make a command: what can't do harm may be got ready.
    Likely(String),
    /// The words of the request, or of a phrase of a dictation.
    Final(String),
    /// Nobody said anything. The listening is over.
    Nothing,
}

/// What the words so far are: how long their end is waited for, and whether they make a command.
pub type Judge<'a> = dyn Fn(&str) -> (Pace, bool) + 'a;

/// The quiet after which the recogniser is flushed: given silence ahead of time, so that it says at once the last words
/// that wait for its next chunk of audio.
const FLUSH_AFTER_MS: u32 = 60;
/// A dictation's phrases end at a longer pause.
const PHRASE_FLUSH_AFTER_MS: u32 = 300;
/// A search goes on across a stop's short silence ("banana | bread"): a flush there only means reading it all again.
const SEARCH_FLUSH_AFTER_MS: u32 = 150;
/// Longer than the recogniser's chunk and its delay: 1.8 s still lost a last word at some places in the first second.
const FLUSH_MS: u32 = 2000;
/// Speech this long after a flush is going on: the utterance is read again without the silence, which garbles it.
const RESUMED_MS: u32 = 40;
/// Sound after a flush that is louder than this may be a soft word, half what counts as speech.
const SOFT_RMS: f32 = LEAST_THRESHOLD / 2.0;
/// This much of it: a click is shorter.
const SOFT_LEAST_MS: u32 = 40;
/// A soft sound going on when the end is due is waited for until it stops, and no longer than this.
const SOFT_MOST_MS: u32 = 1000;
/// Quieter moments shorter than this are part of a soft sound.
const SOFT_GAP_MS: u32 = 100;
/// Words that stand this long are stable enough to get ready for.
const STABLE_MS: u32 = 200;
/// After this much speech a pause may be a breath in a long sentence.
const LONG_MS: u32 = 5000;
const LONG_QUIET_MS: u32 = 1000;
const PHRASE_QUIET_MS: u32 = 500;
const NO_SPEECH_MS: u32 = 8000;
/// With nothing made of what was said by then, the listening still waits for a pause this long.
const NO_SPEECH_PAUSE_MS: u32 = 700;
const LONGEST_MS: u32 = 15_000;
const LONGEST_HELD_MS: u32 = 60_000;

/// Whether someone speaks, told by loudness against a noise floor that follows the room (`EndpointDetector`).
#[derive(Debug)]
pub struct Voice {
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

impl Default for Voice {
    fn default() -> Self {
        Voice {
            floor: 0.004,
            candidate_ms: 0,
            spoke: false,
            speech_ms: 0,
            quiet_ms: 0,
        }
    }
}

impl Voice {
    /// Whether someone speaks now: loud for longer than a knock or a click.
    pub fn speaking(&self) -> bool {
        self.candidate_ms >= LEAST_SPEECH_MS
    }

    pub fn push(&mut self, rms: f32, ms: u32) {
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
/// make a command. `zone` is the user's time zone; a command that is a habit (`habits`) ends at once, and so does opening
/// one of the `apps` that no other app's name goes on from.
pub fn judge(
    mode: Mode,
    words: &str,
    now: i64,
    zone: &dyn Zone,
    habits: &Habits,
    apps: &[InstalledApp],
) -> (Pace, bool) {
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
    // Read as a request is once it is sent: Hindi and the plain phrasings are commands here too.
    match commands::natural::understand_naturally(words, &context).0 {
        Some(intent) => {
            let pace = pace(words, Some(intent.id), &intent.slots);
            // "… in London", "… of this window", "lock …": no habit says that no more comes.
            match intent.id {
                "datetime" | "screenshot" | "lock" => (pace, true),
                "open-app"
                    if pace == Pace::Soon
                        && intent.slots["query"]
                            .as_str()
                            .is_some_and(|query| names_one_app(query, apps)) =>
                {
                    (Pace::Now, true)
                }
                _ => (habits.pace(words, pace), true),
            }
        }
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

/// The rate of the audio that a listening is fed (`Feed`).
pub const FEED_RATE: u32 = 16_000;
/// The pieces it comes in, as from the microphone: 20 ms.
const FEED_CHUNK: usize = 320;
/// The most of them that wait to be read: 30 s, as of the microphone's.
const FEED_WAITING: usize = 1500;

/// Audio that a listening is given, as by the bar's page, rather than takes from the microphone.
pub struct Feed {
    to: SyncSender<Audio>,
    /// What does not yet make a whole piece.
    rest: Vec<f32>,
}

/// A feed, and what the listening reads of it.
pub fn feed() -> (Feed, Receiver<Audio>) {
    let (to, audio) = sync_channel(FEED_WAITING);
    let rest = Vec::with_capacity(FEED_CHUNK);
    (Feed { to, rest }, audio)
}

impl Feed {
    /// More of it, at `FEED_RATE`, however it is cut: it goes on in whole pieces, as the listening counts time by them.
    /// What one far ahead of the recogniser gives beyond what may wait is lost.
    pub fn push(&mut self, samples: &[f32]) {
        self.rest.extend_from_slice(samples);
        let (pieces, left) = self.rest.as_chunks::<FEED_CHUNK>();
        let whole = self.rest.len() - left.len();
        for piece in pieces {
            let _ = self.to.try_send(Audio::Chunk(piece.to_vec()));
        }
        self.rest.drain(..whole);
    }
}

/// The longest audio that is read again (Whisper takes 30 s at once).
const MOST_REREAD_MS: u64 = 30_000;
/// What is kept of the audio before the words are first heard, which lag behind the speech.
const LEAD_MS: u64 = 3000;

/// The audio of an utterance, or of a phrase of a dictation, kept to be read again.
#[derive(Debug, Default)]
pub struct Recorded {
    samples: Vec<f32>,
    worded: bool,
    /// Some of it did not fit.
    clipped: bool,
}

impl Recorded {
    pub fn push(&mut self, chunk: &[f32], rate: u32) {
        let samples = |ms: u64| (ms * u64::from(rate) / 1000) as usize;
        if self.samples.len() + chunk.len() > samples(MOST_REREAD_MS) {
            self.clipped = true;
            return;
        }
        self.samples.extend_from_slice(chunk);
        if !self.worded {
            let extra = self.samples.len().saturating_sub(samples(LEAD_MS));
            self.samples.drain(..extra);
        }
    }

    /// The first words are heard: from here on all is kept.
    pub fn worded(&mut self) {
        self.worded = true;
    }

    /// The audio at 16 kHz, if all of the words' audio was kept; what comes next is another utterance.
    pub fn take(&mut self, rate: u32) -> Option<Vec<f32>> {
        let taken = std::mem::take(self);
        (!taken.clipped).then(|| to_16k(&taken.samples, rate))
    }

    /// The audio so far at 16 kHz, the utterance going on.
    pub fn so_far(&self, rate: u32) -> Option<Vec<f32>> {
        (!self.clipped).then(|| to_16k(&self.samples, rate))
    }
}

fn rms(samples: &[f32]) -> f32 {
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len().max(1) as f32).sqrt()
}

/// Whether two readings have the same words, whatever their case and punctuation.
pub fn same_words(a: &str, b: &str) -> bool {
    words_of(a) == words_of(b)
}

/// Whether `new` says all that `old` does, and maybe more: the words as they were (see `compared`), or with a negation
/// put before their verb ("please do not close …"), or, where it has more of them, in their order but for one word of
/// three or more (one in five of long ones) that was only heard better in its place, beginning the same ("fifty",
/// "fifteen"). Where the words are `acted_on` (a dictation only types them), a command that only goes on
/// (`only_goes_on`), or a word of one that closes, cancels or deletes in either reading, leaves no such word.
fn goes_on_from(old: &str, new: &str, acted_on: bool, only_goes_on: bool) -> bool {
    let (heard, again) = (words_of(old), words_of(new));
    let (old, new) = (compared(&heard), compared(&again));
    if old.is_empty() {
        return again.starts_with(&heard);
    }
    if new.starts_with(&old) {
        return true;
    }
    // A negation put before the verb ("please do not close …") is never given up for the words without it: the command
    // engine does nothing of them. One after it, as in a name ("No Man's Sky"), is not such a negation.
    let places = places_in(&old, &new);
    let verb = old
        .iter()
        .zip(&places)
        .find_map(|(word, place)| place.filter(|_| !OPENERS.contains(&word.as_str())));
    if let Some(verb) = verb
        && new[..verb]
            .iter()
            .any(|word| NEGATIONS.contains(&word.as_str()))
    {
        return places.iter().flatten().count() * 2 >= old.len();
    }
    // "clock" may not become "close", nor "fifteen" "fifty" where a timer is cancelled.
    if acted_on && (only_goes_on || destructive(&old) || destructive(&new)) {
        return false;
    }
    if new.len() <= old.len() || old.len() < 3 {
        return false;
    }
    // A lost word is only one that was heard better where it stood: by the new word in its place.
    let mut next = 0;
    let mut lost = 0;
    for (word, place) in old.iter().zip(&places) {
        if let Some(at) = place {
            next = at + 1;
            continue;
        }
        if places.contains(&Some(next)) || !new.get(next).is_some_and(|other| alike(word, other)) {
            return false;
        }
        (lost, next) = (lost + 1, next + 1);
    }
    lost <= (old.len() / 5).max(1)
}

#[rustfmt::skip]
const NEGATIONS: &[&str] = &[
    "arent", "cannot", "cant", "couldnt", "didnt", "doesnt", "dont", "isnt", "mustnt", "never", "no", "not", "shouldnt",
    "wasnt", "wont", "wouldnt",
];

/// Words that a request may open with, before its verb.
#[rustfmt::skip]
const OPENERS: &[&str] = &[
    "and", "beekeeper", "can", "could", "hey", "just", "kindly", "now", "ok", "okay", "please", "so", "then", "uh", "um",
    "will", "would", "yeah", "yes", "you",
];

/// Verbs that put the PC away, lock it or take something back, besides the command engine's verbs that close, cancel,
/// delete and empty.
#[rustfmt::skip]
const PC_VERBS: &[&str] = &[
    "hibernate", "hibernation", "lock", "power cycle", "power down", "power off", "reboot", "recycle", "restart",
    "revert", "shut off", "shutdown", "sleep", "standby", "suspend", "undo",
];

/// Whether the words hold a verb that closes, cancels, deletes or puts the PC away: its words in order, so that "turn
/// off" is in "turn the timer off" too.
fn destructive(words: &[String]) -> bool {
    [
        CANCEL_VERBS,
        DELETE_VERBS,
        &EMPTY_VERBS,
        &CLOSE_VERBS,
        PC_VERBS,
    ]
    .into_iter()
    .flatten()
    .any(|verb| {
        let mut words = words.iter();
        verb.split(' ').all(|part| words.any(|word| word == part))
    })
}

/// What the command engine would close, cancel, delete, lock or put away on these words: the command and its slots.
fn acts_for_good(text: &str) -> Option<(&'static str, Value)> {
    let context = Context {
        now: 0,
        zone: &Utc,
        heard: true,
        turns: &[],
    };
    commands::natural::understand_naturally(text, &context)
        .0
        // What was read, without greetings, reasons and the like: a search for how to close things closes nothing.
        .filter(|intent| !matches!(intent.id, "web-search" | "youtube"))
        .filter(|intent| destructive(&words_of(&intent.input.text)))
        .map(|intent| (intent.id, intent.slots))
}

/// Whether the second reading of what was said replaces the first: as `goes_on_from` says, but for what the words would
/// do. A reading that no longer does anything for good is believed, as it may have heard the "not"; one that would, or
/// would do something else, only where it goes on from the first.
fn takes_second(first: &str, second: &str, only_goes_on: bool) -> bool {
    match (acts_for_good(first), acts_for_good(second)) {
        (Some(_), None) if !second.trim().is_empty() => true,
        (was, Some(is))
            if was.as_ref() != Some(&is) && !words_of(second).starts_with(&words_of(first)) =>
        {
            false
        }
        _ => goes_on_from(first, second, true, only_goes_on),
    }
}

/// The words that two readings are compared by: without articles, but with "one" for an "a" or "an" that counts a unit
/// ("a minute", "7 a m").
fn compared(words: &[String]) -> Vec<String> {
    let counts = |at: usize| {
        words
            .get(at + 1)
            .is_some_and(|next| next == "percent" || unit_ms(next).is_some())
    };
    let word = |(at, word): (usize, &String)| match word.as_str() {
        "the" => None,
        "a" | "an" => counts(at).then(|| "one".to_string()),
        _ => Some(word.clone()),
    };
    words.iter().enumerate().filter_map(word).collect()
}

/// Words so far that ask for a web search and still wait for what to search for.
fn searching(words: &str) -> bool {
    words.split_whitespace().next().is_some_and(|first| {
        first.eq_ignore_ascii_case("search") || first.eq_ignore_ascii_case("google")
    })
}

/// Whether `other` may be `word` heard better: they begin the same.
fn alike(word: &str, other: &str) -> bool {
    let long = |word: &str| word.chars().count() >= 4;
    long(word) && long(other) && word.chars().take(3).eq(other.chars().take(3))
}

/// What the small model makes of a cough or a chair: alone, it is not shown.
const NOISE: &[&str] = &[
    "a", "and", "huh", "hmm", "i", "it", "mm", "oh", "the", "uh", "um", "you",
];

/// The words to show while they are said: those read so far, and after them what `quick`, a rougher reading of the same
/// audio that does not lag behind, has heard since.
pub fn ahead(read: &str, quick: &str) -> String {
    fn plain(text: &str) -> Vec<(&str, String)> {
        text.split_whitespace()
            .filter(|word| *word != "[unk]")
            .map(|word| {
                let plain = word
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect::<String>();
                (word, plain)
            })
            .filter(|(_, plain)| !plain.is_empty())
            .collect()
    }
    let (read_words, quick_words) = (plain(read), plain(quick));
    if read_words.is_empty() {
        if quick_words
            .iter()
            .all(|(_, word)| NOISE.contains(&word.as_str()))
        {
            return read.to_string();
        }
        let said = quick_words
            .iter()
            .map(|(word, _)| *word)
            .collect::<Vec<_>>()
            .join(" ");
        let mut chars = said.chars();
        return chars.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(chars).collect()
        });
    }
    let old: Vec<String> = read_words.iter().map(|(_, word)| word.clone()).collect();
    let new: Vec<String> = quick_words.iter().map(|(_, word)| word.clone()).collect();
    let places = places_in(&old, &new);
    let (matched, mut next) = places
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, place)| place.map(|place| (i + 1, place + 1)))
        .unwrap_or((0, 0));
    // The words read after the last one that both heard are skipped in the quick reading by their letters: "youtube" may
    // be "you tube" there.
    let letters = |word: &String| word.chars().count();
    let unmatched: usize = old[matched..].iter().map(letters).sum();
    let mut skipped = 0;
    while next < new.len() && skipped * 4 < unmatched * 3 {
        skipped += letters(&new[next]);
        next += 1;
    }
    if next >= new.len() {
        return read.to_string();
    }
    let mut words: Vec<&str> = read_words.iter().map(|(word, _)| *word).collect();
    // A word cut by the end of a chunk ("you" of "youtube"): the quick reading has it whole.
    if matched < old.len()
        && next > 0
        && let (Some(cut), Some(whole)) = (old.last(), new.get(next - 1))
        && whole != cut
        && whole.starts_with(cut.as_str())
        && let Some(last) = words.last_mut()
    {
        *last = quick_words[next - 1].0;
    }
    // "Open YouTube." goes on: its full stop goes.
    if let Some(last) = words.last_mut() {
        *last = last.trim_end_matches(['.', '?', '!', ',']);
    }
    words.extend(quick_words[next..].iter().map(|(word, _)| *word));
    words.join(" ")
}

/// Where each word of `old` stands in `new`, for the most of them that stand there in the same order.
fn places_in(old: &[String], new: &[String]) -> Vec<Option<usize>> {
    let mut most = vec![vec![0; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            most[i][j] = if old[i] == new[j] {
                most[i + 1][j + 1] + 1
            } else {
                most[i + 1][j].max(most[i][j + 1])
            };
        }
    }
    let mut places = vec![None; old.len()];
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            places[i] = Some(j);
            (i, j) = (i + 1, j + 1);
        } else if most[i + 1][j] >= most[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    places
}

fn words_of(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

pub struct Listening<R> {
    mode: Mode,
    recognizer: R,
    /// A quicker, rougher recogniser of the same audio, whose words are shown until the recogniser has them too.
    preview: Option<Box<dyn Streaming>>,
    quick: String,
    voice: Voice,
    words: String,
    /// The last words told: a re-read that has fewer of them for a moment is not told.
    told: String,
    /// The words last shown, which the preview's may go on from.
    shown: String,
    /// The audio of the utterance, or of a phrase of a dictation.
    audio: Vec<f32>,
    /// How much of it was loud enough to be a word, soft ones too.
    sound_ms: u32,
    /// The recogniser was given silence: it takes no more audio unless the speech goes on.
    flushed: bool,
    /// Sound that came after the flush, too soft or short to count as speech, which the recogniser has not read.
    soft_ms: u32,
    /// How long the soft sound going on now has lasted, and the quiet within it since it was last heard.
    soft_run_ms: u32,
    soft_gap_ms: u32,
    stable_ms: u32,
    /// The standing words that a flush has already looked behind.
    checked: String,
    likely: String,
    /// The words last judged, and how.
    judged: (String, Pace, bool),
    elapsed_ms: u32,
    over: bool,
    /// For the latency log: how often all of the audio was read again, and whether a soft sound held the end back.
    rereads: u32,
    held: bool,
}

impl<R: Streaming> Listening<R> {
    pub fn new(mode: Mode, recognizer: R) -> Self {
        Listening {
            mode,
            recognizer,
            preview: None,
            quick: String::new(),
            voice: Voice::default(),
            words: String::new(),
            told: String::new(),
            shown: String::new(),
            audio: Vec::new(),
            sound_ms: 0,
            flushed: false,
            soft_ms: 0,
            soft_run_ms: 0,
            soft_gap_ms: 0,
            stable_ms: 0,
            checked: String::new(),
            likely: String::new(),
            judged: (String::new(), Pace::Unfinished, false),
            elapsed_ms: 0,
            over: false,
            rereads: 0,
            held: false,
        }
    }

    /// Shows the words of `preview` while the recogniser has not read them yet. They change nothing but what is shown.
    pub fn previewed(mut self, preview: impl Streaming + 'static) -> Self {
        self.preview = Some(Box::new(preview));
        self
    }

    /// Whether it has ended: no more audio is wanted.
    pub fn is_over(&self) -> bool {
        self.over
    }

    /// How the end of the words so far is waited for.
    pub fn pace(&self) -> Pace {
        self.judged.1
    }

    /// The words so far, as the recogniser reads them.
    pub fn words(&self) -> &str {
        &self.words
    }

    /// How much sound there was that may be words: while it is unchanged, a recording taken before holds all that was
    /// said.
    pub fn sound_ms(&self) -> u32 {
        self.sound_ms
    }

    /// While he pauses after speaking, how much he has spoken: once for each stretch of speech, what was recorded by the
    /// pause holds it all. Soft noise is no speech and does not change it.
    pub fn paused(&self) -> Option<u32> {
        (self.voice.spoke && self.voice.quiet_ms >= FLUSH_AFTER_MS).then_some(self.voice.speech_ms)
    }

    /// For the latency log: how often all of the audio was read again, and whether a soft sound held the end back.
    pub fn delays(&self) -> (u32, bool) {
        (self.rereads, self.held)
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
        if level > SOFT_RMS.max(self.voice.floor * 2.0) {
            self.sound_ms = self.sound_ms.saturating_add(ms);
        }
        self.audio.extend_from_slice(samples);
        if !self.flushed {
            // The preview is not read while the end is decided: the recogniser has every word by then, and its reading
            // would only add to the wait.
            if let Some(preview) = &mut self.preview {
                self.quick = preview.accept(samples, rate);
            }
            let words = self.recognizer.accept(samples, rate);
            self.heard(words, ms, &mut events);
        } else if self.voice.candidate_ms >= RESUMED_MS {
            self.reread(rate, &mut events);
        } else {
            // Too soft or too short to be taken as going on, but maybe a word: it is read before the end.
            if level > SOFT_RMS.max(self.voice.floor * 2.0) {
                self.soft_ms = self.soft_ms.saturating_add(ms);
                self.soft_run_ms = self.soft_run_ms.saturating_add(self.soft_gap_ms + ms);
                self.soft_gap_ms = 0;
            } else if self.soft_run_ms > 0 {
                self.soft_gap_ms = self.soft_gap_ms.saturating_add(ms);
                if self.soft_gap_ms >= SOFT_GAP_MS {
                    (self.soft_run_ms, self.soft_gap_ms) = (0, 0);
                }
            }
            self.stable_ms = self.stable_ms.saturating_add(ms);
        }

        let flush_after = match self.mode {
            Mode::Dictation => PHRASE_FLUSH_AFTER_MS,
            _ if self.judged.1 == Pace::Search
                || (self.judged.1 == Pace::Unfinished
                    && (searching(&self.words) || searching(&self.quick))) =>
            {
                SEARCH_FLUSH_AFTER_MS
            }
            _ => FLUSH_AFTER_MS,
        };
        // Push-to-talk is ended by its key, not by a pause.
        let paused = self.mode != Mode::Held && self.voice.quiet_ms >= flush_after;
        if paused && self.voice.spoke && !self.flushed {
            events.push(Event::Quiet);
            let words = self.flush(rate);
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
        if command && self.words != self.likely && (self.flushed || self.stable_ms >= STABLE_MS) {
            self.likely.clone_from(&self.words);
            events.push(Event::Likely(self.words.clone()));
        }
        self.show_ahead(&mut events);
        self.ends(pace, rate, &mut events);
        events
    }

    /// Ends it now (push-to-talk let go, the microphone button): what was said is read.
    pub fn finish(&mut self, rate: u32) -> Vec<Event> {
        let mut events = Vec::new();
        if !self.over {
            self.end(rate, &mut events);
        }
        events
    }

    fn heard(&mut self, words: String, ms: u32, events: &mut Vec<Event>) {
        if words == self.words {
            self.stable_ms = self.stable_ms.saturating_add(ms);
        } else {
            self.words = words;
            self.stable_ms = 0;
            if !self.told.starts_with(&self.words) {
                self.told.clone_from(&self.words);
                self.shown.clone_from(&self.words);
                events.push(Event::Partial(self.words.clone()));
            }
            self.show_ahead(events);
        }
    }

    /// Shows what the preview has heard after the words read so far, when it changes what is shown. Once flushed, all is
    /// read.
    fn show_ahead(&mut self, events: &mut Vec<Event>) {
        if self.preview.is_none() || self.flushed {
            return;
        }
        let shown = ahead(&self.words, &self.quick);
        if shown != self.shown && !self.shown.starts_with(&shown) {
            self.shown.clone_from(&shown);
            events.push(Event::Preview(shown));
        }
    }

    fn flush(&mut self, rate: u32) -> String {
        self.flushed = true;
        self.soft_ms = 0;
        self.soft_run_ms = 0;
        self.soft_gap_ms = 0;
        let silence = vec![0.0; (u64::from(rate) * u64::from(FLUSH_MS) / 1000) as usize];
        self.recognizer.accept(&silence, rate)
    }

    /// Has every word said so far: a soft word after the last flush is read with the rest, and flushed out. A click or a
    /// breath there does not change the words.
    fn read_all(&mut self, rate: u32, events: &mut Vec<Event>) {
        let soft = self.flushed && self.soft_ms >= SOFT_LEAST_MS;
        let flushed = soft.then(|| self.words.clone());
        // A command that cannot be taken back, or takes open text, only ever goes on.
        let (judged, pace, command) = &self.judged;
        let only_goes_on =
            *command && matches!(pace, Pace::Later | Pace::Search) && *judged == self.words;
        if soft {
            self.reread(rate, events);
        }
        if !self.flushed {
            let words = self.flush(rate);
            self.heard(words, 0, events);
        }
        if let Some(flushed) = flushed
            && !match self.mode {
                // A dictation only types the words.
                Mode::Dictation => goes_on_from(&flushed, &self.words, false, only_goes_on),
                _ => takes_second(&flushed, &self.words, only_goes_on),
            }
        {
            self.words = flushed;
        }
    }

    /// The speech went on after a flush: all of it is read again, without the flush's silence.
    fn reread(&mut self, rate: u32, events: &mut Vec<Event>) {
        self.flushed = false;
        self.rereads += 1;
        self.recognizer.reset();
        let words = self.recognizer.accept(&self.audio, rate);
        self.heard(words, 0, events);
    }

    /// Whether words that stopped changing, in a room that is never quiet, are all of them. They may stand only because
    /// the recogniser's next chunk is not in yet, so a flush looks behind them first.
    fn stands(&mut self, pace: Pace, rate: u32, events: &mut Vec<Event>) -> bool {
        if self.flushed || self.checked == self.words {
            return self.stable_ms >= Pace::Unfinished.standing_ms();
        }
        if self.stable_ms < pace.standing_ms() {
            return false;
        }
        self.checked.clone_from(&self.words);
        let flushed = self.flush(rate);
        if same_words(&flushed, &self.words) {
            // A flush often adds no more than a full stop.
            self.heard(flushed, 0, events);
            return true;
        }
        self.reread(rate, events);
        false
    }

    /// Reads the soft sound since the flush before the end is taken. When it adds words the request goes on, and the
    /// quiet that ends it is waited for anew.
    fn goes_on_softly(&mut self, rate: u32, events: &mut Vec<Event>) -> bool {
        if self.soft_ms < SOFT_LEAST_MS {
            return false;
        }
        let before = self.words.clone();
        self.read_all(rate, events);
        if same_words(&before, &self.words) {
            return false;
        }
        self.voice.quiet_ms = 0;
        self.stable_ms = 0;
        true
    }

    /// Ends it with the words, all of them read.
    fn end(&mut self, rate: u32, events: &mut Vec<Event>) {
        self.read_all(rate, events);
        self.over = true;
        events.push(match self.words.is_empty() {
            true => Event::Nothing,
            false => Event::Final(std::mem::take(&mut self.words)),
        });
    }

    fn ends(&mut self, pace: Pace, rate: u32, events: &mut Vec<Event>) {
        let quiet = self.voice.quiet_ms;
        match self.mode {
            Mode::Held => {
                if self.elapsed_ms >= LONGEST_HELD_MS {
                    self.end(rate, events);
                }
            }
            Mode::Dictation => {
                let paused = self.flushed && quiet >= PHRASE_QUIET_MS;
                let stood = self.stable_ms >= Pace::Later.standing_ms();
                // A phrase is never longer than push-to-talk may be.
                let long =
                    self.audio.len() as u64 * 1000 >= u64::from(rate) * u64::from(LONGEST_HELD_MS);
                if long || (!self.words.is_empty() && (paused || stood)) {
                    self.read_all(rate, events);
                    if !self.words.is_empty() {
                        events.push(Event::Final(std::mem::take(&mut self.words)));
                    }
                    self.recognizer.reset();
                    if let Some(preview) = &mut self.preview {
                        preview.reset();
                    }
                    self.quick.clear();
                    self.voice = Voice::default();
                    self.audio.clear();
                    self.told.clear();
                    self.shown.clear();
                    self.flushed = false;
                }
            }
            Mode::Command | Mode::Answer => {
                let mut needed = pace.quiet_ms();
                if self.voice.speech_ms >= LONG_MS {
                    needed = needed.max(LONG_QUIET_MS);
                }
                let said = !self.words.is_empty() && self.voice.spoke;
                let quiet_enough = self.flushed && quiet >= needed;
                // Nobody spoke, or nothing was made of it, for as long as one waits to start.
                let unheard = (!self.voice.spoke || self.words.is_empty())
                    && quiet >= NO_SPEECH_PAUSE_MS
                    && self.elapsed_ms >= NO_SPEECH_MS;
                // A soft sound may be a quiet word: the end waits until it stops, and it is read then. Words that nothing
                // more can follow are not held for it, only read again with it.
                let settling = pace != Pace::Now
                    && self.flushed
                    && (1..SOFT_MOST_MS).contains(&self.soft_run_ms);
                self.held |= said && settling && quiet_enough;
                if said && !settling && (quiet_enough || self.stands(pace, rate, events)) {
                    if !self.goes_on_softly(rate, events) {
                        self.end(rate, events);
                    }
                } else if unheard || (self.elapsed_ms >= LONGEST_MS && !self.voice.spoke) {
                    self.over = true;
                    events.push(Event::Nothing);
                } else if self.elapsed_ms >= LONGEST_MS {
                    // Whatever the room does, a listening ends.
                    self.end(rate, events);
                }
            }
        }
    }
}
