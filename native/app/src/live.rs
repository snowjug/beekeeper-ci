//! A live conversation with Gemini from the bar (`live:*`): the page hears him and plays the voice, this holds the
//! socket and does on this PC what the conversation asks, as a spoken request does it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::FetchError;
use beekeeper_core::live::{self, Said};
use beekeeper_core::llm::{self, Provider};
use beekeeper_platform::live::Socket;
use chrono::Local;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::ask;
use crate::models::Models;
use crate::shell::{self, ASSISTANT, Shell};

/// A conversation in which nobody says anything this long is over.
const IDLE: Duration = Duration::from_secs(5 * 60);
/// A conversation lasts at most this long.
const LONGEST: Duration = Duration::from_secs(60 * 60);
const CONNECT: Duration = Duration::from_secs(5);
/// The wait between looks at a socket with nothing to read.
const POLL: Duration = Duration::from_millis(5);
/// After "end the conversation", the longest that its goodbye is waited for.
const FAREWELL: Duration = Duration::from_secs(8);

enum Order {
    /// The microphone's sound, as base64.
    Audio(String),
    /// The page heard him speak.
    Spoke,
    Done {
        id: String,
        name: String,
        result: String,
    },
    Stop,
}

/// The one conversation that is on.
#[derive(Default)]
pub struct Live {
    current: Mutex<Option<(u64, Sender<Order>)>>,
    count: AtomicU64,
}

impl Live {
    fn current(&self) -> MutexGuard<'_, Option<(u64, Sender<Order>)>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, session: Option<u64>, order: Order) {
        if let Some((number, orders)) = self.current().as_ref()
            && session.is_none_or(|session| session == *number)
        {
            let _ = orders.send(order);
        }
    }
}

/// The provider of a conversation, or why there is none (a `LiveUnavailable` of the page). "Keep questions on this PC",
/// a monthly limit, the preference "Off" and a microphone that is switched off each rule it out.
pub fn usable(app: &AppHandle) -> Result<Provider, &'static str> {
    let settings = app.state::<Shell>().settings();
    if settings["voice"]["microphoneAllowed"] == false {
        return Err("mic-off");
    }
    if settings["ai"]["preferredFast"] == "off" {
        return Err("off");
    }
    if llm::stays_here(&settings) {
        return Err("local-only");
    }
    if llm::monthly_limit(&settings).is_some() {
        return Err("limit");
    }
    app.state::<Models>().gemini(&settings).ok_or("no-key")
}

/// `live:status`.
pub fn status(app: &AppHandle) -> Value {
    match usable(app) {
        Ok(_) => json!({ "available": true, "reason": null, "host": live::HOST }),
        Err(reason) => json!({ "available": false, "reason": reason, "host": null }),
    }
}

/// `live:start`: connects and sets the conversation up; what he asked before it began is its first turn.
pub fn start(app: &AppHandle, input: &Value) -> Value {
    let provider = match usable(app) {
        Ok(provider) => provider,
        Err(reason) => return json!({ "ok": false, "reason": reason, "kind": null }),
    };
    let key = provider.key.unwrap_or_default();
    let opened = connect(app, &key, None).and_then(|mut socket| {
        if let Some(first) = input["first"].as_str() {
            socket.send(live::text_turn(first))?;
        }
        Ok(socket)
    });
    let socket = match opened {
        Ok(socket) => socket,
        Err(error) => {
            eprintln!("The live conversation could not start: {error:?}.");
            let refused = matches!(error, FetchError::Status(401 | 403));
            let kind = if refused { "auth" } else { "network" };
            return json!({ "ok": false, "reason": "failed", "kind": kind });
        }
    };
    let state = app.state::<Live>();
    let session = state.count.fetch_add(1, Ordering::Relaxed) + 1;
    let (orders, received) = mpsc::channel();
    if let Some((_, before)) = state.current().replace((session, orders.clone())) {
        let _ = before.send(Order::Stop);
    }
    let conversation = Conversation::new(app.clone(), session, key, orders);
    thread::spawn(move || conversation.run(socket, &received));
    json!({ "ok": true, "session": session, "host": live::HOST })
}

/// `live:audio`.
pub fn audio(app: &AppHandle, input: &Value) -> Result<Value, String> {
    let session = input["session"].as_u64();
    let samples = input["samples"]
        .as_str()
        .filter(|samples| session.is_some() && samples.len() <= 128 * 1024)
        .ok_or("Invalid input for live:audio")?;
    app.state::<Live>()
        .tell(session, Order::Audio(samples.to_string()));
    Ok(Value::Null)
}

/// `live:speech`.
pub fn speech(app: &AppHandle, input: &Value) -> Value {
    app.state::<Live>()
        .tell(input["session"].as_u64(), Order::Spoke);
    Value::Null
}

/// `live:stop`: this one, or whichever is on.
pub fn stop(app: &AppHandle, input: &Value) -> Value {
    app.state::<Live>()
        .tell(input["session"].as_u64(), Order::Stop);
    Value::Null
}

/// A socket that is set up and ready.
fn connect(app: &AppHandle, key: &str, resume: Option<&str>) -> Result<Socket, FetchError> {
    let settings = app.state::<Shell>().settings();
    let language = settings["voice"]["language"].as_str().unwrap_or("auto");
    let now = Local::now().format("%A %Y-%m-%d %H:%M").to_string();
    let mut socket = Socket::open(live::URL, ("x-goog-api-key", key), CONNECT)?;
    socket.send(live::setup(language, &now, resume))?;
    let until = Instant::now() + CONNECT;
    while Instant::now() < until {
        match socket.next()? {
            Some(message) if live::read(&message).contains(&Said::Ready) => return Ok(socket),
            Some(_) => {}
            None => thread::sleep(POLL),
        }
    }
    Err(FetchError::Timeout)
}

fn send(app: &AppHandle, session: u64, mut event: Value) {
    event["session"] = session.into();
    shell::send(app, ASSISTANT, "live:event", event);
}

/// Carries out what the conversation asked, with its cards on the bar. What came of it goes back to the service, but
/// nothing of his own things.
fn act(app: &AppHandle, session: u64, request: &str) -> String {
    let input = json!({ "text": request, "source": "voice" });
    match ask::answer(app, "assistant:submit", &input) {
        Ok(result) => {
            let private = !live::may_tell(request)
                || result["cards"]
                    .as_array()
                    .is_some_and(|cards| cards.iter().any(|card| card["sensitive"] == true));
            let speech = result["speech"].as_str().filter(|said| !said.is_empty());
            let told = match speech {
                _ if private => "Done. What came of it is on his screen.".to_string(),
                Some(speech) => speech.to_string(),
                None => "Done.".to_string(),
            };
            send(app, session, json!({ "type": "cards", "result": result }));
            told
        }
        Err(why) => format!("It did not work: {why}"),
    }
}

struct Conversation {
    app: AppHandle,
    session: u64,
    key: String,
    /// What it asks of this PC, done one after another: a request ends the one before it.
    jobs: Sender<(String, String, String)>,
    /// The number of what it is saying: talking over it mutes that one.
    response: u64,
    speaking: bool,
    /// The length of the voice's audio (base64) and when it began, to know when it has played.
    voice: (usize, Instant),
    heard: String,
    words: String,
    /// With this a lost connection is taken up again.
    handle: Option<String>,
    cancelled: Vec<String>,
    reconnect: bool,
    /// When it was asked to end, and when its goodbye will have played.
    goodbye: Option<Instant>,
    over: Option<Instant>,
    said_at: Instant,
    began: Instant,
}

impl Conversation {
    fn new(app: AppHandle, session: u64, key: String, orders: Sender<Order>) -> Self {
        let (jobs, asked) = mpsc::channel::<(String, String, String)>();
        let worker = app.clone();
        thread::spawn(move || {
            for (id, name, request) in asked {
                let result = act(&worker, session, &request);
                let _ = orders.send(Order::Done { id, name, result });
            }
        });
        Self {
            app,
            session,
            key,
            jobs,
            response: 0,
            speaking: false,
            voice: (0, Instant::now()),
            heard: String::new(),
            words: String::new(),
            handle: None,
            cancelled: Vec::new(),
            reconnect: false,
            goodbye: None,
            over: None,
            said_at: Instant::now(),
            began: Instant::now(),
        }
    }

    fn run(mut self, mut socket: Socket, received: &Receiver<Order>) {
        let reason = loop {
            while let Ok(order) = received.try_recv() {
                let sent = match order {
                    Order::Audio(data) => socket.send(live::audio(&data)),
                    Order::Spoke => {
                        self.said_at = Instant::now();
                        Ok(())
                    }
                    Order::Done { id, name, result } => {
                        self.said_at = Instant::now();
                        if self.cancelled.contains(&id) {
                            Ok(())
                        } else {
                            socket.send(live::tool_response(&id, &name, &result))
                        }
                    }
                    Order::Stop => {
                        socket.close();
                        return;
                    }
                };
                self.reconnect |= sent.is_err();
            }
            match socket.next() {
                Ok(Some(message)) => {
                    for said in live::read(&message) {
                        self.heed(&mut socket, said);
                    }
                }
                Ok(None) => thread::sleep(POLL),
                Err(_) => self.reconnect = true,
            }
            if self.reconnect {
                self.reconnect = false;
                let resumed = self
                    .handle
                    .take()
                    .and_then(|handle| connect(&self.app, &self.key, Some(&handle)).ok());
                match resumed {
                    Some(next) => socket = next,
                    None => break "network",
                }
            }
            let farewell = self.goodbye.is_some_and(|at| at.elapsed() >= FAREWELL);
            if farewell || self.over.is_some_and(|until| Instant::now() >= until) {
                break "ended";
            }
            if self.said_at.elapsed() >= IDLE {
                break "idle";
            }
            if self.began.elapsed() >= LONGEST {
                break "deadline";
            }
        };
        socket.close();
        let state = self.app.state::<Live>();
        {
            let mut current = state.current();
            if current
                .as_ref()
                .is_none_or(|(number, _)| *number != self.session)
            {
                return;
            }
            *current = None;
        }
        if reason == "network" {
            send(
                &self.app,
                self.session,
                json!({ "type": "error", "kind": "network" }),
            );
        }
        send(
            &self.app,
            self.session,
            json!({ "type": "ended", "reason": reason }),
        );
    }

    fn heed(&mut self, socket: &mut Socket, said: Said) {
        let response = |number: u64| format!("r{number}");
        match said {
            Said::Audio(data) => {
                if !self.speaking {
                    self.speaking = true;
                    self.response += 1;
                    self.voice = (0, Instant::now());
                }
                self.voice.0 += data.len();
                self.said_at = Instant::now();
                let id = response(self.response);
                let audio = json!({ "type": "audio", "responseId": id, "samples": data });
                send(&self.app, self.session, audio);
            }
            Said::Heard(text) => {
                self.heard.push_str(&text);
                self.said_at = Instant::now();
            }
            Said::Words(text) => {
                self.words.push_str(&text);
                let words = json!({ "type": "words", "text": self.words });
                send(&self.app, self.session, words);
            }
            Said::Interrupted => {
                let mute = json!({ "type": "mute", "responseId": response(self.response) });
                send(&self.app, self.session, mute);
                self.speaking = false;
                self.words.clear();
            }
            Said::TurnDone => {
                self.speaking = false;
                self.words.clear();
                if !self.heard.is_empty() {
                    let heard = json!({ "type": "heard", "text": std::mem::take(&mut self.heard) });
                    send(&self.app, self.session, heard);
                }
                if self.goodbye.is_some() {
                    // 4 base64 characters are 3 bytes, and 2 bytes are a sample.
                    let samples = self.voice.0 as u64 * 3 / 8;
                    let played = Duration::from_millis(samples * 1000 / u64::from(live::RATE));
                    self.over = Some(self.voice.1 + played);
                }
            }
            Said::Call { id, name, args } => self.call(socket, id, name, &args),
            Said::Cancelled(ids) => self.cancelled.extend(ids),
            Said::GoAway => self.reconnect = true,
            Said::Handle(handle) => self.handle = Some(handle),
            Said::Ready => {}
        }
    }

    fn call(&mut self, socket: &mut Socket, id: String, name: String, args: &Value) {
        self.said_at = Instant::now();
        let answer = match name.as_str() {
            live::DO => {
                let request = args["request"].as_str().unwrap_or_default().to_string();
                let _ = self.jobs.send((id, name, request));
                return;
            }
            live::END => {
                self.goodbye = Some(Instant::now());
                "Done."
            }
            _ => "There is no such tool.",
        };
        self.reconnect |= socket
            .send(live::tool_response(&id, &name, answer))
            .is_err();
    }
}
