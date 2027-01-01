use beekeeper_core::llm::{Provider, base_url, providers};
use beekeeper_core::local_model::{local_model, pick_gpu};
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
fn choosing_ollama_on_this_pc_keeps_the_questions_here_and_its_cloud_models_do_not() {
    let keys = |_: &str, _: &str| Some("k".to_string());
    let asked = |model: &str| -> Vec<String> {
        let ai = json!({ "preferredFast": "ollama", "useAzureOpenAi": true,
            "openAiEndpoint": "https://mine.openai.azure.com", "openAiDeployment": "d",
            "llmProviders": [entry("ollama", "http://localhost:11434/v1", model)] });
        providers(&settings(ai), keys, None)
            .into_iter()
            .map(|p| p.id)
            .collect()
    };
    assert_eq!(asked("llama3.2"), ["ollama"]);
    assert_eq!(asked("gpt-oss:120b-cloud"), ["ollama", "azure"]);
    // Chosen with no entry left: still nothing else is asked.
    let gone = json!({ "preferredFast": "ollama", "useAzureOpenAi": true,
        "openAiEndpoint": "https://mine.openai.azure.com", "openAiDeployment": "d" });
    assert!(providers(&settings(gone), keys, None).is_empty());
}

#[test]
fn the_local_model_is_the_servers_archive_and_the_model_of_each_system() {
    for (os, arch, archive, server) in [
        ("windows", "x86_64", "runtime.zip", "llama-server.exe"),
        ("windows", "aarch64", "runtime.zip", "llama-server.exe"),
        (
            "macos",
            "aarch64",
            "runtime.tar.gz",
            "llama-b13368/llama-server",
        ),
        (
            "linux",
            "x86_64",
            "runtime.tar.gz",
            "llama-b13368/llama-server",
        ),
    ] {
        let local = local_model(os, arch).unwrap();
        assert_eq!(
            (local.archive.as_str(), local.server.as_str()),
            (archive, server)
        );
        let files: Vec<&str> = local.pack.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(files, [archive, local.file.as_str()]);
        assert_eq!(
            local.pack.size_bytes,
            local.pack.files.iter().map(|f| f.bytes).sum::<u64>()
        );
        // Each file is fetched over https and checked against its own SHA-256.
        for file in &local.pack.files {
            assert!(file.url.starts_with("https://"), "{}", file.url);
            assert_eq!(file.sha256.len(), 64, "{}", file.name);
        }
    }
    assert!(local_model("linux", "riscv64").is_none());
}

#[test]
fn only_a_discrete_card_with_room_runs_the_local_model() {
    let listed = |devices: &str| format!("Available devices:\n{devices}");
    for (devices, picked) in [
        ("  (none)\n", None),
        (
            "  Vulkan0: NVIDIA GeForce RTX 3060 Laptop GPU (6144 MiB, 5400 MiB free)\n",
            Some("Vulkan0"),
        ),
        // The processor's own graphics come first in the list, and are passed over.
        (
            "  Vulkan0: Intel(R) Iris(R) Xe Graphics (8096 MiB, 7000 MiB free)\n  Vulkan1: AMD Radeon RX 6600M (8176 MiB, 8000 MiB free)\n",
            Some("Vulkan1"),
        ),
        (
            "  Vulkan0: AMD Radeon(TM) Graphics (12000 MiB, 11000 MiB free)\n",
            None,
        ),
        (
            "  Vulkan0: Intel(R) Arc(TM) Graphics (16000 MiB, 15000 MiB free)\n",
            None,
        ),
        (
            "  Vulkan0: Intel(R) Arc(TM) A770 Graphics (16000 MiB, 15000 MiB free)\n",
            Some("Vulkan0"),
        ),
        // No room for the model.
        (
            "  Vulkan0: NVIDIA GeForce MX150 (2048 MiB, 1900 MiB free)\n",
            None,
        ),
    ] {
        assert_eq!(
            pick_gpu(&listed(devices), 2500).as_deref(),
            picked,
            "{devices}"
        );
    }
}

#[test]
fn nothing_set_up_is_nothing_to_ask() {
    assert!(providers(&defaults(), |_, _| Some("key".into()), None).is_empty());
}
