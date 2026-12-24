use beekeeper_core::llm::{Provider, base_url, providers};
use beekeeper_core::settings::{defaults, patched};
use serde_json::{Value, json};

fn settings(ai: Value) -> Value {
    patched(&defaults(), &json!({ "ai": ai })).unwrap()
}

fn entry(id: &str, base: &str, model: &str) -> Value {
    json!({ "id": id, "label": id, "baseUrl": base, "model": model })
}

fn local() -> Provider {
    Provider {
        id: "local".into(),
        base_url: "http://127.0.0.1:4141/v1".into(),
        model: "qwen".into(),
        key: Some("random".into()),
        local: true,
    }
}

#[test]
fn a_key_goes_only_to_a_safe_address() {
    for (address, base) in [
        (
            " https://api.openai.com/v1/ ",
            Some("https://api.openai.com/v1"),
        ),
        (
            "http://localhost:11434/v1",
            Some("http://localhost:11434/v1"),
        ),
        ("http://127.1:8080", Some("http://127.0.0.1:8080")),
        ("http://[::1]/v1", Some("http://[::1]/v1")),
        ("http://192.168.1.2/v1", None),
        ("http://localhost.example.com/v1", None),
        ("https://user@api.openai.com/v1", None),
        ("https://api.openai.com/v1?key=1", None),
        ("ftp://api.openai.com", None),
        ("api.openai.com", None),
    ] {
        assert_eq!(base_url(address).as_deref(), base, "{address}");
    }
}

#[test]
fn the_models_are_asked_in_order_each_with_its_own_key() {
    let ai = json!({
        "useAzureOpenAi": true,
        "openAiEndpoint": "https://mine.openai.azure.com/",
        "openAiDeployment": "gpt-mini",
        "llmProviders": [
            entry("openai", "https://api.openai.com/v1", "gpt-4.1-mini"),
            entry("nokey", "https://api.anthropic.com/v1", "claude"),
            entry("ollama", "http://localhost:11434/v1", "qwen3:1.7b"),
            entry("relay", "http://localhost:11434/v1", "gpt-oss:120b-cloud"),
            { "id": "off", "label": "off", "baseUrl": "http://localhost:1/v1", "model": "m", "enabled": false },
            { "id": "plain", "label": "plain", "baseUrl": "http://localhost:1/v1", "model": "m", "tools": false },
        ],
    });
    let keys = |name: &str, base: &str| match (name, base) {
        ("openai", "https://mine.openai.azure.com/openai/v1") => Some("azure-key".into()),
        ("llm:openai", "https://api.openai.com/v1") => Some("openai-key".into()),
        _ => None,
    };
    let found = providers(&settings(ai.clone()), keys, Some(local()));
    let summary: Vec<(&str, Option<&str>, bool)> = found
        .iter()
        .map(|p| (p.id.as_str(), p.key.as_deref(), p.local))
        .collect();
    assert_eq!(
        summary,
        [
            ("azure", Some("azure-key"), false),
            ("openai", Some("openai-key"), false),
            ("ollama", None, true),
            ("relay", None, false),
            ("local", Some("random"), true),
        ]
    );
    assert_eq!(found[0].model, "gpt-mini");

    let mut preferred = ai.clone();
    preferred["preferredFast"] = "local".into();
    preferred["localOnly"] = true.into();
    let here: Vec<String> = providers(&settings(preferred), keys, Some(local()))
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(here, ["local", "ollama"]);
}

#[test]
fn nothing_set_up_is_nothing_to_ask() {
    assert!(providers(&defaults(), |_, _| Some("key".into()), None).is_empty());
}
