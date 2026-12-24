//! The Electron app's saved workflows, read from where it keeps them.

use std::fs;

use beekeeper_core::actions::Platform;
use beekeeper_platform::SystemPlatform;

#[test]
fn saved_workflows_are_read_from_the_folders_that_the_app_keeps_them_in() {
    let data = std::env::temp_dir().join(format!("bk-workflows-{}", std::process::id()));
    let _ = fs::remove_dir_all(&data);
    fs::create_dir_all(data.join("workflows")).unwrap();
    fs::write(
        data.join("workflows").join("workflows.json"),
        "the workflows",
    )
    .unwrap();
    fs::write(data.join("workflow-phrases.json"), "their phrases").unwrap();
    let platform =
        SystemPlatform::new(data.join("native"), None).with_workflows(Some(data.clone()));
    let read = platform.saved_workflows();
    fs::remove_dir_all(&data).unwrap();
    assert_eq!(
        read,
        Some(("the workflows".to_string(), "their phrases".to_string()))
    );
}
