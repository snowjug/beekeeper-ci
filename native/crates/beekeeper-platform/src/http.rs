//! https with the system's TLS and certificate store: JSON requests, and the downloads of the models.

use std::io::{self, Read};
use std::sync::LazyLock;
use std::time::Duration;

use beekeeper_core::actions::FetchError;
use beekeeper_core::download::{STALL, Transport};
use serde_json::Value;
use ureq::Error;
use ureq::Timeout;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub(crate) fn tls() -> TlsConfig {
    TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build()
}

/// The app's name to the services that ask for one.
const USER_AGENT: &str = concat!(
    "Beekeeper/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/snowjug/Beekeeper)"
);

pub(crate) fn get_json(url: &str, timeout: Duration) -> Result<Value, FetchError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls())
        .https_only(true)
        .timeout_global(Some(timeout))
        .build()
        .into();
    agent
        .get(url)
        .header("accept", "application/json")
        .call()
        .map_err(fetch_error)?
        .body_mut()
        .read_json()
        .map_err(fetch_error)
}

/// `get_json` with query parameters, following no redirect and reading at most `limit` bytes. An answer that is larger
/// or no JSON is `FetchError::Json`.
pub(crate) fn search_json(
    url: &str,
    query: &[(&str, &str)],
    timeout: Duration,
    limit: u64,
) -> Result<Value, FetchError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls())
        .https_only(true)
        .max_redirects(0)
        .user_agent(USER_AGENT)
        .timeout_global(Some(timeout))
        .build()
        .into();
    let mut request = agent.get(url).header("accept", "application/json");
    for (key, value) in query {
        request = request.query(key, value);
    }
    let text = request
        .call()
        .map_err(fetch_error)?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_string()
        .map_err(|error| match error {
            Error::BodyExceedsLimit(_) => FetchError::Json,
            error => fetch_error(error),
        })?;
    serde_json::from_str(&text).map_err(|_| FetchError::Json)
}

fn fetch_error(error: Error) -> FetchError {
    match error {
        Error::StatusCode(status) => FetchError::Status(status),
        Error::Timeout(_) => FetchError::Timeout,
        Error::Json(_) => FetchError::Json,
        _ => FetchError::Network,
    }
}

/// Whether a model service takes a key, as far as asking it for its models tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCheck {
    Taken,
    Refused,
    Unreachable,
}

/// Asks the service at `base` (https) for its models with `key`; Claude's API takes it as `x-api-key`.
pub fn check_key(base: &str, key: &str, claude: bool) -> KeyCheck {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls())
        .https_only(true)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let request = agent.get(format!("{base}/models"));
    let request = if claude {
        request
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
    } else {
        request.header("authorization", format!("Bearer {key}"))
    };
    match request.call() {
        Ok(response) => verdict(response.status().as_u16()),
        Err(_) => KeyCheck::Unreachable,
    }
}

/// Only a success takes a key. Gemini refuses a wrong one with 400; a 404 is an address with no such API.
fn verdict(status: u16) -> KeyCheck {
    match status {
        200..=299 => KeyCheck::Taken,
        400 | 401 | 403 | 404 => KeyCheck::Refused,
        _ => KeyCheck::Unreachable,
    }
}

/// The agent of the requests to cloud services, one for all: the connection that heard a request (Groq) is used again by
/// the model that answers it, with no second handshake. Each request sets its own limits.
pub(crate) static CLOUD: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .tls_config(tls())
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .into()
});

/// Posts to a cloud service with the user's key: https only, and no redirect is followed, so that the key goes to that
/// address and nowhere else. The status, and at most `most` bytes of a successful answer; a refusal's is not read.
pub fn post_cloud(
    url: &str,
    headers: &[(&'static str, String)],
    body: &[u8],
    timeout: Duration,
    most: u64,
) -> Result<(u16, Vec<u8>), FetchError> {
    let failed = |error: Error| match error {
        Error::Timeout(_) => FetchError::Timeout,
        _ => FetchError::Network,
    };
    let mut request = CLOUD
        .post(url)
        .config()
        .https_only(true)
        .timeout_global(Some(timeout))
        .build();
    for (name, value) in headers {
        request = request.header(*name, value.as_str());
    }
    let mut response = request.send(body).map_err(failed)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Ok((status, Vec::new()));
    }
    let answer = response
        .body_mut()
        .with_config()
        .limit(most)
        .read_to_vec()
        .map_err(failed)?;
    Ok((status, answer))
}

/// The models of the Ollama at `address` (this PC), none where it doesn't run.
pub fn ollama_models(address: &str) -> Vec<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_millis(500)))
        .build()
        .into();
    let Ok(mut response) = agent.get(format!("{address}/api/tags")).call() else {
        return Vec::new();
    };
    let listed: Value = response.body_mut().read_json().unwrap_or_default();
    listed["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| model["name"].as_str())
        .map(str::to_string)
        .collect()
}

/// The downloads' https: redirects followed (to https only), and a stall timeout on each wait rather than on the whole,
/// as the files are large. A proxy is taken from `HTTPS_PROXY` and the like.
pub struct Https(ureq::Agent);

impl Https {
    pub fn new() -> Self {
        let agent = ureq::Agent::config_builder()
            .tls_config(tls())
            .https_only(true)
            .http_status_as_error(false)
            .timeout_resolve(Some(STALL))
            .timeout_connect(Some(STALL))
            .timeout_recv_response(Some(STALL))
            .timeout_per_read(Some(STALL))
            .build()
            .into();
        Self(agent)
    }
}

impl Default for Https {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for Https {
    fn get(&self, url: &str, from: u64) -> io::Result<(u16, Box<dyn Read + Send>)> {
        // The bytes as they are on the server: their size and checksum are pinned.
        let mut request = self.0.get(url).header("accept-encoding", "identity");
        if from > 0 {
            request = request.header("range", format!("bytes={from}-"));
        }
        let response = request.call().map_err(|error| match error {
            // Not reaching the server at all is not a stall.
            Error::Timeout(Timeout::Resolve | Timeout::Connect) => {
                io::ErrorKind::NotConnected.into()
            }
            Error::Timeout(_) => io::ErrorKind::TimedOut.into(),
            error => error.into_io(),
        })?;
        let status = response.status().as_u16();
        Ok((status, Box::new(Body(response.into_body().into_reader()))))
    }
}

/// A body whose stall is an error of kind `TimedOut`, as `Transport` wants it.
struct Body<R>(R);

impl<R: Read> Read for Body<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf).map_err(|error| {
            let timed_out = error
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<Error>())
                .is_some_and(|inner| matches!(inner, Error::Timeout(_)));
            if timed_out {
                io::ErrorKind::TimedOut.into()
            } else {
                error
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{KeyCheck, verdict};

    #[test]
    fn only_a_success_takes_a_key() {
        assert_eq!(verdict(200), KeyCheck::Taken);
        for status in [400, 401, 403, 404] {
            assert_eq!(verdict(status), KeyCheck::Refused, "{status}");
        }
        for status in [301, 429, 500, 503] {
            assert_eq!(verdict(status), KeyCheck::Unreachable, "{status}");
        }
    }
}
