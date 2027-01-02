//! What the agents in terminals leave on this PC: the hook that they run, its pipe to the notch, their processes and
//! windows, and T3 Code's database. `hook_asked` is main()'s first call; `Watcher` is what the app looks with while
//! agents are on; `switch` connects an agent.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

mod pipe;
pub(crate) mod system;

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use beekeeper_core::audit::Record;
use beekeeper_core::notch::agents::hooks::{
    self, CODEX_PATIENCE, Consent, Places, Status, SwitchError,
};
use beekeeper_core::notch::agents::note::{self, Note};
use beekeeper_core::notch::agents::request::{self, Request};
use beekeeper_core::notch::agents::watch::{
    self, Agy, Confirm, Hook, Machine, Options, Pressed, Target,
};
use beekeeper_core::notch::agents::{ASK, DONE, Look, OPTION, Tool, WAIT, t3};
use serde_json::Value;

/// The app's folder in %LOCALAPPDATA% (its identifier), where the notes are.
const APP: &str = "com.atharv.beekeeper.native";
/// Held while a `Watcher` lives: hooks write nothing otherwise.
const LISTENING: &str = r"Local\BeekeeperNotchAgents";
/// The Codex app's program, which is ChatGPT's since they became one.
const CODEX_APP: &str = "chatgpt.exe";

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn notes_folder() -> Option<PathBuf> {
    Some(variable("LOCALAPPDATA")?.join(APP).join("agents"))
}

/// Where the agents of this user keep their settings.
fn places() -> Option<Places> {
    Some(Places::new(variable("USERPROFILE")?, |name| {
        std::env::var_os(name)
    }))
}

fn this_program() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    Some(path.to_str()?.trim_start_matches(r"\\?\").to_string())
}

pub fn status(tool: Tool) -> Status {
    places().map_or(Status::Missing, |places| hooks::status(tool, &places))
}

/// Switches an agent's hook on or off. `confirm` asks in a window of the system (it may block); `record` writes
/// Guardian's audit log and says whether it could.
pub fn switch(
    tool: Tool,
    on: bool,
    answers: bool,
    confirm: &mut dyn FnMut(&Consent) -> bool,
    record: &mut dyn FnMut(Record) -> bool,
) -> Result<Status, SwitchError> {
    let (places, exe) = places().zip(this_program()).ok_or(SwitchError::Missing)?;
    hooks::switch(tool, on, answers, &places, &exe, confirm, record)
}

/// Takes out every hook, as when agents are switched off as a whole; what could not be.
pub fn disconnect_all(record: &mut dyn FnMut(Record) -> bool) -> Vec<(Tool, SwitchError)> {
    match places().zip(this_program()) {
        Some((places, exe)) => hooks::disconnect_all(&places, &exe, record),
        None => Vec::new(),
    }
}

/// Points the hooks at this program where they name another, as after an update or a move.
pub fn refresh(record: &mut dyn FnMut(Record) -> bool) -> Vec<(Tool, SwitchError)> {
    match places().zip(this_program()) {
        Some((places, exe)) => hooks::refresh(&places, &exe, record),
        None => Vec::new(),
    }
}

/// Called first by main(): true when an agent's hook started this run, which has then done its work. No window opens.
pub fn hook_asked() -> bool {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [OPTION, agent, what] => {
            let input = from_stdin(Duration::from_millis(1500));
            if let Some(tool) = Tool::named(agent)
                && [ASK, WAIT, DONE].contains(what)
            {
                hook(tool, what, &input);
            }
            true
        }
        // The uninstaller's: no hook may stay behind to start a program that is gone.
        [OPTION, "remove"] => {
            // Without the window's record writer: Guardian's log goes with the app.
            for (tool, error) in disconnect_all(&mut |_| true) {
                eprintln!("{} could not be disconnected: {error:?}", tool.name());
            }
            true
        }
        [OPTION, ..] => true,
        // Claude Code from before hooks took "args" runs the program without them: told by what it writes.
        [] if system::stdin_is_pipe() => {
            let input = from_stdin(Duration::from_millis(400));
            let what = match input["hook_event_name"].as_str() {
                Some("PermissionRequest") => ASK,
                Some("UserPromptSubmit" | "Stop") => DONE,
                _ => return false,
            };
            hook(Tool::Claude, what, &input);
            true
        }
        _ => false,
    }
}

/// What the agent tells the hook; not waited for long when it never ends.
fn from_stdin(wait: Duration) -> Value {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::stdin()
            .lock()
            .take(32 << 20)
            .read_to_end(&mut bytes);
        let _ = tx.send(serde_json::from_slice(&bytes).unwrap_or(Value::Null));
    });
    rx.recv_timeout(wait).unwrap_or(Value::Null)
}

/// Notes what the agent asks, or that it is over; when it waits, asks the notch over its pipe and prints the choice
/// made there.
fn hook(tool: Tool, what: &str, input: &Value) {
    // Unless Beekeeper looks (agents on), nothing is read or written.
    if !system::listening(LISTENING) {
        return;
    }
    let (Some(dir), Some(places)) = (notes_folder(), places()) else {
        return;
    };
    let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let field = |name: &str| input[name].as_str().filter(|v| !v.is_empty());
    let session = note::session(tool, input, &env);
    let helper = field("agent_id").unwrap_or_default();
    let stem = note::stem(tool, &session, helper);
    if what == DONE {
        note::forget(&dir, &stem);
        return;
    }
    let ask = Request::from_hook(input);
    let host = env("CLAUDE_CODE_ENTRYPOINT").unwrap_or_default();
    let may_wait = what == WAIT && ask.is_some() && tool.can_answer();
    let processes = system::Processes::now();
    let ancestors = processes.ancestors(std::process::id());
    // T3 Code runs the same agents, and its database says when they wait: only the answer goes through here.
    let mut thread = None;
    if !note::from_t3_terminal(&env)
        && t3_engine().is_some_and(|engine| ancestors.contains(&engine))
    {
        let Some(id) = env("T3CODE_THREAD_ID").filter(|_| may_wait && host == "t3-code") else {
            return;
        };
        thread = Some(id);
    }
    let pid = ancestors
        .iter()
        .copied()
        .find(|&p| processes.name(p).is_some_and(|n| !system::is_shell(n)))
        .unwrap_or(0);
    // Codex is silent until its hook ends: whoever looks at it must find its question, not a program that stands still.
    let window = (tool == Tool::Codex)
        .then(|| system::window_of(&processes, pid, true))
        .flatten();
    let began = Instant::now();
    // Once Beekeeper stops looking, no one can press a button.
    let leave = || {
        !system::listening(LISTENING)
            || (tool == Tool::Codex
                && (began.elapsed() > CODEX_PATIENCE
                    || window.is_none_or(|w| {
                        w == system::foreground() && system::in_front(&processes, pid)
                    })))
    };
    // When no one can see the question (`claude -p`), the agent would only stand still waiting for the hook.
    let waits = may_wait
        && match tool {
            Tool::Codex => !leave(),
            _ => thread.is_some() || matches!(host.as_str(), "cli" | "claude-vscode"),
        };
    let told = field("transcript_path");
    let log = note::log_of(tool, &session, helper, told, &places.folder(Tool::Copilot));
    let codex_app = ancestors
        .iter()
        .any(|&p| processes.name(p) == Some(CODEX_APP));
    let waiting = Note {
        agent: tool.key().to_string(),
        folder: field("cwd")
            .map(String::from)
            .or_else(|| env("GEMINI_CWD"))
            .unwrap_or_default(),
        log,
        pid,
        born: system::born(pid).unwrap_or(0),
        since: now_ms(),
        chat: codex_app
            .then(|| note::codex_chat(tool, &session))
            .flatten(),
        thread,
        ask,
    };
    // A note for each request that waits: there can be two at once.
    let stem = if waits {
        let of_request = note::fnv(&input["tool_input"].to_string()) as u32;
        format!("{stem}-{of_request:08x}")
    } else {
        stem
    };
    if note::write(&dir, &stem, &waiting).is_err() || !waits {
        return;
    }
    let path = note::path(&dir, &stem);
    let alive = || waiting.pid == 0 || system::born(waiting.pid) == Some(waiting.born);
    if let Some(choice) = pipe::ask(&stem, &waiting, alive, leave)
        && let Some(response) = request::response(input, &choice)
    {
        let _ = writeln!(std::io::stdout(), "{response}");
        let _ = std::fs::remove_file(&path);
    }
    // Switched off meanwhile: the note may hold a command.
    if !system::listening(LISTENING) {
        let _ = std::fs::remove_file(&path);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_millis() as u64)
}

fn small(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(64 << 10)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

fn t3_folder() -> Option<PathBuf> {
    let dir = variable("USERPROFILE")?.join(".t3").join("userdata");
    dir.join("statev2.sqlite").is_file().then_some(dir)
}

/// The process that runs T3 Code's agents.
fn t3_engine() -> Option<u32> {
    let runtime = small(&t3_folder()?.join("server-runtime.json"))?;
    let value: Value = serde_json::from_slice(&runtime).ok()?;
    u32::try_from(value["pid"].as_u64()?).ok()
}

/// A mark of the write-ahead log's index, which changes with every write; 0 when there is none.
fn stamp(shm: &Path) -> u64 {
    let mut header = [0u8; 48];
    let read = std::fs::File::open(shm).and_then(|mut f| f.read_exact(&mut header));
    if read.is_err() {
        return 0;
    }
    header.iter().fold(0xcbf29ce484222325u64, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

fn has_antigravity() -> bool {
    variable("USERPROFILE").is_some_and(|dir| dir.join(".gemini").join("antigravity-cli").is_dir())
}

fn open_link(link: &str) {
    system::let_others_forward();
    crate::windows::open_url(link);
}

/// Looks at the agents while they are on; their hooks write notes only while one lives.
pub struct Watcher {
    watch: watch::Watcher,
    pc: Pc,
}

impl Watcher {
    pub fn new() -> Option<Self> {
        let pc = Pc {
            notes: notes_folder()?,
            processes: None,
            t3_stamp: 0,
            t3_checked: None,
            t3_running: false,
            agy: Vec::new(),
            agy_checked: None,
            own: this_program()
                .as_deref()
                .and_then(|exe| Path::new(exe).file_name())
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default(),
            _listening: system::listen(LISTENING)?,
            server: pipe::Server::start(),
        };
        watch::Watcher::forget_all(&pc.notes);
        Some(Self {
            watch: watch::Watcher::default(),
            pc,
        })
    }

    /// What the agents do now. Call it about once a second while agents are on, not on the UI thread.
    pub fn look(&mut self) -> Look {
        self.pc.processes = None;
        let notes = self.pc.notes.clone();
        self.watch
            .look(&notes, &mut self.pc, now_ms(), Instant::now())
    }

    /// A button of a question's card: a no is sent at once; a yes is first asked again in a window of the system.
    pub fn press(&mut self, button: &str) -> Pressed {
        self.watch.press(button, &mut self.pc, Instant::now())
    }

    /// What that window said. A yes goes only once `record` has put it in Guardian's audit log.
    pub fn confirm(
        &mut self,
        confirm: Confirm,
        yes: bool,
        record: &mut dyn FnMut(Record) -> bool,
    ) -> bool {
        self.watch
            .confirm(confirm, yes, &mut self.pc, Instant::now(), record)
    }

    /// A click on an agent's bubble.
    pub fn open(&mut self, bubble: &str) {
        self.watch.open(bubble, &mut self.pc);
    }

    pub fn set_options(&mut self, options: Options) {
        self.watch.set_options(options);
    }

    /// The shortcut: to an agent that waits, or else one that finished.
    pub fn go(&mut self) -> bool {
        self.pc.processes = None;
        self.watch.go(&mut self.pc)
    }
}

impl Drop for Watcher {
    /// Agents switched off: every note goes, as it may hold a command.
    fn drop(&mut self) {
        watch::Watcher::forget_all(&self.pc.notes);
    }
}

struct Pc {
    notes: PathBuf,
    /// Taken at most once a round, and only when needed.
    processes: Option<system::Processes>,
    t3_stamp: u64,
    t3_checked: Option<Instant>,
    t3_running: bool,
    /// The Antigravity CLIs open in terminals, by process and when it started.
    agy: Vec<(u32, u64)>,
    agy_checked: Option<Instant>,
    /// Beekeeper's own program's name, which its hooks run as.
    own: String,
    _listening: system::Listening,
    /// None when the pipe could not be made safely: then cards only show, and jump to the chat.
    server: Option<pipe::Server>,
}

impl Pc {
    fn processes(&mut self) -> &system::Processes {
        self.processes.get_or_insert_with(system::Processes::now)
    }
}

impl Machine for Pc {
    fn alive(&self, pid: u32, born: u64) -> bool {
        system::born(pid) == Some(born)
    }

    fn started_by(&mut self, pid: u32, since: u64) -> Vec<u32> {
        let own = self.own.clone();
        let processes = self.processes();
        processes
            .children(pid)
            // Another question's hook is no sign that the agent went on.
            .filter(|&p| processes.name(p) != Some(own.as_str()))
            .filter(|&p| system::born(p).is_some_and(|born| system::unix_ms(born) > since))
            .collect()
    }

    fn in_front(&mut self, pid: u32) -> bool {
        system::in_front(self.processes(), pid)
    }

    fn hooks(&mut self) -> Vec<Hook> {
        // Another program held the pipe's name when last tried: without it nothing can be answered.
        if self.server.is_none() {
            self.server = pipe::Server::start();
        }
        self.server
            .as_ref()
            .map(pipe::Server::hooks)
            .unwrap_or_default()
    }

    fn answer(&mut self, hook: u64, choice: &str) -> bool {
        self.server.as_ref().is_some_and(|s| s.answer(hook, choice))
    }

    fn release(&mut self, hook: u64) {
        if let Some(server) = &self.server {
            server.release(hook);
        }
    }

    fn t3_in_front(&mut self) -> bool {
        let front = system::foreground();
        if system::t3_program().is_some_and(|t3| system::window_program(front) == Some(t3)) {
            return true;
        }
        let Some(engine) = t3_engine() else {
            return false;
        };
        system::window_of(self.processes(), engine, false) == Some(front)
    }

    fn forget_t3(&mut self) {
        self.t3_stamp = 0;
    }

    fn antigravity(&mut self) -> Vec<Agy> {
        // Looking for the programs costs more than reading a title: every few seconds.
        if self
            .agy_checked
            .is_none_or(|at| at.elapsed() >= Duration::from_millis(3600))
        {
            self.agy_checked = Some(Instant::now());
            self.agy = if has_antigravity() {
                let engine = t3_engine();
                let processes = self.processes();
                processes
                    .named("agy.exe")
                    // Not those of T3 Code, nor the helpers that one starts by itself.
                    .filter(|&pid| {
                        !processes
                            .ancestors(pid)
                            .iter()
                            .any(|&a| Some(a) == engine || processes.name(a) == Some("agy.exe"))
                    })
                    .filter_map(|pid| Some((pid, system::born(pid)?)))
                    .collect()
            } else {
                Vec::new()
            };
        }
        self.agy
            .iter()
            .filter(|&&(pid, born)| system::born(pid) == Some(born))
            .filter_map(|&(pid, born)| {
                let title = system::console_title(pid)?;
                Some(Agy { pid, born, title })
            })
            .collect()
    }

    fn t3(&mut self) -> t3::Read {
        let Some(dir) = t3_folder() else {
            self.t3_stamp = 0;
            return t3::Read::Closed;
        };
        // After a crash the conversations stay marked as working.
        if self
            .t3_checked
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(6))
        {
            self.t3_checked = Some(Instant::now());
            self.t3_running = t3_engine().is_some_and(|pid| system::born(pid).is_some());
        }
        if !self.t3_running {
            self.t3_stamp = 0;
            return t3::Read::Closed;
        }
        let stamp = stamp(&dir.join("statev2.sqlite-shm"));
        if stamp != 0 && stamp == self.t3_stamp {
            return t3::Read::Same;
        }
        let database = dir.join("statev2.sqlite");
        let read = t3::read(&mut |sql| crate::notch::sqlite::query(&database, sql));
        let Some(mut snapshot) = read else {
            return t3::Read::Same;
        };
        self.t3_stamp = stamp;
        snapshot.environment = small(&dir.join("environment-id"))
            .map(|id| String::from_utf8_lossy(&id).trim().to_string())
            .unwrap_or_default();
        t3::Read::New(snapshot)
    }

    fn open(&mut self, target: &Target) {
        match target {
            Target::Terminal(pid) => system::show(self.processes(), *pid),
            Target::Chat { pid, link } => {
                // Only a chat of the Codex app is ever opened from a note.
                if link
                    .strip_prefix("codex://threads/")
                    .is_some_and(note::plain)
                {
                    if let Some(window) = system::window_of(self.processes(), *pid, false) {
                        system::bring_forward(window);
                    }
                    open_link(link);
                }
            }
            Target::T3(link) => {
                let program = system::t3_program();
                let window = program
                    .as_deref()
                    .and_then(system::window_of_program)
                    .or_else(|| {
                        let engine = t3_engine()?;
                        system::window_of(self.processes(), engine, false)
                    });
                if let Some(window) = window {
                    system::bring_forward(window);
                }
                // Without T3 Code's environment there is no link to the chat: its program opens.
                if let Some(to) = link.as_ref().or(program.as_ref()) {
                    open_link(to);
                }
            }
        }
    }
}
