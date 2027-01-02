//! The notch's shelf on real files.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use beekeeper_core::notch::shelf::{MAX_ITEMS, Shelf, may_open, opens, safe_name, save_virtual};

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("shelf-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn file(path: PathBuf) -> PathBuf {
    std::fs::write(&path, "x").unwrap();
    path
}

/// A shelf whose list, copies and temporary folder are all inside `root`.
fn shelf(root: &Path) -> Shelf {
    let list = root.join("shelf.json");
    Shelf::open(list, root.join("copies"), root.join("temporary"))
}

fn names(shelf: &Shelf) -> Vec<String> {
    shelf.items().into_iter().map(|item| item.name).collect()
}

#[test]
fn dropped_files_wait_the_newest_first_and_are_kept_between_runs() {
    let root = folder("list");
    let (a, b) = (file(root.join("a.txt")), file(root.join("b.txt")));
    let first = shelf(&root);
    first.drop_files(&[a.clone(), b.clone()]);
    first.drop_files(std::slice::from_ref(&a));
    assert_eq!(names(&first), ["a.txt", "b.txt"]);
    std::fs::remove_file(&b).unwrap();
    assert_eq!(names(&shelf(&root)), ["a.txt"], "what was deleted is gone");
    let many: Vec<PathBuf> = (0..40)
        .map(|n| file(root.join(format!("{n}.txt"))))
        .collect();
    first.drop_files(&many);
    assert_eq!(first.items().len(), MAX_ITEMS);
}

#[test]
fn files_of_the_temporary_folder_are_copied_before_they_go() {
    let root = folder("temporary");
    std::fs::create_dir_all(root.join("temporary")).unwrap();
    let shelf = shelf(&root);
    let extracted = file(root.join("temporary").join("from-archive.txt"));
    shelf.drop_files(std::slice::from_ref(&extracted));
    std::fs::remove_file(&extracted).unwrap();
    let item = shelf.items().remove(0);
    assert_eq!(item.name, "from-archive.txt");
    assert!(item.path.starts_with(root.join("copies")) && item.path.is_file());
}

#[test]
fn what_is_dragged_away_leaves_unless_it_is_let_go_on_the_notch_again() {
    let root = folder("drag");
    let shelf = shelf(&root);
    shelf.drop_files(&[file(root.join("a.txt")), file(root.join("b.txt"))]);
    let ids: Vec<u64> = shelf.items().iter().map(|item| item.id).collect();
    let paths = shelf.dragging(&ids[..1]);
    assert_eq!(paths.len(), 1);
    shelf.drop_files(&paths);
    shelf.dragged(&ids[..1], true);
    assert_eq!(shelf.items().len(), 2);
    shelf.dragging(&ids[..1]);
    shelf.dragged(&ids[..1], false);
    assert_eq!(shelf.items().len(), 2);
    shelf.dragging(&ids[..1]);
    shelf.dragged(&ids[..1], true);
    assert_eq!(shelf.items().len(), 1);
}

#[test]
fn old_copies_that_left_the_shelf_are_removed() {
    let root = folder("clean");
    let copies = root.join("copies");
    let shelf = shelf(&root);
    let kept = save_virtual(&copies, "kept.png", b"png").unwrap();
    let left = save_virtual(&copies, "left.png", b"png").unwrap();
    shelf.drop_files(&[kept.clone(), left.clone()]);
    let item = shelf.items().into_iter().find(|item| item.path == left);
    shelf.remove(item.unwrap().id);
    shelf.clean(Duration::from_secs(3600));
    assert!(left.exists(), "too recent");
    shelf.clean(Duration::ZERO);
    assert!(kept.exists() && !left.exists());
}

#[test]
fn a_big_temporary_file_is_copied_after_the_drop_and_a_cleared_shelf_comes_back() {
    let root = folder("big");
    std::fs::create_dir_all(root.join("temporary")).unwrap();
    let shelf = shelf(&root);
    let big = root.join("temporary").join("film.mp4");
    std::fs::write(&big, vec![7u8; 9 * 1024 * 1024]).unwrap();
    shelf.drop_files(std::slice::from_ref(&big));
    std::fs::remove_file(&big).unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while shelf.items().is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let item = shelf.items().remove(0);
    assert!(item.path.starts_with(root.join("copies")));
    assert_eq!(
        std::fs::metadata(&item.path).unwrap().len(),
        9 * 1024 * 1024
    );
    shelf.clear();
    assert_eq!((shelf.restore(), shelf.restore()), (1, 0));
    assert_eq!(names(&shelf), ["film.mp4"]);
}

#[test]
fn what_is_dropped_as_bytes_is_written_into_the_copies() {
    let root = folder("bytes");
    let shelf = shelf(&root);
    shelf.drop_bytes(vec![("..\\photo.png".into(), b"png".to_vec())]);
    let item = shelf.items().remove(0);
    assert_eq!(item.name, "photo.png");
    assert!(item.path.starts_with(root.join("copies")) && item.path.is_file());
    shelf.drop_bytes(vec![("film.mp4".into(), vec![7u8; 9 * 1024 * 1024])]);
    let until = Instant::now() + Duration::from_secs(20);
    while shelf.items().len() < 2 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(names(&shelf), ["film.mp4", "photo.png"]);
}

#[test]
fn a_folder_that_windows_takes_for_a_program_does_not_open() {
    assert!(may_open(Path::new("Photos"), true) && may_open(Path::new("v1.2"), true));
    let control = "All Tasks.{ED7BA470-8E54-465E-825C-99712043E01C}";
    assert!(!may_open(Path::new(control), true));
    assert!(may_open(Path::new("a.pdf"), false) && !may_open(Path::new("a.exe"), false));
}

/// Windows compares names without case, and may give the temporary folder another way (an 8.3 name) than what is
/// dragged.
#[test]
fn a_file_is_one_in_any_case_and_temporary_however_its_folder_is_spelt() {
    let root = folder("spelt");
    std::fs::create_dir_all(root.join("temporary")).unwrap();
    let first = shelf(&root);
    first.drop_files(&[file(root.join("Notes.txt")), file(root.join("b.txt"))]);
    first.drop_files(&[root.join("NOTES.TXT")]);
    assert_eq!(names(&first), ["NOTES.TXT", "b.txt"]);
    // A folder reached another way, as a short name does.
    #[cfg(unix)]
    {
        let link = root.join("short");
        std::os::unix::fs::symlink(root.join("temporary"), &link).unwrap();
        let shelf = Shelf::open(root.join("other.json"), root.join("copies"), link);
        let extracted = file(root.join("temporary").join("extracted.txt"));
        shelf.drop_files(std::slice::from_ref(&extracted));
        assert!(shelf.items()[0].path.starts_with(root.join("copies")));
    }
}

#[test]
fn names_from_other_programs_stay_in_the_folder() {
    assert_eq!(safe_name("..\\..\\Startup\\bad.exe"), "bad.exe");
    assert_eq!(safe_name("../x/photo?.png"), "photo_.png");
    assert_eq!(safe_name("a.txt:Zone.Identifier"), "a.txt_Zone.Identifier");
    for name in ["", "..", "a/..", " . "] {
        assert_eq!(safe_name(name), "file", "{name:?}");
    }
    assert_eq!(safe_name("con.txt"), "_con.txt");
    assert_eq!(safe_name("conto.txt"), "conto.txt");
    assert!(opens(Path::new("photo.PNG")) && opens(Path::new("notes.pdf")));
    // Only what runs nothing opens; everything else is shown in its folder.
    for name in [
        "Setup.EXE",
        "tool.py",
        "fix.msp",
        "x.lnk",
        "page.html",
        "noextension",
    ] {
        assert!(!opens(Path::new(name)), "{name}");
    }
}
