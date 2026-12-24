//! The app's reading of a file search and of "open 2" against this one (generated/file-cases.json, written by
//! gen/contract.ts).
use beekeeper_core::commands::{Context, Turn, parse};
use beekeeper_core::file_query;
use chrono::Utc;
use serde_json::{Value, json};

fn cases() -> Value {
    serde_json::from_str(include_str!("../generated/file-cases.json")).unwrap()
}

#[test]
fn a_request_is_read_and_matched_as_the_app_does() {
    let file = cases();
    let now = file["now"].as_i64().unwrap();
    let entries = file["entries"].as_array().unwrap();
    for case in file["cases"].as_array().unwrap() {
        let request = case["request"].as_str().unwrap();
        let query = file_query::parse(request, now, &Utc);
        assert_eq!(
            serde_json::to_value(&query).unwrap(),
            case["query"],
            "{request:?}"
        );
        assert_eq!(json!(query.is_empty()), case["empty"], "{request:?}");
        assert_eq!(
            json!(query.describe(&Utc)),
            case["described"],
            "{request:?}"
        );
        let matched: Vec<Value> = entries
            .iter()
            .enumerate()
            .filter_map(|(at, entry)| {
                let name = entry["name"].as_str().unwrap();
                let size = (entry["kind"] == "file").then(|| entry["sizeBytes"].as_u64().unwrap());
                let modified = entry["modifiedAt"].as_i64().unwrap();
                query
                    .matches(name, size, modified)
                    .then(|| json!([at, query.rank(name)]))
            })
            .collect();
        assert_eq!(json!(matched), case["matched"], "{request:?}");
    }
}

#[test]
fn an_entry_of_a_list_is_named_as_in_the_app() {
    let file = cases();
    let now = file["now"].as_i64().unwrap();
    let found = file["found"].as_array().unwrap();
    let mut listed = 0;
    for case in file["followUps"].as_array().unwrap() {
        let text = case["text"].as_str().unwrap();
        let [command, count, age] = [0, 1, 2].map(|at| &case["turn"][at]);
        let count = usize::try_from(count.as_u64().unwrap()).unwrap();
        let turns = [Turn {
            command_id: command.as_str().map(str::to_string),
            context: json!({ "found": found[..count] }),
            at: now - age.as_i64().unwrap(),
            ..Turn::default()
        }];
        let context = Context {
            now,
            zone: &Utc,
            heard: false,
            turns: &turns,
        };
        let read =
            parse(text, &context).map_or(Value::Null, |intent| json!([intent.id, intent.slots]));
        let app = &case["read"];
        // The commands that the app reads are read here too; the rest (a web search of "open two") is another test's.
        if app[0] == "found-file" || read[0] == "found-file" {
            assert_eq!(&read, app, "{text:?} after {command} {count} {age}");
            listed += 1;
        }
    }
    assert!(listed > 20, "{listed} follow-ups of a list");
}
