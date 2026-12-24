//! Capture Studio (`src/main/studio`): the open picture and what its page's buttons do with it. The page draws and
//! edits; what touches the disk or the clipboard is done here, for the open picture only.

use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};

use crate::actions::{Picture, Platform, SystemError, Ticket};
use crate::bar::Rect;
use crate::circle::{Line, text_link};
use crate::cover;
use crate::sensitive;

const PNG_START: &[u8] = b"\x89PNG\r\n\x1a\n";

/// "New capture": a picture of the screen under the pointer, with nothing of it written yet; none once `ended` says that
/// Esc, "stop", the Studio's closing or a newer capture ended it.
pub fn take_picture(
    settings: &Value,
    platform: &dyn Platform,
    read_only: &dyn Fn() -> bool,
    ended: &dyn Fn() -> bool,
) -> Result<Option<Picture>, String> {
    let read_only_refusal = || "Read-only mode is on".to_string();
    if read_only() {
        return Err(read_only_refusal());
    }
    if ended() {
        return Ok(None);
    }
    let picture = match cover::take(settings, platform) {
        Ok(picture) => picture,
        // The platform stops too once the capture is ended.
        Err(_) if ended() => return Ok(None),
        Err(error) => return Err(error.message),
    };
    // Ended or read-only while the screen was taken: nothing is kept.
    if ended() {
        return Ok(None);
    }
    if read_only() {
        return Err(read_only_refusal());
    }
    Ok(Some(picture))
}

/// Whether what is still to be written of a capture with a preview is cancelled. Esc or "stop" (`stop`) cancels it at
/// any time; whatever else ends it (`ended`: the Studio's closing or a later capture) only while its preview has not
/// been on screen (`shown`), since closing a preview keeps what it showed. It can go to the clipboard's own thread,
/// which asks it right before it writes.
pub fn cancellation(
    stop: Ticket,
    shown: Arc<AtomicBool>,
    ended: Arc<dyn Fn() -> bool + Send + Sync>,
) -> impl Fn() -> bool + Clone + Send + Sync + 'static {
    move || stop.ended() || (!shown.load(Ordering::SeqCst) && ended())
}

/// The captures for Capture Studio, numbered as they are asked for: a later one ends what the earlier would show.
#[derive(Debug, Default)]
pub struct Captures {
    asked: AtomicU64,
    closed: AtomicU64,
    /// The number of the scroll capture under way, and of the one that "New capture" ended; 0 for none.
    scrolling: AtomicU64,
    finishing: AtomicU64,
    /// Copies of captures take turns.
    copying: Mutex<()>,
}

/// A capture that was asked for.
#[derive(Debug, Clone, Copy)]
pub struct Asked {
    number: u64,
    /// The closings of the Studio before it, where the next one ends it.
    closed: Option<u64>,
}

impl Captures {
    /// "New capture" or a scroll capture: a later one, or closing the Studio, ends it.
    pub fn ask(&self) -> Asked {
        Asked {
            closed: Some(self.closed.load(Ordering::SeqCst)),
            number: self.asked.fetch_add(1, Ordering::SeqCst) + 1,
        }
    }

    /// A "New capture", admitted as it is asked for, so that one asked for later is not overtaken by it: none when it only
    /// finishes the scroll capture that runs.
    pub fn admit(&self) -> Option<Asked> {
        (!self.finish_scroll()).then(|| self.ask())
    }

    /// The number of the latest that was asked for, which a picture notes as it is taken.
    pub fn latest(&self) -> u64 {
        self.asked.load(Ordering::SeqCst)
    }

    /// The preview of a screenshot that a request took when `latest` was `seen`: none where a capture was asked for
    /// since. Closing an earlier preview does not end it.
    pub fn follow(&self, seen: u64) -> Option<Asked> {
        let number = seen + 1;
        self.asked
            .compare_exchange(seen, number, Ordering::SeqCst, Ordering::SeqCst)
            .ok()?;
        Some(Asked {
            number,
            closed: None,
        })
    }

    /// The Studio was closed.
    pub fn close(&self) {
        self.closed.fetch_add(1, Ordering::SeqCst);
    }

    /// A scroll capture: asked for as with `ask`, and until `scrolled` "New capture" only ends it.
    pub fn scroll(&self) -> Asked {
        let asked = self.ask();
        self.scrolling.store(asked.number, Ordering::SeqCst);
        asked
    }

    /// The scroll capture is over.
    pub fn scrolled(&self, asked: Asked) {
        let _ =
            self.scrolling
                .compare_exchange(asked.number, 0, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// "New capture" while a window is scrolled ends the scrolling, as its key does in the app: what it has is the
    /// picture, and no screenshot is taken. False when nothing is scrolled.
    pub fn finish_scroll(&self) -> bool {
        let number = self.scrolling.load(Ordering::SeqCst);
        let scrolls = number != 0 && number == self.latest();
        if scrolls {
            self.finishing.store(number, Ordering::SeqCst);
        }
        scrolls
    }

    /// Whether "New capture" ended this scroll capture.
    pub fn finishing(&self, asked: Asked) -> bool {
        self.finishing.load(Ordering::SeqCst) == asked.number
    }

    pub fn ended(&self, asked: Asked) -> bool {
        self.latest() != asked.number
            || asked
                .closed
                .is_some_and(|closed| self.closed.load(Ordering::SeqCst) != closed)
    }

    /// Copies a capture's picture with `copy` unless a capture was asked for after it: a slow one must not take the
    /// newer one's place on the clipboard.
    fn copy_latest<T>(&self, asked: Asked, copy: impl FnOnce() -> T) -> Option<T> {
        self.copy_if(|| self.latest() == asked.number, copy)
    }

    /// Copies with `copy` in turn with every other capture's copy, if `still` says so when its turn has come: none
    /// otherwise.
    pub fn copy_if<T>(&self, still: impl FnOnce() -> bool, copy: impl FnOnce() -> T) -> Option<T> {
        let _turn = self.copying.lock().unwrap_or_else(PoisonError::into_inner);
        still().then(copy)
    }
}

/// Whether a capture's preview came on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preview {
    Shown,
    /// Not after waiting for it (it may still come): the picture is kept as the settings say, unless the capture is
    /// cancelled.
    Late,
    /// The capture ended (Esc, "stop", the Studio's closing or a later capture) before the preview was on screen.
    Dropped,
}

/// What became of a capture's picture.
#[derive(Debug, PartialEq, Eq)]
pub enum Delivered {
    /// Its file, when it was saved now, and whether saving it failed.
    Kept {
        saved: Option<String>,
        unsaved: bool,
    },
    /// Ended: nothing of it was kept.
    Ended,
    /// Ended, but its file could not be taken away again.
    LeftBehind(String),
    /// Nowhere: there is no preview of it, it could not be copied, and it was not saved.
    Lost,
}

/// What is told of a picture that was neither saved nor copied (`Delivered::Lost`), from the preview that is up now (its
/// id and whether it is on screen) and the capture's own: a late one may have come up meanwhile.
pub fn lost_notice(
    open: Option<(&str, bool)>,
    preview: Option<&str>,
) -> (&'static str, &'static str) {
    match open.filter(|(id, _)| Some(*id) == preview) {
        Some((_, true)) => (
            "Screenshot not saved",
            "It was not copied either: use Save or Copy in the preview.",
        ),
        Some((_, false)) => (
            "Screenshot not saved",
            "Its preview is slow to open, and it was not copied either.",
        ),
        None => (
            "Screenshot not kept",
            "It was not saved or copied, and no preview is up. Take it again.",
        ),
    }
}

/// What came of the clipboard.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Clipboard {
    Copied,
    /// Nothing was copied: it was not to be, read-only mode held it back, or a later capture has the clipboard.
    Left,
    Failed,
    /// Cancelled by the time it was this copy's turn.
    Cancelled,
}

/// A capture whose picture is there, on its way to the preview, the clipboard and a file as the settings say
/// (`capture.autoCopy`, `capture.autoSave`). In read-only mode, which may come on at any time, nothing is written.
#[derive(Clone, Copy)]
pub struct Delivery<'a> {
    pub settings: &'a Value,
    pub platform: &'a dyn Platform,
    pub captures: &'a Captures,
    pub asked: Asked,
    pub read_only: &'a dyn Fn() -> bool,
    /// Whether the capture is cancelled: ended (Esc, "stop", the Studio's closing or a later capture) before it was
    /// seen. It is asked again right before each thing that is written.
    pub ended: &'a dyn Fn() -> bool,
}

impl Delivery<'_> {
    /// Puts the preview up with `preview`, then copies and saves the picture, so that the preview waits for neither the
    /// clipboard nor the disk. It is copied first: what the user copies from the preview is not overwritten by it.
    /// `name` names its new file; none for a picture that a command has saved already.
    pub fn previewed(
        &self,
        picture: &Picture,
        name: Option<&str>,
        preview: impl FnOnce() -> Preview,
    ) -> Delivered {
        let up = preview();
        if up == Preview::Dropped || (self.ended)() {
            return Delivered::Ended;
        }
        let copied = self.copy(picture);
        if copied == Clipboard::Cancelled || (self.ended)() {
            return Delivered::Ended;
        }
        // The clipboard still holds what was there before: said at once while there is a preview to copy from.
        if copied == Clipboard::Failed && up == Preview::Shown {
            self.platform
                .notify("Screenshot not copied", "Use Copy in the preview.");
        }
        let capture = &self.settings["capture"];
        // A preview that is late or never comes is no reason to write a file that the settings leave out: a picture
        // that is then nowhere is told of.
        let save = capture["autoSave"] != false;
        let delivered = self.kept(picture, name.filter(|_| save));
        let delivered = self.told_if_lost(delivered, up == Preview::Late, copied, name);
        if up != Preview::Shown {
            self.tell_uncopied(&delivered, copied);
        }
        delivered
    }

    /// Without a preview: saved and copied at once. A capture that is cancelled meanwhile keeps nothing: its file is
    /// taken away again.
    pub fn unseen(&self, picture: &Picture, name: Option<&str>) -> Delivered {
        if (self.ended)() {
            return Delivered::Ended;
        }
        let capture = &self.settings["capture"];
        // A picture that is neither saved nor copied would be lost.
        let save = capture["autoSave"] != false || capture["autoCopy"] != true;
        let delivered = self.kept(picture, name.filter(|_| save));
        match delivered {
            Delivered::Kept { saved, unsaved } => match self.copy(picture) {
                Clipboard::Cancelled => self.taken_back(saved),
                copied => {
                    let kept = Delivered::Kept { saved, unsaved };
                    let delivered = self.told_if_lost(kept, true, copied, name);
                    self.tell_uncopied(&delivered, copied);
                    delivered
                }
            },
            ended => ended,
        }
    }

    /// `delivered`, or `Lost` for a new picture (`name`) with no preview of it that was neither saved nor `copied`.
    fn told_if_lost(
        &self,
        delivered: Delivered,
        unseen: bool,
        copied: Clipboard,
        name: Option<&str>,
    ) -> Delivered {
        let nowhere =
            matches!(delivered, Delivered::Kept { saved: None, .. }) && copied != Clipboard::Copied;
        match unseen && name.is_some() && nowhere {
            true => Delivered::Lost,
            false => delivered,
        }
    }

    /// Tells of a copy that the clipboard refused, which still holds what was there before, with no preview on screen; a
    /// picture that is nowhere is told of as lost instead.
    fn tell_uncopied(&self, delivered: &Delivered, copied: Clipboard) {
        if copied == Clipboard::Failed && matches!(delivered, Delivered::Kept { .. }) {
            self.platform
                .notify("Screenshot not copied", "The clipboard refused it.");
        }
    }

    /// Saved as `name`, unless it is cancelled meanwhile.
    fn kept(&self, picture: &Picture, name: Option<&str>) -> Delivered {
        let (saved, unsaved) = self.save(picture, name);
        if (self.ended)() {
            return self.taken_back(saved);
        }
        Delivered::Kept { saved, unsaved }
    }

    /// Nothing of a cancelled capture stays.
    fn taken_back(&self, saved: Option<String>) -> Delivered {
        match saved {
            Some(path) if self.platform.remove_picture(&path).is_err() => {
                Delivered::LeftBehind(path)
            }
            _ => Delivered::Ended,
        }
    }

    fn copy(&self, picture: &Picture) -> Clipboard {
        if self.settings["capture"]["autoCopy"] != true {
            return Clipboard::Left;
        }
        let copied = self.captures.copy_latest(self.asked, || {
            // Asked now that it is this copy's turn, which may have been long in coming.
            if (self.ended)() {
                return Clipboard::Cancelled;
            }
            if (self.read_only)() {
                return Clipboard::Left;
            }
            match self.platform.copy_image(&picture.png) {
                Ok(()) => Clipboard::Copied,
                Err(error) => {
                    eprintln!("The screenshot could not be copied: {}", error.message);
                    Clipboard::Failed
                }
            }
        });
        // None: a later capture has the clipboard.
        copied.unwrap_or_else(|| {
            if (self.ended)() {
                Clipboard::Cancelled
            } else {
                Clipboard::Left
            }
        })
    }

    /// The file of the picture saved as `name`, and whether saving it failed.
    fn save(&self, picture: &Picture, name: Option<&str>) -> (Option<String>, bool) {
        let name = name.filter(|_| !(self.read_only)());
        match name.map(|name| self.platform.save_capture(name, &picture.png)) {
            None => (None, false),
            Some(Ok(path)) => (Some(path), false),
            Some(Err(_)) => (None, true),
        }
    }
}

/// Capture Studio closes an idle preview after `capture.dismissAfterSeconds` (0: never), as the app does: the time
/// starts when the page shows it, starts again with what the user does, and is held while they work at it (a menu, an
/// edit) or another capture runs. Times are milliseconds of one clock.
#[derive(Debug, Default)]
pub struct Dismiss {
    /// The session of the preview that the time is of.
    id: String,
    /// How long an idle preview stays; 0 while there is none to close.
    after: u64,
    busy: bool,
    held: u32,
    due: Option<u64>,
}

impl Dismiss {
    pub fn arm(&mut self, id: &str, seconds: u64, now: u64) {
        self.id = id.to_string();
        self.after = seconds.saturating_mul(1000);
        self.busy = false;
        self.restart(now);
    }

    pub fn activity(&mut self, busy: bool, now: u64) {
        self.busy = busy;
        self.restart(now);
    }

    /// Another capture runs: the preview stays until `release`.
    pub fn hold(&mut self) {
        self.held += 1;
        self.due = None;
    }

    pub fn release(&mut self, now: u64) {
        self.held = self.held.saturating_sub(1);
        self.restart(now);
    }

    /// The preview is closed or replaced.
    pub fn disarm(&mut self) {
        self.after = 0;
        self.due = None;
    }

    /// How long until it is due; none while there is nothing to wait for.
    pub fn wait(&self, now: u64) -> Option<u64> {
        self.due.map(|due| due.saturating_sub(now))
    }

    /// The session whose preview is due now. It fires once.
    pub fn fire(&mut self, now: u64) -> Option<String> {
        let due = self.due.is_some_and(|due| now >= due);
        due.then(|| {
            self.disarm();
            std::mem::take(&mut self.id)
        })
    }

    fn restart(&mut self, now: u64) {
        let idle = self.after > 0 && !self.busy && self.held == 0;
        self.due = idle.then(|| now.saturating_add(self.after));
    }
}

/// The picture that is open in Capture Studio.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub picture: Arc<Picture>,
    /// When it was opened, in milliseconds since the epoch.
    pub created_at: i64,
    /// The file of the picture as it was taken.
    pub saved: Option<String>,
    /// The file of its edit.
    edited: Option<String>,
}

/// A button's answer (`StudioActionResult`).
pub fn result(ok: bool, message: &str) -> Value {
    json!({ "ok": ok, "message": message })
}

impl Session {
    pub fn new(
        id: String,
        picture: impl Into<Arc<Picture>>,
        saved: Option<String>,
        created_at: i64,
    ) -> Self {
        Session {
            id,
            picture: picture.into(),
            created_at,
            saved,
            edited: None,
        }
    }

    pub fn copy(&self, edit: Option<&[u8]>, platform: &dyn Platform) -> Value {
        let png = match edit {
            Some(png) if !png.starts_with(PNG_START) => return unusable(),
            Some(png) => png,
            None => &self.picture.png,
        };
        match platform.copy_image(png) {
            Ok(()) => result(true, "Copied to clipboard"),
            Err(error) => result(false, &error.message),
        }
    }

    /// The bytes of the picture as the page shows it, for "Save as"; none for what is no picture.
    pub fn shown(&self, edit: Option<&[u8]>) -> Option<Vec<u8>> {
        let png = edit.unwrap_or(&self.picture.png);
        png.starts_with(PNG_START).then(|| png.to_vec())
    }

    /// The file that the picture as taken, or as edited, was written to: what "Save as" offers first.
    pub fn written(&self, edited: bool) -> Option<&str> {
        if edited { &self.edited } else { &self.saved }.as_deref()
    }

    /// "Set as wallpaper": the picture as the page shows it. Nothing is written or changed in read-only mode, which is
    /// asked again between writing the picture's copy and making it the background.
    pub fn wallpaper(
        &self,
        edit: Option<&[u8]>,
        stamp: &str,
        platform: &dyn Platform,
        read_only: &dyn Fn() -> bool,
    ) -> Value {
        if read_only() {
            return result(false, "Read-only mode is on");
        }
        let png = edit.unwrap_or(&self.picture.png);
        if !png.starts_with(PNG_START) {
            return unusable();
        }
        match platform.set_wallpaper(png, stamp, &|| !read_only()) {
            Ok(()) => result(true, "Wallpaper updated"),
            Err(error) => result(false, &error.message),
        }
    }

    /// The file of the picture, written once per version: an edit goes into a file of its own, so that the picture as
    /// it was taken is never written over. `stem` names a new file.
    fn persist(
        &mut self,
        edit: Option<&[u8]>,
        stem: &str,
        platform: &dyn Platform,
    ) -> Result<String, Value> {
        let failed = |error: SystemError| result(false, &error.message);
        let Some(png) = edit else {
            if let Some(path) = &self.saved {
                return Ok(path.clone());
            }
            let path = platform
                .save_capture(stem, &self.picture.png)
                .map_err(failed)?;
            self.saved = Some(path.clone());
            return Ok(path);
        };
        if !png.starts_with(PNG_START) {
            return Err(unusable());
        }
        if let Some(path) = &self.edited {
            platform.overwrite_picture(path, png).map_err(failed)?;
            return Ok(path.clone());
        }
        let path = platform.save_capture(stem, png).map_err(failed)?;
        self.edited = Some(path.clone());
        Ok(path)
    }

    pub fn save(&mut self, edit: Option<&[u8]>, stem: &str, platform: &dyn Platform) -> Value {
        match self.persist(edit, stem, platform) {
            Ok(path) => json!({ "ok": true, "path": path, "message": "Saved" }),
            Err(answer) => answer,
        }
    }

    /// "Show in folder": the picture as the page shows it, saved first if it is not; the folder is not opened once
    /// `stopped` meanwhile.
    pub fn reveal(
        &mut self,
        edit: Option<&[u8]>,
        stem: &str,
        platform: &dyn Platform,
        stopped: &dyn Fn() -> bool,
    ) -> Value {
        match self.persist(edit, stem, platform) {
            Ok(_) if stopped() => json!({ "ok": false }),
            Ok(path) if platform.show_picture(&path, true) => json!({ "ok": true, "path": path }),
            Ok(_) => result(false, "The folder could not be opened."),
            Err(answer) => answer,
        }
    }

    /// Moves the files that were written to the bin, one at a time: none once `stopped`, nor once `read_only` says that
    /// read-only mode is on, which may be switched on between the two.
    pub fn delete(
        &mut self,
        platform: &dyn Platform,
        stopped: &dyn Fn() -> bool,
        read_only: &dyn Fn() -> bool,
    ) -> Value {
        if self.saved.is_none() && self.edited.is_none() {
            return result(false, "Not saved, so there is nothing to delete.");
        }
        let mut deleted = false;
        for file in [&mut self.saved, &mut self.edited] {
            if let Some(path) = file.as_deref() {
                if stopped() {
                    return match deleted {
                        true => result(false, "Stopped: one file was not deleted."),
                        false => json!({ "ok": false }),
                    };
                }
                if read_only() {
                    return match deleted {
                        true => result(false, "Read-only mode is on: one file was not deleted."),
                        false => result(false, "Read-only mode is on"),
                    };
                }
                if let Err(error) = platform.trash_picture(path) {
                    return result(false, &error.message);
                }
                *file = None;
                deleted = true;
            }
        }
        result(true, "Moved to the Recycle Bin")
    }
}

/// A button of the open preview that reads or writes files or the clipboard.
#[derive(Debug, Clone, Copy)]
pub enum Button<'a> {
    Copy,
    /// `stem` names a new file.
    Save {
        stem: &'a str,
    },
    Delete,
    Wallpaper {
        stamp: &'a str,
    },
    /// "Show in folder", which saves it first if it is not.
    Reveal {
        stem: &'a str,
    },
    /// A share target that sends the picture's file, saved first if it is not.
    Share {
        stem: &'a str,
        to: SendTo,
    },
}

/// Where "Share" sends the picture's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendTo {
    /// "Copy as file".
    File,
    /// "Open with…".
    OpenWith,
    /// "Email…": the file is copied, to be pasted into the new e-mail.
    Mail,
}

/// What a button of the preview acts with.
pub struct Press<'a> {
    pub platform: &'a dyn Platform,
    pub captures: &'a Captures,
    /// Taken as it was pressed: Esc or "stop" from then on cancels it.
    pub stop: Ticket,
    /// Whether the preview is still the open one.
    pub open: &'a dyn Fn() -> bool,
    pub read_only: &'a dyn Fn() -> bool,
}

impl Press<'_> {
    /// Runs `button` on the preview's `files`, waiting while the capture or another button works on them: nothing is
    /// done once it was stopped meanwhile, and in read-only mode nothing is written, copied or deleted.
    pub fn run(&self, button: Button<'_>, files: &Mutex<Session>, edit: Option<&[u8]>) -> Value {
        let mut session = files.lock().unwrap_or_else(PoisonError::into_inner);
        let stopped = || self.stop.ended();
        let nothing = || json!({ "ok": false });
        let read_only = || result(false, "Read-only mode is on");
        if stopped() {
            return nothing();
        }
        // "Show in folder" may still show a file that is there.
        let changes = match button {
            Button::Reveal { .. } => edit.is_some() || session.saved.is_none(),
            _ => true,
        };
        if changes && (self.read_only)() {
            return read_only();
        }
        match button {
            // In turn with the captures' own copies, and only while this preview is still the open one: one that
            // replaced it keeps the clipboard.
            Button::Copy => self
                .captures
                .copy_if(
                    || (self.open)() && !stopped() && !(self.read_only)(),
                    || session.copy(edit, self.platform),
                )
                .unwrap_or_else(|| match (stopped(), (self.read_only)()) {
                    (true, _) => nothing(),
                    (false, true) => read_only(),
                    (false, false) => result(false, "That screenshot is closed."),
                }),
            Button::Save { stem } => session.save(edit, stem, self.platform),
            Button::Delete => session.delete(self.platform, &stopped, self.read_only),
            Button::Wallpaper { stamp } => {
                let held = || stopped() || (self.read_only)();
                let answer = session.wallpaper(edit, stamp, self.platform, &held);
                if answer["ok"] != true && stopped() {
                    nothing()
                } else {
                    answer
                }
            }
            Button::Reveal { stem } => session.reveal(edit, stem, self.platform, &stopped),
            Button::Share { stem, to } => {
                let path = match session.persist(edit, stem, self.platform) {
                    Ok(path) => path,
                    Err(answer) => return answer,
                };
                if stopped() {
                    return nothing();
                }
                // Switched on while the file was written: nothing is opened with it then.
                if (self.read_only)() {
                    return read_only();
                }
                self.share(to, &path)
            }
        }
    }

    /// Sends the file at `path`; the clipboard takes its turn with the captures' own copies.
    fn share(&self, to: SendTo, path: &str) -> Value {
        let done = json!({ "ok": true, "path": path });
        if to == SendTo::OpenWith {
            return match self.platform.open_with(path) {
                true => done,
                false => result(false, "Could not open it."),
            };
        }
        let copied = self.captures.copy_if(
            || (self.open)() && !self.stop.ended() && !(self.read_only)(),
            || self.platform.copy_file(path),
        );
        match copied {
            Some(true) => {}
            Some(false) => return result(false, "Could not copy the file."),
            None => return json!({ "ok": false }),
        }
        if to == SendTo::File {
            return json!({ "ok": true, "path": path, "message": "Copied as a file" });
        }
        if self.stop.ended() {
            return json!({ "ok": false });
        }
        if (self.read_only)() {
            return result(false, "Read-only mode is on");
        }
        match self.platform.open_mail_draft() {
            true => {
                json!({ "ok": true, "path": path, "message": "Copied: paste it into your e-mail." })
            }
            false => json!({
                "ok": false, "path": path,
                "message": "No e-mail app could be opened. The screenshot is copied: paste it where you need it.",
            }),
        }
    }
}

/// Photo assist's "Hide sensitive info": where the personal data is in the picture of `size`, for the page to blur.
/// `lines` were read from the picture enlarged `factor` times, whose pixels their boxes are in.
pub fn sensitive_found(lines: Vec<Line>, factor: f64, size: (u32, u32)) -> Value {
    let mut lines = lines;
    for word in lines.iter_mut().flat_map(|line| line.words.iter_mut()) {
        word.bbox = Rect {
            x: word.bbox.x / factor,
            y: word.bbox.y / factor,
            width: word.bbox.width / factor,
            height: word.bbox.height / factor,
        };
    }
    let regions = sensitive::regions(&lines, Some(size), sensitive::PADDING);
    if regions.is_empty() {
        return json!({
            "ok": true, "task": "sensitive", "regions": [], "message": "No sensitive info found."
        });
    }
    json!({ "ok": true, "task": "sensitive", "regions": regions })
}

/// Photo assist's "Extract text": what was read, as the page shows it.
pub fn text_found(lines: &[Line]) -> Value {
    let text: Vec<String> = lines.iter().map(Line::text).collect();
    let text = text.join("\n");
    match text.trim() {
        "" => json!({
            "ok": true, "task": "text", "text": "", "message": "No text found in this screenshot."
        }),
        text => json!({ "ok": true, "task": "text", "text": text }),
    }
}

/// "Copy" of the text that was read: nothing once stopped, or in read-only mode.
pub fn copy_read_text(
    platform: &dyn Platform,
    stop: &Ticket,
    read_only: &dyn Fn() -> bool,
    text: &str,
) -> Value {
    if stop.ended() {
        return json!({ "ok": false });
    }
    if read_only() {
        return result(false, "Read-only mode is on");
    }
    match platform.copy_text(text) {
        true => result(true, "Text copied"),
        false => result(false, "Could not copy the text."),
    }
}

/// "Search web" for the text that was read: nothing once stopped, or in read-only mode.
pub fn search_read_text(
    platform: &dyn Platform,
    stop: &Ticket,
    read_only: &dyn Fn() -> bool,
    text: &str,
) -> Value {
    if stop.ended() {
        return json!({ "ok": false });
    }
    if read_only() {
        return result(false, "Read-only mode is on");
    }
    match text_link("search", text) {
        Some(link) if platform.open_url(&link) => json!({ "ok": true }),
        _ => result(false, "Could not open the browser."),
    }
}

/// "Save as": the picture goes into the file that the user chose in the system's dialog, a .png. Nothing is written when
/// read-only mode is on, or when Esc or "stop" came while the dialog was open (`ended`).
pub fn save_chosen(
    png: &[u8],
    path: &str,
    platform: &dyn Platform,
    read_only: &dyn Fn() -> bool,
    ended: &dyn Fn() -> bool,
) -> Value {
    if ended() {
        return json!({ "ok": false });
    }
    if read_only() {
        return result(false, "Read-only mode is on");
    }
    if !path.to_ascii_lowercase().ends_with(".png") {
        return result(false, "Pick a file name that ends with .png.");
    }
    match platform.save_picture_at(path, png) {
        Ok(()) => json!({ "ok": true, "path": path, "message": "Saved" }),
        Err(error) => result(false, &error.message),
    }
}

/// The folder set for screenshots in Settings (`capture.saveFolder`), when it is a usable absolute path.
pub fn capture_folder(settings: &Value) -> Option<PathBuf> {
    let folder = settings["capture"]["saveFolder"].as_str()?.trim();
    if folder.chars().any(char::is_control) || !Path::new(folder).is_absolute() {
        return None;
    }
    // As Node's `normalize` does: "." and ".." are worked out, and a trailing separator is dropped.
    let mut clean = PathBuf::new();
    for part in Path::new(folder).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            part => clean.push(part),
        }
    }
    Some(clean)
}

fn unusable() -> Value {
    result(false, "That image could not be used.")
}
