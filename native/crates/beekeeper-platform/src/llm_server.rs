//! The app's own language model server: llama.cpp's `llama-server`, unpacked from its pinned archive, run hidden on this
//! PC alone with a key of its own, on a port that it picks and then names, and ended with the app.

use std::io::{self, BufRead, BufReader, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use beekeeper_core::download::verified;
use beekeeper_core::local_model::pick_gpu;

/// The system's `tar`, which on Windows reads zip archives as well.
fn tar() -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        PathBuf::from(root).join("System32\\tar.exe")
    } else {
        "tar".into()
    }
}

fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // CREATE_NO_WINDOW: a console program shows none.
        command.creation_flags(0x0800_0000);
    }
    command
}

/// Unpacks `archive` anew into `into`, which it makes whole or not at all, when it is the pinned one of `bytes` and
/// `sha256`; another is removed, so that it is downloaded again.
pub fn unpack(archive: &Path, bytes: u64, sha256: &str, into: &Path) -> io::Result<()> {
    if !verified(archive, bytes, sha256) {
        return Err(io::Error::other("The model server's download has changed."));
    }
    if into.exists() {
        std::fs::remove_dir_all(into)?;
    }
    let partial = into.with_extension("partial");
    if partial.exists() {
        std::fs::remove_dir_all(&partial)?;
    }
    std::fs::create_dir_all(&partial)?;
    let done = hidden(&mut Command::new(tar()))
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&partial)
        .stdin(Stdio::null())
        .status()?;
    if !done.success() {
        return Err(io::Error::other("The model server could not be unpacked."));
    }
    std::fs::rename(partial, into)
}

/// The graphics card that should run the model, as the server lists its devices (`pick_gpu`); none when it does not
/// answer in time.
pub fn graphics(server: &Path, needed_mib: u64) -> Option<String> {
    let mut child = hidden(&mut Command::new(server))
        .arg("--list-devices")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let (said, listed) = channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = out.read_to_string(&mut text);
        let _ = said.send(text);
    });
    let listed = listed.recv_timeout(Duration::from_secs(30));
    let _ = child.kill();
    let _ = child.wait();
    pick_gpu(&listed.ok()?, needed_mib)
}

/// What the server is started with: on this PC alone, on a port that it picks itself, tool calls in the model's own
/// template (`--jinja`), no "thinking" before an answer, no busy waiting for work, and on the graphics card `device`
/// where one was picked (the processor else; macOS keeps its own choice). Its key is not among them: other users of
/// this PC can read a command line.
fn arguments(model: &Path, device: Option<&str>) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "-m",
        &model.to_string_lossy(),
        "--host",
        "127.0.0.1",
        "--port",
        "0",
        "--jinja",
        "--reasoning",
        "off",
        "--no-webui",
        "-c",
        "4096",
        "-np",
        "1",
        "--poll",
        "0",
        // The prompts kept for when another kind of prompt takes the only slot; llama-server's default is 8 GB.
        "--cache-ram",
        "1024",
    ]
    .map(String::from)
    .to_vec();
    match device {
        Some(device) => arguments.extend(["--device", device, "-ngl", "99"].map(String::from)),
        None if cfg!(target_os = "macos") => {}
        None => arguments.extend(["--device", "none"].map(String::from)),
    }
    arguments
}

/// A key that only this run of the app and its server know.
fn new_key() -> io::Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The port that a line of the server's log says that it listens on.
fn named_port(line: &str) -> Option<u16> {
    let (_, port) = line.split_once("listening on http://127.0.0.1:")?;
    port.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// Reads the server's log as long as it runs, so that it never waits on it, and keeps only the port that it names: the
/// log may hold what was asked.
fn follow_log(log: ChildStderr) -> Receiver<u16> {
    let (named, port) = channel();
    std::thread::spawn(move || {
        let mut log = BufReader::new(log);
        let mut line = Vec::new();
        while log.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
            if let Some(port) = named_port(&String::from_utf8_lossy(&line)) {
                let _ = named.send(port);
            }
            line.clear();
        }
    });
    port
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn end(child: &Mutex<Child>) {
    let mut child = lock(child);
    let _ = child.kill();
    let _ = child.wait();
}

/// Ends a server that another thread waits for.
pub struct Stopper(Arc<Mutex<Child>>);

impl Stopper {
    pub fn stop(&self) {
        end(&self.0);
    }
}

pub struct LlmServer {
    child: Arc<Mutex<Child>>,
    named: Receiver<u16>,
    /// 0 until the server names it.
    port: u16,
    key: String,
    #[cfg(windows)]
    _job: job::Job,
}

impl LlmServer {
    pub fn start(server: &Path, model: &Path, device: Option<&str>) -> io::Result<Self> {
        #[cfg(windows)]
        if let Some(ours) = model.parent() {
            job::sweep(server, ours);
        }
        let key = new_key()?;
        let mut child = hidden(&mut Command::new(server))
            .args(arguments(model, device))
            .env("LLAMA_API_KEY", &key)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        #[cfg(windows)]
        let Some(job) = job::Job::holding(&child) else {
            // Without it, the server would outlive an app that crashes (c-sec 063018 F3).
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("The model server could not be held."));
        };
        let Some(log) = child.stderr.take() else {
            return Err(io::Error::other("The model server's log is not read."));
        };
        Ok(Self {
            named: follow_log(log),
            child: Arc::new(Mutex::new(child)),
            port: 0,
            key,
            #[cfg(windows)]
            _job: job,
        })
    }

    /// The address of its OpenAI-compatible API, once it is ready.
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn stopper(&self) -> Stopper {
        Stopper(Arc::clone(&self.child))
    }

    /// Whether it still runs.
    pub fn running(&mut self) -> bool {
        matches!(lock(&self.child).try_wait(), Ok(None))
    }

    /// Waits until it has named its port and answers there that the model is loaded; false when it ended or took longer
    /// than `patience`. Only that port is asked, which the server holds: none that another program could take first.
    pub fn wait_ready(&mut self, patience: Duration) -> bool {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(2)))
            .proxy(None)
            .build()
            .into();
        let until = Instant::now() + patience;
        while Instant::now() < until && self.running() {
            if self.port == 0 {
                match self.named.recv_timeout(Duration::from_millis(200)) {
                    Ok(port) => self.port = port,
                    Err(RecvTimeoutError::Timeout) => {}
                    // Its log ended: the server does, or names nothing.
                    Err(RecvTimeoutError::Disconnected) => sleep(Duration::from_millis(200)),
                }
                continue;
            }
            let health = format!("http://127.0.0.1:{}/health", self.port);
            if agent.get(&health).call().is_ok() {
                return true;
            }
            sleep(Duration::from_millis(200));
        }
        false
    }
}

impl Drop for LlmServer {
    fn drop(&mut self) {
        end(&self.child);
    }
}

/// Windows ends the server with the app, however the app ends.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle as _;
    use std::path::Path;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
    };

    use crate::notch::agents::system::{Processes, image};

    /// Ends a server under `ours` whose app is gone (one that the job did not end, or an older version's): it holds the
    /// model's memory.
    pub fn sweep(server: &Path, ours: &Path) {
        let Some(name) = server.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        let ours = ours.to_string_lossy().to_lowercase();
        let processes = Processes::now();
        for pid in processes.named(&name.to_lowercase()) {
            if !processes.ancestors(pid).is_empty() {
                continue;
            }
            // SAFETY: a process asked to name itself and to end, and closed at once.
            unsafe {
                let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE;
                let process = OpenProcess(rights, 0, pid);
                if !process.is_null() {
                    if image(process).is_some_and(|image| image.starts_with(&ours)) {
                        TerminateProcess(process, 1);
                    }
                    CloseHandle(process);
                }
            }
        }
    }

    pub struct Job(HANDLE);

    // SAFETY: a job handle may be used and closed from any thread.
    unsafe impl Send for Job {}
    // SAFETY: nothing of it is changed after it is made.
    unsafe impl Sync for Job {}

    impl Job {
        pub fn holding(child: &Child) -> Option<Self> {
            // SAFETY: no name and default security; checked below.
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if job.is_null() {
                return None;
            }
            let job = Job(job);
            // SAFETY: a plain struct of numbers, for which zeros are a value.
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
            // SAFETY: the struct and its size; the handles are open.
            let held = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size,
                ) != 0
                    && AssignProcessToJobObject(job.0, child.as_raw_handle()) != 0
            };
            held.then_some(job)
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: created above, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(all(test, windows))]
mod job_tests {
    use std::io::{BufRead as _, BufReader};
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use crate::notch::agents::system::born;

    /// What `holder` does: "job" puts its child in a job, "none" does not.
    const ROLE: &str = "BK_JOB_ROLE";
    const PROGRAM: &str = "BK_JOB_PROGRAM";

    /// Windows ends what the job holds when it closes, which it does with the app, however the app ends.
    #[test]
    fn what_the_job_holds_ends_with_it() {
        let mut child = Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let job = super::job::Job::holding(&child).unwrap();
        assert!(child.try_wait().unwrap().is_none());
        drop(job);
        let until = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < until, "still running");
            sleep(Duration::from_millis(50));
        }
    }

    /// Not a test: a stand-in app (with or without a job round its child) or server, run by the tests below.
    #[test]
    fn holder() {
        let Ok(role) = std::env::var(ROLE) else {
            return;
        };
        if role != "server" {
            let program = std::env::var_os(PROGRAM).unwrap();
            let mut child = stand_in(Path::new(&program), "server");
            let _job = (role == "job").then(|| super::job::Job::holding(&child).unwrap());
            println!("pid:{}", child.id());
            sleep(Duration::from_secs(60));
            let _ = child.wait();
        } else {
            sleep(Duration::from_secs(60));
        }
    }

    fn stand_in(program: &Path, role: &str) -> Child {
        Command::new(program)
            .args(["--exact", "llm_server::job_tests::holder", "--nocapture"])
            .env(ROLE, role)
            .env(PROGRAM, program)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// Runs a stand-in app and force-closes it, as Task Manager does: the id of the server that it had started.
    fn force_closed(program: &Path, role: &str) -> u32 {
        let mut app = stand_in(program, role);
        let pid = BufReader::new(app.stdout.take().unwrap())
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.split_once("pid:")?.1.trim().parse().ok())
            .unwrap();
        assert!(born(pid).is_some(), "the server runs");
        app.kill().unwrap();
        app.wait().unwrap();
        pid
    }

    fn ends(pid: u32) -> bool {
        let until = Instant::now() + Duration::from_secs(10);
        while born(pid).is_some() && Instant::now() < until {
            sleep(Duration::from_millis(50));
        }
        born(pid).is_none()
    }

    #[test]
    fn the_server_ends_with_an_app_that_is_force_closed_and_an_orphan_is_swept() {
        let folder = std::env::temp_dir().join(format!("bk-llm-job-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("llama-server.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();

        assert!(ends(force_closed(&program, "job")), "the job ends it");

        let orphan = force_closed(&program, "none");
        assert!(born(orphan).is_some(), "without a job it stays");
        super::job::sweep(&program, &folder);
        assert!(ends(orphan), "the next start sweeps it away");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
