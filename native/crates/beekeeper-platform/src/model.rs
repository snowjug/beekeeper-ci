//! The request to a language model, whose answer is read line by line as it comes. It is read on a thread of its own, so
//! that a stop is not kept waiting for a slow server; that thread ends the connection once nobody reads its lines.

use std::io::{BufRead, BufReader, Read};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use beekeeper_core::actions::FetchError;
use beekeeper_core::smart::Post;
use ureq::Error;

use crate::process::stopped;

/// A server on this PC may take a while to read a long prompt the first time.
const FIRST_ANSWER: Duration = Duration::from_secs(60);
/// The longest that a whole answer may take.
const WHOLE_ANSWER: Duration = Duration::from_secs(120);
const MAX_ANSWER: u64 = 1024 * 1024;

enum Part {
    Line(String),
    Status(u16),
    Failed(FetchError),
}

fn failed(error: Error) -> FetchError {
    match error {
        Error::Timeout(_) => FetchError::Timeout,
        _ => FetchError::Network,
    }
}

/// Posts the request (redirects are not followed: a key goes to the address that was set up and nowhere else), giving
/// each line of the answer to `line` until it says false; the HTTP status.
pub(crate) fn post_lines(
    post: &Post,
    line: &mut dyn FnMut(&str) -> bool,
) -> Result<u16, FetchError> {
    let mut config = ureq::Agent::config_builder()
        .tls_config(crate::http::tls())
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_recv_response(Some(FIRST_ANSWER))
        .timeout_global(Some(WHOLE_ANSWER));
    // A server on this PC is asked directly, whatever proxy the environment names.
    if post.url.starts_with("http://") {
        config = config.proxy(None);
    }
    let agent: ureq::Agent = config.build().into();
    let (url, headers, body) = (post.url.clone(), post.headers.clone(), post.body.clone());
    let (sender, parts) = mpsc::sync_channel(64);
    thread::spawn(move || {
        let mut request = agent.post(&url);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let response = match request.send(body.as_str()) {
            Ok(response) => response,
            Err(error) => {
                let _ = sender.send(Part::Failed(failed(error)));
                return;
            }
        };
        let status = response.status().as_u16();
        let reader = BufReader::new(response.into_body().into_reader().take(MAX_ANSWER));
        for text in reader.lines() {
            let Ok(text) = text else {
                let _ = sender.send(Part::Failed(FetchError::Network));
                return;
            };
            if sender.send(Part::Line(text)).is_err() {
                return;
            }
        }
        let _ = sender.send(Part::Status(status));
    });
    loop {
        if stopped() {
            return Err(FetchError::Network);
        }
        match parts.recv_timeout(Duration::from_millis(20)) {
            Ok(Part::Line(text)) => {
                if !line(&text) {
                    return Err(FetchError::Network);
                }
            }
            Ok(Part::Status(status)) => return Ok(status),
            Ok(Part::Failed(error)) => return Err(error),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(FetchError::Network),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use super::*;
    use crate::process::stopping;

    /// A server on this PC that answers one request with `answer`, then keeps the connection for `held`.
    fn server(answer: &'static str, held: Duration) -> Post {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut seen = [0; 4096];
            let _ = stream.read(&mut seen);
            let _ = stream.write_all(answer.as_bytes());
            let _ = stream.flush();
            thread::sleep(held);
        });
        Post {
            url: format!("http://127.0.0.1:{port}/v1/chat/completions"),
            headers: vec![("content-type", "application/json".into())],
            body: "{}".into(),
        }
    }

    const EVENTS: &str = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n\
        data: {\"a\":1}\n\ndata: [DONE]\n\n";

    #[test]
    fn the_lines_of_the_answer_are_given_as_they_come_and_a_redirect_is_not_followed() {
        let mut lines = Vec::new();
        let status = post_lines(&server(EVENTS, Duration::ZERO), &mut |text| {
            lines.push(text.to_string());
            true
        });
        assert_eq!(status, Ok(200));
        assert_eq!(lines, ["data: {\"a\":1}", "", "data: [DONE]", ""]);
        const MOVED: &str = "HTTP/1.1 307 Temporary Redirect\r\nlocation: http://127.0.0.1:1/\r\n\
            content-length: 0\r\nconnection: close\r\n\r\n";
        let moved = post_lines(&server(MOVED, Duration::ZERO), &mut |_| true);
        assert_eq!(moved, Ok(307));
    }

    #[test]
    fn a_stop_is_not_kept_waiting_for_a_silent_server() {
        let pressed = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&pressed);
        let post = server("HTTP/1.1 200 OK\r\n\r\ndata: 1\n", Duration::from_secs(10));
        let started = Instant::now();
        let status = stopping(
            move || seen.load(Ordering::SeqCst),
            || {
                post_lines(&post, &mut |_| {
                    pressed.store(true, Ordering::SeqCst);
                    true
                })
            },
        );
        assert!(status.is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
