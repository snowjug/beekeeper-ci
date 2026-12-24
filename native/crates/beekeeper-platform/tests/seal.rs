//! The memory's file is sealed for this user with DPAPI (Windows).
#![cfg(windows)]

use beekeeper_core::memory::{Keep, Stored};
use beekeeper_platform::seal::SealedFile;

#[test]
fn only_sealed_bytes_are_on_the_disk() {
    let folder = std::env::temp_dir().join(format!("beekeeper-seal-{}", std::process::id()));
    let path = folder.join("memory.bin");
    let mut file = SealedFile::new(path.clone());
    assert!(matches!(file.load(), Stored::Absent));
    let plain = br#"{"version":1,"items":[]}"#;
    assert!(file.save(plain));
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"BKMEM\x01"));
    assert!(!bytes.windows(7).any(|part| part == b"version"));
    assert!(matches!(file.load(), Stored::File(read) if read == plain));
    // What was not sealed here is not opened, and a file of another kind is left alone.
    std::fs::write(&path, b"BKMEM\x01not sealed").unwrap();
    assert!(matches!(file.load(), Stored::Locked));
    std::fs::write(&path, b"something else").unwrap();
    assert!(matches!(file.load(), Stored::Damaged));
    assert!(file.set_aside());
    assert!(matches!(file.load(), Stored::Absent));
    std::fs::remove_dir_all(folder).unwrap();
}
