use beekeeper_core::llm::{providers, vision_providers};
use beekeeper_core::settings::{defaults, patched};
use beekeeper_core::setup::{
    Choice, act_patch, choice, chosen, new_key, ollama_model, patch, welcome,
};
use serde_json::{Value, json};

/// The settings after the choice of `input`, with what was kept of it before, and the providers then asked.
fn set_up(settings: &Value, input: Value) -> (Value, Vec<(String, String, Option<String>)>) {
    let choice = choice(&input).unwrap();
    let key = new_key(&choice).unwrap();
    let next = patched(settings, &patch(settings, &choice).unwrap()).unwrap();
    let keys = move |name: &str, address: &str| {
        key.as_ref()
            .filter(|kept| kept.name == name && kept.address == address)
            .map(|kept| kept.key.clone())
    };
    let asked = providers(&next, keys, None)
        .into_iter()
        .map(|p| (p.id, p.model, p.key))
        .collect();
    (next, asked)
}

#[test]
fn a_key_of_a_service_is_asked_first_with_its_fast_model() {
    for (input, id, model) in [
        (
            json!({ "kind": "openai", "key": " sk-1 " }),
            "openai",
            "gpt-6-luna",
        ),
        (
            json!({ "kind": "gemini", "key": "sk-1" }),
            "gemini",
            "gemini-helium",
        ),
        (
            json!({ "kind": "anthropic", "key": "sk-1" }),
            "anthropic",
            "claude-haiku-5-5",
        ),
        (
            json!({ "kind": "azure", "endpoint": "https://v1", "deployment": "mini", "key": "sk-1" }),
            "azure",
            "mini",
        ),
    ] {
        let (next, asked) = set_up(&defaults(), input.clone());
        assert_eq!(
            asked,
            [(id.to_string(), model.to_string(), Some("sk-1".to_string()))],
            "{input}"
        );
        assert_eq!(chosen(&next).as_deref(), Some(id));
    }
}

#[test]
fn a_model_set_up_here_that_reads_pictures_can_be_asked_about_one() {
    let can_ask =
        |settings: &Value| !vision_providers(settings, |_, _| Some("sk".to_string())).is_empty();
    for (input, sees) in [
        (json!({ "kind": "openai", "key": "sk" }), true),
        (json!({ "kind": "gemini", "key": "sk" }), true),
        (json!({ "kind": "anthropic", "key": "sk" }), true),
        (
            json!({ "kind": "azure", "endpoint": "https://v1", "deployment": "mini", "key": "sk" }),
            true,
        ),
        (json!({ "kind": "ollama", "model": "llava:7b" }), true),
        (json!({ "kind": "ollama", "model": "qwen2.5vl:7b" }), true),
        (json!({ "kind": "ollama", "model": "qwen3:1.7b" }), false),
    ] {
        let (next, _) = set_up(&defaults(), input.clone());
        assert_eq!(can_ask(&next), sees, "{input}");
    }
    // Changed to a model that does not, the last one's sight does not stay; a model of the user's keeps what was said.
    let (llava, _) = set_up(&defaults(), json!({ "kind": "ollama", "model": "llava" }));
    let (plain, _) = set_up(&llava, json!({ "kind": "ollama", "model": "qwen3:1.7b" }));
    assert!(!can_ask(&plain));
    let mine = patched(
        &defaults(),
        &json!({ "ai": { "llmProviders": [
            { "id": "openai", "label": "Mine", "baseUrl": "https://api.openai.com/v1", "model": "my-model" },
        ] } }),
    )
    .unwrap();
    assert!(!can_ask(
        &set_up(&mine, json!({ "kind": "openai", "key": "sk" })).0
    ));
}

#[test]
fn a_provider_that_was_set_up_keeps_its_model_and_off_asks_none() {
    let mine = patched(
        &defaults(),
        &json!({ "ai": { "llmProviders": [
            { "id": "openai", "label": "Mine", "baseUrl": "https://api.openai.com/v1", "model": "my-model" },
        ] } }),
    )
    .unwrap();
    let (next, asked) = set_up(&mine, json!({ "kind": "openai", "key": "sk-2" }));
    assert_eq!(asked[0].1, "my-model");
    let (next, asked) = set_up(&next, json!({ "kind": "ollama", "model": "qwen3:1.7b" }));
    assert_eq!(
        asked[0],
        ("ollama".to_string(), "qwen3:1.7b".to_string(), None)
    );
    assert_eq!(ollama_model(&next).as_deref(), Some("qwen3:1.7b"));
    assert_eq!(ollama_model(&mine), None);
    let (off, asked) = set_up(&next, json!({ "kind": "off" }));
    assert!(asked.is_empty());
    assert_eq!(chosen(&off).as_deref(), Some("off"));
    let (local, _) = set_up(&off, json!({ "kind": "local" }));
    assert_eq!(local["ai"]["localModel"], true);
    assert_eq!(chosen(&local).as_deref(), Some("local"));
    assert_eq!(chosen(&defaults()), None);
}

#[test]
fn the_first_start_says_where_the_app_is_and_where_answers_are_chosen() {
    let fresh = defaults();
    assert_eq!(welcome(&fresh), None);
    let done = patched(&fresh, &json!({ "onboarding": { "completed": true } })).unwrap();
    assert!(welcome(&done).unwrap().ends_with("Settings > AI."));
    let local = patched(&done, &patch(&done, &Choice::Local).unwrap()).unwrap();
    assert_eq!(welcome(&local), Some("Beekeeper is ready, by the clock."));
}

#[test]
fn letting_the_model_act_writes_the_switch_and_only_the_confirming_that_was_picked() {
    let on = act_patch(&json!({ "on": true })).unwrap();
    assert_eq!(on, json!({ "ai": { "agentEnabled": true } }));
    let fast = act_patch(&json!({ "on": true, "confirm": "ask-risky" })).unwrap();
    let next = patched(&defaults(), &fast).unwrap();
    assert_eq!(next["ai"]["agentEnabled"], true);
    assert_eq!(next["guardian"]["autonomy"], "ask-risky");
    let open = act_patch(&json!({ "on": false, "localOnly": false })).unwrap();
    assert_eq!(
        open,
        json!({ "ai": { "agentEnabled": false, "localOnly": false } })
    );
    // Another switch writes nothing about whether the model may act (c-adv 120855 F1).
    assert_eq!(
        act_patch(&json!({ "localOnly": true })),
        Some(json!({ "ai": { "localOnly": true } }))
    );
    assert_eq!(
        act_patch(&json!({ "confirm": "ask" })),
        Some(json!({ "guardian": { "autonomy": "ask" } }))
    );
    // The setup offers no level that runs more.
    for input in [
        json!({}),
        json!({ "on": "yes" }),
        json!({ "on": true, "confirm": "allow-list" }),
        json!({ "on": true, "localOnly": "no" }),
    ] {
        assert_eq!(act_patch(&input), None, "{input}");
    }
}

#[test]
fn what_the_setup_cannot_take_is_refused() {
    for input in [
        json!({ "kind": "openai" }),
        json!({ "kind": "openai", "key": "  " }),
        json!({ "kind": "cohere", "key": "k" }),
        json!({ "kind": "ollama", "model": "x".repeat(101) }),
        json!({ "kind": "ollama", "model": "gpt-oss:120b-cloud" }),
        json!({}),
    ] {
        assert_eq!(choice(&input), None, "{input}");
    }
    let plain = Choice::Azure {
        endpoint: "http://mine.openai.azure.com".into(),
        deployment: "mini".into(),
        key: "k".into(),
    };
    assert!(new_key(&plain).is_err());
    assert!(patch(&defaults(), &plain).is_err());
}
