//! The socket of a live conversation: a websocket to the service, which one thread writes and reads without waiting.

use std::io;
use std::net::{TcpStream, ToSocketAddrs as _};
use std::time::Duration;

use beekeeper_core::actions::FetchError;
use tungstenite::client::IntoClientRequest as _;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{HandshakeError, Message, WebSocket};

pub struct Socket(WebSocket<MaybeTlsStream<TcpStream>>);

impl Socket {
    /// Connects to `url` (`wss:`, or `ws:` for a server on this PC) with the key in `header`, each step in `timeout`.
    pub fn open(
        url: &str,
        header: (&'static str, &str),
        timeout: Duration,
    ) -> Result<Self, FetchError> {
        let mut request = url.into_client_request().map_err(|_| FetchError::Network)?;
        let value = header.1.parse().map_err(|_| FetchError::Network)?;
        request.headers_mut().insert(header.0, value);
        let uri = request.uri();
        let host = uri.host().ok_or(FetchError::Network)?.to_string();
        let plain = uri.scheme_str() == Some("ws");
        let port = uri.port_u16().unwrap_or(if plain { 80 } else { 443 });
        let stream = (host.as_str(), port)
            .to_socket_addrs()
            .ok()
            .and_then(|mut addresses| {
                addresses.find_map(|address| TcpStream::connect_timeout(&address, timeout).ok())
            })
            .ok_or(FetchError::Network)?;
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .map_err(|_| FetchError::Network)?;
        let (socket, _) =
            tungstenite::client_tls(request, stream).map_err(|error| match error {
                HandshakeError::Interrupted(_) => FetchError::Timeout,
                HandshakeError::Failure(tungstenite::Error::Http(response)) => {
                    FetchError::Status(response.status().as_u16())
                }
                HandshakeError::Failure(_) => FetchError::Network,
            })?;
        let tcp = match socket.get_ref() {
            MaybeTlsStream::Plain(stream) => stream,
            MaybeTlsStream::NativeTls(stream) => stream.get_ref(),
            _ => return Err(FetchError::Network),
        };
        tcp.set_nonblocking(true).map_err(|_| FetchError::Network)?;
        Ok(Self(socket))
    }

    /// Queues a message and writes what can be written now; the rest goes with the next `next`.
    pub fn send(&mut self, text: String) -> Result<(), FetchError> {
        match self.0.send(Message::text(text)) {
            Err(error) if !waits(&error) => Err(FetchError::Network),
            _ => Ok(()),
        }
    }

    /// The next message of the service, or none when none has come yet.
    pub fn next(&mut self) -> Result<Option<String>, FetchError> {
        if let Err(error) = self.0.flush()
            && !waits(&error)
        {
            return Err(FetchError::Network);
        }
        match self.0.read() {
            Ok(Message::Text(text)) => Ok(Some(text.as_str().to_string())),
            // The service also sends its JSON in binary frames.
            Ok(Message::Binary(bytes)) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Ok(Message::Close(frame)) => {
                if let Some(frame) = frame {
                    eprintln!(
                        "The service closed the conversation: {} {}",
                        frame.code, frame.reason
                    );
                }
                Err(FetchError::Network)
            }
            Ok(_) => Ok(None),
            Err(error) if waits(&error) => Ok(None),
            Err(_) => Err(FetchError::Network),
        }
    }

    pub fn close(&mut self) {
        let _ = self.0.close(None);
        let _ = self.0.flush();
    }
}

fn waits(error: &tungstenite::Error) -> bool {
    matches!(error, tungstenite::Error::Io(error) if error.kind() == io::ErrorKind::WouldBlock)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;
    use std::time::Instant;

    use tungstenite::handshake::server::{ErrorResponse, Request, Response};

    use super::*;

    #[test]
    fn the_key_goes_in_a_header_and_messages_go_both_ways() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}/live", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut key = String::new();
            #[allow(clippy::result_large_err)]
            let keyed =
                |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
                    key = request.headers()["x-goog-api-key"].to_str().unwrap().into();
                    Ok(response)
                };
            let mut socket = tungstenite::accept_hdr(stream, keyed).unwrap();
            let got = socket.read().unwrap().into_text().unwrap();
            socket
                .send(Message::binary(format!("got {got}").into_bytes()))
                .unwrap();
            let _ = socket.close(None);
            key
        });
        let mut socket =
            Socket::open(&url, ("x-goog-api-key", "k1"), Duration::from_secs(5)).unwrap();
        assert_eq!(socket.next(), Ok(None));
        socket.send("hello".into()).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        let mut got = Vec::new();
        while Instant::now() < until {
            match socket.next() {
                Ok(Some(message)) => got.push(message),
                Ok(None) => thread::sleep(Duration::from_millis(5)),
                Err(_) => break,
            }
        }
        assert_eq!(got, ["got hello"]);
        assert_eq!(server.join().unwrap(), "k1");
    }
}
