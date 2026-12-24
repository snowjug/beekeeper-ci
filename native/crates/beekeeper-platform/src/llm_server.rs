//! The app's own language model server: llama.cpp's `llama-server`, unpacked from its pinned archive, run hidden on this
//! PC alone with a key of its own, and ended with the app.

use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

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

/// Unpacks `archive` (checked against its pinned SHA-256 when it was downloaded) into `into`, which it makes whole or not
/// at all.
pub fn unpack(archive: &Path, into: &Path) -> io::Result<()> {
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

/// What the server is started with: on this PC alone, asked only with `key`, tool calls in the model's own template
/// (`--jinja`), no "thinking" before an answer, and no busy waiting for work.
fn arguments(model: &Path, port: u16, key: &str) -> Vec<String> {
    let port = port.to_string();
    [
        "-m",
        &model.to_string_lossy(),
        "--host",
        "127.0.0.1",
        "--port",
        &port,
        "--api-key",
        key,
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
    ]
    .map(String::from)
    .to_vec()
}

/// A key that only this run of the app and its server know.
fn new_key() -> io::Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub struct LlmServer {
    child: Child,
    port: u16,
    key: String,
    #[cfg(windows)]
    _job: Option<job::Job>,
}

impl LlmServer {
    pub fn start(server: &Path, model: &Path) -> io::Result<Self> {
        // A port that is free now; the server takes it a moment later.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
            .local_addr()?
            .port();
        let key = new_key()?;
        let child = hidden(&mut Command::new(server))
            .args(arguments(model, port, &key))
            .stdin(Stdio::null())
            // Its log may hold what was asked.
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            #[cfg(windows)]
            _job: job::Job::holding(&child),
            child,
            port,
            key,
        })
    }

    /// The address of its OpenAI-compatible API.
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    /// Whether it still runs.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Waits until it answers that the model is loaded; false when it ended or took longer than `patience`.
    pub fn wait_ready(&mut self, patience: Duration) -> bool {
        let health = format!("http://127.0.0.1:{}/health", self.port);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(2)))
            .proxy(None)
            .build()
            .into();
        let until = Instant::now() + patience;
        while Instant::now() < until && self.running() {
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
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Windows ends the server with the app, however the app ends.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle as _;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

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
