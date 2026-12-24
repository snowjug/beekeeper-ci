//! The one-click setup of the smart model (`llm:use`): the key that a choice brings, what it changes in the settings, and
//! which choice is in use.

use serde_json::{Value, json};

use crate::llm::{azure_base, base_url, passed_on};

/// A model in the cloud that the setup offers: its address and the model that it starts with.
pub struct Cloud {
    pub id: &'static str,
    pub label: &'static str,
    pub base_url: &'static str,
    pub model: &'static str,
}

/// Their fast, cheap models with tool calls, through their OpenAI-compatible addresses.
pub const CLOUDS: [Cloud; 3] = [
    Cloud {
        id: "openai",
        label: "OpenAI",
        base_url: "https://api.openai.com/v1",
        model: "gpt-6-luna",
    },
    Cloud {
        id: "gemini",
        label: "Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        model: "gemini-helium",
    },
    Cloud {
        id: "anthropic",
        label: "Claude",
        base_url: "https://api.anthropic.com/v1",
        model: "claude-haiku-5-5",
    },
];

/// Where an Ollama on this PC listens.
pub const OLLAMA: &str = "http://127.0.0.1:11434";

const MOST_PROVIDERS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// The app's own model on this PC.
    Local,
    Cloud {
        id: String,
        key: String,
    },
    Azure {
        endpoint: String,
        deployment: String,
        key: String,
    },
    Ollama {
        model: String,
    },
    /// No smart answers.
    Off,
}

/// The input of `llm:use`, held to the bounds of its schema.
pub fn choice(input: &Value) -> Option<Choice> {
    let text = |name: &str, most: usize| {
        input[name]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty() && text.encode_utf16().count() <= most)
            .map(str::to_string)
    };
    Some(match input["kind"].as_str()? {
        "local" => Choice::Local,
        "off" => Choice::Off,
        "ollama" => Choice::Ollama {
            // One of Ollama's cloud models would send the questions on: the card offers those on this PC.
            model: text("model", 100).filter(|model| !passed_on(model))?,
        },
        "azure" => Choice::Azure {
            endpoint: text("endpoint", 300)?,
            deployment: text("deployment", 64)?,
            key: text("key", 500)?,
        },
        kind => Choice::Cloud {
            id: CLOUDS.iter().find(|cloud| cloud.id == kind)?.id.to_string(),
            key: text("key", 500)?,
        },
    })
}

/// A key that a choice brings, and the address that it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewKey {
    /// Its name in the key store: `openai` for Azure, else `llm:<provider>`, as the Electron app names them.
    pub name: String,
    pub address: String,
    pub key: String,
}

/// The https address of an Azure resource as its OpenAI-compatible API, or what to tell the user.
fn azure(endpoint: &str) -> Result<String, String> {
    base_url(endpoint)
        .filter(|endpoint| endpoint.starts_with("https://"))
        .and_then(|endpoint| azure_base(&endpoint))
        .ok_or_else(|| "Use the https address of your Azure resource.".to_string())
}

pub fn new_key(choice: &Choice) -> Result<Option<NewKey>, String> {
    Ok(match choice {
        Choice::Cloud { id, key } => {
            CLOUDS
                .iter()
                .find(|cloud| cloud.id == id)
                .map(|cloud| NewKey {
                    name: format!("llm:{id}"),
                    address: cloud.base_url.to_string(),
                    key: key.clone(),
                })
        }
        Choice::Azure { endpoint, key, .. } => Some(NewKey {
            name: "openai".to_string(),
            address: azure(endpoint)?,
            key: key.clone(),
        }),
        _ => None,
    })
}

/// Whether a model of this name reads pictures: the fast ones of the services, and the common families of Ollama's that
/// do. Another one keeps what the settings say of it.
fn sees(model: &str) -> bool {
    let name = model.to_ascii_lowercase();
    CLOUDS.iter().any(|cloud| cloud.model == model)
        || ["llava", "vision", "-vl", "vl:", "moondream", "minicpm-v"]
            .iter()
            .any(|family| name.contains(family))
}

/// The providers of the settings with this one in them; one that is there keeps its model unless one is chosen.
fn with_provider(
    settings: &Value,
    id: &str,
    label: &str,
    base: &str,
    model: Option<&str>,
    default_model: &str,
) -> Result<Value, String> {
    let mut list = settings["ai"]["llmProviders"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if let Some(entry) = list.iter_mut().find(|entry| entry["id"] == id) {
        entry["baseUrl"] = base.into();
        entry["enabled"] = true.into();
        entry["tools"] = true.into();
        let changed = model.is_some_and(|model| entry["model"] != model);
        if let Some(model) = model {
            entry["model"] = model.into();
        }
        let reads = sees(entry["model"].as_str().unwrap_or_default());
        if reads || changed {
            entry["vision"] = reads.into();
        }
    } else if list.len() >= MOST_PROVIDERS {
        return Err(format!("Remove one of your {MOST_PROVIDERS} models first."));
    } else {
        let model = model.unwrap_or(default_model);
        list.push(json!({
            "id": id, "label": label, "baseUrl": base, "model": model,
            "tier": "fast", "tools": true, "vision": sees(model), "price": null, "enabled": true,
        }));
    }
    Ok(list.into())
}

/// What a choice changes in the settings (`settings:update`), or what to tell the user. A choice other than the app's
/// own model stops that one.
pub fn patch(settings: &Value, choice: &Choice) -> Result<Value, String> {
    let ai = match choice {
        Choice::Local => json!({ "localModel": true, "preferredFast": "local" }),
        Choice::Off => json!({ "localModel": false, "preferredFast": "off" }),
        Choice::Cloud { id, .. } => {
            let cloud = CLOUDS
                .iter()
                .find(|cloud| cloud.id == id)
                .ok_or("That service isn't offered.")?;
            let list = with_provider(settings, id, cloud.label, cloud.base_url, None, cloud.model)?;
            json!({ "localModel": false, "preferredFast": id, "llmProviders": list })
        }
        Choice::Azure {
            endpoint,
            deployment,
            ..
        } => {
            azure(endpoint)?;
            json!({
                "localModel": false, "preferredFast": "azure", "useAzureOpenAi": true,
                "openAiEndpoint": endpoint, "openAiDeployment": deployment,
            })
        }
        Choice::Ollama { model } => {
            let base = format!("{OLLAMA}/v1");
            let list = with_provider(settings, "ollama", "Ollama", &base, Some(model), model)?;
            json!({ "localModel": false, "preferredFast": "ollama", "llmProviders": list })
        }
    };
    Ok(json!({ "ai": ai }))
}

/// What `llm:act` changes in the settings: only what it names, so that no switch writes back what another one showed;
/// None when the input is not one.
pub fn act_patch(input: &Value) -> Option<Value> {
    let given = |name| input.get(name).filter(|value| !value.is_null());
    let mut patch = json!({});
    if let Some(on) = given("on") {
        patch["ai"]["agentEnabled"] = on.as_bool()?.into();
    }
    if let Some(local_only) = given("localOnly") {
        patch["ai"]["localOnly"] = local_only.as_bool()?.into();
    }
    if let Some(confirm) = given("confirm") {
        let level = confirm
            .as_str()
            .filter(|level| ["ask", "ask-risky"].contains(level))?;
        patch["guardian"] = json!({ "autonomy": level });
    }
    // The Electron app's monthly limit, which this app can only take away.
    if let Some(remove) = given("removeLimit") {
        remove.as_bool().filter(|remove| *remove)?;
        patch["ai"]["monthlyLimitUsd"] = Value::Null;
    }
    (patch != json!({})).then_some(patch)
}

/// The model that the settings name for Ollama.
pub fn ollama_model(settings: &Value) -> Option<String> {
    settings["ai"]["llmProviders"]
        .as_array()?
        .iter()
        .find(|entry| entry["id"] == "ollama")?["model"]
        .as_str()
        .map(str::to_string)
}

/// What the first start says to a user of the Electron app, whom no tour opens for: where the app is, and, while nothing
/// answers beyond the commands, where that is chosen. None where the tour opens.
pub fn welcome(settings: &Value) -> Option<&'static str> {
    if settings["onboarding"]["completed"] != true {
        return None;
    }
    Some(match chosen(settings) {
        Some(_) => "Beekeeper is ready, by the clock.",
        None => {
            "Beekeeper is ready, by the clock. Choose what answers your questions in Settings > AI."
        }
    })
}

/// The choice in use: the preferred model, else the app's own, else the first one set up.
pub fn chosen(settings: &Value) -> Option<String> {
    let ai = &settings["ai"];
    let preferred = ai["preferredFast"].as_str().unwrap_or_default().trim();
    if !preferred.is_empty() {
        return Some(preferred.to_string());
    }
    if ai["localModel"] == true {
        return Some("local".to_string());
    }
    if ai["useAzureOpenAi"] == true {
        return Some("azure".to_string());
    }
    ai["llmProviders"]
        .as_array()?
        .iter()
        .find(|entry| entry["enabled"] != false)?["id"]
        .as_str()
        .map(str::to_string)
}
