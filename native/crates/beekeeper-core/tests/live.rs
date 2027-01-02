//! The messages of a live conversation with Gemini.

use beekeeper_core::live::{self, Said};
use beekeeper_core::llm::Provider;
use serde_json::{Value, json};

#[test]
fn the_setup_names_the_model_his_accent_and_the_tools() {
    let setup: Value =
        serde_json::from_str(&live::setup("hi", "Friday 10:00", Some("h1"))).unwrap();
    let setup = &setup["setup"];
    assert_eq!(setup["model"], format!("models/{}", live::MODEL));
    assert_eq!(
        setup["generationConfig"]["speechConfig"]["languageCode"],
        "hi-IN"
    );
    assert_eq!(setup["sessionResumption"]["handle"], "h1");
    let tools = setup["tools"][0]["functionDeclarations"]
        .as_array()
        .unwrap();
    let named = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap();
    // Gemini takes types in capitals and no object without properties.
    let volume = &named("volume")["parameters"];
    assert_eq!(volume["type"], "OBJECT");
    assert_eq!(volume["properties"]["level"]["type"], "NUMBER");
    assert!(named("lock_pc").get("parameters").is_none());
    assert_eq!(tools.last().unwrap()["name"], live::END);
    assert_eq!(setup["tools"][1], json!({ "googleSearch": {} }));
    let first: Value = serde_json::from_str(&live::setup("auto", "x", None)).unwrap();
    assert_eq!(first["setup"]["sessionResumption"], json!({}));
    assert_eq!(
        first["setup"]["generationConfig"]["speechConfig"]["languageCode"],
        "en-IN"
    );
}

#[test]
fn each_part_of_a_message_is_read_in_order() {
    let message = json!({ "serverContent": {
        "inputTranscription": { "text": "bye" },
        "modelTurn": { "parts": [{ "inlineData": { "mimeType": "audio/pcm;rate=24000", "data": "AAA=" } }] },
        "outputTranscription": { "text": "Goodbye!" },
        "turnComplete": true,
    } });
    assert_eq!(
        live::read(&message.to_string()),
        [
            Said::Heard("bye".into()),
            Said::Audio("AAA=".into()),
            Said::Words("Goodbye!".into()),
            Said::TurnDone,
        ]
    );
    let calls = json!({ "toolCall": { "functionCalls": [{ "id": "1", "name": "open_app", "args": { "name": "notepad" } }] } });
    assert_eq!(
        live::read(&calls.to_string()),
        [Said::Call {
            id: "1".into(),
            name: "open_app".into(),
            args: json!({ "name": "notepad" }),
        }]
    );
    for (message, said) in [
        (json!({ "setupComplete": {} }), Said::Ready),
        (
            json!({ "serverContent": { "groundingMetadata": { "webSearchQueries": ["x"] } } }),
            Said::Grounded,
        ),
        (
            json!({ "serverContent": { "interrupted": true } }),
            Said::Interrupted,
        ),
        (json!({ "goAway": { "timeLeft": "5s" } }), Said::GoAway),
        (
            json!({ "toolCallCancellation": { "ids": ["1"] } }),
            Said::Cancelled(vec!["1".into()]),
        ),
        (
            json!({ "sessionResumptionUpdate": { "newHandle": "h2", "resumable": true } }),
            Said::Handle("h2".into()),
        ),
    ] {
        assert_eq!(live::read(&message.to_string()), [said]);
    }
    assert!(live::read("not json").is_empty());
}

#[test]
fn only_gemini_speaks_and_words_about_his_own_things_stay_here() {
    let provider = |base: &str, key: Option<&str>| Provider {
        id: "p".into(),
        base_url: base.into(),
        model: "m".into(),
        key: key.map(str::to_string),
        local: false,
    };
    let providers = [
        provider("https://api.groq.com/openai/v1", Some("a")),
        provider(
            "https://generativelanguage.googleapis.com/v1beta/openai",
            Some("b"),
        ),
    ];
    assert_eq!(
        live::gemini(&providers).and_then(|p| p.key.as_deref()),
        Some("b")
    );
    assert!(live::gemini(&providers[..1]).is_none());
    assert!(live::may_tell("why is the sky blue"));
    assert!(!live::may_tell("my password is hunter22 and it fails"));
}
