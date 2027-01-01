//! The app's own language model: a llama.cpp server and a small open model (`local-model.json`: pinned releases, their
//! sizes and SHA-256), downloaded as one pack by `packs`. llama.cpp is MIT licensed, Qwen3 Apache-2.0.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::speech::{Pack, PackFile};

/// The pack's name, which is also its folder.
pub const PACK: &str = "local-model";

#[derive(Deserialize)]
struct Catalog {
    model: Model,
    runtime: BTreeMap<String, Runtime>,
}

#[derive(Deserialize)]
struct Model {
    name: String,
    file: String,
    url: String,
    bytes: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Runtime {
    url: String,
    bytes: u64,
    sha256: String,
    /// The server program in the unpacked archive.
    server: String,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../local-model.json")).expect("local-model.json")
});

#[derive(Debug, Clone)]
pub struct LocalModel {
    /// The model's name, as the server is asked for it.
    pub name: String,
    /// The model's file in the pack's folder.
    pub file: String,
    /// The server's archive in the pack's folder.
    pub archive: String,
    /// The server program in the unpacked archive.
    pub server: String,
    pub pack: Pack,
}

/// The graphics card in `llama-server --list-devices` that should run the model: a discrete one with `needed_mib` free.
/// A processor's own graphics run a model this small slower than the processor does.
pub fn pick_gpu(listed: &str, needed_mib: u64) -> Option<String> {
    const DISCRETE: [&str; 11] = [
        "nvidia",
        "geforce",
        "quadro",
        "rtx",
        "radeon rx",
        "radeon pro",
        "arc a",
        "arc b",
        "arc(tm) a",
        "arc(tm) b",
        "tesla",
    ];
    listed.lines().find_map(|line| {
        // "  Vulkan0: NVIDIA GeForce RTX 3060 (6144 MiB, 5400 MiB free)"
        let (id, rest) = line.trim().split_once(": ")?;
        let (name, memory) = rest.rsplit_once(" (")?;
        let free: u64 = memory
            .split_once(", ")?
            .1
            .split_once(" MiB free")?
            .0
            .parse()
            .ok()?;
        let name = name.to_lowercase();
        let discrete = DISCRETE.iter().any(|sign| name.contains(sign));
        let id_ok = id.ends_with(|c: char| c.is_ascii_digit())
            && id.chars().all(|c| c.is_ascii_alphanumeric());
        (id_ok && discrete && free >= needed_mib).then(|| id.to_string())
    })
}

/// What the local model is made of on `os` and `arch` (`std::env::consts`); None where llama.cpp has no build.
pub fn local_model(os: &str, arch: &str) -> Option<LocalModel> {
    let catalog = &*CATALOG;
    let runtime = catalog.runtime.get(&format!("{os}-{arch}"))?;
    let model = &catalog.model;
    let archive = if runtime.url.ends_with(".zip") {
        "runtime.zip"
    } else {
        "runtime.tar.gz"
    };
    let file = |name: &str, url: &str, bytes, sha256: &str| PackFile {
        name: name.to_string(),
        bytes,
        sha256: sha256.to_string(),
        url: url.to_string(),
    };
    Some(LocalModel {
        name: model.name.clone(),
        file: model.file.clone(),
        archive: archive.to_string(),
        server: runtime.server.clone(),
        pack: Pack {
            size_bytes: runtime.bytes + model.bytes,
            files: vec![
                file(archive, &runtime.url, runtime.bytes, &runtime.sha256),
                file(&model.file, &model.url, model.bytes, &model.sha256),
            ],
            archive: None,
        },
    })
}
