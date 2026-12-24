//! The Vosk recogniser (libvosk), loaded when it is needed: without the library the app runs, and only the wake word is
//! missing. The model is the one that the Electron app downloads (vosk-model-small-en-us-0.15), unpacked.

use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use beekeeper_core::listener::{Engine, Recognizer as Recognize};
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
        let path = narrow(folder)
            .to_str()
            .and_then(|p| CString::new(p).ok())
            .ok_or_else(missing)?;
        // SAFETY: a NUL-terminated path.
        let raw = unsafe { (self.api.model_new)(path.as_ptr()) };
        if raw.is_null() {
            return Err(missing());
        }
        Ok(Model {
            api: Arc::clone(&self.api),
            raw,
        })
    }
}

/// The folder as libvosk's C runtime takes it. Its file calls may read a path in the system's code page whatever the
/// app's manifest says, so on Windows a folder with other letters is given by its short (8.3) name, which is ASCII.
#[cfg(windows)]
fn narrow(folder: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

    if folder.to_str().is_some_and(str::is_ascii) {
        return folder.to_path_buf();
    }
    let wide: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut short = vec![0; 32_768];
    // SAFETY: a NUL-terminated path, and a buffer of the length that is given.
    let length = unsafe { GetShortPathNameW(wide.as_ptr(), short.as_mut_ptr(), 32_768) } as usize;
    if length == 0 || length >= short.len() {
        return folder.to_path_buf();
    }
    PathBuf::from(OsString::from_wide(&short[..length]))
}

#[cfg(not(windows))]
fn narrow(folder: &Path) -> PathBuf {
    folder.to_path_buf()
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn a_folder_with_other_letters_is_given_by_its_short_name() {
        let folder = std::env::temp_dir().join(format!("beekeeper-\u{915}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let given = super::narrow(&folder);
        std::fs::remove_dir(&folder).expect("removed");
        // A volume may keep no short names: then there is none to give.
        if given != folder {
            assert!(given.to_str().is_some_and(str::is_ascii), "{given:?}");
        }
    }
}

pub struct Model {
    api: Arc<Api>,
    raw: *mut c_void,
}

// SAFETY: a Vosk model is read-only once loaded, and Vosk counts its users atomically.
unsafe impl Send for Model {}

impl Drop for Model {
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
        // SAFETY: the model is alive and the grammar NUL-terminated.
        let raw = unsafe {
            (self.api.recognizer_new)(self.raw, sample_rate as c_float, grammar.as_ptr())
        };
        if raw.is_null() {
            return Err(VoskError::Recognizer);
        }
        // SAFETY: a recogniser that was just made.
        unsafe { (self.api.set_words)(raw, 1) };
        Ok(Recognizer {
            api: Arc::clone(&self.api),
            raw,
        })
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
        // SAFETY: made by vosk_recognizer_new_grm, freed once.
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
