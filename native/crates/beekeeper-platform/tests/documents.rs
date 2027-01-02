use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use beekeeper_core::actions::NoteBook;
use beekeeper_platform::documents::{self, Document, SettingsFile};
use serde_json::{Value, json};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bk-documents-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(path: &std::path::Path, earlier: Option<&std::path::Path>) -> NoteBook {
    documents::open(path, earlier, 7, NoteBook::load, NoteBook::unreadable)
}

#[test]
fn a_file_the_user_chose_is_replaced_only_by_a_whole_one() {
    let dir = folder("replace");
    let path = dir.join("photo.png");
    fs::write(&path, b"old").unwrap();
    let failed = documents::replace(&path, |file| {
        file.write_all(b"half")?;
        Err(std::io::Error::other("the disk is full"))
    });
    assert!(failed.is_err());
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    documents::replace(&path, |file| file.write_all(b"new")).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"new");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
}

#[test]
fn a_missing_document_takes_the_electron_apps_once() {
    let dir = folder("import");
    let ours = dir.join("rust").join("notes.json");
    let earlier = dir.join("notes.json");
    let text = r#"{"version":1,"notes":[{"id":"a","text":"milk","createdAt":1}]}"#;
    fs::write(&earlier, text).unwrap();
    let book = open(&ours, Some(&earlier));
    assert_eq!(book.list(None, 10).1, 1);
    assert_eq!(documents::read(&ours), Document::Text(text.to_string()));
    fs::write(&earlier, r#"{"version":1,"notes":[]}"#).unwrap();
    assert_eq!(open(&ours, Some(&earlier)).list(None, 10).1, 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_held_electron_file_is_copied_once_it_reads() {
    let dir = folder("held-import");
    let ours = dir.join("rust").join("notes.json");
    let earlier = dir.join("notes.json");
    // A folder stands for a file that another program holds.
    fs::create_dir(&earlier).unwrap();
    let held = open(&ours, Some(&earlier));
    assert!(!held.readable());
    assert_eq!(documents::read(&ours), Document::Missing);
    fs::remove_dir(&earlier).unwrap();
    let text = r#"{"version":1,"notes":[{"id":"a","text":"milk","createdAt":1}]}"#;
    fs::write(&earlier, text).unwrap();
    assert_eq!(open(&ours, Some(&earlier)).list(None, 10).1, 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_settings_are_read_as_the_electron_app_reads_them() {
    let dir = folder("settings");
    let file = dir.join("settings.json");
    // Notepad and Windows PowerShell 5.1 put a byte order mark first.
    let text = "\u{feff}{\"hotkeys\":{\"assistant\":\"Ctrl+Alt+J\"}}";
    fs::write(&file, text).unwrap();
    let read = documents::settings(&file).unwrap();
    assert_eq!(read["hotkeys"]["assistant"], "Ctrl+Alt+J");
    // A file that is there and cannot be read is not a missing one: a folder stands for one that is held.
    assert_eq!(documents::settings(&dir), None);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_page_s_change_is_written_into_the_settings_file() {
    let dir = folder("change");
    let file = dir.join("Beekeeper").join("settings.json");
    let mut kept = None;
    let mut change = |path: &std::path::Path, patch| {
        kept = None;
        SettingsFile::new(path.to_path_buf())
            .change(&patch, 7, |next| kept = Some(next.clone()))
            .map(|next| assert_eq!(kept.as_ref(), Some(&next)))
            .inspect_err(|_| assert_eq!(kept, None))
    };
    // The first change of an install without the Electron app.
    change(&file, json!({ "voice": { "wakeWord": true } })).unwrap();
    assert_eq!(
        documents::settings(&file).unwrap()["voice"]["wakeWord"],
        true
    );
    // A refused change leaves the file, and one that is held is not written over.
    let text = fs::read_to_string(&file).unwrap();
    assert!(change(&file, json!({ "voice": { "wakeWord": 1 } })).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    assert!(change(&dir, json!({})).is_err());
    // One that is no JSON is kept aside.
    fs::write(&file, "{").unwrap();
    change(&file, json!({ "voice": { "wakeWord": true } })).unwrap();
    let aside = dir.join("Beekeeper").join("settings.json.corrupt-7");
    assert_eq!(fs::read_to_string(aside).unwrap(), "{");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_restriction_that_cannot_be_written_holds_until_a_change_is() {
    let dir = folder("held");
    let file = dir.join("settings.json");
    fs::write(
        &file,
        r#"{"voice":{"microphoneAllowed":true,"wakeWord":true}}"#,
    )
    .unwrap();
    let settings = SettingsFile::new(file.clone());
    // A folder by the temporary name keeps the new text from being written beside.
    let blocked = dir.join("settings.tmp");
    fs::create_dir(&blocked).unwrap();
    let held = |next: &Value| {
        (
            next["voice"]["microphoneAllowed"].clone(),
            next["guardian"]["readOnly"].clone(),
        )
    };
    let mut kept = None;
    let mut change = |patch: Value| {
        kept = None;
        let failed = settings.change(&patch, 7, |next| kept = Some(held(next)));
        (failed.unwrap_err(), kept.clone())
    };

    let (why, kept_first) = change(json!({ "voice": { "microphoneAllowed": false } }));
    assert!(why.contains("could not save"), "{why}");
    assert_eq!(kept_first, Some((json!(false), json!(false))));
    // A later change does not bring the microphone back (c-cor 043514 F1).
    let (_, after) = change(json!({ "guardian": { "readOnly": true } }));
    assert_eq!(after, Some((json!(false), json!(true))));
    // One that turns something on and cannot be written is not taken, nor one that only turns a convenience off.
    let (why, loosened) = change(json!({ "voice": { "microphoneAllowed": true } }));
    assert!(why.starts_with("Your change couldn't be saved"), "{why}");
    assert_eq!(loosened, None);
    for ordinary in [
        json!({ "voice": { "ttsEnabled": false } }),
        json!({ "capture": { "autoSave": false } }),
    ] {
        assert_eq!(change(ordinary.clone()).1, None, "{ordinary}");
    }
    // Nor does a read of the file, which still allows it, bring it back.
    let mut read = None;
    assert!(settings.read(|next| read = Some(held(&next))));
    assert_eq!(read, Some((json!(false), json!(true))));

    fs::remove_dir(&blocked).unwrap();
    settings
        .change(&json!({ "general": { "theme": "dark" } }), 7, |_| {})
        .unwrap();
    let written = documents::settings(&file).unwrap();
    assert_eq!(held(&written), (json!(false), json!(true)));
    // Once written, the file has the last word again.
    fs::write(&file, r#"{"voice":{"microphoneAllowed":true}}"#).unwrap();
    assert!(settings.read(|next| read = Some(held(&next))));
    assert_eq!(read, Some((json!(true), json!(false))));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_restriction_holds_while_another_program_holds_the_file() {
    let dir = folder("held-file");
    let file = dir.join("settings.json");
    fs::write(&file, r#"{"general":{"theme":"dark"}}"#).unwrap();
    let settings = SettingsFile::new(file.clone());
    assert!(settings.read(|_| {}));
    // A folder by the file's name stands for one that another program holds.
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    let mut kept = None;
    let patch = json!({ "voice": { "microphoneAllowed": false } });
    let why = settings
        .change(&patch, 7, |next| kept = Some(next.clone()))
        .unwrap_err();
    assert!(why.contains("could not save"), "{why}");
    let kept = kept.unwrap();
    assert_eq!(kept["voice"]["microphoneAllowed"], false);
    // Over what was read before it was held.
    assert_eq!(kept["general"]["theme"], "dark");
    assert!(!settings.read(|_| panic!("the file is held")));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn clearing_removes_only_that_file_of_the_electron_app() {
    let (ours, electron) = (folder("clear-ours"), folder("clear-electron"));
    fs::write(ours.join("notes.json"), "native").unwrap();
    let files = [
        "notes.json",
        "notes.json.tmp",
        "notes.json.exit.tmp",
        "history.json",
        "settings.json",
    ];
    for name in files {
        fs::write(electron.join(name), "electron").unwrap();
    }
    documents::remove_copy(&electron, "notes.json").unwrap();
    // Once it is gone, there is nothing to remove.
    documents::remove_copy(&electron, "notes.json").unwrap();
    let left: Vec<bool> = files
        .iter()
        .map(|name| electron.join(name).exists())
        .collect();
    assert_eq!(left, [false, false, false, true, true]);
    assert_eq!(
        fs::read_to_string(ours.join("notes.json")).unwrap(),
        "native"
    );
    // A copy that cannot be removed is said, after the others are.
    fs::write(electron.join("history.json.exit.tmp"), "electron").unwrap();
    fs::create_dir(electron.join("history.json.tmp")).unwrap();
    assert!(documents::remove_copy(&electron, "history.json").is_err());
    assert!(!electron.join("history.json").exists());
    assert!(!electron.join("history.json.exit.tmp").exists());
    fs::remove_dir_all(ours).unwrap();
    fs::remove_dir_all(electron).unwrap();
}

#[test]
fn a_damaged_settings_file_is_kept_aside_and_the_last_saved_one_is_read() {
    let dir = folder("damaged");
    let file = dir.join("settings.json");
    let settings = SettingsFile::new(file.clone());
    settings
        .change(&json!({ "notch": { "shape": "bezel" } }), 7, |_| {})
        .unwrap();
    fs::write(&file, r#"{"notch":{"shape":"pi"#).unwrap();
    assert_eq!(
        documents::settings(&file).unwrap()["notch"]["shape"],
        "bezel"
    );
    // The next change keeps the damaged file aside and starts from the backup.
    settings
        .change(&json!({ "notch": { "glass": "crystal" } }), 7, |_| {})
        .unwrap();
    let written = documents::settings(&file).unwrap();
    assert_eq!(written["notch"]["shape"], "bezel");
    assert_eq!(written["notch"]["glass"], "crystal");
    assert_eq!(
        fs::read_to_string(dir.join("settings.json.corrupt-7")).unwrap(),
        r#"{"notch":{"shape":"pi"#
    );
    // Deleting the file starts afresh.
    fs::remove_file(&file).unwrap();
    assert_eq!(
        documents::settings(&file).unwrap()["notch"]["shape"],
        "pill"
    );
    // A change that cannot be written leaves the damaged file, and with it the backup's settings.
    fs::write(&file, "{").unwrap();
    fs::create_dir(dir.join("settings.tmp")).unwrap();
    assert!(
        settings
            .change(&json!({ "notch": { "glass": "smoked" } }), 8, |_| {})
            .is_err()
    );
    assert_eq!(
        documents::settings(&file).unwrap()["notch"]["glass"],
        "crystal"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "{");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_a_newer_version_wrote_is_kept() {
    let dir = folder("newer");
    let file = dir.join("settings.json");
    let newer = r#"{"voice":{"wakeWord":false,"fromTomorrow":1},"tomorrow":{"a":true},
        "general":{"weatherLocation":{"mode":"manual","city":"Tokyo","later":1}}}"#;
    fs::write(&file, newer).unwrap();
    let patch = json!({ "voice": { "wakeWord": true } });
    SettingsFile::new(file.clone())
        .change(&patch, 7, |_| {})
        .unwrap();
    let written: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(written["voice"]["wakeWord"], true);
    assert_eq!(written["voice"]["fromTomorrow"], 1);
    assert_eq!(written["tomorrow"]["a"], true);
    assert_eq!(written["general"]["weatherLocation"]["later"], 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn changes_made_at_once_are_all_kept() {
    let dir = folder("at-once");
    let file = dir.join("settings.json");
    let settings = SettingsFile::new(file.clone());
    let changes = [
        json!({ "voice": { "wakeWord": true } }),
        json!({ "voice": { "pushToTalk": true } }),
        json!({ "voice": { "ttsEnabled": false } }),
        json!({ "onboarding": { "completed": true } }),
        json!({ "general": { "theme": "dark" } }),
        json!({ "capture": { "autoSave": false } }),
    ];
    let taken = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for patch in &changes {
            let (settings, taken) = (&settings, &taken);
            scope.spawn(move || {
                settings
                    .change(patch, 7, |next| taken.lock().unwrap().push(next.clone()))
                    .unwrap();
            });
        }
    });
    let written = documents::settings(&file).unwrap();
    for patch in &changes {
        for (section, fields) in patch.as_object().unwrap() {
            for (key, value) in fields.as_object().unwrap() {
                assert_eq!(&written[section][key], value, "{section}.{key}");
            }
        }
    }
    // The last one taken up is what the file holds: an earlier one is never applied over a later one.
    assert_eq!(taken.into_inner().unwrap().last(), Some(&written));
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(windows)]
#[test]
fn a_document_that_cannot_be_replaced_says_so() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    let dir = folder("held-write");
    let path = dir.join("notes.json");
    documents::write(&path, "one").unwrap();
    // A program that holds it without letting it be deleted keeps it from being replaced.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&path)
        .unwrap();
    assert!(documents::write(&path, "two").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "one");
    drop(held);
    documents::write(&path, "two").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "two");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_broken_document_that_cannot_be_put_aside_is_not_written_over() {
    let dir = folder("stuck");
    let path = dir.join("notes.json");
    documents::write(&path, r#"{"version":1,"notes":[{"id":"a""#).unwrap();
    // A folder by the name it would get keeps it from being moved.
    fs::create_dir(dir.join("notes.json.corrupt-7")).unwrap();
    let book = open(&path, None);
    assert!(!book.readable());
    assert_eq!(book.unsaved(), None);
    fs::remove_dir(dir.join("notes.json.corrupt-7")).unwrap();
    // The next read tries again.
    assert!(open(&path, None).readable());
    assert!(dir.join("notes.json.corrupt-7").is_file());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_broken_document_is_put_aside() {
    let dir = folder("broken");
    let path = dir.join("notes.json");
    documents::write(&path, "not json").unwrap();
    assert!(!dir.join("notes.tmp").exists());
    assert_eq!(open(&path, None).list(None, 10).1, 0);
    assert_eq!(documents::read(&path), Document::Missing);
    assert_eq!(
        fs::read_to_string(dir.join("notes.json.corrupt-7")).unwrap(),
        "not json"
    );
    fs::remove_dir_all(dir).unwrap();
}
