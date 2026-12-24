//! The shared microphone, with a source that gives what a test sends it.

use std::any::Any;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use beekeeper_core::listener::Audio;
use beekeeper_speech::hub::{Hub, Lost, Sink, Source};

/// A source whose chunks the test sends; `opened` counts the openings and each closing is told.
struct Fake {
    sinks: Arc<Mutex<Option<Sink>>>,
    opened: Arc<Mutex<u32>>,
    closed: Sender<()>,
}

struct Closing(Sender<()>);

impl Drop for Closing {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

impl Source for Fake {
    fn open(&mut self, sink: Sink, _lost: Lost) -> Result<(Box<dyn Any>, u32), String> {
        *self.sinks.lock().unwrap() = Some(sink);
        *self.opened.lock().unwrap() += 1;
        Ok((Box::new(Closing(self.closed.clone())), 1000))
    }
}

struct Rig {
    hub: Hub,
    sinks: Arc<Mutex<Option<Sink>>>,
    opened: Arc<Mutex<u32>>,
    closed: Receiver<()>,
}

fn rig() -> Rig {
    let sinks: Arc<Mutex<Option<Sink>>> = Arc::default();
    let opened: Arc<Mutex<u32>> = Arc::default();
    let (closing, closed) = channel();
    let hub = Hub::new(Fake {
        sinks: sinks.clone(),
        opened: opened.clone(),
        closed: closing,
    })
    .unwrap();
    Rig {
        hub,
        sinks,
        opened,
        closed,
    }
}

impl Rig {
    /// 10 ms chunks at 1000 Hz, each sample its place in the stream.
    fn send(&self, from: u32, to: u32) {
        let mut sink = self.sinks.lock().unwrap();
        let sink = sink.as_mut().expect("opened");
        for at in (from..to).step_by(10) {
            sink((at..at + 10).map(|s| s as f32).collect());
        }
    }
}

fn first_samples(audio: &Receiver<Audio>, chunks: usize) -> Vec<(f32, usize)> {
    (0..chunks)
        .map(
            |_| match audio.recv_timeout(Duration::from_secs(5)).unwrap() {
                Audio::Chunk(chunk) => (chunk[0], chunk.len()),
                Audio::Lost(why) => panic!("{why}"),
            },
        )
        .collect()
}

#[test]
fn a_late_listener_hears_what_was_kept_and_then_what_comes() {
    let rig = rig();
    let wake = rig.hub.listen(100, 0).unwrap();
    rig.send(0, 4000);
    assert_eq!(first_samples(&wake.audio, 2), [(0.0, 100), (100.0, 100)]);
    drop(wake);
    // The last 300 ms of the 3 s kept, in 20 ms chunks, without opening anew.
    let session = rig.hub.listen(20, 300).unwrap();
    assert_eq!(session.rate, 1000);
    assert_eq!(first_samples(&session.audio, 1), [(3700.0, 20)]);
    rig.send(4000, 4020);
    let rest = first_samples(&session.audio, 15);
    assert_eq!(rest.last(), Some(&(4000.0, 20)), "{rest:?}");
    assert_eq!(*rig.opened.lock().unwrap(), 1);
}

#[test]
fn dropping_the_hub_ends_its_thread_and_lets_go_of_the_source() {
    let rig = rig();
    let tap = rig.hub.listen(100, 0).unwrap();
    drop(rig.hub);
    rig.closed
        .recv_timeout(Duration::from_secs(10))
        .expect("the microphone let go of");
    // Who was listening learns that nothing more comes.
    assert!(tap.audio.recv_timeout(Duration::from_secs(10)).is_err());
}

#[test]
fn the_microphone_is_let_go_a_moment_after_the_last_listener() {
    let rig = rig();
    let tap = rig.hub.listen(100, 0).unwrap();
    drop(tap);
    assert!(rig.closed.recv_timeout(Duration::from_millis(500)).is_err());
    rig.closed
        .recv_timeout(Duration::from_secs(10))
        .expect("closed after the linger");
    let _again = rig.hub.listen(100, 1000).unwrap();
    assert_eq!(*rig.opened.lock().unwrap(), 2);
}
