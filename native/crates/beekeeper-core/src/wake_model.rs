//! The wake word's speech model: the one of src/shared/model-manifest.json, as the Electron app downloads it. The app
//! downloads it into its own models folder (`modelManager.ts`) and looks for it there first, then in the Electron app's,
//! which is only read; the pages ask about it as `VoiceModelState` (`modelState.ts`).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::download::{
    self, ATTEMPTS, BACKOFF, Failure, Meter, Progress, Run, STALL, Transport, Wanted, due, length,
    lock, part_of, remove_file, remove_folder,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeModel {
    pub display_name: String,
    /// The archive's name in a models folder.
    pub file_name: String,
    /// The folder at the top of the archive.
    pub archive_root: String,
    /// Its mirrors, the first one first.
    pub urls: Vec<String>,
    pub sha256: String,
    pub size_bytes: u64,
}

pub static WAKE_MODEL: LazyLock<WakeModel> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../generated/wake-model.json"))
        .expect("generated/wake-model.json is written by gen/generate.mjs")
});

impl WakeModel {
    /// The archive in the app's own models folder, else in the Electron app's; only one of the pinned size (its checksum
    /// is checked as it is unpacked).
    pub fn archive(&self, own: &Path, electron: Option<&Path>) -> Option<PathBuf> {
        std::iter::once(own)
            .chain(electron)
            .map(|models| models.join(&self.file_name))
            .find(|archive| archive.is_file() && length(archive) == self.size_bytes)
    }
}

/// The model's download and what is known of it.
pub struct ModelDownload {
    model: WakeModel,
    /// The app's own models folder, where it downloads and unpacks.
    own: PathBuf,
    electron: Option<PathBuf>,
    transport: Arc<dyn Transport>,
    /// Told when the download starts, comes on or ends.
    changed: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
    /// Archives that unpacking found not to be the pinned model, and that could not be removed.
    rejected: Mutex<Vec<PathBuf>>,
    /// The wait before a retry.
    pub backoff: Duration,
    /// A try ends when hardly anything comes for this long.
    pub stall: Duration,
}

/// The latest download.
#[derive(Default)]
struct State {
    /// While it runs.
    run: Option<Arc<Run>>,
    received: u64,
    attempt: u32,
    /// What the try before failed with, until bytes come again.
    retrying: Option<Failure>,
    meter: Meter,
    told: Option<Instant>,
    failed: Option<Failure>,
}

impl ModelDownload {
    pub fn new(
        model: WakeModel,
        own: PathBuf,
        electron: Option<PathBuf>,
        transport: Arc<dyn Transport>,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            model,
            own,
            electron,
            transport,
            changed: Box::new(changed),
            state: Mutex::default(),
            rejected: Mutex::default(),
            backoff: BACKOFF,
            stall: STALL,
        }
    }

    pub fn own(&self) -> &Path {
        &self.own
    }

    /// The archive to unpack: the one that is there, else where the app would download it.
    pub fn archive(&self) -> PathBuf {
        self.usable()
            .unwrap_or_else(|| self.own.join(&self.model.file_name))
    }

    /// The first archive of the pinned size that was not rejected.
    fn usable(&self) -> Option<PathBuf> {
        let rejected = lock(&self.rejected);
        std::iter::once(&self.own)
            .chain(self.electron.as_ref())
            .map(|models| models.join(&self.model.file_name))
            .find(|archive| {
                archive.is_file()
                    && length(archive) == self.model.size_bytes
                    && !rejected.contains(archive)
            })
    }

    /// Unpacking found that the archive at `path` is not the pinned model: the app's own copy goes, so that it is
    /// downloaded again; the Electron app's is only passed over.
    pub fn reject(&self, path: &Path) {
        if !(path.starts_with(&self.own) && remove_file(path).is_ok()) {
            lock(&self.rejected).push(path.to_path_buf());
        }
        (self.changed)();
    }

    /// Whether the model is there to be used: unpacked, or as its archive.
    pub fn ready(&self) -> bool {
        self.own.join(&self.model.archive_root).is_dir() || self.usable().is_some()
    }

    fn partial(&self) -> u64 {
        length(&part_of(&self.own.join(&self.model.file_name)))
    }

    /// The `VoiceModelState`. It has no URL: the Rust app gives no page the model to hear with.
    pub fn status(&self) -> Value {
        let state = lock(&self.state);
        let total = self.model.size_bytes;
        let running = state.run.is_some();
        let (name, received, message) = if running {
            let message = state.retrying.map(|failure| failure.model_message(true));
            ("downloading", state.received, message)
        } else if self.ready() {
            ("ready", total, None)
        } else if let Some(failure) = state.failed {
            ("error", self.partial(), Some(failure.model_message(false)))
        } else if self.partial() > 0 {
            ("partial", self.partial(), None)
        } else {
            ("missing", 0, None)
        };
        let meter = if running {
            state.meter
        } else {
            Meter::default()
        };
        let mut status = json!({ "state": name, "receivedBytes": received, "totalBytes": total,
            "bytesPerSecond": meter.bytes_per_second.round(), "etaSeconds": meter.eta_seconds,
            "attempt": if running { state.attempt.max(1) } else { 1 },
            "maxAttempts": if running { ATTEMPTS } else { 1 },
            "modelUrl": null, "displayName": self.model.display_name });
        if let Some(message) = message {
            status["message"] = message.into();
        }
        status
    }

    /// Starts the download, or joins the one that runs; none where the model is there. It never fails: the status says how
    /// it went.
    pub fn ensure(self: &Arc<Self>) -> Option<Arc<Run>> {
        let run = {
            let mut state = lock(&self.state);
            if let Some(run) = &state.run {
                return Some(Arc::clone(run));
            }
            if self.ready() {
                return None;
            }
            let run = Arc::<Run>::default();
            *state = State {
                run: Some(Arc::clone(&run)),
                received: self.partial(),
                ..State::default()
            };
            run
        };
        (self.changed)();
        let this = Arc::clone(self);
        let started = download::in_background(&run, move |run| {
            let downloaded = this.download(run);
            this.ended(downloaded.err());
        });
        if !started {
            self.ended(Some(Failure::Other));
        }
        Some(run)
    }

    pub fn cancel(&self) {
        if let Some(run) = &lock(&self.state).run {
            run.cancel();
        }
    }

    /// Removes the app's own copy, the unpacked one too, once a download has ended; the Electron app's stays.
    pub fn remove(&self) -> io::Result<()> {
        let run = lock(&self.state).run.clone();
        if let Some(run) = run {
            run.cancel();
            run.wait();
        }
        let archive = self.own.join(&self.model.file_name);
        remove_file(&archive)?;
        remove_file(&part_of(&archive))?;
        let root = &self.model.archive_root;
        remove_folder(&self.own.join(root))?;
        remove_folder(&self.own.join(format!("{root}.partial")))?;
        *lock(&self.state) = State::default();
        (self.changed)();
        Ok(())
    }

    fn download(&self, run: &Run) -> Result<(), Failure> {
        let target = self.own.join(&self.model.file_name);
        let wanted = Wanted {
            urls: &self.model.urls,
            target: &target,
            bytes: self.model.size_bytes,
            sha256: &self.model.sha256,
            patient: true,
            backoff: self.backoff,
            stall: self.stall,
        };
        download::fetch(
            self.transport.as_ref(),
            &wanted,
            &run.cancel,
            &mut |progress| self.progress(progress),
        )
    }

    fn progress(&self, progress: Progress) {
        let tell = {
            let mut state = lock(&self.state);
            state.received = progress.received;
            state.attempt = progress.attempt;
            state.retrying = progress.retrying;
            if progress.retrying.is_some() {
                state.meter = Meter::default();
                true
            } else {
                state.meter.sample(progress.received, self.model.size_bytes);
                due(&mut state.told)
            }
        };
        if tell {
            (self.changed)();
        }
    }

    fn ended(&self, failed: Option<Failure>) {
        // A cancel is no failure: it resumes the next time.
        let cancelled = failed == Some(Failure::Cancelled);
        let failed = failed.filter(|failure| *failure != Failure::Cancelled);
        if let Some(failure) = failed {
            eprintln!("The wake word's model could not be downloaded: {failure:?}");
        } else if !cancelled {
            // A new file is in the old one's place.
            let downloaded = self.own.join(&self.model.file_name);
            lock(&self.rejected).retain(|path| *path != downloaded);
        }
        *lock(&self.state) = State {
            failed,
            ..State::default()
        };
        (self.changed)();
    }
}
