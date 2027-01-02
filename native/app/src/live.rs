//! A live conversation with Gemini from the bar (`live:*`): the page hears him and plays the voice, this holds the
//! socket and does on this PC what the conversation asks (`actions::live_call`).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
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
/// How often a conversation asks whether it may still go on.
const CHECK: Duration = Duration::from_secs(3);
/// His words are transcribed apart from the calls: one that comes before them waits this long for them, and after a
/// piece of them this much longer for the rest.
const WORDS_WAIT: Duration = Duration::from_millis(800);
const WORDS_SETTLE: Duration = Duration::from_millis(250);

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

/// A call of the conversation, for the thread that does one after another.
struct Job {
    id: String,
    name: String,
    args: Value,
    /// His words that it answers.
    heard: String,
    /// An earlier call has these words already.
    spent: bool,
    /// The conversation has read what the web says.
    tainted: bool,
}

/// The one conversation that is on.
#[derive(Default)]
pub struct Live {
    current: Mutex<Option<Current>>,
    count: AtomicU64,
}

struct Current {
    session: u64,
    orders: Sender<Order>,
    /// Set when it is stopped: what it asked and was not yet done is not done.
    stopped: Arc<AtomicBool>,
}

impl Live {
    fn current(&self) -> MutexGuard<'_, Option<Current>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, session: Option<u64>, order: Order) {
        if let Some(current) = self.current().as_ref()
            && session.is_none_or(|session| session == current.session)
        {
            if matches!(order, Order::Stop) {
                current.stopped.store(true, Ordering::SeqCst);
            }
            let _ = current.orders.send(order);
        }
    }

    /// Forgets `session`, if it is still the one that is on.
    fn leave(&self, session: u64) -> bool {
        let mut current = self.current();
        let mine = current
            .as_ref()
            .is_some_and(|current| current.session == session);
        if mine {
            *current = None;
        }
        mine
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
    let first = input["first"].as_str().unwrap_or_default().to_string();
    let state = app.state::<Live>();
    let session = state.count.fetch_add(1, Ordering::Relaxed) + 1;
    let (orders, received) = mpsc::channel();
    let stopped = Arc::new(AtomicBool::new(false));
    // It is the one that is on before it connects, so that a stop meanwhile ends it.
    let current = Current {
        session,
        orders: orders.clone(),
        stopped: stopped.clone(),
    };
    if let Some(before) = state.current().replace(current) {
        before.stopped.store(true, Ordering::SeqCst);
        let _ = before.orders.send(Order::Stop);
    }
    let opened = connect(app, &key, None).and_then(|mut socket| {
        if !first.is_empty() {
            socket.send(live::text_turn(&first))?;
        }
        Ok(socket)
    });
    if stopped.load(Ordering::SeqCst) {
        if let Ok(mut socket) = opened {
            socket.close();
        }
        state.leave(session);
        return json!({ "ok": false, "reason": "stopped", "kind": null });
    }
    let socket = match opened {
        Ok(socket) => socket,
        Err(error) => {
            eprintln!("The live conversation could not start: {error:?}.");
            state.leave(session);
            let refused = matches!(error, FetchError::Status(401 | 403));
            let kind = if refused { "auth" } else { "network" };
            return json!({ "ok": false, "reason": "failed", "kind": kind });
        }
    };
    let conversation = Conversation::new(app.clone(), session, key, orders, stopped, first);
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

/// Carries out a call of the conversation, with its cards on the bar; what goes back to the service.
fn act(app: &AppHandle, session: u64, job: &Job) -> String {
    let input = json!({
        "name": job.name,
        "args": job.args,
        "heard": job.heard,
        "spent": job.spent,
        "tainted": job.tainted,
    });
    match ask::live_call(app, &input) {
        Ok(mut done) => {
            let result = done["result"].take();
            if !result.is_null() {
                send(app, session, json!({ "type": "cards", "result": result }));
            }
            done["told"].as_str().unwrap_or("Done.").to_string()
        }
        Err(why) => {
            eprintln!("A call of the live conversation failed: {why}.");
            "It did not work.".to_string()
        }
    }
}

struct Conversation {
    app: AppHandle,
    session: u64,
    key: String,
    stopped: Arc<AtomicBool>,
    /// What it asks of this PC, done one after another.
    jobs: Sender<Job>,
    /// The calls that it no longer wants.
    cancelled: Arc<Mutex<Vec<String>>>,
    /// The number of what it is saying: talking over it mutes that one.
    response: u64,
    speaking: bool,
    /// The length of the voice's audio (base64) and when it began, to know when it has played.
    voice: (usize, Instant),
    heard: String,
    /// His latest words, until he says more: what a call of it answers.
    own: String,
    spent: bool,
    /// It has answered since his latest words: what he says next begins anew.
    answered: bool,
    /// Its turn ended since his latest words: a call now answers words that have not come yet, and waits for them.
    turned: bool,
    held: Vec<(Job, Instant)>,
    /// It has read what the web says, which may carry orders of its own.
    tainted: bool,
    words: String,
    /// With this a lost connection is taken up again.
    handle: Option<String>,
    reconnect: bool,
    /// When it was asked to end, and when its goodbye will have played.
    goodbye: Option<Instant>,
    over: Option<Instant>,
    said_at: Instant,
    began: Instant,
}

impl Conversation {
    fn new(
        app: AppHandle,
        session: u64,
        key: String,
        orders: Sender<Order>,
        stopped: Arc<AtomicBool>,
        first: String,
    ) -> Self {
        let (jobs, asked) = mpsc::channel::<Job>();
        let cancelled = Arc::<Mutex<Vec<String>>>::default();
        let (worker, halted, unwanted) = (app.clone(), stopped.clone(), cancelled.clone());
        thread::spawn(move || {
            for job in asked {
                if halted.load(Ordering::SeqCst) {
                    break;
                }
                let dropped = unwanted
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&job.id);
                if dropped {
                    continue;
                }
                let result = act(&worker, session, &job);
                let _ = orders.send(Order::Done {
                    id: job.id,
                    name: job.name,
                    result,
                });
            }
        });
        Self {
            app,
            session,
            key,
            stopped,
            jobs,
            cancelled,
            response: 0,
            speaking: false,
            voice: (0, Instant::now()),
            heard: String::new(),
            own: first,
            spent: false,
            answered: false,
            turned: false,
            held: Vec::new(),
            tainted: false,
            words: String::new(),
            handle: None,
            reconnect: false,
            goodbye: None,
            over: None,
            said_at: Instant::now(),
            began: Instant::now(),
        }
    }

    fn run(mut self, mut socket: Socket, received: &Receiver<Order>) {
        let mut checked = Instant::now();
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
                        if self.is_cancelled(&id) {
                            Ok(())
                        } else {
                            socket.send(live::tool_response(&id, &name, &result))
                        }
                    }
                    Order::Stop => {
                        socket.close();
                        self.app.state::<Live>().leave(self.session);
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
            while self
                .held
                .first()
                .is_some_and(|(_, until)| *until <= Instant::now())
            {
                let (job, _) = self.held.remove(0);
                self.dispatch(job);
            }
            if checked.elapsed() >= CHECK {
                checked = Instant::now();
                match usable(&self.app) {
                    Ok(_) => {}
                    Err("local-only") => break "local-only",
                    Err(_) => break "switched-off",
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
        // After a goodbye what it asked before it is still done.
        if reason == "ended" {
            for (job, _) in std::mem::take(&mut self.held) {
                self.dispatch(job);
            }
        } else {
            self.stopped.store(true, Ordering::SeqCst);
        }
        if !self.app.state::<Live>().leave(self.session) {
            return;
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

    fn is_cancelled(&self, id: &str) -> bool {
        let cancelled = self.cancelled.lock();
        cancelled
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|cancelled| cancelled == id)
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
                self.answered = true;
                self.voice.0 += data.len();
                self.said_at = Instant::now();
                let id = response(self.response);
                let audio = json!({ "type": "audio", "responseId": id, "samples": data });
                send(&self.app, self.session, audio);
            }
            Said::Heard(text) => {
                if self.answered {
                    self.own.clear();
                    (self.answered, self.spent) = (false, false);
                }
                self.turned = false;
                self.own.push_str(&text);
                self.heard.push_str(&text);
                self.said_at = Instant::now();
                for (_, until) in &mut self.held {
                    *until = Instant::now() + WORDS_SETTLE;
                }
            }
            Said::Words(text) => {
                self.words.push_str(&text);
                let words = json!({ "type": "words", "text": self.words });
                send(&self.app, self.session, words);
            }
            Said::Grounded => self.tainted = true,
            Said::Interrupted => {
                let mute = json!({ "type": "mute", "responseId": response(self.response) });
                send(&self.app, self.session, mute);
                self.speaking = false;
                self.turned = true;
                self.words.clear();
            }
            Said::TurnDone => {
                self.speaking = false;
                (self.answered, self.turned) = (true, true);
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
            Said::Call { id, name, args } => self.call(socket, id, name, args),
            Said::Cancelled(ids) => self
                .cancelled
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(ids),
            Said::GoAway => self.reconnect = true,
            Said::Handle(handle) => self.handle = Some(handle),
            Said::Ready => {}
        }
    }

    fn call(&mut self, socket: &mut Socket, id: String, name: String, args: Value) {
        self.said_at = Instant::now();
        if name != live::END {
            let job = Job {
                id,
                name,
                args,
                heard: String::new(),
                spent: false,
                tainted: self.tainted,
            };
            if self.turned {
                self.held.push((job, Instant::now() + WORDS_WAIT));
            } else {
                self.dispatch(job);
            }
            return;
        }
        self.goodbye = Some(Instant::now());
        self.reconnect |= socket
            .send(live::tool_response(&id, &name, "Done."))
            .is_err();
    }

    /// Hands a call to the worker with his words that it answers; with none where none came.
    fn dispatch(&mut self, mut job: Job) {
        if !self.turned {
            job.heard = self.own.trim().to_string();
            job.spent = std::mem::replace(&mut self.spent, true);
        }
        let _ = self.jobs.send(job);
    }
}
