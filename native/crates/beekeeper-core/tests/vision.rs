use beekeeper_core::actions::FetchError;
use beekeeper_core::llm::{Provider, vision_providers};
use beekeeper_core::settings::{defaults, patched};
use beekeeper_core::smart::Post;
use beekeeper_core::vision::{Question, Told, ask, may_send, request};
use serde_json::{Value, json};

fn settings(ai: Value) -> Value {
    patched(&defaults(), &json!({ "ai": ai })).unwrap()
}

fn provider(model: &str, local: bool) -> Provider {
    Provider {
        id: model.into(),
        base_url: if local {
            "http://127.0.0.1:1/v1".into()
        } else {
            "https://api.example.com/v1".into()
        },
        model: model.into(),
        key: (!local).then(|| "k".into()),
        local,
    }
}

#[test]
fn what_is_sent_is_what_the_electron_app_sends() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../generated/vision-cases.json")).unwrap();
    assert!(cases.len() > 8);
    for case in cases {
        // As read, also what the settings would refuse (too long): it is still cut and cleaned.
        let settings = json!({ "ai": {
            "personality": case["personality"],
            "instructions": case["instructions"],
        }});
        let question = Question {
            image: "data:image/png;base64,cG5n",
            words: case["question"].as_str(),
            settings: &settings,
        };
        let post = request(&provider("m", false), &question);
        let body: Value = serde_json::from_str(&post.body).unwrap();
        assert_eq!(body["messages"], case["messages"], "{case}");
        assert_eq!(body["model"], "m");
        assert_eq!(body["stream"], true);
        assert_eq!(post.url, "https://api.example.com/v1/chat/completions");
        assert!(
            post.headers
                .contains(&("authorization", "Bearer k".to_string()))
        );
    }
}

#[test]
fn only_models_that_can_look_at_pictures_are_asked_about_one() {
    let entry = |id: &str, base: &str, vision: bool| json!({ "id": id, "label": id, "baseUrl": base, "model": id, "vision": vision });
    let ai = json!({
        "useAzureOpenAi": true,
        "openAiEndpoint": "https://mine.openai.azure.com/",
        "openAiDeployment": "gpt-mini",
        "llmProviders": [
            entry("blind", "https://api.openai.com/v1", false),
            entry("sees", "https://api.openai.com/v1", true),
            entry("llava", "http://localhost:11434/v1", true),
        ],
    });
    let ids = |ai: &Value| -> Vec<String> {
        vision_providers(&settings(ai.clone()), |_, _| Some("key".into()))
            .into_iter()
            .map(|p| p.id)
            .collect()
    };
    assert_eq!(ids(&ai), ["azure", "sees", "llava"]);
    let mut here = ai.clone();
    here["azureVision"] = false.into();
    here["localOnly"] = true.into();
    assert_eq!(ids(&here), ["llava"]);
    let mut blind = ai.clone();
    blind["azureVision"] = false.into();
    assert_eq!(ids(&blind), ["sees", "llava"]);
}

/// The answer of each model in turn: its lines, then the status.
type Answer = (Vec<&'static str>, Result<u16, FetchError>);

fn asked(
    providers: Vec<Provider>,
    ai: Value,
    answers: Vec<Answer>,
    ended_after: usize,
) -> (Vec<Told>, Vec<String>) {
    asked_while(providers, ai, None, answers, ended_after)
}

/// As `asked`, with the settings changed to `later` while the first model is asked.
fn asked_while(
    providers: Vec<Provider>,
    ai: Value,
    later: Option<Value>,
    answers: Vec<Answer>,
    ended_after: usize,
) -> (Vec<Told>, Vec<String>) {
    let settings = settings(ai);
    let question = Question {
        image: "data:,",
        words: None,
        settings: &settings,
    };
    let now = std::cell::RefCell::new(settings.clone());
    let told = std::cell::RefCell::new(Vec::new());
    let mut models = Vec::new();
    let mut answers = answers.into_iter();
    ask(
        providers,
        &question,
        &|provider| may_send(provider, &now.borrow()),
        |_: &Provider, post: &Post, line: &mut dyn FnMut(&str) -> bool| {
            let body: Value = serde_json::from_str(&post.body).unwrap();
            models.push(body["model"].as_str().unwrap().to_string());
            if let Some(later) = &later {
                *now.borrow_mut() = self::settings(later.clone());
            }
            let (lines, status) = answers.next().unwrap();
            for text in lines {
                if !line(text) {
                    return Err(FetchError::Network);
                }
            }
            status
        },
        &|| told.borrow().len() >= ended_after,
        &mut |part| told.borrow_mut().push(part),
    );
    (told.into_inner(), models)
}

fn delta(text: &str) -> Told {
    Told::Delta(text.into())
}

const SSE_THOUGHT: [&str; 5] = [
    r#"data: {"choices":[{"delta":{"content":"<thi"}}]}"#,
    r#"data: {"choices":[{"delta":{"content":"nk>a car?</think>\n\nA red "}}]}"#,
    r#"data: {"choices":[{"delta":{"content":"car <"}}]}"#,
    r#"data: {"choices":[{"delta":{"content":"b>"},"finish_reason":"length"}]}"#,
    "data: [DONE]",
];

#[test]
fn an_answer_is_told_as_it_comes_without_the_thinking() {
    let (told, models) = asked(
        vec![provider("a", true)],
        json!({}),
        vec![(SSE_THOUGHT.to_vec(), Ok(200))],
        usize::MAX,
    );
    assert_eq!(
        told,
        [
            delta("A red "),
            delta("car "),
            delta("<b>"),
            Told::Notice("The answer was cut off: the model ran out of room.".into()),
            Told::Done,
        ]
    );
    assert_eq!(models, ["a"]);

    // A server that does not stream.
    let whole = r#"{"choices":[{"message":{"content":"<think>x</think>Whole < answer <"}}]}"#;
    let (told, _) = asked(
        vec![provider("a", true)],
        json!({}),
        vec![(vec![whole], Ok(200))],
        usize::MAX,
    );
    assert_eq!(told, [delta("Whole < answer <"), Told::Done]);
}

#[test]
fn a_model_that_does_not_answer_is_passed_over_and_said() {
    let providers = vec![provider("a", false), provider("b", true)];
    let (told, models) = asked(
        providers.clone(),
        json!({}),
        vec![
            (vec![], Ok(401)),
            (
                vec![r#"data: {"choices":[{"delta":{"content":"Yes"}}]}"#],
                Ok(200),
            ),
        ],
        usize::MAX,
    );
    assert_eq!(
        told,
        [
            Told::Notice("Switched from a to b: it rejected the key.".into()),
            delta("Yes"),
            Told::Done,
        ]
    );
    assert_eq!(models, ["a", "b"]);

    let (told, _) = asked(
        providers.clone(),
        json!({}),
        vec![
            (vec![], Err(FetchError::Timeout)),
            (vec!["data: [DONE]"], Ok(200)),
        ],
        usize::MAX,
    );
    assert_eq!(
        told.last(),
        Some(&Told::Error(
            "b could not answer: it gave no answer. Check it in Settings > AI.".into()
        ))
    );

    // Words that came before the connection broke stay; no other model is asked.
    let part = r#"data: {"choices":[{"delta":{"content":"Half"}}]}"#;
    let (told, models) = asked(
        providers,
        json!({}),
        vec![(vec![part], Err(FetchError::Network))],
        usize::MAX,
    );
    assert_eq!(
        told,
        [delta("Half"), Told::Error("The answer broke off.".into())]
    );
    assert_eq!(models, ["a"]);
}

#[test]
fn a_stopped_question_tells_nothing_more_and_asks_no_other_model() {
    let lines = vec![
        r#"data: {"choices":[{"delta":{"content":"One"}}]}"#,
        r#"data: {"choices":[{"delta":{"content":"Two"}}]}"#,
    ];
    let (told, models) = asked(
        vec![provider("a", true), provider("b", true)],
        json!({}),
        vec![(lines, Ok(200))],
        1,
    );
    assert_eq!(told, [delta("One")]);
    assert_eq!(models, ["a"]);
}

#[test]
fn a_picture_is_not_sent_off_this_pc_once_a_setting_says_so_meanwhile() {
    for later in [
        json!({ "localOnly": true }),
        json!({ "monthlyLimitUsd": 5 }),
    ] {
        let (told, models) = asked_while(
            vec![provider("here", true), provider("cloud", false)],
            json!({}),
            Some(later),
            vec![(vec![], Err(FetchError::Timeout))],
            usize::MAX,
        );
        assert_eq!(models, ["here"]);
        assert_eq!(
            told,
            [Told::Error(
                "here could not answer: it took too long. Check it in Settings > AI.".into()
            )]
        );
    }
}

#[test]
fn an_error_said_in_the_answer_is_not_taken_for_its_end() {
    let part = r#"data: {"choices":[{"delta":{"content":"Half"}}]}"#;
    let error = r#"data: {"error":{"message":"overloaded"}}"#;
    let (told, models) = asked(
        vec![provider("a", true), provider("b", true)],
        json!({}),
        vec![(vec![part, error, "data: [DONE]"], Ok(200))],
        usize::MAX,
    );
    assert_eq!(
        told,
        [delta("Half"), Told::Error("The answer broke off.".into())]
    );
    assert_eq!(models, ["a"]);

    // Before any words, the next model is asked.
    let (told, models) = asked(
        vec![provider("a", true), provider("b", true)],
        json!({}),
        vec![(vec![error], Ok(200)), (vec![part], Ok(200))],
        usize::MAX,
    );
    assert_eq!(
        told,
        [
            Told::Notice("Switched from a to b: it had a problem.".into()),
            delta("Half"),
            Told::Done,
        ]
    );
    assert_eq!(models, ["a", "b"]);
}

#[test]
fn with_a_monthly_limit_only_a_model_on_this_pc_sees_the_picture() {
    let limit = json!({ "monthlyLimitUsd": 5 });
    let (told, models) = asked(
        vec![provider("cloud", false)],
        limit.clone(),
        vec![],
        usize::MAX,
    );
    assert!(
        matches!(told.as_slice(), [Told::Error(why)] if why.contains("spending limit")),
        "{told:?}"
    );
    assert!(models.is_empty());
    let (_, models) = asked(
        vec![provider("cloud", false), provider("here", true)],
        limit,
        vec![(vec!["data: [DONE]"], Ok(200))],
        usize::MAX,
    );
    assert_eq!(models, ["here"]);
    let (told, _) = asked(vec![], json!({}), vec![], usize::MAX);
    assert!(
        matches!(told.as_slice(), [Told::Error(why)] if why.starts_with("No model")),
        "{told:?}"
    );
    assert!(vision_providers(&defaults(), |_, _| None).is_empty());
}
