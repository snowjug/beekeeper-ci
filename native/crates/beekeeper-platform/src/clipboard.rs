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
    /// Text with its formatting, as copied out of a document or a page.
    Rich {
        html: String,
        text: String,
    },
}

enum Request {
    Put(Content),
    /// Puts the text there, and gives back what was there.
    Swap(String),
    /// Puts back what was there (nothing: empties it), while the text put there is still there.
    PutBack {
        text: String,
        before: Option<Content>,
    },
}

/// Whether it was done, and for a swap what was there before.
type Reply = (bool, Option<Content>);

type Copy = (Request, Gate, SyncSender<Reply>);

static COPIES: OnceLock<Sender<Copy>> = OnceLock::new();

trait Board {
    fn put(&mut self, content: Content) -> bool;

    fn held(&mut self) -> Option<Content> {
        None
    }

    fn text(&mut self) -> Option<String> {
        None
    }

    fn clear(&mut self) -> bool {
        false
    }

    /// Whether what is there is marked as not to be kept, as a password manager marks what it copies; also where that
    /// cannot be told.
    fn marked(&mut self) -> bool {
        false
    }

    /// Whether nothing at all is there.
    fn empty(&mut self) -> bool {
        false
    }

    /// Notes that what was just put there is to be pasted, not the person's own copy.
    fn note_lent(&mut self) {}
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
            Content::Rich { html, text } => self.set().html(html, Some(text)),
        }
        .is_ok()
    }

    fn held(&mut self) -> Option<Content> {
        if let Ok(files) = self.get().file_list()
            && !files.is_empty()
        {
            return Some(Content::Files(files));
        }
        // Text before a picture: copied cells and parts of a document come with a picture of themselves too.
        if let Ok(text) = self.get_text()
            && !text.is_empty()
        {
            return Some(match self.get().html() {
                Ok(html) if !html.is_empty() => Content::Rich { html, text },
                _ => Content::Text(text),
            });
        }
        self.get_image().ok().map(|image| Content::Image {
            width: image.width,
            height: image.height,
            rgba: image.bytes.into_owned(),
        })
    }

    fn text(&mut self) -> Option<String> {
        self.get_text().ok()
    }

    fn clear(&mut self) -> bool {
        arboard::Clipboard::clear(self).is_ok()
    }

    #[cfg(windows)]
    fn marked(&mut self) -> bool {
        marks::marked()
    }

    #[cfg(windows)]
    fn empty(&mut self) -> bool {
        marks::empty()
    }

    #[cfg(windows)]
    fn note_lent(&mut self) {
        marks::note_lent();
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn marked(&mut self) -> bool {
        match marks::targets() {
            Some(targets) => targets
                .iter()
                .flatten()
                .any(|target| target == "x-kde-passwordManagerHint"),
            None => true,
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn empty(&mut self) -> bool {
        matches!(marks::targets(), Some(None))
    }
}

/// The formats that say a copy is not to be recorded, as the Electron app reads them (`clipboardProbe.ts`), and the
/// numbers of the clipboard that Beekeeper's own copies to paste left.
#[cfg(windows)]
mod marks {
    use std::collections::VecDeque;
    use std::sync::{Mutex, PoisonError};

    use windows_sys::Win32::System::DataExchange::{
        CountClipboardFormats, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
        RegisterClipboardFormatW,
    };

    const NOT_TO_BE_KEPT: [&str; 3] = [
        "ExcludeClipboardContentFromMonitorProcessing",
        "CanIncludeInClipboardHistory",
        "CanUploadToCloudClipboard",
    ];

    static LENT: Mutex<VecDeque<u32>> = Mutex::new(VecDeque::new());

    pub(super) fn note_lent() {
        // SAFETY: no arguments.
        let number = unsafe { GetClipboardSequenceNumber() };
        let mut lent = LENT.lock().unwrap_or_else(PoisonError::into_inner);
        lent.push_back(number);
        if lent.len() > 8 {
            lent.pop_front();
        }
    }

    pub(super) fn lent(number: u32) -> bool {
        let lent = LENT.lock().unwrap_or_else(PoisonError::into_inner);
        lent.contains(&number)
    }

    pub(super) fn marked() -> bool {
        NOT_TO_BE_KEPT.iter().any(|name| {
            let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
            // SAFETY: a NUL-terminated name.
            let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
            // SAFETY: a format number.
            format == 0 || unsafe { IsClipboardFormatAvailable(format) } != 0
        })
    }

    pub(super) fn empty() -> bool {
        // SAFETY: no arguments.
        unsafe { CountClipboardFormats() == 0 }
    }
}

/// What the owner of X11's clipboard offers it as.
#[cfg(all(unix, not(target_os = "macos")))]
mod marks {
    use std::thread;
    use std::time::{Duration, Instant};

    use x11rb::connection::Connection;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, WindowClass};

    /// How long the owner may take to say.
    const ANSWER: Duration = Duration::from_millis(200);

    /// The names of the targets; `Some(None)` where nothing is on the clipboard, None where it cannot be told.
    pub(super) fn targets() -> Option<Option<Vec<String>>> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let atom = |name: &str| {
            let reply = connection.intern_atom(false, name.as_bytes()).ok()?.reply();
            reply.ok().map(|reply| reply.atom)
        };
        let (clipboard, wanted) = (atom("CLIPBOARD")?, atom("TARGETS")?);
        let owner = connection
            .get_selection_owner(clipboard)
            .ok()?
            .reply()
            .ok()?;
        if owner.owner == x11rb::NONE {
            return Some(None);
        }
        let property = atom("BEEKEEPER_TARGETS")?;
        let window = connection.generate_id().ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        connection
            .create_window(
                0,
                window,
                root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_ONLY,
                0,
                &CreateWindowAux::new(),
            )
            .ok()?;
        connection
            .convert_selection(window, clipboard, wanted, property, x11rb::CURRENT_TIME)
            .ok()?;
        connection.flush().ok()?;
        let asked = Instant::now();
        loop {
            match connection.poll_for_event().ok()? {
                Some(Event::SelectionNotify(told)) if told.requestor == window => {
                    if told.property == x11rb::NONE {
                        return None;
                    }
                    break;
                }
                Some(_) => {}
                None if asked.elapsed() >= ANSWER => return None,
                None => thread::sleep(Duration::from_millis(5)),
            }
        }
        let reply = connection
            .get_property(true, window, property, AtomEnum::ATOM, 0, 256)
            .ok()?
            .reply()
            .ok()?;
        let names = reply.value32()?.map(|atom| {
            let reply = connection.get_atom_name(atom).ok()?.reply().ok()?;
            Some(String::from_utf8_lossy(&reply.name).into_owned())
        });
        names.collect::<Option<Vec<_>>>().map(Some)
    }
}

fn answer<B: Board>(board: &mut B, request: Request) -> Reply {
    match request {
        Request::Put(content) => (board.put(content), None),
        Request::Swap(text) => {
            // What could not be put back as it was is left alone: a secret would lose its marks, and what only its own
            // program reads would be lost.
            if board.marked() {
                return (false, None);
            }
            let before = board.held();
            if before.is_none() && !board.empty() {
                return (false, None);
            }
            let done = board.put(Content::Text(text));
            if done {
                board.note_lent();
            }
            (done, before)
        }
        Request::PutBack { text, before } => {
            let ours = board.text().is_some_and(|there| there == text);
            let done = ours
                && match before {
                    Some(content) => board.put(content),
                    None => board.clear(),
                };
            if done {
                board.note_lent();
            }
            (done, None)
        }
    }
}

fn serve<B: Board>(copies: Receiver<Copy>, open: impl Fn() -> Option<B>) {
    let mut board = None;
    for (request, gate, done) in copies {
        if board.is_none() {
            board = open();
        }
        // "stop", a closing or read-only mode may have come while it waited for its turn. What was lent is put back all the
        // same.
        let reply = match board.as_mut() {
            Some(board) if matches!(request, Request::PutBack { .. }) || gate.check().is_ok() => {
                answer(board, request)
            }
            _ => (false, None),
        };
        if reply.0 {
            note_own();
        }
        let _ = done.send(reply);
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

fn ask_of(owner: &Sender<Copy>, request: Request) -> Reply {
    let (done, result) = sync_channel(1);
    if owner.send((request, Gate::current(), done)).is_err() {
        return (false, None);
    }
    result.recv().unwrap_or((false, None))
}

fn ask(request: Request) -> Reply {
    ask_of(COPIES.get_or_init(owner), request)
}

#[cfg(test)]
fn put_on(owner: &Sender<Copy>, content: Content) -> bool {
    ask_of(owner, Request::Put(content)).0
}

fn put(content: Content) -> bool {
    ask(Request::Put(content)).0
}

/// Whether the clipboard's number `number` is what Beekeeper's own copy to paste left there (or put back).
#[cfg(windows)]
pub(crate) fn lent(number: u32) -> bool {
    marks::lent(number)
}

/// Puts the text on the clipboard; false when it could not.
pub fn copy_text(text: &str) -> bool {
    put(Content::Text(text.to_string()))
}

/// What the clipboard held before a text was put there to be pasted.
pub struct Before(Option<Content>);

/// Puts the text there to be pasted, and gives back what was there, for `put_back`; None when it could not.
pub fn lend_text(text: &str) -> Option<Before> {
    let (done, before) = ask(Request::Swap(text.to_string()));
    done.then_some(Before(before))
}

/// Puts back what was there before `text` was lent, unless something else was copied since.
pub fn put_back(text: &str, before: Before) {
    ask(Request::PutBack {
        text: text.to_string(),
        before: before.0,
    });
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

    /// A clipboard that holds a text, as a person left it; marked as a password manager's, or holding what only its
    /// program reads.
    #[derive(Default)]
    struct Holding {
        text: Option<String>,
        marked: bool,
        private: bool,
    }

    impl Holding {
        fn of(text: Option<&str>) -> Self {
            Holding {
                text: text.map(str::to_string),
                ..Holding::default()
            }
        }
    }

    impl Board for Holding {
        fn put(&mut self, content: Content) -> bool {
            self.text = match content {
                Content::Text(text) => Some(text),
                _ => Some("a picture or files".to_string()),
            };
            self.private = false;
            true
        }

        fn held(&mut self) -> Option<Content> {
            self.text.clone().map(Content::Text)
        }

        fn text(&mut self) -> Option<String> {
            self.text.clone()
        }

        fn clear(&mut self) -> bool {
            self.text = None;
            true
        }

        fn marked(&mut self) -> bool {
            self.marked
        }

        fn empty(&mut self) -> bool {
            self.text.is_none() && !self.private
        }
    }

    #[test]
    fn a_lent_clipboard_is_put_back_unless_something_else_was_copied_since() {
        for before in [Some("mine"), None] {
            let mut board = Holding::of(before);
            let (done, held) = answer(&mut board, Request::Swap("dictated".to_string()));
            assert!(done);
            assert_eq!(board.text.as_deref(), Some("dictated"));
            let back = Request::PutBack {
                text: "dictated".to_string(),
                before: held,
            };
            assert!(answer(&mut board, back).0);
            assert_eq!(board.text.as_deref(), before);
        }
        let mut board = Holding::of(Some("mine"));
        let (_, held) = answer(&mut board, Request::Swap("dictated".to_string()));
        board.text = Some("copied since".to_string());
        let back = Request::PutBack {
            text: "dictated".to_string(),
            before: held,
        };
        assert!(!answer(&mut board, back).0);
        assert_eq!(board.text.as_deref(), Some("copied since"));
    }

    #[test]
    fn a_secret_and_what_cannot_be_put_back_are_not_borrowed() {
        let secret = Holding {
            marked: true,
            ..Holding::of(Some("hunter2"))
        };
        let private = Holding {
            private: true,
            ..Holding::default()
        };
        for mut board in [secret, private] {
            let there = board.text.clone();
            let (done, before) = answer(&mut board, Request::Swap("dictated".to_string()));
            assert!(!done && before.is_none());
            assert_eq!(board.text, there);
        }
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
