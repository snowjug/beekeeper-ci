//! The clipboard, on a thread of its own: on Linux what was copied is gone when the program's clipboard is, and the
//! macOS one cannot move between threads. A copy asks its caller's gate on that thread, right before it is made.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::thread;

use crate::process::Gate;

enum Content {
    Text(String),
    Image {
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
    Files(Vec<PathBuf>),
}

type Copy = (Content, Gate, SyncSender<bool>);

static COPIES: OnceLock<Sender<Copy>> = OnceLock::new();

trait Board {
    fn put(&mut self, content: Content) -> bool;
}

impl Board for arboard::Clipboard {
    fn put(&mut self, content: Content) -> bool {
        match content {
            Content::Text(text) => self.set_text(text),
            Content::Image {
                width,
                height,
                rgba,
            } => self.set_image(arboard::ImageData {
                width,
                height,
                bytes: Cow::Owned(rgba),
            }),
            Content::Files(paths) => self.set().file_list(&paths),
        }
        .is_ok()
    }
}

fn serve<B: Board>(copies: Receiver<Copy>, open: impl Fn() -> Option<B>) {
    let mut board = None;
    for (content, gate, done) in copies {
        if board.is_none() {
            board = open();
        }
        // "stop", a closing or read-only mode may have come while it waited for its turn.
        let ok = gate.check().is_ok() && board.as_mut().is_some_and(|board| board.put(content));
        if ok {
            note_own();
        }
        let _ = done.send(ok);
    }
}

/// This app's copies name no window to Windows (arboard opens the clipboard with none): their number is noted, so that
/// they are told from another program's.
#[cfg(windows)]
fn note_own() {
    crate::windows_clipboard::copied();
}

#[cfg(not(windows))]
fn note_own() {}

fn owner() -> Sender<Copy> {
    let (sender, receiver) = channel::<Copy>();
    thread::spawn(move || serve(receiver, || arboard::Clipboard::new().ok()));
    sender
}

fn put_on(owner: &Sender<Copy>, content: Content) -> bool {
    let (done, result) = sync_channel(1);
    owner.send((content, Gate::current(), done)).is_ok() && result.recv().unwrap_or(false)
}

fn put(content: Content) -> bool {
    put_on(COPIES.get_or_init(owner), content)
}

/// Puts the text on the clipboard; false when it could not.
pub fn copy_text(text: &str) -> bool {
    put(Content::Text(text.to_string()))
}

/// Puts the files on the clipboard, to be pasted into a folder or a message.
pub(crate) fn copy_files(paths: Vec<PathBuf>) -> bool {
    put(Content::Files(paths))
}

/// Puts a picture on the clipboard, four bytes a pixel.
pub(crate) fn copy_pixels(width: usize, height: usize, rgba: Vec<u8>) -> bool {
    put(Content::Image {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use super::*;
    use crate::process::guarded;

    /// A clipboard whose first copy is held until `release` says so.
    struct Slow {
        texts: Arc<Mutex<Vec<String>>>,
        first: Option<(Sender<()>, Receiver<()>)>,
    }

    impl Board for Slow {
        fn put(&mut self, content: Content) -> bool {
            if let Some((entered, release)) = self.first.take() {
                entered.send(()).unwrap();
                release.recv().unwrap();
            }
            if let Content::Text(text) = content {
                self.texts.lock().unwrap().push(text);
            }
            true
        }
    }

    /// A copy made through `guard` that waits for its turn behind another while `guard`'s flag is set; whether it was
    /// made, and what the clipboard got.
    fn queued(
        guard: impl FnOnce(Arc<AtomicBool>, Box<dyn FnOnce() -> bool>) -> bool + Send + 'static,
    ) -> (bool, Vec<String>) {
        let texts = Arc::new(Mutex::new(Vec::new()));
        let (entered, holding) = channel();
        let (release, held) = channel();
        let board = Mutex::new(Some(Slow {
            texts: texts.clone(),
            first: Some((entered, held)),
        }));
        let (copies, receiver) = channel();
        thread::spawn(move || {
            serve(receiver, move || {
                board.lock().unwrap_or_else(PoisonError::into_inner).take()
            });
        });
        let text = |text: &str| Content::Text(text.to_string());
        let blocker = {
            let (copies, content) = (copies.clone(), text("first"));
            thread::spawn(move || put_on(&copies, content))
        };
        holding.recv().unwrap();
        let flag = Arc::new(AtomicBool::new(false));
        let waiting = {
            let (copies, content, flag) = (copies.clone(), text("second"), flag.clone());
            thread::spawn(move || guard(flag, Box::new(move || put_on(&copies, content))))
        };
        thread::sleep(Duration::from_millis(50));
        flag.store(true, Ordering::SeqCst);
        release.send(()).unwrap();
        assert!(blocker.join().unwrap());
        let made = waiting.join().unwrap();
        let texts = texts.lock().unwrap().clone();
        (made, texts)
    }

    #[test]
    fn a_copy_stopped_or_held_back_while_it_waits_for_its_turn_is_not_made() {
        let stopped =
            queued(|flag, copy| guarded(move || flag.load(Ordering::SeqCst), || false, copy));
        let read_only =
            queued(|flag, copy| guarded(|| false, move || flag.load(Ordering::SeqCst), copy));
        for made in [stopped, read_only] {
            assert_eq!(made, (false, vec!["first".to_string()]));
        }
    }
}
