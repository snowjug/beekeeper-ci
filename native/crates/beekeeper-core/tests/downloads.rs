//! Downloading the speech models, on a server of files in memory: resume, checks, retries, cancel, joining, safe
//! unpacking and the app's folder before the Electron app's.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

use beekeeper_core::download::{Failure, Transport, Wanted, fetch};
use beekeeper_core::packs::Packs;
use beekeeper_core::speech::{Archive, Pack, PackFile};
use beekeeper_core::wake_model::{ModelDownload, WAKE_MODEL, WakeModel};
use bzip2::Compression;
use bzip2::write::BzEncoder;
use sha2::{Digest, Sha256};

/// What the body of the next answer does in place of the whole rest of the file.
enum Fault {
    /// The connection drops after so many bytes.
    Drop(usize),
    /// Gives so many bytes, meets the test at the barrier twice, and ends.
    Pause(usize, Arc<Barrier>),
    /// Gives so many bytes, and then its read never returns.
    Hang(usize),
    /// Gives so many bytes, and then a byte now and then.
    Trickle(usize),
}

#[derive(Default)]
struct Server {
    files: BTreeMap<String, Vec<u8>>,
    /// Answers the whole file, whatever Range is asked.
    whole_only: bool,
    faults: Mutex<VecDeque<Fault>>,
    asked: Mutex<Vec<(String, u64)>>,
    /// While the test holds it, no request is answered.
    gate: Mutex<()>,
}

struct Dropped;

impl Read for Dropped {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::ConnectionReset.into())
    }
}

struct Hung;

impl Read for Hung {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        loop {
            std::thread::park();
        }
    }
}

struct Trickling(Cursor<Vec<u8>>);

impl Read for Trickling {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        std::thread::sleep(Duration::from_millis(10));
        self.0.read(&mut into[..1])
    }
}

struct Meet(Arc<Barrier>);

impl Read for Meet {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        self.0.wait();
        self.0.wait();
        Ok(0)
    }
}

impl Server {
    fn with(files: &[(&str, &[u8])]) -> Server {
        Server {
            files: files
                .iter()
                .map(|(name, data)| (url(name), data.to_vec()))
                .collect(),
            ..Server::default()
        }
    }

    fn fail(&self, fault: Fault) {
        self.faults.lock().unwrap().push_back(fault);
    }

    /// The bytes that each request asked from.
    fn asked(&self) -> Vec<u64> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .map(|(_, from)| *from)
            .collect()
    }
}

impl Transport for Server {
    fn get(&self, url: &str, from: u64) -> io::Result<(u16, Box<dyn Read + Send>)> {
        self.asked.lock().unwrap().push((url.to_string(), from));
        drop(self.gate.lock().unwrap());
        let Some(data) = self.files.get(url) else {
            return Ok((404, Box::new(io::empty())));
        };
        let from = if self.whole_only { 0 } else { from as usize };
        let status = if from > 0 { 206 } else { 200 };
        let rest = data[from..].to_vec();
        let body: Box<dyn Read + Send> = match self.faults.lock().unwrap().pop_front() {
            Some(Fault::Drop(after)) => {
                Box::new(Cursor::new(rest[..after].to_vec()).chain(Dropped))
            }
            Some(Fault::Pause(after, barrier)) => {
                Box::new(Cursor::new(rest[..after].to_vec()).chain(Meet(barrier)))
            }
            Some(Fault::Hang(after)) => Box::new(Cursor::new(rest[..after].to_vec()).chain(Hung)),
            Some(Fault::Trickle(after)) => Box::new(
                Cursor::new(rest[..after].to_vec())
                    .chain(Trickling(Cursor::new(rest[after..].to_vec()))),
            ),
            None => Box::new(Cursor::new(rest)),
        };
        Ok((status, body))
    }
}

fn url(name: &str) -> String {
    format!("https://models.test/{name}")
}

fn data(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|n| (n * 7 % 251) as u8).collect()
}

fn sha256(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("dl-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// A pack of files as the server has them.
fn files_pack(files: &[(&str, &[u8])]) -> Pack {
    Pack {
        size_bytes: files.iter().map(|(_, data)| data.len() as u64).sum(),
        files: files
            .iter()
            .map(|(name, data)| PackFile {
                name: (*name).to_string(),
                bytes: data.len() as u64,
                sha256: sha256(data),
                url: url(name),
            })
            .collect(),
        archive: None,
    }
}

fn packs(catalog: &[(&str, Pack)], roots: &[&Path], server: &Arc<Server>) -> Arc<Packs> {
    let catalog = catalog
        .iter()
        .map(|(id, pack)| ((*id).to_string(), pack.clone()))
        .collect();
    let roots = roots.iter().map(|root| root.to_path_buf()).collect();
    let mut packs = Packs::new(catalog, roots, server.clone(), || {});
    packs.backoff = Duration::ZERO;
    Arc::new(packs)
}

fn install(packs: &Arc<Packs>, id: &str) {
    if let Some(run) = packs.ensure(id) {
        run.wait();
    }
}

fn state(packs: &Packs, id: &str) -> (String, String) {
    let status = &packs.status(true)[id];
    let text = |name: &str| status[name].as_str().unwrap_or_default().to_string();
    (text("state"), text("message"))
}

fn download(server: &Server, target: &Path, file: &[u8]) -> Result<(), Failure> {
    let urls = [url("model")];
    let wanted = Wanted {
        urls: &urls,
        target,
        bytes: file.len() as u64,
        sha256: &sha256(file),
        patient: false,
        backoff: Duration::ZERO,
        stall: Duration::from_millis(300),
    };
    fetch(server, &wanted, &AtomicBool::new(false), &mut |_| {})
}

#[test]
fn resumes_from_its_part() {
    let file = data(5000);
    for whole_only in [false, true] {
        let dir = folder(&format!("resume-{whole_only}"));
        let target = dir.join("model");
        fs::write(dir.join("model.part"), &file[..2000]).unwrap();
        let server = Server {
            whole_only,
            ..Server::with(&[("model", &file)])
        };
        assert_eq!(download(&server, &target, &file), Ok(()));
        assert_eq!(server.asked(), [2000]);
        assert_eq!(fs::read(&target).unwrap(), file);
        assert!(!dir.join("model.part").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn tries_again_from_where_a_connection_dropped() {
    let file = data(5000);
    let dir = folder("drop");
    let server = Server::with(&[("model", &file)]);
    server.fail(Fault::Drop(1500));
    assert_eq!(download(&server, &dir.join("model"), &file), Ok(()));
    assert_eq!(server.asked(), [0, 1500]);
    assert_eq!(fs::read(dir.join("model")).unwrap(), file);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn leaves_a_connection_that_hangs_or_trickles_and_goes_on() {
    let file = data(40_000);
    for (name, fault) in [
        ("hang", Fault::Hang(1500)),
        ("trickle", Fault::Trickle(1500)),
    ] {
        let dir = folder(name);
        let server = Server::with(&[("model", &file)]);
        server.fail(fault);
        assert_eq!(
            download(&server, &dir.join("model"), &file),
            Ok(()),
            "{name}"
        );
        let asked = server.asked();
        assert_eq!(asked.len(), 2, "{name}");
        assert!(asked[1] >= 1500, "{name}: {asked:?}");
        assert_eq!(fs::read(dir.join("model")).unwrap(), file, "{name}");
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn removes_a_file_that_does_not_match_its_checksum() {
    let file = data(5000);
    let mut other = file.clone();
    other[10] ^= 0xff;
    let dir = folder("checksum");
    let server = Server::with(&[("model", &other)]);
    let target = dir.join("model");
    assert_eq!(download(&server, &target, &file), Err(Failure::Integrity));
    assert_eq!(server.asked(), [0; 5]);
    assert!(!target.exists() && !dir.join("model.part").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn installs_a_pack_once_that_two_ask_for() {
    let (encoder, tokens) = (data(3000), data(100));
    let pack = files_pack(&[("encoder.onnx", &encoder), ("tokens.txt", &tokens)]);
    let dir = folder("join");
    let server = Arc::new(Server::with(&[
        ("encoder.onnx", &encoder),
        ("tokens.txt", &tokens),
    ]));
    let packs = packs(&[("whisper-base", pack)], &[&dir], &server);

    let gate = server.gate.lock().unwrap();
    let first = packs.ensure("whisper-base").expect("a download");
    let second = packs.ensure("whisper-base").expect("the same one");
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(state(&packs, "whisper-base").0, "downloading");
    drop(gate);
    second.wait();

    assert_eq!(server.asked(), [0, 0]);
    assert_eq!(state(&packs, "whisper-base").0, "ready");
    assert_eq!(
        fs::read(dir.join("whisper-base/tokens.txt")).unwrap(),
        tokens
    );
    assert!(dir.join("whisper-base/pack.json").is_file());
    assert!(packs.ensure("whisper-base").is_none(), "nothing to do");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_cancel_leaves_the_pack_missing_and_its_part_for_the_next_time() {
    let encoder = data(3000);
    let dir = folder("cancel");
    let server = Arc::new(Server::with(&[("encoder.onnx", &encoder)]));
    let meet = Arc::new(Barrier::new(2));
    server.fail(Fault::Pause(1000, meet.clone()));
    let pack = files_pack(&[("encoder.onnx", &encoder)]);
    let packs = packs(&[("whisper-base", pack)], &[&dir], &server);

    let run = packs.ensure("whisper-base").expect("a download");
    meet.wait();
    packs.cancel("whisper-base");
    meet.wait();
    run.wait();

    assert_eq!(state(&packs, "whisper-base"), ("missing".into(), "".into()));
    assert_eq!(server.asked(), [0], "not tried again");
    let part = dir.join("whisper-base/encoder.onnx.part");
    assert_eq!(fs::metadata(part).unwrap().len(), 1000);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn asked_for_again_while_a_cancel_ends_it_a_download_goes_on_after_it() {
    let encoder = data(3000);
    let dir = folder("cancel-again");
    let server = Arc::new(Server::with(&[("encoder.onnx", &encoder)]));
    let meet = Arc::new(Barrier::new(2));
    server.fail(Fault::Pause(1000, meet.clone()));
    let pack = files_pack(&[("encoder.onnx", &encoder)]);
    let packs = packs(&[("whisper-base", pack)], &[&dir], &server);

    let run = packs.ensure("whisper-base").expect("a download");
    meet.wait();
    packs.cancel("whisper-base");
    packs.ensure("whisper-base");
    meet.wait();
    run.wait();

    // Without another ask it goes on from its part.
    while state(&packs, "whisper-base").0 == "downloading" {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(state(&packs, "whisper-base").0, "ready");
    assert_eq!(server.asked(), [0, 1000]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn asked_for_while_it_is_being_removed_a_pack_does_not_come_back() {
    let encoder = data(3000);
    let dir = folder("remove-asked");
    let server = Arc::new(Server::with(&[("encoder.onnx", &encoder)]));
    let meet = Arc::new(Barrier::new(2));
    server.fail(Fault::Pause(1000, meet.clone()));
    let pack = files_pack(&[("encoder.onnx", &encoder)]);
    let packs = packs(&[("whisper-base", pack)], &[&dir], &server);

    packs.ensure("whisper-base").expect("a download");
    meet.wait();
    packs.cancel("whisper-base");
    let removing = {
        let packs = Arc::clone(&packs);
        std::thread::spawn(move || packs.remove("whisper-base").unwrap())
    };
    // Time for the removal to be under way, waiting for the download to end.
    std::thread::sleep(Duration::from_millis(100));
    packs.ensure("whisper-base");
    meet.wait();
    removing.join().unwrap();

    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(server.asked(), [0], "nothing is downloaded again");
    assert!(!dir.join("whisper-base").exists());
    assert_eq!(state(&packs, "whisper-base").0, "missing");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_cancel_during_the_last_read_publishes_nothing() {
    let encoder = data(3000);
    let dir = folder("cancel-last");
    let server = Arc::new(Server::with(&[("encoder.onnx", &encoder)]));
    let meet = Arc::new(Barrier::new(2));
    server.fail(Fault::Pause(3000, meet.clone()));
    let pack = files_pack(&[("encoder.onnx", &encoder)]);
    let packs = packs(&[("whisper-base", pack)], &[&dir], &server);

    let run = packs.ensure("whisper-base").expect("a download");
    meet.wait();
    packs.cancel("whisper-base");
    meet.wait();
    run.wait();

    assert_eq!(state(&packs, "whisper-base"), ("missing".into(), "".into()));
    assert!(!dir.join("whisper-base/encoder.onnx").exists());
    fs::remove_dir_all(&dir).unwrap();
}

/// A .tar.bz2 of these entries; a name ending in `@` is a symbolic link to the text of its data.
fn tar_bz2(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar = tar::Builder::new(BzEncoder::new(Vec::new(), Compression::fast()));
    for (name, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o644);
        let (name, data) = match name.strip_suffix('@') {
            Some(link) => {
                header.set_entry_type(tar::EntryType::Symlink);
                header
                    .set_link_name(std::str::from_utf8(data).unwrap())
                    .unwrap();
                (link, &[][..])
            }
            None => (*name, *data),
        };
        header.set_size(data.len() as u64);
        // The name as it is: the builder's own refuses `..`.
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        tar.append(&header, data).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

/// A pack of an archive that keeps `voice.bin` and `tts.json`.
fn voice_pack(archive: &[u8]) -> Pack {
    Pack {
        size_bytes: archive.len() as u64,
        files: Vec::new(),
        archive: Some(Archive {
            url: url("voice.tar.bz2"),
            bytes: archive.len() as u64,
            sha256: sha256(archive),
            files: [("voice.bin".into(), 5), ("tts.json".into(), 2)].into(),
        }),
    }
}

#[test]
fn unpacks_only_the_files_of_the_pack() {
    let archive = tar_bz2(&[
        ("top/voice.bin", b"voice"),
        ("top/README.md", b"read me"),
        ("top/test/voice.bin", b"other"),
        ("top/link@", b"../../outside"),
        ("top/tts.json", b"{}"),
    ]);
    let dir = folder("unpack");
    let server = Arc::new(Server::with(&[("voice.tar.bz2", &archive)]));
    let packs = packs(&[("supertonic-3", voice_pack(&archive))], &[&dir], &server);
    install(&packs, "supertonic-3");

    assert_eq!(state(&packs, "supertonic-3"), ("ready".into(), "".into()));
    let mut kept: Vec<_> = fs::read_dir(dir.join("supertonic-3"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    kept.sort();
    assert_eq!(kept, ["pack.json", "tts.json", "voice.bin"]);
    assert_eq!(
        fs::read(dir.join("supertonic-3/voice.bin")).unwrap(),
        b"voice"
    );
    assert!(!dir.join(".downloads/supertonic-3").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn refuses_an_archive_with_an_entry_that_points_outside() {
    for escaping in ["../tts.json", "top/../../tts.json", "/top/tts.json"] {
        let archive = tar_bz2(&[
            ("top/voice.bin", b"voice"),
            ("top/tts.json", b"{}"),
            (escaping, b"{}"),
        ]);
        let dir = folder("escape");
        let server = Arc::new(Server::with(&[("voice.tar.bz2", &archive)]));
        let root = dir.join("speech");
        let packs = packs(&[("supertonic-3", voice_pack(&archive))], &[&root], &server);
        install(&packs, "supertonic-3");

        let (state, message) = state(&packs, "supertonic-3");
        assert_eq!(state, "error", "{escaping}");
        assert_eq!(message, "Pack archive did not contain the expected files");
        assert!(!root.join("supertonic-3").exists(), "{escaping}");
        assert!(!dir.join("tts.json").exists() && !root.join("tts.json").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn looks_in_the_apps_folder_first_and_downloads_nothing_that_the_electron_app_has() {
    let encoder = data(100);
    let pack = files_pack(&[("encoder.onnx", &encoder)]);
    let dir = folder("roots");
    let (own, electron) = (dir.join("own"), dir.join("electron"));
    let server = Arc::new(Server::with(&[("encoder.onnx", &encoder)]));
    // The Electron app's: installed there as it installs one.
    install(
        &packs(&[("whisper-base", pack.clone())], &[&electron], &server),
        "whisper-base",
    );

    let packs = packs(
        &[("whisper-base", pack.clone())],
        &[&own, &electron],
        &server,
    );
    assert!(packs.ensure("whisper-base").is_none());
    assert_eq!(server.asked().len(), 1, "only the Electron app's");
    assert_eq!(
        packs.folder("whisper-base"),
        Some(electron.join("whisper-base"))
    );
    assert_eq!(state(&packs, "whisper-base").0, "ready");

    fs::create_dir_all(own.join("whisper-base")).unwrap();
    for name in ["encoder.onnx", "pack.json"] {
        let from = electron.join("whisper-base").join(name);
        fs::copy(from, own.join("whisper-base").join(name)).unwrap();
    }
    assert_eq!(packs.folder("whisper-base"), Some(own.join("whisper-base")));
    packs.remove("whisper-base").unwrap();
    assert!(!own.join("whisper-base").exists());
    assert_eq!(
        packs.folder("whisper-base"),
        Some(electron.join("whisper-base"))
    );
    fs::remove_dir_all(&dir).unwrap();
}

/// A model of this data, on two mirrors.
fn wake_model(file: &[u8]) -> WakeModel {
    WakeModel {
        urls: vec![url("first"), url("second")],
        sha256: sha256(file),
        size_bytes: file.len() as u64,
        ..WAKE_MODEL.clone()
    }
}

#[test]
fn a_corrupt_archive_of_the_wake_model_is_downloaded_again() {
    let file = data(10_000);
    let model = wake_model(&file);
    let dir = folder("wake-corrupt");
    let (own, electron) = (dir.join("own"), dir.join("electron"));
    let server = Arc::new(Server::with(&[("first", &file)]));
    let download = Arc::new(ModelDownload::new(
        model.clone(),
        own.clone(),
        Some(electron.clone()),
        server.clone(),
        || {},
    ));
    // Of the pinned size but not the pinned model, in both folders: unpacking finds that.
    for folder in [&own, &electron] {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join(&model.file_name), vec![0; file.len()]).unwrap();
    }
    assert_eq!(download.status()["state"], "ready");
    download.reject(&download.archive());
    assert!(!own.join(&model.file_name).exists());
    download.reject(&download.archive());
    assert!(electron.join(&model.file_name).exists(), "only passed over");
    assert_eq!(download.status()["state"], "missing");
    download.ensure().expect("a download").wait();
    assert_eq!(download.status()["state"], "ready");
    assert_eq!(download.archive(), own.join(&model.file_name));
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_cancelled_download_keeps_a_rejected_archive_rejected() {
    use std::os::unix::fs::PermissionsExt;

    let file = data(3000);
    let model = wake_model(&file);
    let dir = folder("wake-cancel");
    let own = dir.join("own");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join(&model.file_name), vec![0; file.len()]).unwrap();
    let server = Arc::new(Server::with(&[("first", &file)]));
    let meet = Arc::new(Barrier::new(2));
    server.fail(Fault::Pause(1000, meet.clone()));
    let download = Arc::new(ModelDownload::new(
        model.clone(),
        own.clone(),
        None,
        server.clone(),
        || {},
    ));
    // A folder that can't be written keeps the damaged file.
    fs::set_permissions(&own, fs::Permissions::from_mode(0o555)).unwrap();
    download.reject(&download.archive());
    fs::set_permissions(&own, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(own.join(&model.file_name).exists());

    let run = download.ensure().expect("a download");
    meet.wait();
    download.cancel();
    meet.wait();
    run.wait();
    assert_ne!(download.status()["state"], "ready");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn gets_the_wake_model_from_a_mirror_into_the_apps_folder() {
    let file = data(1_000_000);
    let model = wake_model(&file);
    let dir = folder("wake");
    let (own, electron) = (dir.join("own"), dir.join("electron"));
    // The first mirror has it no more, and the second drops the connection more often than a count of tries allows.
    let server = Arc::new(Server::with(&[("second", &file)]));
    for _ in 0..8 {
        server.fail(Fault::Drop(100_000));
    }
    let mut download = ModelDownload::new(
        model.clone(),
        own.clone(),
        Some(electron.clone()),
        server.clone(),
        || {},
    );
    download.backoff = Duration::ZERO;
    let download = Arc::new(download);
    assert_eq!(download.status()["state"], "missing");
    download.ensure().expect("a download").wait();

    let status = download.status();
    assert_eq!(status["state"], "ready", "{status}");
    assert_eq!(status["receivedBytes"], 1_000_000);
    assert!(status["modelUrl"].is_null());
    assert_eq!(server.asked().len(), 10);
    assert_eq!(download.archive(), own.join(&model.file_name));

    fs::create_dir_all(&electron).unwrap();
    fs::write(electron.join(&model.file_name), &file).unwrap();
    assert_eq!(
        model.archive(&own, Some(&electron)),
        Some(own.join(&model.file_name))
    );
    download.remove().unwrap();
    assert_eq!(download.status()["state"], "ready", "the Electron app's");
    assert_eq!(download.archive(), electron.join(&model.file_name));
    fs::remove_file(electron.join(&model.file_name)).unwrap();
    assert_eq!(download.status()["state"], "missing");
    fs::remove_dir_all(&dir).unwrap();
}
