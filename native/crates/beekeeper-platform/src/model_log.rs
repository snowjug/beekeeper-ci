//! What a model had done or asked to do, a line each in `model-steps.jsonl` in the app's folder, written and synced
//! before the step is done; never the words of it. The file before is kept when this one grows past `MOST`.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

use serde_json::Value;

const FILE: &str = "model-steps.jsonl";
const MOST: u64 = 256 * 1024;

pub(crate) fn append(folder: &Path, step: &Value) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = folder.join(FILE);
    if fs::metadata(&path).is_ok_and(|file| file.len() >= MOST) {
        fs::rename(&path, folder.join("model-steps.old.jsonl"))?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(format!("{step}\n").as_bytes())?;
    file.sync_data()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn steps_are_kept_line_by_line_and_a_full_file_is_set_aside() {
        let folder = std::env::temp_dir().join(format!("bk-steps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        append(&folder, &json!({ "command": "volume" })).unwrap();
        append(&folder, &json!({ "command": "lock" })).unwrap();
        let kept = fs::read_to_string(folder.join(FILE)).unwrap();
        assert_eq!(kept, "{\"command\":\"volume\"}\n{\"command\":\"lock\"}\n");
        fs::write(folder.join(FILE), "x".repeat(MOST as usize)).unwrap();
        append(&folder, &json!({ "command": "lock" })).unwrap();
        assert!(folder.join("model-steps.old.jsonl").exists());
        assert_eq!(
            fs::read_to_string(folder.join(FILE))
                .unwrap()
                .lines()
                .count(),
            1
        );
        fs::remove_dir_all(&folder).unwrap();
    }
}
