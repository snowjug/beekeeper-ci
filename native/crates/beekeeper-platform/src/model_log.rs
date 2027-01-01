//! What a model had done or asked to do, and what of a saved workflow ran, goes into Guardian's audit log
//! (`beekeeper_core::audit`) in the app's folder, written and synced before the step is done.

use std::io;
use std::path::Path;

use beekeeper_core::audit;
use serde_json::Value;

pub(crate) fn append(folder: &Path, step: &Value) -> io::Result<()> {
    audit::shared(&folder.join(audit::FOLDER)).record_step(step)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;

    #[test]
    fn a_step_is_chained_into_the_audit_log_before_it_is_done() {
        let folder = std::env::temp_dir().join(format!("bk-steps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        append(
            &folder,
            &audit::model_step("volume", &json!({ "action": "mute" }), "run", false),
        )
        .unwrap();
        append(&folder, &json!({ "command": "lock", "verdict": "refused" })).unwrap();
        let log = audit::shared(&folder.join(audit::FOLDER));
        assert_eq!(log.recent(5).unwrap().len(), 2);
        assert!(matches!(
            log.verify().unwrap(),
            audit::Verification::Intact { entries: 2, .. }
        ));
        // What cannot be written fails, so that the step is not done.
        let blocked = folder.join("blocked");
        fs::write(&blocked, "").unwrap();
        assert!(append(&blocked, &json!({ "command": "lock", "verdict": "run" })).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
