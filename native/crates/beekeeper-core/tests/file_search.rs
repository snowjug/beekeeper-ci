//! The walk of a file search, against real folders.

use std::path::PathBuf;

use beekeeper_core::file_query;
use beekeeper_core::file_search::{Files, Folder, Limits, Walked};
use chrono::Utc;

/// A home of its own under the temporary folder, removed when dropped.
struct Home(PathBuf);

impl Home {
    fn new(tag: &str, files: &[&str]) -> Self {
        let root = std::env::temp_dir().join(format!("bk-files-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for folder in ["Documents", "Downloads"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "tax").unwrap();
        }
        Home(root)
    }

    fn files(&self, protected: &[&str]) -> Files {
        Files {
            folders: ["Documents", "Downloads"]
                .map(|name| Folder {
                    name: name.to_string(),
                    path: self.0.join(name),
                })
                .to_vec(),
            protected: protected.iter().map(|place| self.0.join(place)).collect(),
        }
    }

    fn path(&self, file: &str) -> String {
        self.0.join(file).to_string_lossy().into_owned()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn search(files: &Files, request: &str, limits: Limits) -> Walked {
    let query = file_query::parse(request, 0, &Utc);
    files.search(&query, 10, limits, &|| false)
}

fn names(walked: &Walked) -> Vec<&str> {
    walked.found.iter().map(|file| file.name.as_str()).collect()
}

#[test]
fn only_what_may_be_looked_at_is_found() {
    let home = Home::new(
        "walk",
        &[
            "Documents/Taxes/tax 2025.pdf",
            "Documents/.secret/tax.pdf",
            "Documents/.tax.pdf",
            "Documents/~$tax.docx",
            "Documents/node_modules/tax.pdf",
            "Documents/Keys/tax.pdf",
            "Downloads/tax.exe",
            "Elsewhere/tax.pdf",
        ],
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(home.0.join("Elsewhere"), home.0.join("Documents/link"))
            .unwrap();
        std::os::unix::fs::symlink(
            home.0.join("Elsewhere/tax.pdf"),
            home.0.join("Documents/tax link.pdf"),
        )
        .unwrap();
    }
    #[cfg(windows)]
    {
        // A junction, which needs no administrator, is a link too.
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(home.0.join("Documents").join("junction"))
            .arg(home.0.join("Elsewhere"))
            .status()
            .unwrap();
        assert!(made.success());
    }
    let files = home.files(&["Documents/Keys"]);
    let walked = search(&files, "tax", Limits::default());
    // The whole name comes first; a folder is found by its name.
    assert_eq!(walked.found[0].name, "tax.exe");
    let mut all = names(&walked);
    all.sort_unstable();
    assert_eq!(all, ["Taxes", "tax 2025.pdf", "tax.exe"]);
    let nested = walked
        .found
        .iter()
        .find(|file| file.name == "tax 2025.pdf")
        .unwrap();
    assert_eq!(
        nested.folder,
        format!("Documents{}Taxes", std::path::MAIN_SEPARATOR)
    );
    assert!(!walked.truncated);
    assert_eq!(walked.searched, ["Documents", "Downloads"]);
    let named = search(&files, "tax in downloads", Limits::default());
    assert_eq!(names(&named), ["tax.exe"]);
    assert_eq!(named.searched, ["Downloads"]);

    // What may be opened is a document inside a folder; a program, a folder and what is outside are not.
    assert!(
        files
            .may_open(&home.path("Documents/Taxes/tax 2025.pdf"))
            .is_some()
    );
    assert!(files.may_show(&home.path("Documents/Taxes")).is_some());
    assert!(files.may_show(&home.path("Downloads/tax.exe")).is_some());
    for refused in [
        "Downloads/tax.exe",
        "Documents/Taxes",
        "Elsewhere/tax.pdf",
        "Documents/Keys/tax.pdf",
        "Documents/Taxes/../Keys/tax.pdf",
        "Documents/gone.pdf",
    ] {
        assert_eq!(files.may_open(&home.path(refused)), None, "{refused}");
    }
    #[cfg(unix)]
    let linked = ["Documents/link/tax.pdf", "Documents/tax link.pdf"];
    #[cfg(windows)]
    let linked = ["Documents/junction/tax.pdf"];
    for linked in linked {
        assert_eq!(files.may_open(&home.path(linked)), None, "{linked}");
        assert_eq!(files.may_show(&home.path(linked)), None, "{linked}");
    }
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_listed_is_told_and_not_counted_as_looked_in() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new(
        "unread",
        &["Documents/closed/tax.pdf", "Downloads/other.txt"],
    );
    let mode = |folder: &str, mode| {
        std::fs::set_permissions(home.0.join(folder), std::fs::Permissions::from_mode(mode))
            .unwrap();
    };
    mode("Documents/closed", 0o000);
    let walked = search(&home.files(&[]), "tax", Limits::default());
    mode("Downloads", 0o000);
    let closed = search(&home.files(&[]), "tax", Limits::default());
    mode("Downloads", 0o755);
    mode("Documents/closed", 0o755);
    // What the closed folder holds was not seen.
    assert_eq!(names(&walked), Vec::<&str>::new());
    assert!(walked.unread && closed.unread);
    assert_eq!(walked.searched, ["Documents", "Downloads"]);
    assert_eq!(closed.searched, ["Documents"]);
}

#[test]
fn a_search_stops_at_its_limits_and_when_stopped() {
    let home = Home::new(
        "limits",
        &[
            "Documents/a/b/tax.pdf",
            "Documents/tax.txt",
            "Documents/tax.md",
        ],
    );
    let files = home.files(&[]);
    let deep = Limits {
        depth: 1,
        ..Limits::default()
    };
    assert_eq!(names(&search(&files, "tax txt", deep)), ["tax.txt"]);
    let one = Limits {
        matches: 1,
        ..Limits::default()
    };
    let walked = search(&files, "tax", one);
    assert_eq!(walked.found.len(), 1);
    assert!(walked.truncated);
    let few = Limits {
        visited: 1,
        ..Limits::default()
    };
    assert!(search(&files, "tax", few).truncated);
    let query = file_query::parse("tax", 0, &Utc);
    let stopped = files.search(&query, 10, Limits::default(), &|| true);
    assert!(stopped.found.is_empty());
}
