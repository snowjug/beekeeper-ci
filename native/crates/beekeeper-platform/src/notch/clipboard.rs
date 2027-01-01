//! Watching what is copied, on a window of its own that only takes messages (`AddClipboardFormatListener`: nothing is
//! polled), and putting a copy back.
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use beekeeper_core::notch::clipboard::{
    Clips, Content, Keeping, MAX_PICTURE_BYTES, MAX_TEXT_BYTES, SECRET_FORMATS, SECRET_WHEN_ZERO,
    says_no, thumbnail,
};
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Storage::Compression::{
    COMPRESS_ALGORITHM_XPRESS_HUFF, CloseCompressor, CloseDecompressor, Compress, CreateCompressor,
    CreateDecompressor, Decompress,
};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, KillTimer, MSG,
    PostMessageW, RegisterClassW, SetTimer, WM_APP, WM_CLIPBOARDUPDATE, WM_TIMER, WNDCLASSW,
};

use crate::process::Gate;

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

/// A program may write its formats one by one: read this long after the last change.
const SETTLE_MS: u32 = 60;
const TIMER: usize = 1;
/// The clipboard changed.
const CHANGED: u32 = WM_APP + 1;
/// Something to put on it waits.
const PUT: u32 = WM_APP + 2;
const PUT_WAIT: Duration = Duration::from_secs(3);

struct Put {
    format: u32,
    bytes: Vec<u8>,
    gate: Gate,
    done: SyncSender<bool>,
}

/// The watcher's window, and what it is asked to put on the clipboard.
static WATCHER: OnceLock<(isize, Sender<Put>)> = OnceLock::new();

/// Watches the clipboard for `clips` from now on. False when it cannot, or when it is watched already.
pub fn watch(clips: Arc<Clips>) -> bool {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return false;
    }
    let (ready, started) = sync_channel(1);
    let spawned = thread::Builder::new()
        .name("clipboard-history".into())
        .spawn(move || serve(&clips, &ready));
    spawned.is_ok() && started.recv().unwrap_or(false)
}

/// Puts a copy of the history back on the clipboard, from any thread but the watcher's; false when it could not.
pub fn copy_again(content: &Content) -> bool {
    let Some((window, puts)) = WATCHER.get() else {
        return false;
    };
    let (format, bytes) = match content {
        Content::Text(text) => {
            let units = text.encode_utf16().chain([0]);
            (CF_UNICODETEXT, units.flat_map(u16::to_le_bytes).collect())
        }
        Content::Picture { packed, .. } => match unpack(packed) {
            Some(dib) => (CF_DIB, dib),
            None => return false,
        },
    };
    let (done, answer) = sync_channel(1);
    let put = Put {
        format,
        bytes,
        gate: Gate::current(),
        done,
    };
    // SAFETY: a message number to a window, which ignores one that is gone.
    let asked = puts.send(put).is_ok() && unsafe { PostMessageW(*window as HWND, PUT, 0, 0) } != 0;
    asked && answer.recv_timeout(PUT_WAIT).unwrap_or(false)
}

/// The watcher's thread: its window and its messages.
fn serve(clips: &Clips, ready: &SyncSender<bool>) {
    let Some(window) = listener() else {
        let _ = ready.send(false);
        return;
    };
    let (sender, puts): (Sender<Put>, Receiver<Put>) = channel();
    let _ = WATCHER.set((window as isize, sender));
    let _ = ready.send(true);
    // SAFETY: MSG is plain data that GetMessageW fills.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: `message` lives through the loop.
    while unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } > 0 {
        match message.message {
            CHANGED => {
                // Nothing copied in a private session is ever read: not even a timer is set.
                let keeping = clips.keeping() == Keeping::On;
                // SAFETY: the watcher's window and its one timer.
                unsafe {
                    if keeping {
                        SetTimer(window, TIMER, SETTLE_MS, None);
                    } else {
                        KillTimer(window, TIMER);
                    }
                }
            }
            WM_TIMER if message.wParam == TIMER => {
                // SAFETY: the watcher's window and its one timer.
                unsafe { KillTimer(window, TIMER) };
                read(window, clips);
            }
            PUT => {
                for put in puts.try_iter() {
                    // "stop" or read-only mode may have come while it waited for its turn.
                    let done = put.gate.check().is_ok() && write(window, put.format, &put.bytes);
                    let _ = put.done.send(done);
                }
            }
            // SAFETY: a message that GetMessageW gave.
            _ => unsafe {
                DispatchMessageW(&message);
            },
        }
    }
}

unsafe extern "system" fn proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the arguments are Windows' own.
    unsafe {
        if message == WM_CLIPBOARDUPDATE {
            PostMessageW(window, CHANGED, 0, 0);
            return 0;
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

/// A window that only takes messages, told of each change of the clipboard.
fn listener() -> Option<HWND> {
    let class: Vec<u16> = "BeekeeperClipboard\0".encode_utf16().collect();
    // SAFETY: the class name ends with a zero and outlives the calls; the window procedure is `proc`; the other
    // pointers may be null.
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let mut described: WNDCLASSW = std::mem::zeroed();
        described.lpfnWndProc = Some(proc);
        described.hInstance = instance;
        described.lpszClassName = class.as_ptr();
        RegisterClassW(&described);
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        (!window.is_null() && AddClipboardFormatListener(window) != 0).then_some(window)
    }
}

/// The clipboard held open, closed when dropped.
struct Open;

impl Open {
    fn new(window: HWND) -> Option<Open> {
        // Another program may hold it for a moment.
        let opened = (0..10).any(|attempt| {
            if attempt > 0 {
                thread::sleep(Duration::from_millis(25));
            }
            // SAFETY: the watcher's window.
            unsafe { OpenClipboard(window) != 0 }
        });
        opened.then_some(())?;
        Some(Open)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by `new`.
        unsafe { CloseClipboard() };
    }
}

enum Copied {
    Text(Vec<u8>),
    Bitmap(Vec<u8>),
}

/// What was copied, unless it is not to be kept: a password manager's, files, or a text that Beekeeper put there to be
/// pasted.
fn copied(window: HWND) -> Option<Copied> {
    let _open = Open::new(window)?;
    // SAFETY: no arguments.
    let number = unsafe { GetClipboardSequenceNumber() };
    if crate::clipboard::lent(number) || secret() || available(CF_HDROP) {
        return None;
    }
    if available(CF_UNICODETEXT) {
        return bytes(CF_UNICODETEXT, MAX_TEXT_BYTES).map(Copied::Text);
    }
    bytes(CF_DIB, MAX_PICTURE_BYTES).map(Copied::Bitmap)
}

fn read(window: HWND, clips: &Clips) {
    // Asked again: a private session may have begun while it waited.
    if clips.keeping() != Keeping::On {
        return;
    }
    // Read first, then made small and packed once the clipboard is closed again.
    let content = match copied(window) {
        Some(Copied::Text(text)) => Content::text_of(&text),
        Some(Copied::Bitmap(dib)) => picture(&dib),
        None => None,
    };
    if let Some(content) = content {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |since| since.as_millis() as i64);
        clips.keep(content, now);
    }
}

fn picture(dib: &[u8]) -> Option<Content> {
    let (thumbnail, width, height) = thumbnail(dib)?;
    Some(Content::Picture {
        packed: pack(dib)?.into(),
        thumbnail,
        width,
        height,
    })
}

fn format(name: &str) -> u32 {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated name.
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

fn available(format: u32) -> bool {
    // SAFETY: a format number.
    unsafe { IsClipboardFormatAvailable(format) != 0 }
}

/// Whether what is on the open clipboard is marked as not to be kept; also where that cannot be told.
fn secret() -> bool {
    let marked = |name: &&str| match format(name) {
        0 => true,
        format => available(format),
    };
    let refused = |name: &&str| match format(name) {
        0 => true,
        format => available(format) && says_no(bytes(format, 64).as_deref()),
    };
    SECRET_FORMATS.iter().any(marked) || SECRET_WHEN_ZERO.iter().any(refused)
}

/// The bytes of a format of the open clipboard; none when there are none or more than `most`.
fn bytes(format: u32, most: usize) -> Option<Vec<u8>> {
    // SAFETY: the clipboard is open; the handle is its own, locked only while it is copied, and its size is asked of it.
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return None;
        }
        let size = GlobalSize(handle);
        if size == 0 || size > most {
            return None;
        }
        let data = GlobalLock(handle).cast::<u8>();
        if data.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(data, size).to_vec();
        GlobalUnlock(handle);
        Some(bytes)
    }
}

fn write(window: HWND, format: u32, bytes: &[u8]) -> bool {
    let Some(_open) = Open::new(window) else {
        return false;
    };
    // SAFETY: the clipboard is open for the watcher's window; the memory is as long as `bytes`, and is Windows' once
    // SetClipboardData takes it.
    unsafe {
        if EmptyClipboard() == 0 {
            return false;
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if memory.is_null() {
            return false;
        }
        let to = GlobalLock(memory).cast::<u8>();
        if to.is_null() {
            GlobalFree(memory);
            return false;
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
        GlobalUnlock(memory);
        if SetClipboardData(format, memory).is_null() {
            GlobalFree(memory);
            return false;
        }
        true
    }
}

/// Packed with Windows' compression: a few milliseconds, and equal pictures pack alike, so that they are found.
fn pack(dib: &[u8]) -> Option<Vec<u8>> {
    // SAFETY: each buffer is given with its length, and the compressor made here is closed.
    unsafe {
        let mut compressor = ptr::null_mut();
        let made = CreateCompressor(
            COMPRESS_ALGORITHM_XPRESS_HUFF,
            ptr::null(),
            &mut compressor,
        );
        if made == 0 {
            return None;
        }
        // Noise grows a little at worst.
        let mut packed = vec![0u8; dib.len() + dib.len() / 64 + 4096];
        let mut size = 0;
        let done = Compress(
            compressor,
            dib.as_ptr().cast(),
            dib.len(),
            packed.as_mut_ptr().cast(),
            packed.len(),
            &mut size,
        );
        CloseCompressor(compressor);
        (done != 0).then(|| {
            packed.truncate(size);
            packed.shrink_to_fit();
            packed
        })
    }
}

fn unpack(packed: &[u8]) -> Option<Vec<u8>> {
    // SAFETY: each buffer is given with its length (none to ask the size), and the decompressor made here is closed.
    unsafe {
        let mut decompressor = ptr::null_mut();
        let made = CreateDecompressor(
            COMPRESS_ALGORITHM_XPRESS_HUFF,
            ptr::null(),
            &mut decompressor,
        );
        if made == 0 {
            return None;
        }
        let mut size = 0;
        // The first call only says how much room it needs.
        Decompress(
            decompressor,
            packed.as_ptr().cast(),
            packed.len(),
            ptr::null_mut(),
            0,
            &mut size,
        );
        let mut dib = vec![0u8; size];
        let done = Decompress(
            decompressor,
            packed.as_ptr().cast(),
            packed.len(),
            dib.as_mut_ptr().cast(),
            dib.len(),
            &mut size,
        );
        CloseDecompressor(decompressor);
        (done != 0 && size > 0).then(|| {
            dib.truncate(size);
            dib
        })
    }
}
