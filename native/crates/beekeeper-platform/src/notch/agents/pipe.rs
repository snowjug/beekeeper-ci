//! The pipe between a waiting hook and the notch: only this user may open it, never over the network, one connection
//! for each request, and each end checks that the other runs Beekeeper's own program as this user. What goes over it is
//! `beekeeper_core::notch::agents::channel`.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use beekeeper_core::notch::agents::channel::{self, Answer, Challenge};
use beekeeper_core::notch::agents::note::Note;
use beekeeper_core::notch::agents::watch::Hook;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, PeekNamedPipe,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};

/// The most hooks that wait at once.
const MOST: usize = 16;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn image(process: HANDLE) -> Option<String> {
    let mut path = vec![0u16; 32_768];
    let mut length = path.len() as u32;
    // SAFETY: the buffer and its length, and an open process.
    if unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(path.get(..length as usize)?).to_lowercase())
}

/// The user's SID as text.
fn user(process: HANDLE) -> Option<String> {
    let mut token = std::ptr::null_mut();
    // SAFETY: an open process and a place for the token, closed below.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    // Aligned for a TOKEN_USER, with room for its SID.
    let mut buffer = [0u64; 32];
    let mut length = 0;
    // SAFETY: the buffer and its size in bytes.
    let read = unsafe {
        let size = std::mem::size_of_val(&buffer) as u32;
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &mut length,
        )
    };
    // SAFETY: opened above.
    unsafe { CloseHandle(token) };
    if read == 0 {
        return None;
    }
    let mut text = std::ptr::null_mut();
    // SAFETY: Windows wrote a TOKEN_USER at the start of the buffer.
    let converted = unsafe {
        let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        ConvertSidToStringSidW(sid, &mut text)
    };
    if converted == 0 {
        return None;
    }
    // SAFETY: a string ending with a zero that Windows allocated; read, then freed once.
    unsafe {
        let mut length = 0;
        while *text.add(length) != 0 {
            length += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        Some(sid)
    }
}

/// A process's program and user.
fn identity(pid: u32) -> Option<(String, String)> {
    // SAFETY: asks only what any user may know of a process.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let found = image(process).zip(user(process));
    // SAFETY: opened above.
    unsafe { CloseHandle(process) };
    found
}

fn me() -> Option<(String, String)> {
    // SAFETY: no arguments.
    identity(unsafe { GetCurrentProcessId() })
}

/// Whether that process runs Beekeeper's own program, as this user.
fn ours(pid: u32) -> bool {
    me().is_some_and(|mine| identity(pid) == Some(mine))
}

fn name() -> Option<String> {
    let (_, user) = me()?;
    Some(format!(
        r"\\.\pipe\com.atharv.beekeeper.native.agents.{user}"
    ))
}

/// 128 random bits.
fn nonce() -> Option<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(channel::hex(&bytes))
}

/// Whether the other end sent something; an error once it closed.
fn ready(pipe: &File) -> io::Result<bool> {
    let mut available = 0;
    // SAFETY: an open pipe, of which only the count is asked.
    let read = unsafe {
        PeekNamedPipe(
            pipe.as_raw_handle(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &mut available,
            std::ptr::null_mut(),
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(available > 0)
}

fn arrives(pipe: &File, within: Duration) -> bool {
    let until = Instant::now() + within;
    loop {
        match ready(pipe) {
            Ok(true) => return true,
            Err(_) => return false,
            Ok(false) if Instant::now() >= until => return false,
            Ok(false) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// One instance of the pipe, which this user alone may open, and never over the network.
fn instance(name: &str, first: bool) -> Option<File> {
    let (_, user) = me()?;
    let sddl = wide(&format!("D:P(A;;GA;;;{user})"));
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: the string ends with a zero; the descriptor is freed below.
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 {
        return None;
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    // The first instance fails when another program already holds the name.
    let open = PIPE_ACCESS_DUPLEX
        | if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
    // Bytes and blocking calls are the defaults.
    let mode = PIPE_REJECT_REMOTE_CLIENTS;
    let name = wide(name);
    // SAFETY: the name ends with a zero; the attributes live through the call.
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            open,
            mode,
            PIPE_UNLIMITED_INSTANCES,
            64 << 10,
            64 << 10,
            0,
            &attributes,
        )
    };
    // SAFETY: allocated by the conversion, used no more.
    unsafe { LocalFree(descriptor) };
    // SAFETY: a handle of this process that nothing else holds, now owned by the File.
    (handle != INVALID_HANDLE_VALUE).then(|| unsafe { File::from_raw_handle(handle) })
}

/// A hook that waits.
struct Conn {
    id: u64,
    pipe: File,
    stem: String,
    note: Note,
    nonce: String,
    digest: String,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    next: AtomicU64,
    waiting: Mutex<Vec<Conn>>,
}

fn lock(waiting: &Mutex<Vec<Conn>>) -> MutexGuard<'_, Vec<Conn>> {
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The notch's end of the pipe, listening on a thread of its own.
pub struct Server {
    shared: Arc<Shared>,
    name: String,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// None when the pipe cannot be made safely, as when another program holds its name: then nothing is answered.
    pub fn start() -> Option<Server> {
        let name = name()?;
        let first = instance(&name, true)?;
        let shared = Arc::new(Shared::default());
        let (theirs, listened) = (Arc::clone(&shared), name.clone());
        let thread = std::thread::spawn(move || listen(&theirs, &listened, first));
        Some(Server {
            shared,
            name,
            thread: Some(thread),
        })
    }

    /// The hooks that wait, oldest first; those that left are dropped.
    pub fn hooks(&self) -> Vec<Hook> {
        let mut waiting = lock(&self.shared.waiting);
        waiting.retain(|c| ready(&c.pipe).is_ok());
        waiting
            .iter()
            .map(|c| Hook {
                id: c.id,
                stem: c.stem.clone(),
                note: c.note.clone(),
            })
            .collect()
    }

    /// Sends the choice to the hook of that connection, which then goes.
    pub fn answer(&self, id: u64, choice: &str) -> bool {
        let Some(mut conn) = self.take(id) else {
            return false;
        };
        let answer = Answer {
            nonce: conn.nonce,
            digest: conn.digest,
            choice: choice.to_string(),
        };
        channel::send(&mut conn.pipe, &answer).is_ok()
    }

    /// Closes a hook's connection without an answer.
    pub fn release(&self, id: u64) {
        drop(self.take(id));
    }

    fn take(&self, id: u64) -> Option<Conn> {
        let mut waiting = lock(&self.shared.waiting);
        let at = waiting.iter().position(|c| c.id == id)?;
        Some(waiting.remove(at))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // A connection of its own wakes the listening thread, which then ends and lets go of the pipe's name.
        if let Some(thread) = self.thread.take() {
            for _ in 0..20 {
                if thread.is_finished() || open(&self.name).is_ok() {
                    let _ = thread.join();
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        // Every waiting hook is let go.
        lock(&self.shared.waiting).clear();
    }
}

/// Takes each hook on a thread of its own, with one instance always listening for the next.
fn listen(shared: &Arc<Shared>, name: &str, mut pipe: File) {
    loop {
        // SAFETY: an open instance of the pipe, without overlapped I/O.
        let connected = unsafe {
            ConnectNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut()) != 0
                || GetLastError() == ERROR_PIPE_CONNECTED
        };
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let Some(next) = instance(name, false) else {
            return;
        };
        let client = std::mem::replace(&mut pipe, next);
        if connected {
            let shared = Arc::clone(shared);
            std::thread::spawn(move || welcome(&shared, client));
        }
    }
}

/// Only Beekeeper's own program, run by this user, is heard.
fn welcome(shared: &Shared, mut pipe: File) {
    let mut pid = 0;
    // SAFETY: a connected pipe and a place for the id.
    if unsafe { GetNamedPipeClientProcessId(pipe.as_raw_handle(), &mut pid) } == 0 || !ours(pid) {
        return;
    }
    let Some(challenge) = nonce() else {
        return;
    };
    let hello = Challenge {
        challenge: challenge.clone(),
    };
    if channel::send(&mut pipe, &hello).is_err() || !arrives(&pipe, Duration::from_secs(5)) {
        return;
    }
    let Ok(frame) = channel::receive(&mut pipe) else {
        return;
    };
    let Some(ask) = channel::accept(&frame, &challenge) else {
        return;
    };
    let mut waiting = lock(&shared.waiting);
    if waiting.len() < MOST {
        waiting.push(Conn {
            id: shared.next.fetch_add(1, Ordering::SeqCst) + 1,
            pipe,
            stem: ask.stem,
            note: ask.note,
            nonce: ask.nonce,
            digest: channel::digest(&frame),
        });
    }
}

fn open(name: &str) -> io::Result<File> {
    // The other end may learn who this is, not act as it.
    OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(name)
}

/// The hook's end, once the other end is checked to be Beekeeper.
fn connect() -> Option<File> {
    let name = name()?;
    let mut tries = 0;
    let pipe = loop {
        match open(&name) {
            Ok(pipe) => break pipe,
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && tries < 40 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    };
    let mut pid = 0;
    // SAFETY: an open pipe and a place for the id.
    let found = unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } != 0;
    (found && ours(pid)).then_some(pipe)
}

/// Asks the notch and waits for its answer. None once the notch lets go, the agent ends or `leave` says so.
pub fn ask(
    stem: &str,
    note: &Note,
    alive: impl Fn() -> bool,
    leave: impl Fn() -> bool,
) -> Option<String> {
    let mut pipe = connect()?;
    if !arrives(&pipe, Duration::from_secs(2)) {
        return None;
    }
    let challenge = channel::receive(&mut pipe).ok()?;
    let nonce = nonce()?;
    let question = channel::question(&challenge, &nonce, stem, note)?;
    let sent = channel::digest(&channel::send(&mut pipe, &question).ok()?);
    loop {
        match ready(&pipe) {
            Ok(false) => {}
            // The answer, or the notch letting go; what it sent before closing can still be read.
            Ok(true) | Err(_) => {
                let frame = channel::receive(&mut pipe).ok()?;
                return channel::verdict(&frame, &nonce, &sent);
            }
        }
        if !alive() || leave() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}
