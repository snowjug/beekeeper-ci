//! The agents' hooks on real Windows, as the app and the agents run them: settings in made-up folders, each hook's
//! command through the shell its agent uses, the pipe, processes, windows and T3 Code's database. No agent is installed
//! or called, and nothing of the user's is touched. Each thing shown writes a `notch seen A<n>: …` line.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99). It has no test harness: the hooks must run this very
//! program, which alone the pipe hears.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    live::main()
}

#[cfg(windows)]
mod live {
    use std::collections::HashMap;
    use std::ffi::{CString, c_char, c_void};
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::os::windows::process::CommandExt as _;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::{Path, PathBuf};
    use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
    use std::ptr::{null, null_mut};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use beekeeper_core::audit::{Outcome, Record};
    use beekeeper_core::notch::agents::hooks::{Status, SwitchError};
    use beekeeper_core::notch::agents::note::{self, Note};
    use beekeeper_core::notch::agents::watch::{Options, Pressed};
    use beekeeper_core::notch::agents::{Bubble, Look, News, Question, State, Tool};
    use beekeeper_platform::notch::agents::{self, Watcher};
    use serde_json::{Value, json};
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND};
    use windows_sys::Win32::System::Console::SetConsoleTitleW;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, REG_SZ, RegCloseKey, RegDeleteTreeW,
        RegOpenKeyExW, RegSetKeyValueW,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_MENU, keybd_event};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, EnumWindows, GetForegroundWindow, GetMessageW,
        GetWindowTextW, GetWindowThreadProcessId, IsIconic, MSG, SW_MINIMIZE, SW_RESTORE,
        SW_SHOWNORMAL, SetForegroundWindow, ShowWindow, TranslateMessage, WS_OVERLAPPEDWINDOW,
        WS_VISIBLE,
    };

    /// `CREATE_NO_WINDOW`, `DETACHED_PROCESS` and `CREATE_NEW_CONSOLE`.
    const HIDDEN: u32 = 0x0800_0000;
    const DETACHED: u32 = 0x0000_0008;
    const OWN_CONSOLE: u32 = 0x0000_0010;
    /// An unassigned key: pressed while Alt is held, its release opens no window's menu.
    const MASK_KEY: u8 = 0xE8;
    /// Generous: a CI runner starts PowerShell slowly, and success never waits for it.
    const SOON: Duration = Duration::from_secs(30);

    pub fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let first = args.first().map(String::as_str).unwrap_or_default();
        match first {
            "--agent-hook" => {
                agents::hook_asked();
                return ExitCode::SUCCESS;
            }
            "" if std::env::var_os("NOTCH_OLD_HOOK").is_some() => {
                agents::hook_asked();
                return ExitCode::SUCCESS;
            }
            "--connect" => return connect(&args[1..]),
            "--fake-agent" => return fake_agent(),
            "--titled" => return titled(),
            "--record" => {
                let _ = std::fs::write(&args[1], args[2..].join(" "));
                return ExitCode::SUCCESS;
            }
            "--tab" => return tab(&args[1], &args[2]),
            "--scenario" => return detached(&args[1], &args[2]),
            // `cargo test -- --list`, or a filter for other tests: nothing here is one of them.
            "--list" => return ExitCode::SUCCESS,
            _ => {}
        }
        let filter: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
        if !filter.is_empty()
            && !filter
                .iter()
                .any(|f| "notch_live_agents".contains(f.as_str()))
        {
            return ExitCode::SUCCESS;
        }

        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("notch-agents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("a folder to work in");
        environment(&root);
        let mut failed = false;
        type Scenario = fn(&Path);
        let scenarios: [(&str, &str, Scenario); 7] = [
            ("settings", "A107 A108 A109 A114", settings),
            (
                "answers",
                "A110 A111 A126 A127 A128 A129 A130 A131 A132 A134 A135",
                answers,
            ),
            ("t3", "A105 A106 A121 A137 A119", t3),
            ("ends", "A111 A116 A118 A119 A120 A138", ends),
            ("codex", "A136", codex),
            ("antigravity", "A112", antigravity),
            ("tabs", "A119", tabs),
        ];
        for (name, rows, scenario) in scenarios {
            reset(&root);
            line(&format!("test notch_live_agents::{name} ..."));
            if catch_unwind(AssertUnwindSafe(|| scenario(&root))).is_err() {
                failed = true;
                line(&format!("notch FAILED {rows}: {name}, see the panic above"));
            } else {
                line(&format!("test notch_live_agents::{name} ... ok"));
            }
        }
        let _ = std::fs::remove_dir_all(root);
        if failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    }

    /// Written straight to stderr, so the report's lines are never held back.
    fn line(text: &str) {
        let _ = writeln!(std::io::stderr(), "{text}");
    }

    fn seen(row: &str, what: &str) {
        line(&format!("notch seen {row}: {what}"));
    }

    fn unseen(row: &str, why: &str) {
        line(&format!("notch unseen {row}: {why}"));
    }

    /// Points every place an agent keeps things at made-up folders, for this process and what it starts.
    fn environment(root: &Path) {
        let home = root.join("home");
        let set = [
            ("USERPROFILE", home.clone()),
            ("LOCALAPPDATA", root.join("local")),
            ("CLAUDE_CONFIG_DIR", home.join("claude-moved")),
            ("CODEX_HOME", home.join("codex-moved")),
            ("COPILOT_HOME", home.join("copilot-moved")),
            ("XDG_CONFIG_HOME", home.join("xdg")),
        ];
        for (name, value) in set {
            // SAFETY: before this process starts any thread.
            unsafe { std::env::set_var(name, value) };
        }
        for name in [
            "T3CODE_THREAD_ID",
            "TERM_PROGRAM",
            "CLAUDE_CODE_ENTRYPOINT",
            "GEMINI_SESSION_ID",
            "GEMINI_CWD",
        ] {
            // SAFETY: as above.
            unsafe { std::env::remove_var(name) };
        }
    }

    /// Fresh folders for a scenario.
    fn reset(root: &Path) {
        for folder in ["home", "local", "logs"] {
            let folder = root.join(folder);
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(folder).expect("a folder");
        }
    }

    fn home() -> PathBuf {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .expect("home")
    }

    fn notes() -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .expect("local")
            .join("com.atharv.beekeeper.native")
            .join("agents")
    }

    fn me() -> PathBuf {
        std::env::current_exe().expect("this program")
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |t| t.as_millis() as u64)
    }

    fn pause(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn until<T>(what: &str, within: Duration, mut found: impl FnMut() -> Option<T>) -> T {
        let end = Instant::now() + within;
        loop {
            if let Some(value) = found() {
                return value;
            }
            assert!(Instant::now() < end, "not in time: {what}");
            pause(100);
        }
    }

    /// Looks at the agents until `done` says so; what was last seen, and all the news on the way.
    fn look_until(
        watcher: &mut Watcher,
        what: &str,
        within: Duration,
        mut done: impl FnMut(&Look) -> bool,
    ) -> (Look, Vec<News>) {
        let end = Instant::now() + within;
        let mut news = Vec::new();
        loop {
            let mut look = watcher.look();
            news.append(&mut look.news);
            if done(&look) {
                return (look, news);
            }
            assert!(
                Instant::now() < end,
                "not in time: {what}; bubbles: {:?}",
                look.bubbles
            );
            pause(150);
        }
    }

    fn named<'a>(look: &'a Look, name: &str) -> Option<&'a Bubble> {
        look.bubbles.iter().find(|b| b.name == name)
    }

    /// The card whose body holds `text`, once a hook listens for its answer.
    fn card_of<'a>(look: &'a Look, text: &str) -> Option<&'a Question> {
        look.bubbles
            .iter()
            .filter_map(|b| b.question.as_ref())
            .find(|q| q.body.contains(text) && q.choices.len() > 1)
    }

    fn choice<'a>(question: &'a Question, label: &str) -> &'a str {
        question
            .choices
            .iter()
            .find(|c| c.label == label)
            .map(|c| c.id.as_str())
            .unwrap_or_else(|| panic!("no {label:?} on {question:?}"))
    }

    fn labels(question: &Question) -> Vec<&str> {
        question.choices.iter().map(|c| c.label.as_str()).collect()
    }

    /// Presses a button; a yes is confirmed and recorded, as the app does. The window's question and the records.
    fn press(watcher: &mut Watcher, button: &str) -> (Option<String>, Vec<Record>) {
        let mut records = Vec::new();
        let pressed = watcher.press(button);
        match pressed {
            Pressed::Done(record) => {
                records.extend(record);
                (None, records)
            }
            Pressed::Confirm(confirm) => {
                let text = format!("[{}] {}", confirm.button, confirm.text);
                let went = watcher.confirm(confirm, true, &mut |record| {
                    records.push(record);
                    true
                });
                assert!(went, "the yes did not reach the hook");
                (Some(text), records)
            }
        }
    }

    fn outcomes(records: &[Record]) -> Vec<Option<Outcome>> {
        records.iter().map(|r| r.outcome).collect()
    }

    fn decision(output: &str) -> Value {
        let value: Value = serde_json::from_str(output.trim())
            .unwrap_or_else(|e| panic!("the hook printed {output:?}: {e}"));
        assert_eq!(
            value["hookSpecificOutput"]["hookEventName"],
            "PermissionRequest"
        );
        value["hookSpecificOutput"]["decision"].clone()
    }

    fn tool_input(session: &str, tool: &str, input: Value, log: Option<&Path>) -> String {
        let mut value = json!({
            "session_id": session,
            "cwd": home().join("work"),
            "hook_event_name": "PermissionRequest",
            "tool_name": tool,
            "tool_input": input,
        });
        if let Some(log) = log {
            value["transcript_path"] = json!(log);
        }
        value.to_string()
    }

    // ---- A fake agent: a process of its own that runs hooks, commands and a window, as a terminal agent does.

    struct Agent {
        child: Child,
        input: ChildStdin,
        replies: Receiver<Value>,
        kept: HashMap<u64, Value>,
        next: u64,
    }

    impl Agent {
        fn new(env: &[(&str, &str)]) -> Agent {
            Agent::of(&me(), env)
        }

        fn of(program: &Path, env: &[(&str, &str)]) -> Agent {
            let mut command = Command::new(program);
            command
                .arg("--fake-agent")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .creation_flags(HIDDEN);
            for (name, value) in env {
                command.env(name, value);
            }
            let mut child = command.spawn().expect("a fake agent");
            let input = child.stdin.take().expect("stdin");
            let output = child.stdout.take().expect("stdout");
            let (tx, replies) = channel();
            std::thread::spawn(move || {
                for reply in BufReader::new(output).lines().map_while(Result::ok) {
                    if let Ok(value) = serde_json::from_str(&reply) {
                        let _ = tx.send(value);
                    }
                }
            });
            Agent {
                child,
                input,
                replies,
                kept: HashMap::new(),
                next: 0,
            }
        }

        fn pid(&self) -> u32 {
            self.child.id()
        }

        fn send(&mut self, mut what: Value) -> u64 {
            self.next += 1;
            what["id"] = json!(self.next);
            writeln!(self.input, "{what}").expect("the fake agent reads");
            self.input.flush().expect("flush");
            self.next
        }

        fn reply(&mut self, id: u64, within: Duration) -> Option<Value> {
            let end = Instant::now() + within;
            loop {
                if let Some(value) = self.kept.remove(&id) {
                    return Some(value);
                }
                let left = end.saturating_duration_since(Instant::now());
                let value = self.replies.recv_timeout(left).ok()?;
                let of = value["id"].as_u64().unwrap_or_default();
                self.kept.insert(of, value);
            }
        }

        fn ask(&mut self, what: Value) -> Value {
            let id = self.send(what);
            self.reply(id, SOON).expect("the fake agent answers")
        }

        /// Runs a hook of ours with `input`, as the agent's own child.
        fn hook(&mut self, args: &[&str], input: &str) -> u64 {
            self.send(json!({ "do": "hook", "args": args, "input": input }))
        }

        /// What the hook printed, once it ended.
        fn output(&mut self, id: u64, within: Duration) -> Option<String> {
            self.reply(id, within)
                .map(|v| v["out"].as_str().unwrap_or_default().to_string())
        }

        fn done(&mut self, id: u64) -> String {
            self.output(id, SOON).expect("the hook ended")
        }

        /// The agent runs a command of its own.
        fn command(&mut self, program: &str, args: &[&str]) {
            self.ask(json!({ "do": "run", "program": program, "args": args }));
        }

        fn window(&mut self) {
            self.ask(json!({ "do": "window" }));
        }

        fn state(&mut self) -> (bool, bool) {
            let state = self.ask(json!({ "do": "state" }));
            (state["iconic"] == true, state["front"] == true)
        }

        fn minimize(&mut self) {
            self.ask(json!({ "do": "minimize" }));
        }

        /// Brings its window in front, as a person clicking on it; whether Windows did.
        fn front(&mut self) -> bool {
            self.ask(json!({ "do": "front" }))["front"] == true
        }

        fn kill(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    impl Drop for Agent {
        fn drop(&mut self) {
            self.kill();
        }
    }

    fn fake_agent() -> ExitCode {
        let (replies, outgoing) = channel::<String>();
        std::thread::spawn(move || {
            for reply in outgoing {
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "{reply}");
                let _ = out.flush();
            }
        });
        let mut window: Option<usize> = None;
        let mut children = Vec::new();
        for command in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(what) = serde_json::from_str::<Value>(&command) else {
                continue;
            };
            let id = what["id"].as_u64().unwrap_or_default();
            let args: Vec<&str> = what["args"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let mut reply = match what["do"].as_str().unwrap_or_default() {
                "hook" => {
                    run_hook(id, &what, &args, replies.clone());
                    continue;
                }
                "run" => {
                    let program = what["program"].as_str().unwrap_or_default();
                    let child = Command::new(program)
                        .args(&args)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .creation_flags(HIDDEN)
                        .spawn()
                        .expect("a command");
                    children.push(child);
                    json!({})
                }
                "window" => {
                    window = Some(make_window());
                    json!({})
                }
                "minimize" => {
                    if let Some(window) = window {
                        // SAFETY: the window made here.
                        unsafe { ShowWindow(window as HWND, SW_MINIMIZE) };
                    }
                    json!({})
                }
                "front" => json!({ "front": window.is_some_and(bring_front) }),
                "state" => {
                    let handle = window.unwrap_or_default() as HWND;
                    // SAFETY: a window handle, which these answer even once it is gone.
                    let (iconic, front) =
                        unsafe { (IsIconic(handle) != 0, GetForegroundWindow() == handle) };
                    json!({ "iconic": iconic, "front": front })
                }
                _ => json!({}),
            };
            reply["id"] = json!(id);
            let _ = replies.send(reply.to_string());
        }
        for mut child in children {
            let _ = child.kill();
        }
        ExitCode::SUCCESS
    }

    /// `"hook"` runs this program with `args`; `"line"` a command as its agent's shell runs it.
    fn run_hook(id: u64, what: &Value, args: &[&str], replies: Sender<String>) {
        let mut command = match (what["program"].as_str(), what["raw"].as_str()) {
            (Some(program), Some(raw)) => {
                let mut command = Command::new(program);
                command.args(args).raw_arg(raw);
                command
            }
            (Some(program), None) => {
                let mut command = Command::new(program);
                command.args(args);
                command
            }
            _ => {
                let mut command = Command::new(me());
                command.args(args);
                command
            }
        };
        if what["old"] == true {
            command.env("NOTCH_OLD_HOOK", "1");
        }
        let input = what["input"].as_str().unwrap_or_default().to_string();
        let keep = what["keep"] == true;
        std::thread::spawn(move || {
            let started = Instant::now();
            let spawned = command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .creation_flags(HIDDEN)
                .spawn();
            let mut child = match spawned {
                Ok(child) => child,
                Err(error) => {
                    let _ = replies.send(
                        json!({ "id": id, "out": format!("cannot run: {error}") }).to_string(),
                    );
                    return;
                }
            };
            let mut stdin = child.stdin.take();
            if let Some(stdin) = &mut stdin {
                let _ = stdin.write_all(input.as_bytes());
            }
            // Closed at once, unless it plays an agent that never closes its hook's input.
            if !keep {
                stdin = None;
            }
            let mut out = String::new();
            if let Some(mut stdout) = child.stdout.take() {
                let _ = stdout.read_to_string(&mut out);
            }
            let _ = child.wait();
            drop(stdin);
            let ms = started.elapsed().as_millis() as u64;
            let _ = replies.send(json!({ "id": id, "out": out, "ms": ms }).to_string());
        });
    }

    /// A window on a thread of its own that takes its messages.
    fn make_window() -> usize {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let (class, title) = (wide("STATIC"), wide("fake agent"));
            // SAFETY: a system class and strings that end in a nul.
            let window = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    60,
                    60,
                    420,
                    260,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                )
            };
            let _ = tx.send(window as usize);
            // SAFETY: a zeroed MSG is a valid place for a message.
            let mut message: MSG = unsafe { std::mem::zeroed() };
            // SAFETY: the messages of this thread's window.
            unsafe {
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        });
        let window = rx.recv().unwrap_or_default();
        assert!(window != 0, "no window");
        window
    }

    fn bring_front(window: usize) -> bool {
        let window = window as HWND;
        for _ in 0..10 {
            // SAFETY: keys pressed and let go, and the window made here. Only the process that had the last input takes
            // the foreground: a press of Alt makes that this one.
            unsafe {
                keybd_event(VK_MENU as u8, 0, 0, 0);
                keybd_event(MASK_KEY, 0, 0, 0);
                keybd_event(MASK_KEY, 0, KEYEVENTF_KEYUP, 0);
                keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
                ShowWindow(window, SW_RESTORE);
                SetForegroundWindow(window);
            }
            pause(150);
            // SAFETY: no arguments.
            if unsafe { GetForegroundWindow() } == window {
                return true;
            }
        }
        false
    }

    // ---- A107 A108 A109 A114: connecting, each command as its agent runs it, disconnecting.

    /// Connects or disconnects an agent with a yes and a record, as the settings page does.
    fn set(tool: Tool, on: bool, answers: bool) -> Result<Status, SwitchError> {
        agents::switch(tool, on, answers, &mut |_| true, &mut |_| true)
    }

    /// `--connect <agent> on|answers`: run from a copy of this program, whose path the hooks then name.
    fn connect(args: &[String]) -> ExitCode {
        let tool = Tool::named(&args[0]).expect("an agent");
        match set(tool, true, args[1] == "answers") {
            Ok(Status::On { .. }) => ExitCode::SUCCESS,
            other => {
                line(&format!("connect {tool:?}: {other:?}"));
                ExitCode::FAILURE
            }
        }
    }

    fn folders(root: &Path) -> [(Tool, PathBuf, &'static str); 7] {
        let home = root.join("home");
        [
            (Tool::Claude, home.join("claude-moved"), "settings.json"),
            (Tool::Codex, home.join("codex-moved"), "hooks.json"),
            (Tool::Gemini, home.join(".gemini"), "settings.json"),
            (
                Tool::Copilot,
                home.join("copilot-moved"),
                "hooks/beekeeper.json",
            ),
            (
                Tool::OpenCode,
                home.join("xdg").join("opencode"),
                "plugin/beekeeper.js",
            ),
            (
                Tool::Kilo,
                home.join("xdg").join("kilo"),
                "plugin/beekeeper.js",
            ),
            (Tool::Qwen, home.join(".qwen"), "settings.json"),
        ]
    }

    fn json_of(path: &Path) -> Value {
        let text = std::fs::read_to_string(path).expect("settings");
        serde_json::from_str(text.trim_start_matches('\u{feff}')).expect("JSON settings")
    }

    /// The first hook of `event` that a settings file holds.
    fn hook_of(file: &Path, event: &str) -> Value {
        let value = json_of(file);
        value["hooks"][event]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|group| group["hooks"].as_array().into_iter().flatten())
            .find(|hook| hook.to_string().contains("--agent-hook"))
            .cloned()
            .unwrap_or_else(|| panic!("no hook for {event} in {value}"))
    }

    fn strings(value: &Value) -> Vec<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect()
    }

    fn settings(root: &Path) {
        let places = folders(root);
        let file = |tool: Tool| {
            places
                .iter()
                .find(|p| p.0 == tool)
                .map(|p| p.1.join(p.2))
                .expect("a file")
        };
        assert_eq!(agents::status(Tool::Claude), Status::Missing);
        for (_, folder, _) in &places {
            std::fs::create_dir_all(folder).expect("an agent's folder");
        }
        assert!(
            Tool::ALL
                .into_iter()
                .all(|t| agents::status(t) == Status::Off)
        );

        // What the user already has, which must survive.
        let theirs = "{\r\n  \"model\": \"opus\",\r\n  \"hooks\": {\r\n    \"Stop\": [\r\n      { \"hooks\": [ { \"type\": \"command\", \"command\": \"bell.exe\" } ] }\r\n    ]\r\n  }\r\n}\r\n";
        std::fs::write(file(Tool::Claude), theirs).expect("theirs");
        std::fs::write(file(Tool::Gemini), "{ \"theme\": \"dark\" }\n").expect("theirs");

        let declined = agents::switch(Tool::Claude, true, true, &mut |_| false, &mut |_| true);
        assert_eq!(declined, Err(SwitchError::Declined));
        let unrecorded = agents::switch(Tool::Claude, true, true, &mut |_| true, &mut |_| false);
        assert_eq!(unrecorded, Err(SwitchError::NotRecorded));
        assert_eq!(
            std::fs::read_to_string(file(Tool::Claude)).expect("kept"),
            theirs
        );
        seen(
            "A107",
            "agents are off until switched on, and a no or no audit record writes nothing",
        );

        // Connected by a copy of this program in a folder whose name needs quoting, as an install in a user's folder.
        let folder = root.join("l'app mia");
        std::fs::create_dir_all(&folder).expect("a folder");
        let copy = folder.join("beekeeper.exe");
        std::fs::copy(me(), &copy).expect("a copy of this program");
        for tool in Tool::ALL {
            let status = Command::new(&copy)
                .args(["--connect", tool.key(), "on"])
                .status()
                .expect("the copy runs");
            assert!(status.success(), "{tool:?} not connected");
        }
        for tool in Tool::ALL {
            assert_eq!(
                agents::status(tool),
                Status::On { answers: false },
                "{tool:?}"
            );
        }
        let backup = file(Tool::Claude).with_file_name("settings.json.before-beekeeper");
        assert_eq!(std::fs::read_to_string(backup).expect("a copy"), theirs);
        seen(
            "A107",
            "seven agents connect in their moved folders (CLAUDE_CONFIG_DIR, CODEX_HOME, COPILOT_HOME, XDG_CONFIG_HOME)",
        );
        for event in ["PermissionRequest", "UserPromptSubmit", "Stop"] {
            hook_of(&file(Tool::Claude), event);
            hook_of(&file(Tool::Codex), event);
        }
        for event in ["Notification", "BeforeAgent", "AfterAgent"] {
            hook_of(&file(Tool::Gemini), event);
        }
        for event in ["Notification", "UserPromptSubmit", "Stop"] {
            hook_of(&file(Tool::Qwen), event);
        }
        let copilot = json_of(&file(Tool::Copilot));
        for event in ["notification", "userPromptSubmitted", "agentStop"] {
            assert!(
                copilot["hooks"][event][0]["powershell"].is_string(),
                "{event}"
            );
        }
        seen(
            "A108",
            "each agent's file holds its events' hooks (OpenCode and Kilo a plugin)",
        );

        let mut watcher = Watcher::new().expect("a watcher");
        let mut agent = Agent::new(&[]);
        let input = |session: &str| {
            json!({ "session_id": session, "cwd": home().join("work"), "hook_event_name": "Notification" })
                .to_string()
        };
        // Claude Code and Qwen Code run the program with its arguments, with no shell.
        for (tool, event) in [
            (Tool::Claude, "PermissionRequest"),
            (Tool::Qwen, "Notification"),
        ] {
            let hook = hook_of(&file(tool), event);
            let id = agent.send(json!({ "do": "hook", "program": hook["command"],
                "args": strings(&hook["args"]), "input": input(tool.key()) }));
            agent.done(id);
            shown(&mut watcher, tool);
        }
        // Codex's line reads the same in cmd and in PowerShell.
        let codex = hook_of(&file(Tool::Codex), "PermissionRequest");
        let codex = codex["command"].as_str().expect("a command");
        for (program, args, raw) in [
            ("cmd.exe", vec!["/d", "/c"], Some(codex)),
            (
                "powershell.exe",
                vec!["-NoProfile", "-Command", codex],
                None,
            ),
        ] {
            let id = agent.send(
                json!({ "do": "hook", "program": program, "args": args, "raw": raw,
                "input": input(program) }),
            );
            agent.done(id);
            shown(&mut watcher, Tool::Codex);
            let done = agent.hook(&["--agent-hook", "codex", "done"], &input(program));
            agent.done(done);
        }
        // Gemini CLI and Copilot CLI run theirs in PowerShell.
        for (tool, line) in [
            (
                Tool::Gemini,
                hook_of(&file(Tool::Gemini), "Notification")["command"].clone(),
            ),
            (
                Tool::Copilot,
                copilot["hooks"]["notification"][0]["powershell"].clone(),
            ),
        ] {
            let line = line.as_str().expect("a command");
            let id = agent.send(json!({ "do": "hook", "program": "powershell.exe",
                "args": ["-NoProfile", "-Command", line], "input": input(tool.key()) }));
            agent.done(id);
            shown(&mut watcher, tool);
        }
        seen(
            "A108",
            "the written commands run as each agent runs them (no shell, cmd and PowerShell, a path with a space and an apostrophe)",
        );

        // OpenCode's and Kilo's plugins, driven by node as their app would.
        plugin(&mut watcher, root, Tool::OpenCode, &file(Tool::OpenCode));
        plugin(&mut watcher, root, Tool::Kilo, &file(Tool::Kilo));

        // Words that finish a wait: the done hooks clear each agent's bubble.
        for tool in Tool::ALL {
            let mine = input(tool.key());
            let id = agent.hook(&["--agent-hook", tool.key(), "done"], &mine);
            agent.done(id);
        }
        let (look, _) = look_until(&mut watcher, "done hooks clear", SOON, |look| {
            look.bubbles.is_empty()
        });
        assert!(look.bubbles.is_empty());
        seen("A111", "each agent's done hook clears its wait");
        drop(watcher);

        // After an update or a move, the hooks point at the program that runs now.
        let moved = agents::refresh(&mut |_| true);
        assert!(moved.is_empty(), "{moved:?}");
        let program = hook_of(&file(Tool::Claude), "PermissionRequest");
        let now = me().to_string_lossy().replace('\\', "/");
        assert_eq!(
            program["command"].as_str().map(str::to_lowercase),
            Some(now.to_lowercase())
        );
        seen(
            "A109",
            "a hook naming a moved program is pointed at the one that runs (refresh at start)",
        );

        assert_eq!(
            set(Tool::Claude, true, true),
            Ok(Status::On { answers: true })
        );
        let wait = hook_of(&file(Tool::Claude), "PermissionRequest");
        assert_eq!(strings(&wait["args"]), ["--agent-hook", "claude", "wait"]);
        assert_eq!(wait["timeout"], 43_200);
        seen("A135", "Claude Code's answering hook may wait 12 h");

        // The uninstaller takes every hook of ours out, and nothing else.
        let unreadable = "// my settings\n{ \"hooks\": {} }\n";
        assert_eq!(set(Tool::Qwen, false, false), Ok(Status::Off));
        std::fs::write(file(Tool::Qwen), unreadable).expect("theirs");
        assert_eq!(agents::status(Tool::Qwen), Status::Unreadable);
        assert!(matches!(
            set(Tool::Qwen, true, false),
            Err(SwitchError::Unreadable(_))
        ));
        let removed = Command::new(me())
            .args(["--agent-hook", "remove"])
            .status()
            .expect("the uninstaller's run");
        assert!(removed.success());
        assert_eq!(
            std::fs::read_to_string(file(Tool::Claude)).expect("theirs"),
            theirs
        );
        assert_eq!(
            std::fs::read_to_string(file(Tool::Gemini)).expect("theirs"),
            "{ \"theme\": \"dark\" }\n"
        );
        assert!(!file(Tool::Copilot).exists() && !file(Tool::OpenCode).exists());
        assert_eq!(
            std::fs::read_to_string(file(Tool::Qwen)).expect("theirs"),
            unreadable
        );
        seen(
            "A109",
            "--agent-hook remove leaves the user's own settings byte for byte; an unreadable file is never touched; a backup is kept",
        );
    }

    /// The bubble of a terminal agent's wait shows, with its name and logo.
    fn shown(watcher: &mut Watcher, tool: Tool) {
        let (look, _) = look_until(watcher, tool.name(), SOON, |look| {
            named(look, tool.name()).is_some()
        });
        let bubble = named(&look, tool.name()).expect("its bubble");
        assert_eq!(bubble.logo, tool.key());
        assert_eq!(bubble.state, State::Waiting);
        assert!(bubble.title.ends_with("· work"), "{:?}", bubble.title);
        seen(
            "A114",
            &format!(
                "{} shows its own bubble and logo, titled {:?}",
                tool.name(),
                bubble.title
            ),
        );
    }

    /// Runs the written plugin in node: a question that stays shows after 300 ms, one answered at once never does.
    fn plugin(watcher: &mut Watcher, root: &Path, tool: Tool, file: &Path) {
        std::fs::copy(file, root.join(format!("{}.mjs", tool.key()))).expect("the plugin");
        let driver = root.join("drive.mjs");
        std::fs::write(
            &driver,
            "import { createInterface } from 'node:readline';\n\
             const { Beekeeper } = await import(new URL(process.argv[2], import.meta.url));\n\
             const plugin = await Beekeeper({ directory: process.argv[3] });\n\
             for await (const line of createInterface({ input: process.stdin })) {\n\
               if (line === 'exit') break;\n\
               await plugin.event({ event: JSON.parse(line) });\n\
             }\n",
        )
        .expect("the driver");
        let spawned = Command::new("node")
            .arg(driver)
            .arg(format!("./{}.mjs", tool.key()))
            .arg(home().join("work"))
            .stdin(Stdio::piped())
            .creation_flags(HIDDEN)
            .spawn();
        let Ok(mut node) = spawned else {
            unseen("A108", "no node to run the OpenCode plugin");
            return;
        };
        let mut input = node.stdin.take().expect("stdin");
        let mut tell = |event: Value| {
            writeln!(input, "{event}").expect("node reads");
        };
        let asked = |id: &str, session: &str| json!({ "type": "permission.asked", "properties": { "id": id, "sessionID": session } });
        let replied =
            |id: &str| json!({ "type": "permission.replied", "properties": { "requestID": id } });
        // Answered before the 300 ms: never told.
        tell(asked(&format!("{}-quick", tool.key()), "s"));
        tell(replied(&format!("{}-quick", tool.key())));
        pause(1500);
        assert!(
            named(&watcher.look(), tool.name()).is_none(),
            "a quick one showed"
        );
        tell(asked(&format!("{}-slow", tool.key()), "s"));
        shown(watcher, tool);
        tell(replied(&format!("{}-slow", tool.key())));
        look_until(watcher, "the plugin's done", SOON, |look| {
            named(look, tool.name()).is_none()
        });
        let _ = writeln!(input, "exit");
        drop(input);
        let _ = node.wait();
        seen(
            "A108",
            &format!(
                "{}'s plugin tells after 300 ms, not a question answered at once, and clears it once answered",
                tool.name()
            ),
        );
    }

    // ---- A110 A111 A126-A135: the hook protocol end to end over the named pipe.

    /// Sends a waiting hook of Claude Code and waits for its card.
    fn asks(
        agent: &mut Agent,
        watcher: &mut Watcher,
        session: &str,
        tool: &str,
        input: Value,
        find: &str,
    ) -> (u64, Question) {
        let value = tool_input(session, tool, input, None);
        let id = agent.hook(&["--agent-hook", "claude", "wait"], &value);
        let (look, _) = look_until(watcher, find, SOON, |look| card_of(look, find).is_some());
        (id, card_of(&look, find).expect("its card").clone())
    }

    /// Says no to end a card, which the hook hears.
    fn deny(agent: &mut Agent, watcher: &mut Watcher, id: u64, question: &Question) {
        press(watcher, choice(question, "Deny"));
        assert_eq!(decision(&agent.done(id))["behavior"], "deny");
    }

    fn answers(root: &Path) {
        let mut watcher = Watcher::new().expect("a watcher");
        let mut agent = Agent::new(&[("CLAUDE_CODE_ENTRYPOINT", "cli")]);

        let (id, card) = asks(
            &mut agent,
            &mut watcher,
            "s1",
            "Bash",
            json!({ "command": "git push" }),
            "git push",
        );
        assert_eq!(labels(&card), ["Allow", "Deny", "Open"]);
        assert_eq!(card.title, "Claude Code wants to run");
        assert!(
            card.body.contains("command: git push") && card.body.contains("cwd: ~\\work"),
            "{}",
            card.body
        );
        // An answer written into the folder, as the original read it, does nothing.
        for (stem, _) in note::read_all(&notes()) {
            let _ = std::fs::write(notes().join(format!("{stem}.risposta")), "si");
            let _ = std::fs::write(
                notes().join(format!("{stem}.answer")),
                r#"{"choice":"allow"}"#,
            );
        }
        assert!(
            agent.output(id, Duration::from_millis(1500)).is_none(),
            "answered by a file"
        );
        stranger();
        let (window, records) = press(&mut watcher, choice(&card, "Allow"));
        let window = window.expect("a yes is asked again");
        assert!(
            window.starts_with("[Allow]") && window.contains("command: git push"),
            "{window}"
        );
        assert_eq!(outcomes(&records), [Some(Outcome::Approved)]);
        assert_eq!(decision(&agent.done(id))["behavior"], "allow");
        seen(
            "A135",
            "Claude Code's hook waited on the named pipe and got Allow, confirmed in a window and recorded",
        );
        seen(
            "A134",
            "answer files are ignored; a stranger that opens the pipe gets nothing",
        );

        let (id, card) = asks(
            &mut agent,
            &mut watcher,
            "s2",
            "Bash",
            json!({ "command": "git pull" }),
            "git pull",
        );
        let (window, records) = press(&mut watcher, choice(&card, "Deny"));
        assert!(window.is_none());
        assert_eq!(outcomes(&records), [Some(Outcome::Declined)]);
        let no = decision(&agent.done(id));
        assert_eq!(
            (&no["behavior"], &no["message"]),
            (&json!("deny"), &json!("The user declined this request."))
        );
        seen(
            "A135",
            "Deny goes at once: \"The user declined this request.\"",
        );

        let questions = json!({ "questions": [{ "question": "Keep or replace the file?", "header": "File",
            "options": [{ "label": "Keep", "description": "leave it" }, { "label": "Replace", "description": "write the new one" }] }] });
        let (id, card) = asks(
            &mut agent,
            &mut watcher,
            "s3",
            "AskUserQuestion",
            questions,
            "Keep or replace",
        );
        assert_eq!(labels(&card), ["Keep", "Replace", "Open"]);
        assert!(
            card.body.contains("Replace: write the new one"),
            "{}",
            card.body
        );
        let (window, _) = press(&mut watcher, choice(&card, "Replace"));
        assert!(window.expect("asked again").contains("Answer \"Replace\"?"));
        let chosen = decision(&agent.done(id));
        assert_eq!(chosen["behavior"], "allow");
        assert_eq!(
            chosen["updatedInput"]["answers"],
            json!({ "Keep or replace the file?": "Replace" })
        );
        seen(
            "A132",
            "a question's ready answers are buttons; the picked one goes back after a window",
        );

        cards(&mut agent, &mut watcher);
        elsewhere(root, &mut agent, &mut watcher);

        // `claude -p` and other unseen runs do not wait.
        let mut unseen_run = Agent::new(&[("CLAUDE_CODE_ENTRYPOINT", "sdk-cli")]);
        let value = tool_input("sdk", "Bash", json!({ "command": "make sdk" }), None);
        let id = unseen_run.hook(&["--agent-hook", "claude", "wait"], &value);
        assert_eq!(unseen_run.done(id), "");
        unseen_run.kill();
        // Claude Code from before hooks had "args" runs the program alone.
        let old = json!({ "hook_event_name": "PermissionRequest", "session_id": "old", "cwd": home(), "tool_name": "Bash", "tool_input": { "command": "make old" } });
        let id =
            agent.send(json!({ "do": "hook", "args": [], "old": true, "input": old.to_string() }));
        assert_eq!(agent.done(id), "");
        look_until(&mut watcher, "the old hook's note", SOON, |look| {
            look.bubbles.iter().any(|b| b.detail.contains("make old"))
        });
        let id = agent.send(
            json!({ "do": "hook", "args": ["--agent-hook", "claude", "wait"], "keep": true,
            "input": tool_input("open", "Bash", json!({ "command": "make open" }), None) }),
        );
        assert_eq!(
            agent.output(id, Duration::from_secs(5)).as_deref(),
            Some("")
        );
        seen(
            "A110",
            "the hook reads its input for 1.5 s at most, notes the ask and ends when it need not wait (also Claude Code's old form)",
        );

        // With "Show what they ask" off, the agent asks in its own window.
        watcher.set_options(Options {
            show_asks: false,
            ..Options::default()
        });
        let value = tool_input("hidden", "Bash", json!({ "command": "make secret" }), None);
        let id = agent.hook(&["--agent-hook", "claude", "wait"], &value);
        let mut hidden = false;
        look_until(&mut watcher, "the hook let go", SOON, |look| {
            hidden |= look
                .bubbles
                .iter()
                .any(|b| b.detail.ends_with("waiting for you"));
            assert!(!look.bubbles.iter().any(|b| b.detail.contains("secret")));
            hidden
                && agent
                    .output(id, Duration::ZERO)
                    .is_some_and(|out| out.is_empty())
        });
        seen(
            "A126",
            "\"Show what they ask\" off shows no request and lets the hook go",
        );
        watcher.set_options(Options::default());

        let value = tool_input("closing", "Bash", json!({ "command": "make close" }), None);
        let id = agent.hook(&["--agent-hook", "claude", "wait"], &value);
        look_until(&mut watcher, "make close", SOON, |look| {
            card_of(look, "make close").is_some()
        });
        drop(watcher);
        assert_eq!(agent.done(id), "");
        assert!(note::read_all(&notes()).is_empty(), "notes stay behind");
        seen(
            "A135",
            "the hook stops waiting when the notch closes, and no note stays",
        );
        let value = tool_input("nobody", "Bash", json!({ "command": "make nobody" }), None);
        let id = agent.hook(&["--agent-hook", "claude", "wait"], &value);
        assert_eq!(agent.done(id), "");
        assert!(!notes().exists() || note::read_all(&notes()).is_empty());
        seen(
            "A110",
            "with no notch looking, a hook writes nothing and ends",
        );

        squatter(&mut agent);
    }

    /// A128-A131: what the card shows, and when it offers Allow.
    fn cards(agent: &mut Agent, watcher: &mut Watcher) {
        let file = home().join("notes.txt");
        let (id, card) = asks(
            agent,
            watcher,
            "w",
            "Write",
            json!({ "file_path": file, "content": "hello\nworld" }),
            "notes.txt",
        );
        assert_eq!(
            card.body,
            "Write\nfile_path: ~\\notes.txt\n+ hello\n+ world"
        );
        assert!(card.choices.iter().any(|c| c.label == "Allow"));
        deny(agent, watcher, id, &card);
        seen("A127", "the home folder shows as ~");
        seen(
            "A129",
            "a Write shows its path and whole content, then may be allowed",
        );

        let long = (0..40)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let (id, card) = asks(
            agent,
            watcher,
            "l",
            "Write",
            json!({ "file_path": file, "content": long }),
            "line 0",
        );
        assert_eq!(labels(&card), ["Deny", "Open"]);
        assert_eq!(
            card.footnote,
            "Not all of it shows here: answer in the chat."
        );
        assert!(card.body.ends_with('…'), "{}", card.body);
        deny(agent, watcher, id, &card);
        seen("A129", "a Write too long for the card has no Allow");

        let (id, card) = asks(
            agent,
            watcher,
            "u",
            "Bash",
            json!({ "command": "echo \u{202e}cod.exe" }),
            "cod.exe",
        );
        assert_eq!(labels(&card), ["Deny", "Open"]);
        assert!(
            card.body.contains('\u{fffd}') && !card.body.contains('\u{202e}'),
            "{}",
            card.body
        );
        deny(agent, watcher, id, &card);
        let (id, card) = asks(
            agent,
            watcher,
            "p",
            "ExitPlanMode",
            json!({ "plan": "1. do it" }),
            "plan is ready",
        );
        assert_eq!(labels(&card), ["Deny", "Open"]);
        deny(agent, watcher, id, &card);
        seen(
            "A131",
            "hidden or right-to-left characters become U+FFFD and block Allow, and so does a plan",
        );

        let (id, card) = asks(
            agent,
            watcher,
            "m",
            "mcp__db__query",
            json!({ "command": "select 1", "database": "prod" }),
            "select 1",
        );
        assert!(
            card.body.contains("mcp__db__query") && card.body.contains("database: prod"),
            "{}",
            card.body
        );
        assert!(card.choices.iter().any(|c| c.label == "Allow"));
        deny(agent, watcher, id, &card);
        seen("A128", "an unknown tool shows its name and every argument");
        seen(
            "A130",
            "a tool with a command argument also shows its name and other arguments",
        );

        let words = "word ".repeat(60);
        let (id, card) = asks(
            agent,
            watcher,
            "c",
            "Bash",
            json!({ "command": words.trim() }),
            "word word",
        );
        assert!(
            card.body.lines().all(|l| l.chars().count() <= 72),
            "{}",
            card.body
        );
        assert!(
            card.body.lines().any(|l| l.starts_with('↪')),
            "{}",
            card.body
        );
        deny(agent, watcher, id, &card);
        seen(
            "A127",
            "long lines wrap at 72 columns and say that they go on",
        );
    }

    /// A111: answered in the agent's own window: its log grows and the hook is let go.
    fn elsewhere(root: &Path, agent: &mut Agent, watcher: &mut Watcher) {
        let log = root.join("logs").join("s9.jsonl");
        std::fs::write(&log, "{}\n").expect("a log");
        let value = tool_input("s9", "Bash", json!({ "command": "make log" }), Some(&log));
        let id = agent.hook(&["--agent-hook", "claude", "wait"], &value);
        look_until(watcher, "make log", SOON, |look| {
            card_of(look, "make log").is_some()
        });
        pause(1800);
        assert!(card_of(&watcher.look(), "make log").is_some());
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&log)
            .expect("the log");
        writeln!(file, "{{\"type\":\"tool_result\"}}").expect("written");
        drop(file);
        look_until(watcher, "answered elsewhere", SOON, |look| {
            card_of(look, "make log").is_none()
        });
        assert_eq!(agent.done(id), "");
        seen(
            "A111",
            "an answer given in the agent's own window (its log grows) ends the wait, and the hook prints nothing",
        );
        // And its done hook.
        let value = tool_input("s10", "Bash", json!({ "command": "make done" }), None);
        let id = agent.hook(&["--agent-hook", "claude", "wait"], &value);
        look_until(watcher, "make done", SOON, |look| {
            card_of(look, "make done").is_some()
        });
        let done = agent.hook(&["--agent-hook", "claude", "done"], &value);
        agent.done(done);
        look_until(watcher, "the done hook", SOON, |look| {
            card_of(look, "make done").is_none()
        });
        assert_eq!(agent.done(id), "");
    }

    fn pipe_name() -> String {
        let out = Command::new("whoami")
            .args(["/user", "/fo", "csv", "/nh"])
            .output()
            .expect("whoami");
        let out = String::from_utf8_lossy(&out.stdout);
        let sid = out
            .trim()
            .rsplit(',')
            .next()
            .unwrap_or_default()
            .trim_matches('"');
        format!("com.atharv.beekeeper.native.agents.{sid}")
    }

    fn power_shell(script: &str) -> Command {
        let mut command = Command::new("powershell.exe");
        command
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .stdin(Stdio::null())
            .creation_flags(HIDDEN);
        command
    }

    /// Another program of the same user opens the pipe: it must hear nothing.
    fn stranger() {
        let script = format!(
            "$p = New-Object System.IO.Pipes.NamedPipeClientStream('.', '{}', [System.IO.Pipes.PipeDirection]::InOut)\n\
             $p.Connect(5000)\n\
             try {{ $t = $p.ReadAsync((New-Object byte[] 64), 0, 64); if ($t.Wait(3000)) {{ \"read $($t.Result)\" }} else {{ 'read 0' }} }} catch {{ 'read 0' }}\n\
             $p.Dispose()",
            pipe_name()
        );
        let out = power_shell(&script).output().expect("PowerShell");
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            text.trim(),
            "read 0",
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Another program takes the pipe's name first: a hook tells it nothing; once it goes, the notch takes the pipe.
    fn squatter(agent: &mut Agent) {
        let script = format!(
            "$s = New-Object System.IO.Pipes.NamedPipeServerStream('{}', [System.IO.Pipes.PipeDirection]::InOut, 1)\n\
             [Console]::Out.WriteLine('ready'); [Console]::Out.Flush()\n\
             $s.WaitForConnection()\n\
             $n = $s.Read((New-Object byte[] 4096), 0, 4096)\n\
             [Console]::Out.WriteLine(\"got $n\"); [Console]::Out.Flush()\n\
             Start-Sleep -Seconds 60",
            pipe_name()
        );
        let mut squatter = power_shell(&script)
            .stdout(Stdio::piped())
            .spawn()
            .expect("PowerShell");
        let output = squatter.stdout.take().expect("stdout");
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for text in BufReader::new(output).lines().map_while(Result::ok) {
                let _ = tx.send(text);
            }
        });
        let next = || {
            lines
                .recv_timeout(Duration::from_secs(30))
                .unwrap_or_default()
        };
        assert_eq!(next(), "ready");
        let mut watcher = Watcher::new().expect("a watcher");
        let value = tool_input("sq", "Bash", json!({ "command": "make squat" }), None);
        let id = agent.hook(&["--agent-hook", "claude", "wait"], &value);
        assert_eq!(next(), "got 0");
        assert_eq!(agent.done(id), "");
        let _ = squatter.kill();
        let _ = squatter.wait();
        watcher.look();
        let (id, card) = asks(
            agent,
            &mut watcher,
            "sq2",
            "Bash",
            json!({ "command": "make free" }),
            "make free",
        );
        deny(agent, &mut watcher, id, &card);
        seen(
            "A134",
            "a program that holds the pipe's name first gets no byte of a request, and the pipe is taken back once free",
        );
    }

    // ---- T3 Code's database, made with Windows' own SQLite.

    type Open =
        unsafe extern "system" fn(*const c_char, *mut *mut c_void, i32, *const c_char) -> i32;
    type Exec = unsafe extern "system" fn(
        *mut c_void,
        *const c_char,
        *const c_void,
        *mut c_void,
        *mut *mut c_char,
    ) -> i32;

    type Close = unsafe extern "system" fn(*mut c_void) -> i32;

    struct Database {
        db: *mut c_void,
        exec: Exec,
        close: Close,
    }

    impl Drop for Database {
        fn drop(&mut self) {
            // SAFETY: opened by `create`, closed once; then its folder can go.
            unsafe { (self.close)(self.db) };
        }
    }

    impl Database {
        fn create(path: &Path) -> Database {
            let library = wide("winsqlite3.dll");
            // SAFETY: a system library by name, from System32 alone.
            let module = unsafe {
                LoadLibraryExW(library.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32)
            };
            assert!(!module.is_null(), "no winsqlite3");
            let symbol = |name: &[u8]| {
                // SAFETY: the loaded library and a name that ends in a nul.
                unsafe { GetProcAddress(module, name.as_ptr()) }.expect("a symbol")
            };
            // SAFETY: the signatures of SQLite's C API, which winsqlite3 exports.
            let (open, exec, close) = unsafe {
                (
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Open>(symbol(
                        b"sqlite3_open_v2\0",
                    )),
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Exec>(symbol(
                        b"sqlite3_exec\0",
                    )),
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Close>(symbol(
                        b"sqlite3_close\0",
                    )),
                )
            };
            let name = CString::new(path.to_str().expect("UTF-8")).expect("no nul");
            let mut db = null_mut();
            // SAFETY: a path that ends in a nul, and a place for the handle (SQLITE_OPEN_READWRITE | CREATE).
            let code = unsafe { open(name.as_ptr(), &mut db, 6, null()) };
            assert_eq!(code, 0, "cannot make the database");
            let database = Database { db, exec, close };
            database.run("PRAGMA journal_mode=WAL");
            database
        }

        fn run(&self, sql: &str) {
            let text = CString::new(sql).expect("no nul");
            // SAFETY: an open database and SQL that ends in a nul; no callback or message.
            let code =
                unsafe { (self.exec)(self.db, text.as_ptr(), null(), null_mut(), null_mut()) };
            assert_eq!(code, 0, "{sql}");
        }
    }

    fn ago(seconds: i64) -> String {
        format!(
            "strftime('%Y-%m-%dT%H:%M:%fZ','now','{} seconds')",
            -seconds
        )
    }

    /// T3 Code's tables, as the notch reads them, with one conversation that asks, one that works and one finished.
    fn t3_database(dir: &Path) -> Database {
        let db = Database::create(&dir.join("statev2.sqlite"));
        db.run("CREATE TABLE orchestration_v2_projection_runs(run_id TEXT, thread_id TEXT, ordinal INTEGER, provider TEXT, provider_instance_id TEXT, status TEXT, requested_at TEXT, completed_at TEXT, payload_json TEXT)");
        db.run("CREATE TABLE orchestration_v2_projection_threads(thread_id TEXT, title TEXT, deleted_at TEXT, archived_at TEXT, payload_json TEXT)");
        db.run("CREATE TABLE orchestration_v2_projection_runtime_requests(thread_id TEXT, status TEXT, created_at TEXT, resolved_at TEXT, node_id TEXT)");
        db.run("CREATE TABLE orchestration_v2_projection_turn_items(node_id TEXT, type TEXT, payload_json TEXT)");
        for (thread, title) in [
            ("asks", "Refactor the settings page"),
            ("works", "Fix the login"),
        ] {
            db.run(&format!("INSERT INTO orchestration_v2_projection_threads VALUES('{thread}','{title}',NULL,NULL,json_object('lineage',json_object(),'lastVisitedAt',{}))", ago(3600)));
            db.run(&format!("INSERT INTO orchestration_v2_projection_runs VALUES('r-{thread}','{thread}',1,'claudeAgent','claudeAgent','running',{},NULL,'{{}}')", ago(60)));
        }
        db.run(&format!("INSERT INTO orchestration_v2_projection_runtime_requests VALUES('asks','pending',{},NULL,'n1')", ago(20)));
        db.run("INSERT INTO orchestration_v2_projection_turn_items VALUES('n1','approval_request',json_object('requestKind','command','prompt','git push'))");
        finished(&db, "done", "Write the tests", 400, 120, "'completed'");
        finished(&db, "failed", "Deploy", 300, 200, "'failed'");
        // Archived, a sub-agent's, or looked at since: never listed.
        finished(&db, "archived", "Old", 400, 100, "'completed'");
        db.run(&format!("UPDATE orchestration_v2_projection_threads SET archived_at={} WHERE thread_id='archived'", ago(50)));
        finished(&db, "sub", "Helper", 400, 100, "'completed'");
        db.run("UPDATE orchestration_v2_projection_threads SET payload_json=json_set(payload_json,'$.lineage.parentThreadId','asks') WHERE thread_id='sub'");
        finished(&db, "visited", "Seen", 400, 100, "'completed'");
        db.run(&format!("UPDATE orchestration_v2_projection_threads SET payload_json=json_set(payload_json,'$.lastVisitedAt',{}) WHERE thread_id='visited'", ago(10)));
        for i in 0..9 {
            finished(
                &db,
                &format!("old{i}"),
                "Earlier",
                4000 + i,
                3600 + i,
                "'completed'",
            );
        }
        db
    }

    fn finished(db: &Database, thread: &str, title: &str, asked: i64, ended: i64, status: &str) {
        db.run(&format!("INSERT INTO orchestration_v2_projection_threads VALUES('{thread}','{title}',NULL,NULL,json_object('lineage',json_object(),'lastVisitedAt',{}))", ago(36_000)));
        db.run(&format!("INSERT INTO orchestration_v2_projection_runs VALUES('r-{thread}','{thread}',1,'codex','codex',{status},{},{},'{{}}')", ago(asked), ago(ended)));
    }

    fn t3_bubble<'a>(look: &'a Look, thread: &str) -> Option<&'a Bubble> {
        look.bubbles.iter().find(|b| b.id == format!("t3:{thread}"))
    }

    fn t3(root: &Path) {
        let dir = home().join(".t3").join("userdata");
        std::fs::create_dir_all(&dir).expect("T3 Code's folder");
        let db = t3_database(&dir);
        std::fs::write(dir.join("environment-id"), "env-test\n").expect("an environment");
        let mut engine = Agent::new(&[
            ("CLAUDE_CODE_ENTRYPOINT", "t3-code"),
            ("T3CODE_THREAD_ID", "asks"),
        ]);
        std::fs::write(
            dir.join("server-runtime.json"),
            json!({ "pid": engine.pid() }).to_string(),
        )
        .expect("the engine");
        let mut watcher = Watcher::new().expect("a watcher");

        let (look, news) = look_until(&mut watcher, "T3 Code's chats", SOON, |look| {
            t3_bubble(look, "asks").is_some()
        });
        assert!(
            news.is_empty(),
            "what was already there is not news: {news:?}"
        );
        let asks_now = t3_bubble(&look, "asks").expect("asks");
        assert_eq!(
            (
                asks_now.state,
                asks_now.title.as_str(),
                asks_now.name.as_str()
            ),
            (State::Waiting, "Refactor the settings page", "Claude")
        );
        assert!(asks_now.detail.contains("git push"), "{}", asks_now.detail);
        let card = asks_now.question.as_ref().expect("its card");
        assert_eq!(labels(card), ["Open"]);
        assert_eq!(
            t3_bubble(&look, "works").map(|b| b.state),
            Some(State::Working)
        );
        assert_eq!(t3_bubble(&look, "done").map(|b| b.state), Some(State::Done));
        assert_eq!(
            t3_bubble(&look, "failed").map(|b| b.state),
            Some(State::Failed)
        );
        for gone in ["archived", "sub", "visited"] {
            assert!(t3_bubble(&look, gone).is_none(), "{gone} listed");
        }
        let finished_now = look
            .bubbles
            .iter()
            .filter(|b| matches!(b.state, State::Done | State::Failed))
            .count();
        assert_eq!(finished_now, 8, "at most 8 finished");
        assert_eq!(look.bubbles[0].id, "t3:asks", "who waits is first");
        seen(
            "A105",
            "T3 Code's database (winsqlite3, read only) shows working, waiting, finished and failed chats while its engine runs",
        );
        seen(
            "A106",
            "finished and unopened: at most 8, not archived, not a sub-agent's, not seen since",
        );

        // Its requests are answered through the Claude hook that T3 Code runs.
        let push = tool_input("t", "Bash", json!({ "command": "git push" }), None);
        let pull = tool_input("t", "Bash", json!({ "command": "git pull" }), None);
        let first = engine.hook(&["--agent-hook", "claude", "wait"], &push);
        look_until(&mut watcher, "the push's hook", SOON, |look| {
            card_of(look, "git push").is_some()
        });
        let second = engine.hook(&["--agent-hook", "claude", "wait"], &pull);
        pause(2000);
        let (look, _) = look_until(&mut watcher, "both hooks", SOON, |look| {
            card_of(look, "git push").is_some()
        });
        let card = card_of(&look, "git push").expect("the shown one").clone();
        assert_eq!(labels(&card), ["Allow", "Deny", "Open"]);
        press(&mut watcher, choice(&card, "Deny"));
        assert_eq!(decision(&engine.done(first))["behavior"], "deny");
        let (look, _) = look_until(&mut watcher, "the other request", SOON, |look| {
            card_of(look, "git pull").is_some()
        });
        assert_eq!(
            t3_bubble(&look, "asks").map(|b| b.state),
            Some(State::Waiting)
        );
        let card = card_of(&look, "git pull").expect("the other").clone();
        press(&mut watcher, choice(&card, "Deny"));
        let pressed = Instant::now();
        assert_eq!(decision(&engine.done(second))["behavior"], "deny");
        let look = watcher.look();
        if pressed.elapsed() < Duration::from_millis(2000) {
            assert_eq!(
                t3_bubble(&look, "asks").map(|b| b.state),
                Some(State::Working),
                "hidden after the answer"
            );
        }
        seen(
            "A137",
            "T3 Code's requests are answered by their Claude hook; the chat's other request stays; waiting hides 2.5 s after an answer",
        );

        // A chat that finishes is news at once, and a bubble 3 s later.
        db.run(&format!("UPDATE orchestration_v2_projection_runs SET status='completed', completed_at={} WHERE run_id='r-works'", ago(0)));
        let started = Instant::now();
        let (_, news) = look_until(&mut watcher, "the finish", SOON, |look| {
            t3_bubble(look, "works").is_none()
        });
        let news = news
            .iter()
            .find(|n| n.bubble == "t3:works")
            .expect("its news");
        assert_eq!(
            (news.state, news.title.as_str(), news.logo),
            (State::Done, "Fix the login", "claude")
        );
        assert!(
            news.detail.starts_with("Finished · ") && news.detail.ends_with(" min"),
            "{}",
            news.detail
        );
        seen(
            "A121",
            "news of a finish: \"Finished · 1 min\" with the chat's title and logo",
        );
        look_until(&mut watcher, "the finished bubble", SOON, |look| {
            t3_bubble(look, "works").map(|b| b.state) == Some(State::Done)
        });
        assert!(
            started.elapsed() >= Duration::from_millis(1900),
            "shown before 3 s"
        );
        seen(
            "A106",
            "a finished chat's bubble shows 3 s after it finished",
        );

        t3_links(root, &db, &mut watcher, &mut engine);

        // Looked at in T3 Code, a finished chat leaves.
        assert!(t3_bubble(&watcher.look(), "failed").is_some());
        db.run(&format!("UPDATE orchestration_v2_projection_threads SET payload_json=json_set(payload_json,'$.lastVisitedAt',{}) WHERE thread_id='failed'", ago(0)));
        look_until(&mut watcher, "looked at", SOON, |look| {
            t3_bubble(look, "failed").is_none()
        });
        seen("A106", "a chat looked at in T3 Code leaves the list");
        engine.kill();
        look_until(
            &mut watcher,
            "the engine gone",
            Duration::from_secs(20),
            |look| look.bubbles.is_empty(),
        );
        seen(
            "A105",
            "with T3 Code's engine gone (checked every 6 s) nothing shows",
        );
    }

    /// A registry key of this user's classes, which the test alone made.
    struct Protocol(String);

    impl Drop for Protocol {
        fn drop(&mut self) {
            let key = wide(&self.0);
            // SAFETY: a key under HKCU that `protocol` made.
            unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
        }
    }

    /// Registers `scheme` to record its links into `file`; only on GitHub's runners, and only when no program has it.
    fn protocol(scheme: &str, file: &Path) -> Option<Protocol> {
        std::env::var_os("GITHUB_ACTIONS")?;
        let name = wide(scheme);
        let mut key: HKEY = null_mut();
        // SAFETY: a name that ends in a nul, and a place for the key, closed below.
        let found =
            unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, name.as_ptr(), 0, 0x20019, &mut key) };
        if found == 0 {
            // SAFETY: opened above.
            unsafe { RegCloseKey(key) };
            return None;
        }
        let base = format!(r"Software\Classes\{scheme}");
        let command = format!(
            "\"{}\" --record \"{}\" \"%1\"",
            me().display(),
            file.display()
        );
        let made = Protocol(base.clone());
        let set = |key: &str, value: Option<&str>, data: &str| {
            let (key, data) = (wide(key), wide(data));
            let value = value.map(wide);
            // SAFETY: strings that end in a nul; the data's size is its bytes with the nul.
            let code = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    value.as_ref().map_or(null(), |v| v.as_ptr()),
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                )
            };
            assert_eq!(code, 0, "the registry");
        };
        set(&base, None, &format!("URL:{scheme}"));
        set(&base, Some("URL Protocol"), "");
        set(&format!(r"{base}\shell\open\command"), None, &command);
        Some(made)
    }

    /// The link that a click opened, once the recorder wrote it.
    fn link(file: &Path) -> Option<String> {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            if let Ok(text) = std::fs::read_to_string(file)
                && !text.is_empty()
            {
                return Some(text);
            }
            pause(200);
        }
        None
    }

    /// A119: the click opens the chat's link; A106: T3 in front, a quick reply is not announced.
    fn t3_links(root: &Path, db: &Database, watcher: &mut Watcher, engine: &mut Agent) {
        let file = root.join("logs").join("t3-link.txt");
        let Some(_registered) = protocol("t3code", &file) else {
            unseen(
                "A119",
                "the t3code:// link is opened only on GitHub's runners",
            );
            return;
        };
        watcher.open("t3:done");
        match link(&file) {
            Some(link) => {
                assert!(
                    link.trim_end_matches('/')
                        .ends_with("t3code://threads/env-test/done"),
                    "{link}"
                );
                seen(
                    "A119",
                    "a click on a T3 Code chat opens t3code://threads/env-test/done",
                );
                look_until(watcher, "opened from here", SOON, |look| {
                    t3_bubble(look, "done").is_none()
                });
                seen("A106", "a chat opened from the notch leaves the list");
            }
            None => unseen("A119", "the link did not open here"),
        }
        // T3 Code's program in front (the registered one is this program): a quick reply needs no news.
        engine.window();
        if !engine.front() {
            unseen("A106", "no window could come in front");
            return;
        }
        db.run(&format!("INSERT INTO orchestration_v2_projection_threads VALUES('quick','Quick one',NULL,NULL,json_object('lineage',json_object(),'lastVisitedAt',{}))", ago(36_000)));
        db.run(&format!("INSERT INTO orchestration_v2_projection_runs VALUES('r-quick','quick',1,'codex','codex','running',{},NULL,'{{}}')", ago(5)));
        look_until(watcher, "the quick one", SOON, |look| {
            t3_bubble(look, "quick").is_some()
        });
        db.run(&format!("UPDATE orchestration_v2_projection_runs SET status='completed', completed_at={} WHERE run_id='r-quick'", ago(0)));
        let (_, news) = look_until(watcher, "the quick one done", SOON, |look| {
            t3_bubble(look, "quick").map(|b| b.state) == Some(State::Done)
        });
        assert!(
            news.iter().all(|n| n.bubble != "t3:quick"),
            "announced: {news:?}"
        );
        seen(
            "A106",
            "a reply under 20 s with T3 Code in front is not announced",
        );
    }

    // ---- A111 A116 A118-A120 A138: how waits end, and jumping to the agent.

    /// An `ask` hook of Claude Code, which notes and ends.
    fn noted(
        agent: &mut Agent,
        watcher: &mut Watcher,
        session: &str,
        log: Option<&Path>,
    ) -> String {
        let command = format!("make {session}");
        let value = tool_input(session, "Bash", json!({ "command": command }), log);
        let id = agent.hook(&["--agent-hook", "claude", "ask"], &value);
        agent.done(id);
        let (look, _) = look_until(watcher, &command, SOON, |look| {
            look.bubbles.iter().any(|b| b.detail.contains(&command))
        });
        look.bubbles
            .iter()
            .find(|b| b.detail.contains(&command))
            .map(|b| b.id.clone())
            .expect("its bubble")
    }

    fn there(look: &Look, id: &str) -> bool {
        look.bubbles.iter().any(|b| b.id == id)
    }

    fn ends(root: &Path) {
        let mut watcher = Watcher::new().expect("a watcher");

        // A command of the agent's that runs 4 s or more: it went on.
        let mut agent = Agent::new(&[]);
        let id = noted(&mut agent, &mut watcher, "child", None);
        pause(1300);
        agent.command("ping", &["-n", "20", "127.0.0.1"]);
        pause(2000);
        assert!(there(&watcher.look(), &id), "gone before 4 s");
        look_until(&mut watcher, "its command", SOON, |look| !there(look, &id));
        seen(
            "A111",
            "a command that the agent runs for 4 s ends the wait",
        );
        agent.kill();

        let mut agent = Agent::new(&[]);
        let id = noted(&mut agent, &mut watcher, "exit", None);
        agent.kill();
        look_until(&mut watcher, "the agent gone", SOON, |look| {
            !there(look, &id)
        });
        seen("A111", "an agent that ends takes its wait with it");

        // Two agents in windows of their own, minimised.
        let log = root.join("logs").join("c.jsonl");
        std::fs::write(&log, "{}\n").expect("a log");
        let mut c = Agent::new(&[]);
        let mut d = Agent::new(&[]);
        c.window();
        let c_id = noted(&mut c, &mut watcher, "one", Some(&log));
        pause(1100);
        d.window();
        let d_id = noted(&mut d, &mut watcher, "two", Some(&log));
        let look = watcher.look();
        let order: Vec<&str> = look.bubbles.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(
            order,
            [c_id.as_str(), d_id.as_str()],
            "the longest wait first"
        );
        seen("A116", "waiting agents come first, the longest wait first");

        for (expect_c, who) in [(true, "C"), (false, "D"), (true, "C")] {
            c.minimize();
            d.minimize();
            assert!(watcher.go(), "no one to go to");
            let (agent, other) = if expect_c {
                (&mut c, &mut d)
            } else {
                (&mut d, &mut c)
            };
            until(&format!("window {who} restored"), SOON, || {
                (!agent.state().0).then_some(())
            });
            assert!(other.state().0, "the other was opened too");
        }
        seen(
            "A138",
            "the agent hotkey goes to each waiting agent in turn, restoring its window",
        );
        d.minimize();
        watcher.open(&d_id);
        until("D restored", SOON, || (!d.state().0).then_some(()));
        seen(
            "A118",
            "a click opens the chat: the agent's window comes back",
        );
        seen(
            "A119",
            "a click brings forward the first ancestor window of the agent",
        );
        assert!(
            there(&watcher.look(), &d_id),
            "a log can tell, so a click does not end the wait"
        );
        let mut e = Agent::new(&[]);
        e.window();
        let e_id = noted(&mut e, &mut watcher, "three", None);
        e.minimize();
        watcher.open(&e_id);
        look_until(&mut watcher, "the click ended it", SOON, |look| {
            !there(look, &e_id)
        });
        until("E restored", SOON, || (!e.state().0).then_some(()));
        seen(
            "A120",
            "a click ends a terminal wait only when no log could tell of its answer",
        );

        codex_app(root, &mut watcher);
    }

    /// A119: an agent in the Codex app opens its chat's codex:// link.
    fn codex_app(root: &Path, watcher: &mut Watcher) {
        let file = root.join("logs").join("codex-link.txt");
        let Some(_registered) = protocol("codex", &file) else {
            unseen(
                "A119",
                "the codex:// link is opened only on GitHub's runners",
            );
            return;
        };
        let app = root.join("chatgpt.exe");
        std::fs::copy(me(), &app).expect("a copy");
        let mut codex = Agent::of(&app, &[]);
        let value = tool_input("019b-test", "Bash", json!({ "command": "make chat" }), None);
        let id = codex.hook(&["--agent-hook", "codex", "ask"], &value);
        codex.done(id);
        let (look, _) = look_until(watcher, "make chat", SOON, |look| {
            look.bubbles.iter().any(|b| b.detail.contains("make chat"))
        });
        let bubble = look
            .bubbles
            .iter()
            .find(|b| b.detail.contains("make chat"))
            .expect("it");
        watcher.open(&bubble.id);
        match link(&file) {
            Some(link) => {
                assert!(
                    link.trim_end_matches('/')
                        .ends_with("codex://threads/019b-test"),
                    "{link}"
                );
                seen(
                    "A119",
                    "a click on the Codex app's agent opens codex://threads/<its chat>",
                );
            }
            None => unseen("A119", "the codex:// link did not open here"),
        }
    }

    // ---- A136: Codex's hook holds while its terminal is not in front, 25 s at most.

    fn codex_wait(agent: &mut Agent, command: &str) -> u64 {
        let value = tool_input("cx", "Bash", json!({ "command": command }), None);
        agent.hook(&["--agent-hook", "codex", "wait"], &value)
    }

    fn codex(_: &Path) {
        let mut watcher = Watcher::new().expect("a watcher");
        let mut agent = Agent::new(&[]);
        agent.window();
        agent.minimize();

        let id = codex_wait(&mut agent, "make one");
        let (look, _) = look_until(&mut watcher, "make one", SOON, |look| {
            card_of(look, "make one").is_some()
        });
        assert!(
            agent.output(id, Duration::from_secs(3)).is_none(),
            "gave up while not in front"
        );
        let card = card_of(&look, "make one").expect("card").clone();
        press(&mut watcher, choice(&card, "Deny"));
        assert_eq!(decision(&agent.done(id))["behavior"], "deny");
        seen(
            "A136",
            "Codex's hook holds while its terminal is not in front and takes the notch's answer",
        );

        let id = codex_wait(&mut agent, "make two");
        look_until(&mut watcher, "make two", SOON, |look| {
            card_of(look, "make two").is_some()
        });
        if agent.front() {
            assert_eq!(agent.done(id), "");
            seen(
                "A136",
                "back at Codex's terminal, its hook hands the question back at once",
            );
        } else {
            unseen("A136", "no window could come in front");
        }
        agent.minimize();

        let value = tool_input("cx2", "Bash", json!({ "command": "make ask" }), None);
        let id = agent.hook(&["--agent-hook", "codex", "ask"], &value);
        assert_eq!(agent.done(id), "");
        seen(
            "A136",
            "without answering switched on, Codex's hook never holds",
        );

        agent.minimize();
        let began = Instant::now();
        let id = codex_wait(&mut agent, "make slow");
        let out = loop {
            watcher.look();
            if let Some(out) = agent.output(id, Duration::from_millis(500)) {
                break out;
            }
            assert!(began.elapsed() < Duration::from_secs(45), "held too long");
        };
        assert_eq!(out, "");
        let held = began.elapsed();
        assert!(held >= Duration::from_secs(20), "held only {held:?}");
        seen(
            "A136",
            &format!(
                "with no answer Codex's hook gives the question back after {} s",
                held.as_secs()
            ),
        );
    }

    // ---- Scenarios that need a process without a console, as the app has none.

    /// Runs `scenario` in a process of its own without a console, and passes on what it wrote.
    fn apart(root: &Path, scenario: &str) {
        let log = root.join(format!("{scenario}.log"));
        let _ = std::fs::remove_file(&log);
        // A file, not a pipe: a program left behind cannot hold the tests up.
        let errors = root.join(format!("{scenario}.err"));
        let status = Command::new(me())
            .args(["--scenario", scenario])
            .arg(root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&errors).expect("its errors"))
            .creation_flags(DETACHED)
            .status()
            .expect("a process of its own");
        for text in std::fs::read_to_string(&log).unwrap_or_default().lines() {
            line(text);
        }
        assert!(
            status.success(),
            "{scenario}: {}",
            std::fs::read_to_string(&errors).unwrap_or_default()
        );
    }

    /// `--scenario <name> <root>`: what it shows goes to `<root>/<name>.log`.
    fn detached(name: &str, root: &str) -> ExitCode {
        let root = PathBuf::from(root);
        let log = root.join(format!("{name}.log"));
        let mut out = Vec::new();
        let done = catch_unwind(AssertUnwindSafe(|| match name {
            "antigravity" => antigravity_here(&root, &mut out),
            "tabs" => tabs_here(&root, &mut out),
            _ => panic!("no scenario {name}"),
        }));
        let _ = std::fs::write(log, out.join("\n"));
        if done.is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    fn antigravity(root: &Path) {
        std::fs::create_dir_all(home().join(".gemini").join("antigravity-cli"))
            .expect("its folder");
        apart(root, "antigravity");
    }

    /// `--titled`: a console whose title each line of input sets, as Antigravity CLI sets its own.
    fn titled() -> ExitCode {
        for title in std::io::stdin().lock().lines().map_while(Result::ok) {
            let title = wide(&title);
            // SAFETY: a string that ends in a nul.
            unsafe { SetConsoleTitleW(title.as_ptr()) };
        }
        ExitCode::SUCCESS
    }

    fn antigravity_here(root: &Path, out: &mut Vec<String>) {
        let agy = root.join("agy").join("agy.exe");
        std::fs::create_dir_all(agy.parent().expect("a folder")).expect("its folder");
        std::fs::copy(me(), &agy).expect("a copy");
        let mut watcher = Watcher::new().expect("a watcher");
        let mut child = Command::new(&agy)
            .arg("--titled")
            .stdin(Stdio::piped())
            .creation_flags(OWN_CONSOLE)
            .spawn()
            .expect("agy");
        let mut input = child.stdin.take().expect("stdin");
        writeln!(input, "⚑ 1 needs you · Antigravity CLI · Fix the menu").expect("a title");
        let (look, _) = look_until(&mut watcher, "agy waits", SOON, |look| {
            named(look, "Antigravity").is_some()
        });
        let bubble = named(&look, "Antigravity").expect("its bubble");
        assert_eq!(
            (bubble.title.as_str(), bubble.logo, bubble.state),
            ("Antigravity · Fix the menu", "antigravity", State::Waiting)
        );
        writeln!(input, "Antigravity CLI · Fix the menu").expect("a title");
        look_until(&mut watcher, "agy goes on", SOON, |look| {
            named(look, "Antigravity").is_none()
        });
        let _ = child.kill();
        let _ = child.wait();
        out.push("notch seen A112: Antigravity's console title \"⚑ 1 needs you · …\" shows its bubble, which leaves with the flag".to_string());
    }

    fn tabs(root: &Path) {
        apart(root, "tabs");
    }

    /// `--tab <root> <name>`: a program in a tab of Windows Terminal, titled after it.
    fn tab(root: &str, name: &str) -> ExitCode {
        let title = wide(name);
        // SAFETY: a string that ends in a nul.
        unsafe { SetConsoleTitleW(title.as_ptr()) };
        let root = Path::new(root);
        let _ = std::fs::write(
            root.join(format!("tab-{name}.pid")),
            std::process::id().to_string(),
        );
        // Ending well, its tab closes by itself.
        let began = Instant::now();
        while !root.join("tabs.stop").exists() && began.elapsed() < Duration::from_secs(60) {
            pause(200);
        }
        ExitCode::SUCCESS
    }

    fn born(pid: u32) -> u64 {
        // SAFETY: asks only what any user may know of a process; the times go into four FILETIMEs.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return 0;
            }
            let mut times = [FILETIME::default(); 4];
            let [created, exited, kernel, user] = &mut times;
            GetProcessTimes(process, created, exited, kernel, user);
            CloseHandle(process);
            (u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime)
        }
    }

    unsafe extern "system" fn add_window(window: HWND, list: isize) -> i32 {
        // SAFETY: the Vec that `window_titled` passes, which outlives the enumeration.
        let list = unsafe { &mut *(list as *mut Vec<HWND>) };
        list.push(window);
        1
    }

    /// The process of a window titled `title`, if there is one.
    fn window_titled(title: &str) -> Option<u32> {
        let mut windows: Vec<HWND> = Vec::new();
        // SAFETY: the callback writes the Vec only during this call.
        unsafe { EnumWindows(Some(add_window), &mut windows as *mut Vec<HWND> as isize) };
        windows.into_iter().find_map(|window| {
            let mut text = [0u16; 256];
            // SAFETY: the buffer and its length; and a window of the enumeration.
            unsafe {
                let length = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
                let length = usize::try_from(length).unwrap_or(0).min(text.len());
                (String::from_utf16_lossy(&text[..length]) == title).then(|| {
                    let mut pid = 0;
                    GetWindowThreadProcessId(window, &mut pid);
                    pid
                })
            }
        })
    }

    const TABS: [&str; 2] = ["notch-tab-one", "notch-tab-two"];

    fn tabs_here(root: &Path, out: &mut Vec<String>) {
        // Windows Terminal's alias, which `exists` cannot follow.
        let found = std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join("wt.exe"))
                .find(|file| std::fs::symlink_metadata(file).is_ok())
        });
        let tab = |name: &str| {
            let (program, root) = (me(), root.display());
            format!("new-tab \"{}\" --tab \"{root}\" {name}", program.display())
        };
        let arguments = format!("-w new {} ; {}", tab(TABS[0]), tab(TABS[1]));
        if !found.is_some_and(|wt| shell_start(&wt, &arguments)) {
            out.push("notch unseen A119: no Windows Terminal to try its tabs".to_string());
            return;
        }
        select_in_tabs(root, out);
        let _ = std::fs::write(root.join("tabs.stop"), "");
    }

    /// Started by the shell, which passes on none of this process's handles: they would hold the tests' output open.
    fn shell_start(program: &Path, arguments: &str) -> bool {
        let (verb, file) = (wide("open"), wide(&program.to_string_lossy()));
        let arguments = wide(arguments);
        // SAFETY: strings that end in a nul and live through the call; no owner window or folder.
        let started = unsafe {
            ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                arguments.as_ptr(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        started as usize > 32
    }

    fn select_in_tabs(root: &Path, out: &mut Vec<String>) {
        let pids: Vec<u32> = {
            let end = Instant::now() + Duration::from_secs(30);
            loop {
                let read: Vec<u32> = TABS
                    .iter()
                    .filter_map(|name| {
                        std::fs::read_to_string(root.join(format!("tab-{name}.pid")))
                            .ok()?
                            .parse()
                            .ok()
                    })
                    .collect();
                if read.len() == TABS.len() {
                    break read;
                }
                if Instant::now() > end {
                    out.push(
                        "notch unseen A119: Windows Terminal did not open the tabs".to_string(),
                    );
                    return;
                }
                pause(300);
            }
        };
        let end = Instant::now() + Duration::from_secs(20);
        while window_titled(TABS[1]).is_none() {
            if Instant::now() > end {
                out.push("notch unseen A119: no window shows the last tab".to_string());
                return;
            }
            pause(300);
        }
        let mut watcher = Watcher::new().expect("a watcher");
        let log = root.join("logs").join("tabs.jsonl");
        std::fs::write(&log, "{}\n").expect("a log");
        let since = now_ms();
        let note = Note {
            agent: "claude".to_string(),
            log: Some(log.to_string_lossy().into_owned()),
            pid: pids[0],
            born: born(pids[0]),
            since,
            ..Note::default()
        };
        let stem = "claude-00000000000000a1";
        note::write(&notes(), stem, &note).expect("a note");
        let id = format!("cli:{stem}:{since}");
        look_until(&mut watcher, "the tab's wait", SOON, |look| {
            there(look, &id)
        });
        watcher.open(&id);
        let end = Instant::now() + Duration::from_secs(10);
        let mut selected = false;
        while !selected && Instant::now() < end {
            pause(200);
            selected = window_titled(TABS[0]).is_some();
        }
        if selected {
            out.push("notch seen A119: a click selects the agent's tab in Windows Terminal (by its console's title, over UI Automation)".to_string());
        } else {
            out.push("notch unseen A119: the tab was not selected".to_string());
        }
    }
}
