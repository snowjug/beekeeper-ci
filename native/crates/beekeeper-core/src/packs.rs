//! The speech packs, as `src/main/speech/packManager.ts` keeps them: downloaded into the app's own models folder,
//! verified and (the voice's) unpacked, and looked for there first and then in the Electron app's, which is only read.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bzip2::read::MultiBzDecoder;
use serde_json::{Map, Value, json};

use crate::download::{
    self, BACKOFF, Failure, Meter, Run, STALL, Transport, Wanted, due, length, lock, remove_file,
    remove_folder,
};
use crate::speech::{Archive, MARKER, Pack};

/// Where a pack's archive is downloaded and unpacked, beside the packs.
const WORK: &str = ".downloads";
const NO_LIBRARY: &str = "The speech library sherpa-onnx is missing beside Beekeeper.";

pub struct Packs {
    catalog: BTreeMap<String, Pack>,
    /// The first is the app's own, where downloads go; the others are only read.
    roots: Vec<PathBuf>,
    transport: Arc<dyn Transport>,
    /// Told when a download starts, comes on or ends.
    changed: Box<dyn Fn() + Send + Sync>,
    downloads: Mutex<BTreeMap<String, Download>>,
    /// The wait before a retry.
    pub backoff: Duration,
    /// A try ends when hardly anything comes for this long.
    pub stall: Duration,
}

/// The latest download of a pack.
#[derive(Default)]
struct Download {
    /// While it runs.
    run: Option<Arc<Run>>,
    /// Asked for while a cancelled run was still ending: it starts anew once that has.
    again: bool,
    /// The pack is being removed: nothing starts until it is gone.
    removing: bool,
    extracting: bool,
    received: u64,
    meter: Meter,
    told: Option<Instant>,
    failed: Option<Failure>,
    /// What the try under way is retrying after, until bytes come again.
    retrying: Option<Failure>,
}

impl Packs {
    pub fn new(
        catalog: BTreeMap<String, Pack>,
        roots: Vec<PathBuf>,
        transport: Arc<dyn Transport>,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            catalog,
            roots,
            transport,
            changed: Box::new(changed),
            downloads: Mutex::default(),
            backoff: BACKOFF,
            stall: STALL,
        }
    }

    /// Why the last download of a pack failed; none while one runs.
    pub fn failure(&self, id: &str) -> Option<Failure> {
        let downloads = lock(&self.downloads);
        downloads
            .get(id)
            .filter(|download| download.run.is_none())
            .and_then(|download| download.failed)
    }

    /// The folder of an installed pack: in the first of the roots that has it.
    pub fn folder(&self, id: &str) -> Option<PathBuf> {
        let pack = self.catalog.get(id)?;
        self.roots
            .iter()
            .map(|root| root.join(id))
            .find(|folder| pack.installed_in(folder))
    }

    /// The `SpeechPackState` of every pack; an installed one is ready only where `library` is there to run it.
    pub fn status(&self, library: bool) -> Value {
        let downloads = lock(&self.downloads);
        let states: Map<String, Value> = self
            .catalog
            .iter()
            .map(|(id, pack)| {
                let total = pack.size_bytes;
                let running = downloads.get(id).filter(|download| download.run.is_some());
                let failed = downloads
                    .get(id)
                    .and_then(|download| Some((download.failed?, download.received)));
                let (state, received, message) = if let Some(download) = running {
                    let phase = if download.extracting {
                        "extracting"
                    } else {
                        "downloading"
                    };
                    (
                        phase,
                        download.received,
                        download.retrying.map(Failure::pack_message),
                    )
                } else if self.folder(id).is_some() {
                    if library {
                        ("ready", total, None)
                    } else {
                        ("error", total, Some(NO_LIBRARY.to_string()))
                    }
                } else if let Some((failure, received)) = failed {
                    ("error", received, Some(failure.pack_message()))
                } else {
                    ("missing", 0, None)
                };
                let meter = running.map(|download| download.meter).unwrap_or_default();
                let mut status = json!({ "id": id, "state": state, "receivedBytes": received,
                    "totalBytes": total, "bytesPerSecond": meter.bytes_per_second.round(),
                    "etaSeconds": meter.eta_seconds });
                if let Some(message) = message {
                    status["message"] = message.into();
                }
                (id.clone(), status)
            })
            .collect();
        Value::Object(states)
    }

    /// Starts the download of a pack, or joins the one that runs; none for an installed or an unknown one. It never fails:
    /// the status says how it went.
    pub fn ensure(self: &Arc<Self>, id: &str) -> Option<Arc<Run>> {
        let pack = self.catalog.get(id)?.clone();
        let run = {
            let mut downloads = lock(&self.downloads);
            let download = downloads.entry(id.to_string()).or_default();
            if download.removing {
                return None;
            }
            if let Some(run) = &download.run {
                if run.cancel.load(Ordering::Acquire) {
                    download.again = true;
                }
                return Some(Arc::clone(run));
            }
            if self.folder(id).is_some() {
                return None;
            }
            let run = Arc::<Run>::default();
            *download = Download {
                run: Some(Arc::clone(&run)),
                ..Download::default()
            };
            run
        };
        (self.changed)();
        let (packs, name) = (Arc::clone(self), id.to_string());
        let started = download::in_background(&run, move |run| {
            let installed = packs.install(&name, &pack, run);
            // Before this run ends, so that who waits for it then finds the renewed one.
            if packs.ended(&name, installed.err()) {
                packs.ensure(&name);
            }
        });
        if !started {
            self.ended(id, Some(Failure::Other));
        }
        Some(run)
    }

    pub fn cancel(&self, id: &str) {
        if let Some(download) = lock(&self.downloads).get_mut(id)
            && let Some(run) = &download.run
        {
            run.cancel();
            download.again = false;
        }
    }

    /// Removes the app's own copy of a pack, once a download of it has ended; the Electron app's stays.
    pub fn remove(&self, id: &str) -> io::Result<()> {
        if !self.catalog.contains_key(id) {
            return Ok(());
        }
        let run = {
            let mut downloads = lock(&self.downloads);
            let download = downloads.entry(id.to_string()).or_default();
            download.removing = true;
            download.again = false;
            download.run.clone()
        };
        if let Some(run) = run {
            run.cancel();
            run.wait();
        }
        let own = &self.roots[0];
        let removed =
            remove_folder(&own.join(id)).and_then(|()| remove_folder(&own.join(WORK).join(id)));
        lock(&self.downloads).remove(id);
        (self.changed)();
        removed
    }

    fn install(&self, id: &str, pack: &Pack, run: &Run) -> Result<(), Failure> {
        let folder = self.roots[0].join(id);
        let marker = folder.join(MARKER);
        remove_file(&marker)?;
        match &pack.archive {
            Some(archive) => self.unpack(id, archive, run)?,
            None => {
                let mut done = 0;
                for file in &pack.files {
                    let target = folder.join(&file.name);
                    if !download::verified(&target, file.bytes, &file.sha256) {
                        let wanted = self.wanted(&file.url, &target, file.bytes, &file.sha256);
                        self.fetch(id, &wanted, run, done)?;
                    }
                    done += file.bytes;
                    self.progress(id, done, None);
                }
            }
        }
        // A cancel that came as the last file ended leaves the pack missing.
        if run.cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        // The same marker as the Electron app writes.
        let files: Vec<Value> = pack
            .expected()
            .iter()
            .map(|(name, bytes)| json!({ "name": name, "bytes": bytes }))
            .collect();
        fs::write(
            &marker,
            json!({ "version": 1, "id": id, "files": files }).to_string(),
        )?;
        if pack.installed_in(&folder) {
            Ok(())
        } else {
            Err(Failure::Other)
        }
    }

    fn wanted<'a>(
        &self,
        url: &'a String,
        target: &'a Path,
        bytes: u64,
        sha256: &'a str,
    ) -> Wanted<'a> {
        Wanted {
            urls: std::slice::from_ref(url),
            target,
            bytes,
            sha256,
            // Large files: a connection that drops or stalls goes on from where it got to, as often as it gets further.
            patient: true,
            backoff: self.backoff,
            stall: self.stall,
        }
    }

    /// Downloads one file of a pack, `before` bytes of which are there.
    fn fetch(&self, id: &str, wanted: &Wanted, run: &Run, before: u64) -> Result<(), Failure> {
        download::fetch(
            self.transport.as_ref(),
            wanted,
            &run.cancel,
            &mut |progress| self.progress(id, before + progress.received, progress.retrying),
        )
    }

    fn unpack(&self, id: &str, archive: &Archive, run: &Run) -> Result<(), Failure> {
        let own = &self.roots[0];
        let work = own.join(WORK).join(id);
        let packed = work.join("pack.tar.bz2");
        // One that was downloaded before is not downloaded again.
        if !download::verified(&packed, archive.bytes, &archive.sha256) {
            let wanted = self.wanted(&archive.url, &packed, archive.bytes, &archive.sha256);
            self.fetch(id, &wanted, run, 0)?;
        }
        if let Some(download) = lock(&self.downloads).get_mut(id) {
            download.extracting = true;
            download.received = archive.bytes;
            download.meter = Meter::default();
        }
        (self.changed)();
        let unpacked = work.join("unpacked");
        remove_folder(&unpacked)?;
        fs::create_dir_all(&unpacked)?;
        extract(&packed, &unpacked, &archive.files, &run.cancel)?;
        let folder = own.join(id);
        remove_folder(&folder)?;
        download::rename(&unpacked, &folder)?;
        // Left behind, it would only take room.
        let _ = fs::remove_dir_all(&work);
        Ok(())
    }

    fn progress(&self, id: &str, received: u64, retrying: Option<Failure>) {
        let total = self.catalog.get(id).map_or(0, |pack| pack.size_bytes);
        let tell = lock(&self.downloads).get_mut(id).is_some_and(|download| {
            download.received = received;
            // A retry, or its end, is told at once.
            if download.retrying != retrying {
                download.retrying = retrying;
                download.meter = Meter::default();
                download.told = None;
            }
            if retrying.is_none() {
                download.meter.sample(received, total);
            }
            due(&mut download.told)
        });
        if tell {
            (self.changed)();
        }
    }

    /// Whether the pack was asked for again while this run was ending.
    fn ended(&self, id: &str, failed: Option<Failure>) -> bool {
        // A cancel is no failure: the pack is missing again.
        let failed = failed.filter(|failure| *failure != Failure::Cancelled);
        if let Some(failure) = failed {
            eprintln!("The speech pack {id} could not be installed: {failure:?}");
        }
        let mut again = false;
        if let Some(download) = lock(&self.downloads).get_mut(id) {
            again = download.again;
            *download = Download {
                removing: download.removing,
                received: download.received,
                failed,
                ..Download::default()
            };
        }
        (self.changed)();
        again
    }
}

/// Unpacks the pack's files of a .tar.bz2 into `folder`, from its top or the folder at its top. Nothing else of it is
/// written, no link is made, and an entry that points outside refuses the whole archive.
fn extract(
    archive: &Path,
    folder: &Path,
    files: &BTreeMap<String, u64>,
    cancel: &AtomicBool,
) -> Result<(), Failure> {
    let mut archive = tar::Archive::new(MultiBzDecoder::new(BufReader::new(File::open(archive)?)));
    let mut chunk = vec![0; 64 * 1024];
    for entry in archive.entries().map_err(|_| Failure::Archive)? {
        let mut entry = entry.map_err(|_| Failure::Archive)?;
        let path = entry.path().map_err(|_| Failure::Archive)?.into_owned();
        let mut parts = Vec::new();
        for component in path.components() {
            match component {
                Component::Normal(part) => parts.push(part),
                Component::CurDir => {}
                _ => return Err(Failure::Archive),
            }
        }
        let kept = parts
            .last()
            .filter(|_| parts.len() <= 2)
            .and_then(|name| files.get_key_value(name.to_str()?));
        let Some((name, bytes)) = kept else {
            continue;
        };
        if !entry.header().entry_type().is_file() || entry.size() != *bytes {
            continue;
        }
        let mut file = File::create(folder.join(name))?;
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err(Failure::Cancelled);
            }
            let read = entry.read(&mut chunk).map_err(|_| Failure::Archive)?;
            if read == 0 {
                break;
            }
            file.write_all(&chunk[..read])?;
        }
    }
    let whole = files
        .iter()
        .all(|(name, bytes)| length(&folder.join(name)) == *bytes);
    whole.then_some(()).ok_or(Failure::Archive)
}
