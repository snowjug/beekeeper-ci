use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use beekeeper_core::download::Transport;
use beekeeper_core::wake_model::{ModelDownload, WAKE_MODEL, WakeModel};
use beekeeper_speech::model::{ModelError, unpacked, unpacked_or_fetched};
use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};

/// A small archive shaped like the model's, and its checksum.
fn archive(dir: &Path) -> (PathBuf, String) {
    let path = dir.join("model.tar.gz");
    let mut tar = tar::Builder::new(GzEncoder::new(
        File::create(&path).unwrap(),
        Compression::fast(),
    ));
    let mut header = tar::Header::new_gnu();
    header.set_size(5);
    header.set_mode(0o644);
    header.set_cksum();
    tar.append_data(&mut header, "vosk-x/am/final.mdl", &b"model"[..])
        .unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    let sum = Sha256::digest(fs::read(&path).unwrap());
    (path, sum.iter().map(|b| format!("{b:02x}")).collect())
}

struct Serves(Vec<u8>);

impl Transport for Serves {
    fn get(&self, _url: &str, from: u64) -> io::Result<(u16, Box<dyn Read + Send>)> {
        let rest = self.0[from as usize..].to_vec();
        Ok((
            if from > 0 { 206 } else { 200 },
            Box::new(io::Cursor::new(rest)),
        ))
    }
}

#[test]
fn corrupt_archives_of_both_apps_are_downloaded_again() {
    let dir = std::env::temp_dir().join(format!("bk-model-again-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let (path, sha256) = archive(&dir);
    let good = fs::read(&path).unwrap();
    let model = WakeModel {
        file_name: "model.tar.gz".into(),
        archive_root: "vosk-x".into(),
        sha256,
        size_bytes: good.len() as u64,
        urls: vec!["https://models.test/model".into()],
        ..WAKE_MODEL.clone()
    };
    let (own, electron) = (dir.join("own"), dir.join("electron"));
    for folder in [&own, &electron] {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("model.tar.gz"), vec![0; good.len()]).unwrap();
    }
    let download = Arc::new(ModelDownload::new(
        model.clone(),
        own.clone(),
        Some(electron),
        Arc::new(Serves(good)),
        || {},
    ));
    assert!(unpacked_or_fetched(&model, &download).is_err());
    let started = Instant::now();
    while download.status()["state"] != "ready" && started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let folder = unpacked_or_fetched(&model, &download).unwrap();
    assert_eq!(folder, own.join("vosk-x"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn unpacks_the_pinned_archive_once() {
    let dir = std::env::temp_dir().join(format!("bk-model-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (path, sha256) = archive(&dir);
    let model = WakeModel {
        file_name: "model.tar.gz".into(),
        archive_root: "vosk-x".into(),
        sha256,
        ..WAKE_MODEL.clone()
    };
    let into = dir.join("models");

    let wrong = WakeModel {
        sha256: "0".repeat(64),
        ..model.clone()
    };
    assert!(matches!(
        unpacked(&wrong, &path, &into),
        Err(ModelError::Changed(_))
    ));
    let folder = unpacked(&model, &path, &into).unwrap();
    assert_eq!(fs::read(folder.join("am/final.mdl")).unwrap(), b"model");
    assert!(!into.join("vosk-x.partial").exists());
    fs::remove_file(&path).unwrap();
    assert_eq!(unpacked(&model, &path, &into).unwrap(), folder);
    assert!(matches!(
        unpacked(&model, &path, &dir.join("elsewhere")),
        Err(ModelError::Missing(_))
    ));
    fs::remove_dir_all(&dir).unwrap();
    assert!(WAKE_MODEL.file_name.ends_with(".tar.gz"));
}
