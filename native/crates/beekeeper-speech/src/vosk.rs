//! The Vosk recogniser (libvosk), loaded when it is needed: without the library the app runs, and only the wake word is
//! missing. The model is the one that the Electron app downloads (vosk-model-small-en-us-0.15), unpacked.

use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(any(windows, test))]
use std::sync::{Mutex, PoisonError};

use beekeeper_core::listener::{Engine, Recognizer as Recognize};
use beekeeper_core::listening::Streaming;
use libloading::Library;

use crate::library;

pub use beekeeper_core::listener::{Heard, Word};

/// The file of the library on this system.
pub const LIBRARY_NAME: &str = if cfg!(windows) {
    "libvosk.dll"
} else if cfg!(target_os = "macos") {
    "libvosk.dylib"
} else {
    "libvosk.so"
};

#[derive(Debug)]
pub enum VoskError {
    /// The library could not be loaded, or is not Vosk's.
    Library(String),
    /// Vosk took no model from this folder.
    Model(PathBuf),
    Recognizer,
}

impl fmt::Display for VoskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VoskError::Library(why) => write!(f, "libvosk could not be loaded: {why}"),
            VoskError::Model(folder) => write!(f, "No Vosk model in {}", folder.display()),
            VoskError::Recognizer => f.write_str("Vosk could not make a recogniser"),
        }
    }
}

impl std::error::Error for VoskError {}

struct Api {
    model_new: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    model_free: unsafe extern "C" fn(*mut c_void),
    recognizer_new: unsafe extern "C" fn(*mut c_void, c_float, *const c_char) -> *mut c_void,
    /// A recogniser that knows every word, not only a grammar's.
    recognizer_any: unsafe extern "C" fn(*mut c_void, c_float) -> *mut c_void,
    reset: unsafe extern "C" fn(*mut c_void),
    set_words: unsafe extern "C" fn(*mut c_void, c_int),
    accept: unsafe extern "C" fn(*mut c_void, *const i16, c_int) -> c_int,
    result: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    partial_result: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    final_result: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    recognizer_free: unsafe extern "C" fn(*mut c_void),
    set_log_level: unsafe extern "C" fn(c_int),
    /// Kept so that the functions above stay loaded.
    _library: Library,
}

/// The DLLs that libvosk is built on, which lie beside it on Windows.
const BESIDE: &[&str] = &[
    "libwinpthread-1.dll",
    "libgcc_s_seh-1.dll",
    "libstdc++-6.dll",
];

impl Api {
    fn load(path: &Path) -> Result<Api, String> {
        let library = library::open(path, BESIDE)?;
        let symbol = |error| library::unloaded(&error, path);
        // SAFETY: the names and signatures are those of vosk_api.h.
        unsafe {
            Ok(Api {
                model_new: *library.get(b"vosk_model_new\0").map_err(symbol)?,
                model_free: *library.get(b"vosk_model_free\0").map_err(symbol)?,
                recognizer_new: *library.get(b"vosk_recognizer_new_grm\0").map_err(symbol)?,
                recognizer_any: *library.get(b"vosk_recognizer_new\0").map_err(symbol)?,
                reset: *library.get(b"vosk_recognizer_reset\0").map_err(symbol)?,
                set_words: *library
                    .get(b"vosk_recognizer_set_words\0")
                    .map_err(symbol)?,
                accept: *library
                    .get(b"vosk_recognizer_accept_waveform_s\0")
                    .map_err(symbol)?,
                result: *library.get(b"vosk_recognizer_result\0").map_err(symbol)?,
                partial_result: *library
                    .get(b"vosk_recognizer_partial_result\0")
                    .map_err(symbol)?,
                final_result: *library
                    .get(b"vosk_recognizer_final_result\0")
                    .map_err(symbol)?,
                recognizer_free: *library.get(b"vosk_recognizer_free\0").map_err(symbol)?,
                set_log_level: *library.get(b"vosk_set_log_level\0").map_err(symbol)?,
                _library: library,
            })
        }
    }
}

/// The loaded library.
#[derive(Clone)]
pub struct Vosk {
    api: Arc<Api>,
}

impl Vosk {
    pub fn load(path: &Path) -> Result<Vosk, VoskError> {
        let api = Api::load(path).map_err(VoskError::Library)?;
        // SAFETY: takes an int; -1 keeps Vosk from writing to the console.
        unsafe { (api.set_log_level)(-1) };
        Ok(Vosk { api: Arc::new(api) })
    }

    pub fn model(&self, folder: &Path) -> Result<Model, VoskError> {
        let missing = || VoskError::Model(folder.to_path_buf());
        let raw = open_model(folder, |path| {
            let path = path.to_str().and_then(|p| CString::new(p).ok())?;
            // SAFETY: a NUL-terminated path.
            Some(unsafe { (self.api.model_new)(path.as_ptr()) })
        })
        .flatten()
        .filter(|raw| !raw.is_null())
        .ok_or_else(missing)?;
        Ok(Model {
            loaded: Arc::new(LoadedModel {
                api: Arc::clone(&self.api),
                raw,
            }),
        })
    }
}

/// What libvosk is given for a model folder, and the folder it is relative to. Its C runtime may read a path in the
/// system's code page whatever the app's manifest says, so a folder with other letters is given by its short (8.3) name,
/// which is ASCII; where the volume keeps none, by its own name, with its parent made the current folder.
#[cfg(any(windows, test))]
fn reachable(folder: &Path, short: Option<PathBuf>) -> (Option<&Path>, PathBuf) {
    let ascii = |path: &Path| path.to_str().is_some_and(str::is_ascii);
    if ascii(folder) {
        return (None, folder.to_path_buf());
    }
    if let Some(short) = short.filter(|short| ascii(short)) {
        return (None, short);
    }
    match (folder.parent(), folder.file_name()) {
        (Some(parent), Some(name)) if ascii(Path::new(name)) => (Some(parent), name.into()),
        _ => (None, folder.to_path_buf()),
    }
}

/// Opens the model in `folder` with `open`, which is given the path as `reachable` says.
#[cfg(windows)]
fn open_model<T>(folder: &Path, open: impl FnOnce(&Path) -> T) -> Option<T> {
    let (within, path) = reachable(folder, short_name(folder));
    from_within(within, &path, open)
}

#[cfg(not(windows))]
fn open_model<T>(folder: &Path, open: impl FnOnce(&Path) -> T) -> Option<T> {
    Some(open(folder))
}

/// Calls `open` with `path`, with `within` as the current folder meanwhile. The current folder is the whole process's, so
/// one load at a time changes it and it is put back however the load ends; None when it cannot be changed, as the relative
/// path would then name something else.
#[cfg(any(windows, test))]
fn from_within<T>(within: Option<&Path>, path: &Path, open: impl FnOnce(&Path) -> T) -> Option<T> {
    static CHANGING: Mutex<()> = Mutex::new(());
    let Some(folder) = within else {
        return Some(open(path));
    };
    let _one = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let _back = PutBack(std::env::current_dir().ok()?);
    std::env::set_current_dir(folder).ok()?;
    Some(open(path))
}

#[cfg(any(windows, test))]
struct PutBack(PathBuf);

#[cfg(any(windows, test))]
impl Drop for PutBack {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
}

#[cfg(windows)]
fn short_name(folder: &Path) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

    let wide: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut short = vec![0; 32_768];
    // SAFETY: a NUL-terminated path, and a buffer of the length that is given.
    let length = unsafe { GetShortPathNameW(wide.as_ptr(), short.as_mut_ptr(), 32_768) } as usize;
    (length > 0 && length < short.len()).then(|| OsString::from_wide(&short[..length]).into())
}

/// A loaded model. Copies share it.
#[derive(Clone)]
pub struct Model {
    loaded: Arc<LoadedModel>,
}

struct LoadedModel {
    api: Arc<Api>,
    raw: *mut c_void,
}

// SAFETY: a Vosk model is read-only once loaded, Vosk counts its users atomically, and recognisers may be made of it on
// several threads at once.
unsafe impl Send for LoadedModel {}
unsafe impl Sync for LoadedModel {}

impl Drop for LoadedModel {
    fn drop(&mut self) {
        // SAFETY: made by vosk_model_new, freed once; recognisers hold their own reference.
        unsafe { (self.api.model_free)(self.raw) };
    }
}

impl Model {
    /// A recogniser that takes audio at `sample_rate` and knows only the phrases of `grammar` (a JSON list, `[unk]` for
    /// anything else).
    pub fn recognizer(&self, sample_rate: u32, grammar: &str) -> Result<Recognizer, VoskError> {
        let grammar = CString::new(grammar).map_err(|_| VoskError::Recognizer)?;
        let api = &self.loaded.api;
        // SAFETY: the model is alive and the grammar NUL-terminated.
        let raw = unsafe {
            (api.recognizer_new)(self.loaded.raw, sample_rate as c_float, grammar.as_ptr())
        };
        if raw.is_null() {
            return Err(VoskError::Recognizer);
        }
        // SAFETY: a recogniser that was just made.
        unsafe { (api.set_words)(raw, 1) };
        Ok(Recognizer {
            api: Arc::clone(api),
            raw,
        })
    }

    /// Every word of the audio, as it comes, with no grammar: rough, but there long before a recogniser that reads in long
    /// chunks has them.
    pub fn preview(&self, sample_rate: u32) -> Result<Preview, VoskError> {
        let api = &self.loaded.api;
        // SAFETY: the model is alive.
        let raw = unsafe { (api.recognizer_any)(self.loaded.raw, sample_rate as c_float) };
        if raw.is_null() {
            return Err(VoskError::Recognizer);
        }
        let recognizer = Recognizer {
            api: Arc::clone(api),
            raw,
        };
        Ok(Preview {
            recognizer,
            // Looking at the words takes work: ten times a second is as often as anyone sees them.
            every: (sample_rate / 10) as usize,
            unseen: 0,
            done: String::new(),
            words: String::new(),
        })
    }
}

/// The words of what is heard, so far (`Model::preview`).
pub struct Preview {
    recognizer: Recognizer,
    every: usize,
    /// Samples taken since the words were last looked at.
    unseen: usize,
    /// What Vosk has ended as utterances.
    done: String,
    words: String,
}

fn joined(first: &str, then: &str) -> String {
    match (first.is_empty(), then.is_empty()) {
        (false, false) => format!("{first} {then}"),
        (false, true) => first.to_string(),
        (true, _) => then.to_string(),
    }
}

impl Streaming for Preview {
    /// The audio must be at the rate that the preview was made for.
    fn accept(&mut self, samples: &[f32], _rate: u32) -> String {
        let ended = self.recognizer.accept(samples);
        if let Some(heard) = &ended {
            self.done = joined(&self.done, &heard.text);
        }
        self.unseen += samples.len();
        if ended.is_some() || self.unseen >= self.every {
            self.unseen = 0;
            self.words = joined(&self.done, &self.recognizer.partial());
        }
        self.words.clone()
    }

    fn reset(&mut self) {
        // SAFETY: a live recogniser.
        unsafe { (self.recognizer.api.reset)(self.recognizer.raw) };
        self.unseen = 0;
        self.done.clear();
        self.words.clear();
    }
}

pub struct Recognizer {
    api: Arc<Api>,
    raw: *mut c_void,
}

// SAFETY: a recogniser is used by one thread at a time (every call takes &mut self), and may move to another.
unsafe impl Send for Recognizer {}

impl Drop for Recognizer {
    fn drop(&mut self) {
        // SAFETY: made by vosk_recognizer_new(_grm), freed once.
        unsafe { (self.api.recognizer_free)(self.raw) };
    }
}

impl Recognize for Recognizer {
    fn accept(&mut self, samples: &[f32]) -> Option<Heard> {
        Recognizer::accept(self, samples)
    }

    fn flush(&mut self) -> Heard {
        Recognizer::flush(self)
    }

    fn partial(&mut self) -> String {
        Recognizer::partial(self)
    }
}

impl Engine for Model {
    type Session = Recognizer;
    type Error = VoskError;

    fn recognizer(&self, sample_rate: u32, grammar: &str) -> Result<Recognizer, VoskError> {
        Model::recognizer(self, sample_rate, grammar)
    }
}

/// # Safety
/// `json` is null or a NUL-terminated string, as Vosk's results are until the next call on the recogniser.
unsafe fn parse(json: *const c_char) -> Heard {
    if json.is_null() {
        return Heard::default();
    }
    // SAFETY: not null, and NUL-terminated.
    let text = unsafe { CStr::from_ptr(json) }.to_string_lossy();
    serde_json::from_str(&text).unwrap_or_default()
}

impl Recognizer {
    /// Gives the recogniser audio (-1.0 to 1.0, one channel). Some when Vosk finds that an utterance has ended.
    pub fn accept(&mut self, samples: &[f32]) -> Option<Heard> {
        let pcm: Vec<i16> = samples
            .iter()
            .map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect();
        let length = c_int::try_from(pcm.len()).unwrap_or(c_int::MAX);
        // SAFETY: a buffer of at least `length` samples.
        let ended = unsafe { (self.api.accept)(self.raw, pcm.as_ptr(), length) };
        // SAFETY: a live recogniser; its result is a NUL-terminated string.
        (ended == 1).then(|| unsafe { parse((self.api.result)(self.raw)) })
    }

    /// Ends the utterance under way and says what it was.
    pub fn flush(&mut self) -> Heard {
        // SAFETY: a live recogniser; its result is a NUL-terminated string.
        unsafe { parse((self.api.final_result)(self.raw)) }
    }

    /// The words so far of the utterance under way.
    pub fn partial(&mut self) -> String {
        // SAFETY: a live recogniser; its result is a NUL-terminated string.
        let json = unsafe { (self.api.partial_result)(self.raw) };
        if json.is_null() {
            return String::new();
        }
        // SAFETY: not null, and NUL-terminated until the next call on the recogniser.
        let text = unsafe { CStr::from_ptr(json) }.to_string_lossy();
        serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|value| value["partial"].as_str().map(str::to_string))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{from_within, reachable};

    #[test]
    fn libvosk_is_only_given_an_ascii_path() {
        let folder = Path::new("/users/\u{915}/models/vosk-model-small-en-us-0.15");
        let short = PathBuf::from("/users/U~1/models/VOSK-M~1.15");
        assert_eq!(
            reachable(folder, Some(short.clone())),
            (None, short.clone())
        );
        // A volume that keeps no short names gives the long one back.
        assert_eq!(
            reachable(folder, Some(folder.into())),
            (folder.parent(), "vosk-model-small-en-us-0.15".into())
        );
        let plain = Path::new("/users/me/models/vosk");
        assert_eq!(reachable(plain, Some(short)), (None, plain.into()));
    }

    #[test]
    fn loads_that_change_the_current_folder_take_turns_and_put_it_back() {
        let root = std::env::temp_dir().join(format!("beekeeper-folder-{}", std::process::id()));
        let folders = [root.join("a"), root.join("b")];
        for folder in &folders {
            std::fs::create_dir_all(folder).expect("a folder");
        }
        let before = std::env::current_dir().expect("a current folder");
        std::thread::scope(|scope| {
            for folder in &folders {
                scope.spawn(move || {
                    for _ in 0..200 {
                        let seen = from_within(Some(folder), Path::new("."), |_| {
                            std::thread::yield_now();
                            std::env::current_dir().and_then(std::fs::canonicalize)
                        });
                        assert_eq!(seen.and_then(Result::ok), folder.canonicalize().ok());
                    }
                });
            }
        });
        assert_eq!(std::env::current_dir().expect("a current folder"), before);
        std::fs::remove_dir_all(root).expect("removed");
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_with_other_letters_has_an_ascii_short_name_where_the_volume_keeps_them() {
        let folder = std::env::temp_dir().join(format!("beekeeper-\u{915}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let given = super::short_name(&folder);
        std::fs::remove_dir(&folder).expect("removed");
        if let Some(given) = given.filter(|given| *given != folder) {
            assert!(given.to_str().is_some_and(str::is_ascii), "{given:?}");
        }
    }
}
