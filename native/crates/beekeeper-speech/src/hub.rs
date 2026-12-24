//! One microphone for all who listen: the wake word and the bar's listening. The last seconds are kept, so that the words
//! said in the same breath as the wake phrase are heard, and the device stays open a moment between one listener and the
//! next. It is closed when nobody listens.

use std::any::Any;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::listener::Audio;

use crate::capture::Microphone;

/// The audio that is kept for one who starts listening late.
const KEPT_MS: u32 = 3000;
/// The device stays open this long with nobody listening.
const LINGER: Duration = Duration::from_secs(2);
/// How much audio may wait to be heard before the newest is dropped.
const WAITING_MS: u32 = 30_000;

pub type Sink = Box<dyn FnMut(Vec<f32>) + Send>;
pub type Lost = Box<dyn FnMut(String) + Send>;

/// What gives the audio: a device or a file. The guard is made and dropped on the hub's thread.
pub trait Source: Send + 'static {
    fn open(&mut self, sink: Sink, lost: Lost) -> Result<(Box<dyn Any>, u32), String>;
}

/// The default microphone.
pub struct Device;

impl Source for Device {
    fn open(&mut self, sink: Sink, lost: Lost) -> Result<(Box<dyn Any>, u32), String> {
        let microphone = Microphone::open(sink, lost).map_err(|error| error.to_string())?;
        let rate = microphone.rate();
        Ok((Box::new(microphone), rate))
    }
}

/// A 16-bit mono WAV file played in real time in place of the microphone, then silence: for the latency checks of a
/// machine without one.
pub struct Recording(pub PathBuf);

impl Source for Recording {
    fn open(&mut self, mut sink: Sink, _lost: Lost) -> Result<(Box<dyn Any>, u32), String> {
        let mut reader = hound::WavReader::open(&self.0).map_err(|error| error.to_string())?;
        let spec = reader.spec();
        if (spec.channels, spec.bits_per_sample) != (1, 16) {
            return Err("The recording is not 16-bit mono.".to_string());
        }
        let samples: Vec<f32> = reader
            .samples::<i16>()
            .map(|s| s.map(|s| f32::from(s) / 32768.0))
            .collect::<Result<_, _>>()
            .map_err(|error| error.to_string())?;
        let rate = spec.sample_rate;
        let stop = Arc::new(AtomicBool::new(false));
        let playing = Arc::clone(&stop);
        thread::Builder::new()
            .name("recording".into())
            .spawn(move || {
                let size = (rate / 50).max(1) as usize;
                let started = Instant::now();
                for at in 0.. {
                    if playing.load(Ordering::Acquire) {
                        break;
                    }
                    let mut chunk = vec![0.0; size];
                    let from = at * size;
                    if from < samples.len() {
                        let part = &samples[from..samples.len().min(from + size)];
                        chunk[..part.len()].copy_from_slice(part);
                    }
                    // A chunk is given once its time has passed, as a microphone gives it.
                    let due = Duration::from_secs_f64(((at + 1) * size) as f64 / f64::from(rate));
                    thread::sleep(due.saturating_sub(started.elapsed()));
                    sink(chunk);
                }
            })
            .map_err(|error| error.to_string())?;
        Ok((Box::new(StopOnDrop(stop)), rate))
    }
}

struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

enum Control {
    Listen {
        chunk_ms: u32,
        back_ms: u32,
        reply: Sender<Result<Tap, String>>,
    },
    Gone(u64),
    Chunk(u64, Vec<f32>),
    Lost(u64, String),
    /// The hub is dropped.
    Stop,
}

/// One listener's audio; dropping it stops it.
pub struct Tap {
    pub audio: Receiver<Audio>,
    pub rate: u32,
    guard: Guard,
}

impl Tap {
    /// Its audio, its rate, and what keeps it going until it is dropped.
    pub fn split(self) -> (Receiver<Audio>, u32, Guard) {
        (self.audio, self.rate, self.guard)
    }
}

pub struct Guard {
    id: u64,
    control: Sender<Control>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Gone(self.id));
    }
}

pub struct Hub {
    control: Sender<Control>,
}

impl Drop for Hub {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Stop);
    }
}

impl Hub {
    pub fn new(source: impl Source) -> std::io::Result<Hub> {
        let (control, inbox) = channel();
        let own = control.clone();
        thread::Builder::new()
            .name("microphone".into())
            .spawn(move || Running::new(source, own).run(inbox))?;
        Ok(Hub { control })
    }

    /// Listens in chunks of `chunk_ms`, the first being the last `back_ms` that were heard (as far as they are kept).
    pub fn listen(&self, chunk_ms: u32, back_ms: u32) -> Result<Tap, String> {
        let (reply, answer) = channel();
        let gone = || "The microphone is not there.".to_string();
        self.control
            .send(Control::Listen {
                chunk_ms,
                back_ms,
                reply,
            })
            .map_err(|_| gone())?;
        answer.recv().map_err(|_| gone())?
    }
}

/// One tap as the hub keeps it: what it is given and the part of a chunk that waits for more.
struct Out {
    id: u64,
    size: usize,
    part: Vec<f32>,
    to: SyncSender<Audio>,
}

impl Out {
    fn give(&mut self, samples: &[f32]) {
        self.part.extend_from_slice(samples);
        let whole = self.part.len() / self.size * self.size;
        for chunk in self.part[..whole].chunks(self.size) {
            // The hub never waits: a chunk that finds no room is dropped.
            let _ = self.to.try_send(Audio::Chunk(chunk.to_vec()));
        }
        self.part.drain(..whole);
    }
}

struct Open {
    _guard: Box<dyn Any>,
    rate: u32,
    opening: u64,
}

struct Running<S> {
    source: S,
    control: Sender<Control>,
    device: Option<Open>,
    openings: u64,
    kept: VecDeque<f32>,
    taps: Vec<Out>,
    ids: u64,
}

impl<S: Source> Running<S> {
    fn new(source: S, control: Sender<Control>) -> Self {
        Running {
            source,
            control,
            device: None,
            openings: 0,
            kept: VecDeque::new(),
            taps: Vec::new(),
            ids: 0,
        }
    }

    fn run(mut self, inbox: Receiver<Control>) {
        let mut idle_since = Instant::now();
        loop {
            let next = if self.device.is_some() && self.taps.is_empty() {
                inbox.recv_timeout(LINGER.saturating_sub(idle_since.elapsed()))
            } else {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match next {
                Ok(Control::Listen {
                    chunk_ms,
                    back_ms,
                    reply,
                }) => {
                    let _ = reply.send(self.listen(chunk_ms, back_ms));
                }
                Ok(Control::Gone(id)) => {
                    self.taps.retain(|tap| tap.id != id);
                    idle_since = Instant::now();
                }
                Ok(Control::Chunk(opening, chunk)) => self.heard(opening, &chunk),
                Ok(Control::Lost(opening, why)) => {
                    if self.device.as_ref().is_some_and(|d| d.opening == opening) {
                        for tap in self.taps.drain(..) {
                            let _ = tap.to.try_send(Audio::Lost(why.clone()));
                        }
                        self.close();
                    }
                }
                Ok(Control::Stop) => return,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // Chunks keep coming while nobody listens: the linger is counted from when the last one left.
            if self.device.is_some() && self.taps.is_empty() && idle_since.elapsed() >= LINGER {
                self.close();
            }
        }
    }

    fn close(&mut self) {
        self.device = None;
        self.kept.clear();
    }

    fn listen(&mut self, chunk_ms: u32, back_ms: u32) -> Result<Tap, String> {
        let rate = match &self.device {
            Some(device) => device.rate,
            None => self.open()?,
        };
        self.ids += 1;
        let (to, audio) = sync_channel((WAITING_MS / chunk_ms.max(1)).max(1) as usize);
        let mut tap = Out {
            id: self.ids,
            size: (u64::from(rate) * u64::from(chunk_ms.max(1)) / 1000).max(1) as usize,
            part: Vec::new(),
            to,
        };
        let back = (u64::from(rate) * u64::from(back_ms) / 1000) as usize;
        let from = self.kept.len().saturating_sub(back);
        let earlier: Vec<f32> = self.kept.range(from..).copied().collect();
        tap.give(&earlier);
        self.taps.push(tap);
        Ok(Tap {
            audio,
            rate,
            guard: Guard {
                id: self.ids,
                control: self.control.clone(),
            },
        })
    }

    fn open(&mut self) -> Result<u32, String> {
        self.openings += 1;
        let opening = self.openings;
        let (chunks, lost) = (self.control.clone(), self.control.clone());
        let (guard, rate) = self.source.open(
            Box::new(move |chunk| {
                let _ = chunks.send(Control::Chunk(opening, chunk));
            }),
            Box::new(move |why| {
                let _ = lost.send(Control::Lost(opening, why));
            }),
        )?;
        self.kept.clear();
        self.device = Some(Open {
            _guard: guard,
            rate,
            opening,
        });
        Ok(rate)
    }

    fn heard(&mut self, opening: u64, chunk: &[f32]) {
        let Some(device) = self.device.as_ref().filter(|d| d.opening == opening) else {
            return;
        };
        let most = (u64::from(device.rate) * u64::from(KEPT_MS) / 1000) as usize;
        self.kept.extend(chunk.iter().copied());
        let over = self.kept.len().saturating_sub(most);
        self.kept.drain(..over);
        for tap in &mut self.taps {
            tap.give(chunk);
        }
    }
}
