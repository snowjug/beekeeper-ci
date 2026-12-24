//! The language models that the user set up, for the smart path: OpenAI-compatible addresses, in the order to try them.
//! Where a key may go and what counts as on this PC are the Electron app's rules (`src/shared/ai/providers.ts`,
//! `src/main/ai/registry.ts`).

use serde_json::Value;
use url::{Host, Url};

use crate::setup;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    pub id: String,
    /// The API, without a trailing slash (`https://api.openai.com/v1`): `{base_url}/chat/completions`.
    pub base_url: String,
    pub model: String,
    /// Sent as `Authorization: Bearer`.
    pub key: Option<String>,
    /// Nothing that is sent leaves this PC.
    pub local: bool,
}

fn on_this_pc(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// The address of a model server, without trailing slashes, or None where a key must not go: https, or http for a server
/// on this PC, with no user name, password, query or fragment (`safeBaseUrl`).
pub fn base_url(value: &str) -> Option<String> {
    let url = Url::parse(value.trim()).ok()?;
    let bare = url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none_or(str::is_empty)
        && url.fragment().is_none_or(str::is_empty);
    let safe = url.scheme() == "https" || url.scheme() == "http" && on_this_pc(&url);
    (bare && safe).then(|| url.as_str().trim_end_matches(['/', '?', '#']).to_string())
}

/// Where an address leads (scheme, host and port), which a saved key is bound to (`originOfAddress`).
pub fn origin(address: &str) -> Option<String> {
    let origin = Url::parse(address.trim()).ok()?.origin();
    origin.is_tuple().then(|| origin.ascii_serialization())
}

/// Ollama answers its cloud models at its address on this PC and sends what it is asked on to its own servers.
pub fn passed_on(model: &str) -> bool {
    let model = model.to_ascii_lowercase();
    model.ends_with(":cloud") || model.ends_with("-cloud")
}

/// Azure's OpenAI-compatible address of a resource's endpoint, on the same host.
pub(crate) fn azure_base(endpoint: &str) -> Option<String> {
    let mut url = Url::parse(endpoint).ok()?;
    let path = {
        let parts: Vec<&str> = url
            .path()
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        let mut kept = parts.as_slice();
        for given in ["v1", "openai"] {
            if let Some((last, rest)) = kept.split_last()
                && *last == given
            {
                kept = rest;
            }
        }
        [kept, &["openai", "v1"]].concat().join("/")
    };
    url.set_path(&path);
    Some(url.to_string())
}

/// Whether the user's questions stay on this PC: "Keep questions on this PC", or a model on this PC chosen (the app's
/// own, or one of Ollama's that runs here), which the setup offers as keeping them here.
pub fn stays_here(settings: &Value) -> bool {
    let ai = &settings["ai"];
    let preferred = ai["preferredFast"].as_str().unwrap_or_default().trim();
    ai["localOnly"] == true
        || preferred == "local"
        || (preferred.is_empty() && ai["localModel"] == true)
        || (setup::chosen(settings).as_deref() == Some("ollama") && ollama_runs_here(ai))
}

/// Whether the chosen Ollama runs on this PC: unless its entry names one of Ollama's cloud models or another machine.
/// Turned off, it is still what was chosen.
fn ollama_runs_here(ai: &Value) -> bool {
    ai["llmProviders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["id"] == "ollama")
        .all(|entry| {
            let url = base_url(entry["baseUrl"].as_str().unwrap_or_default())
                .and_then(|base| Url::parse(&base).ok());
            !passed_on(entry["model"].as_str().unwrap_or_default().trim())
                && url.is_none_or(|url| on_this_pc(&url))
        })
}

/// The Electron app's monthly limit on models in the cloud, which this app cannot count: while it is set, none is asked.
pub fn monthly_limit(settings: &Value) -> Option<f64> {
    settings["ai"]["monthlyLimitUsd"].as_f64()
}

/// What a model is asked for.
#[derive(Clone, Copy, PartialEq)]
enum Needs {
    /// The smart path's tool calls.
    Tools,
    /// A look at a picture.
    Vision,
    /// An answer in words: any model.
    Words,
}

/// The models to ask, in the order to try them: the preferred one, Azure, the others as they are listed and `local` (the
/// app's own model server) last. A model in the cloud is left out without its key, and every one of them while the
/// questions stay on this PC (`stays_here`); all are with the preference "off" (the setup's "no smart answers"). `key` is
/// the saved key of a name (`openai` for Azure, else `llm:<id>`) for an address.
pub fn providers(
    settings: &Value,
    key: impl Fn(&str, &str) -> Option<String>,
    local: Option<Provider>,
) -> Vec<Provider> {
    listed(settings, key, local, Needs::Tools)
}

/// The models that can look at a picture, in the order of `providers`; the app's own model cannot.
pub fn vision_providers(
    settings: &Value,
    key: impl Fn(&str, &str) -> Option<String>,
) -> Vec<Provider> {
    listed(settings, key, None, Needs::Vision)
}

/// The models that answer in words, in the order of `providers`, also those that cannot call tools.
pub fn word_providers(
    settings: &Value,
    key: impl Fn(&str, &str) -> Option<String>,
    local: Option<Provider>,
) -> Vec<Provider> {
    listed(settings, key, local, Needs::Words)
}

fn listed(
    settings: &Value,
    key: impl Fn(&str, &str) -> Option<String>,
    local: Option<Provider>,
    needs: Needs,
) -> Vec<Provider> {
    let ai = &settings["ai"];
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_string();
    let preferred = text(&ai["preferredFast"]);
    if preferred == "off" {
        return Vec::new();
    }
    let saved = |name: &str, base: &str| key(name, base).filter(|key| !key.is_empty());
    let mut found = Vec::new();
    if ai["useAzureOpenAi"] == true
        && (needs != Needs::Vision || ai["azureVision"] != false)
        && let Some(endpoint) = base_url(&text(&ai["openAiEndpoint"]))
        && endpoint.starts_with("https://")
        && let Some(base) = azure_base(&endpoint)
    {
        let model = text(&ai["openAiDeployment"]);
        if let Some(key) = saved("openai", &base)
            && !model.is_empty()
        {
            found.push(Provider {
                id: "azure".into(),
                base_url: base,
                model,
                key: Some(key),
                local: false,
            });
        }
    }
    for entry in ai["llmProviders"].as_array().into_iter().flatten() {
        let able = match needs {
            Needs::Tools => entry["tools"] != false,
            Needs::Vision => entry["vision"] == true,
            Needs::Words => true,
        };
        if entry["enabled"] == false || !able {
            continue;
        }
        let (id, model) = (text(&entry["id"]), text(&entry["model"]));
        let Some(base) = base_url(&text(&entry["baseUrl"])) else {
            continue;
        };
        let here = Url::parse(&base).is_ok_and(|url| on_this_pc(&url));
        let key = saved(&format!("llm:{id}"), &base);
        if id.is_empty() || model.is_empty() || (!here && key.is_none()) {
            continue;
        }
        found.push(Provider {
            local: here && !passed_on(&model),
            id,
            base_url: base,
            model,
            key,
        });
    }
    found.extend(local);
    // Pictures have their own rule (`vision::may_send`), which says why.
    if stays_here(settings) || (needs == Needs::Tools && monthly_limit(settings).is_some()) {
        found.retain(|provider| provider.local);
    }
    found.sort_by_key(|provider| provider.id != preferred);
    found
}
