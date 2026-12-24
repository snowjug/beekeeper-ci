//! The models that the smart path asks come from the app, which keeps their keys and runs its own.

use beekeeper_core::actions::Platform;
use beekeeper_core::llm;
use beekeeper_platform::SystemPlatform;
use serde_json::json;

#[test]
fn the_app_gives_the_smart_path_its_models_and_keys() {
    let platform = SystemPlatform::new(std::env::temp_dir(), None);
    let settings = json!({ "ai": { "llmProviders": [
        { "id": "openai", "baseUrl": "https://api.openai.com/v1", "model": "m", "tools": true }
    ] } });
    assert!(
        platform.providers(&settings).is_empty(),
        "no key without the app"
    );
    platform.models_with(|settings| llm::providers(settings, |_, _| Some("key".into()), None));
    let found = platform.providers(&settings);
    assert_eq!(found[0].key.as_deref(), Some("key"));
}
