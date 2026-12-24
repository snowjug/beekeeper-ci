//! The language models that the user set up, for the smart path: OpenAI-compatible addresses, in the order to try them.
//! Where a key may go and what counts as on this PC are the Electron app's rules (`src/shared/ai/providers.ts`,
//! `src/main/ai/registry.ts`).

use serde_json::Value;
use url::{Host, Url};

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
fn passed_on(model: &str) -> bool {
    let model = model.to_ascii_lowercase();
    model.ends_with(":cloud") || model.ends_with("-cloud")
}

/// Azure's OpenAI-compatible address of a resource's endpoint.
fn azure_base(endpoint: &str) -> String {
    let resource = endpoint.trim_end_matches("/v1").trim_end_matches("/openai");
    format!("{resource}/openai/v1")
}

/// The models to ask, in the order to try them: the preferred one, Azure, the others as they are listed and `local` (the
/// app's own model server) last. A model in the cloud is left out without its key, and every one of them with "keep
/// questions on this PC". `key` is the saved key of a name (`openai` for Azure, else `llm:<id>`) for an address.
pub fn providers(
    settings: &Value,
    key: impl Fn(&str, &str) -> Option<String>,
    local: Option<Provider>,
) -> Vec<Provider> {
    let ai = &settings["ai"];
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_string();
    let saved = |name: &str, base: &str| key(name, base).filter(|key| !key.is_empty());
    let mut found = Vec::new();
    if ai["useAzureOpenAi"] == true
        && let Some(endpoint) = base_url(&text(&ai["openAiEndpoint"]))
        && endpoint.starts_with("https://")
    {
        let model = text(&ai["openAiDeployment"]);
        let base = azure_base(&endpoint);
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
        // The smart path asks for tool calls.
        if entry["enabled"] == false || entry["tools"] == false {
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
    if ai["localOnly"] == true {
        found.retain(|provider| provider.local);
    }
    let preferred = text(&ai["preferredFast"]);
    found.sort_by_key(|provider| provider.id != preferred);
    found
}
