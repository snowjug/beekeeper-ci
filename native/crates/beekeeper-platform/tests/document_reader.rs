//! A document read for a summary by the real adapter (`files/summaries/read.ts`): only a plain file of the user's
//! folders, and only as much of it as is allowed.

use std::fs;
use std::path::PathBuf;

use beekeeper_core::actions::Platform;
use beekeeper_core::document::{DocumentKind, ReadLimits, ReadRefusal};
use beekeeper_core::file_search::Folder;
use beekeeper_platform::SystemPlatform;

#[test]
fn only_a_plain_file_of_the_users_folders_is_read() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("document-read-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let documents = root.join("Documents");
    let elsewhere = root.join("Elsewhere");
    fs::create_dir_all(documents.join("Work")).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(documents.join("Work/notes.txt"), "Buy milk.").unwrap();
    fs::write(documents.join("keys.env"), "KEY=1").unwrap();
    fs::write(elsewhere.join("other.txt"), "x").unwrap();
    let folder = Folder {
        name: "Documents".to_string(),
        path: documents.clone(),
    };
    let platform = SystemPlatform::new(root.join("data"), None).with_user_folders(vec![folder]);
    let read = |path: PathBuf, limits: ReadLimits| {
        platform.read_document(&path.to_string_lossy(), limits, &|| true)
    };
    let text = DocumentKind::Text.limits();
    let notes = documents.join("Work").join("notes.txt");
    let whole = read(notes.clone(), text).unwrap();
    assert_eq!(
        (whole.bytes.as_slice(), whole.cut),
        (&b"Buy milk."[..], false)
    );
    let short = ReadLimits {
        max_bytes: 3,
        partial: true,
    };
    let start = read(notes.clone(), short).unwrap();
    assert_eq!((start.bytes.as_slice(), start.cut), (&b"Buy"[..], true));
    let package = ReadLimits {
        max_bytes: 3,
        partial: false,
    };
    assert_eq!(read(notes.clone(), package), Err(ReadRefusal::TooLarge));
    for (path, why) in [
        (elsewhere.join("other.txt"), ReadRefusal::Outside),
        (documents.join("keys.env"), ReadRefusal::Secret),
        (documents.join("gone.txt"), ReadRefusal::Gone),
        (documents.join("Work"), ReadRefusal::NotAFile),
    ] {
        assert_eq!(read(path.clone(), text), Err(why), "{}", path.display());
    }
    let stopped = platform.read_document(&notes.to_string_lossy(), text, &|| false);
    assert_eq!(stopped, Err(ReadRefusal::Stopped));
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(elsewhere.join("other.txt"), documents.join("link.txt")).unwrap();
        symlink(&elsewhere, documents.join("Away")).unwrap();
        fs::hard_link(&notes, documents.join("twice.txt")).unwrap();
        for (file, why) in [
            ("link.txt", ReadRefusal::Linked),
            ("Away/other.txt", ReadRefusal::Outside),
            ("twice.txt", ReadRefusal::Linked),
        ] {
            assert_eq!(read(documents.join(file), text), Err(why), "{file}");
        }
    }
    let _ = fs::remove_dir_all(&root);
}
