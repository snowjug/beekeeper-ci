//! The request to a language model, whose answer is read line by line as it comes. It is read on a thread of its own, so
//! that a stop is not kept waiting for a slow server; that thread ends the connection once nobody reads its lines. A stop
//! that comes before the words are sent keeps them here, and only a successful answer's lines are given.

use std::io::{self, BufRead, BufReader, Cursor, Read};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::FetchError;
use beekeeper_core::smart::Post;
use ureq::{Error, SendBody};

use crate::process::{Gate, stopped};

/// A server on this PC may take a while to read a long prompt the first time.
const FIRST_ANSWER: Duration = Duration::from_secs(60);
/// The longest that a whole answer may take; longer for a long text, whose answer may be as long as it.
const WHOLE_ANSWER: Duration = Duration::from_secs(120);
const LONG_ANSWER: Duration = Duration::from_secs(360);
const LONG_BODY: usize = 16 * 1024;
/// The most that is read of a streamed answer, most of which is the framing of each token.
const MAX_ANSWER: u64 = 16 * 1024 * 1024;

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

/// What is sent, read only while the request is still wanted.
struct Wanted {
    body: Cursor<Vec<u8>>,
    gate: Gate,
}

impl Read for Wanted {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.gate.is_stopped() {
            return Err(io::Error::other("The request was stopped."));
        }
        self.body.read(into)
    }
}

/// Sends the request, asking at each piece of the body whether it is still wanted: a stop that comes while the server is
/// being reached keeps the words here.
fn send(
    agent: &ureq::Agent,
    post: Post,
    gate: Gate,
) -> Result<ureq::http::Response<ureq::Body>, Error> {
    let whole = if post.body.len() > LONG_BODY {
        LONG_ANSWER
    } else {
        WHOLE_ANSWER
    };
    let mut request = agent
        .post(&post.url)
        .config()
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_recv_response(Some(FIRST_ANSWER))
        .timeout_global(Some(whole))
        .build();
    for (name, value) in post.headers {
        request = request.header(name, value);
    }
    let body = Wanted {
        body: Cursor::new(post.body.into_bytes()),
        gate,
    };
    // A length of its own: a body that is read as it goes is otherwise sent in chunks.
    request = request.header("content-length", body.body.get_ref().len().to_string());
    request.send(SendBody::from_owned_reader(body))
}

/// Posts the request (redirects are not followed: a key goes to the address that was set up and nowhere else), giving
/// each line of a successful answer to `line` until it says false; the HTTP status. Nothing is sent for a request that
/// was stopped.
pub(crate) fn post_lines(
    post: &Post,
    line: &mut dyn FnMut(&str) -> bool,
) -> Result<u16, FetchError> {
    if stopped() {
        return Err(FetchError::Network);
    }
    // A server on this PC is asked directly, whatever proxy the environment names; a cloud service over the shared agent.
    let agent = if post.url.starts_with("http://") {
        ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .max_redirects(0)
                .max_redirects_will_error(false)
                .http_status_as_error(false)
                .proxy(None)
                .build(),
        )
    } else {
        crate::http::CLOUD.clone()
    };
    let patience = post.patience;
    let post = post.clone();
    let gate = Gate::current();
    let (sender, parts) = mpsc::sync_channel(64);
    thread::spawn(move || {
        let response = match send(&agent, post, gate) {
            Ok(response) => response,
            Err(error) => {
                let _ = sender.send(Part::Failed(failed(error)));
                return;
            }
        };
        let status = response.status().as_u16();
        // What a refusal says is no answer of the model's: none of it is acted on.
        if (200..300).contains(&status) {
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
        }
        let _ = sender.send(Part::Status(status));
    });
    let (asked, mut answering) = (Instant::now(), false);
    loop {
        if stopped() {
            return Err(FetchError::Network);
        }
        match parts.recv_timeout(Duration::from_millis(20)) {
            Ok(Part::Line(text)) => {
                answering |= text.starts_with("data:");
                if !line(&text) {
                    return Err(FetchError::Network);
                }
            }
            Ok(Part::Status(status)) => return Ok(status),
            Ok(Part::Failed(error)) => return Err(error),
            // Left for the next model: the connection ends once it finds nobody reading.
            Err(RecvTimeoutError::Timeout)
                if !answering && patience.is_some_and(|patience| asked.elapsed() >= patience) =>
            {
                return Err(FetchError::Timeout);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(FetchError::Network),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use super::*;
    use crate::process::stopping;

    /// The whole request, head and body: closing with bytes of it unread resets the connection on Windows, before the
    /// answer is read.
    fn read_request(stream: &mut TcpStream) {
        let mut seen = Vec::new();
        let mut chunk = [0; 4096];
        loop {
            if let Some(end) = seen.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&seen[..end]).to_ascii_lowercase();
                let length = head
                    .lines()
                    .find_map(|header| header.strip_prefix("content-length:"))
                    .and_then(|value| value.trim().parse().ok())
                    .unwrap_or(0_usize);
                if seen.len() >= end + 4 + length {
                    return;
                }
            }
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(read) => seen.extend_from_slice(&chunk[..read]),
            }
        }
    }

    /// A server on this PC that answers one request with `answer`, then keeps the connection for `held`.
    fn server(answer: &'static str, held: Duration) -> Post {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_request(&mut stream);
            let _ = stream.write_all(answer.as_bytes());
            let _ = stream.flush();
            thread::sleep(held);
        });
        Post {
            url: format!("http://127.0.0.1:{port}/v1/chat/completions"),
            headers: vec![("content-type", "application/json".into())],
            body: "{}".into(),
            patience: None,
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
    fn what_a_refusal_says_is_not_given() {
        const BROKEN: &str = "HTTP/1.1 500 Internal Server Error\r\ncontent-type: text/event-stream\r\n\
            connection: close\r\n\r\ndata: {\"a\":1}\n\ndata: [DONE]\n\n";
        let mut lines = 0;
        let status = post_lines(&server(BROKEN, Duration::ZERO), &mut |_| {
            lines += 1;
            true
        });
        assert_eq!((status, lines), (Ok(500), 0));
    }

    #[test]
    fn a_stopped_request_is_not_sent_and_a_stop_while_connecting_keeps_the_words() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let post = Post {
            url: format!(
                "http://{}/v1/chat/completions",
                listener.local_addr().unwrap()
            ),
            headers: vec![("content-type", "application/json".into())],
            body: "{\"words\":\"canary\"}".into(),
            patience: None,
        };
        let status = stopping(|| true, || post_lines(&post, &mut |_| true));
        assert!(status.is_err());
        listener.set_nonblocking(true).unwrap();
        thread::sleep(Duration::from_millis(200));
        assert!(listener.accept().is_err(), "nothing connects");
        listener.set_nonblocking(false).unwrap();

        // A stop that the sending thread only sees once it has reached the server.
        let received = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut seen = Vec::new();
            let _ = stream.read_to_end(&mut seen);
            String::from_utf8_lossy(&seen).into_owned()
        });
        let gate = stopping(|| true, Gate::current);
        let agent = ureq::Agent::new_with_defaults();
        assert!(send(&agent, post, gate).is_err());
        drop(agent);
        let seen = received.join().unwrap();
        assert!(!seen.contains("canary"), "{seen}");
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
