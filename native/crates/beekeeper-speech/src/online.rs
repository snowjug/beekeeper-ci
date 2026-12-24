//! A streaming recogniser of sherpa-onnx (a zipformer transducer), with hot words: the words so far come as the audio
//! does. Loaded once, with a stream for each listening.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::ptr::null;
use std::sync::Arc;

use beekeeper_core::hotwords;
use beekeeper_core::listening::Streaming;
use libloading::Library;

use crate::library;
use crate::sherpa::{BESIDE, SherpaError, file};
use crate::sherpa_ffi as ffi;

struct Api {
    create: unsafe extern "C" fn(*const ffi::OnlineRecognizerConfig) -> *const c_void,
    destroy: unsafe extern "C" fn(*const c_void),
    stream: unsafe extern "C" fn(*const c_void) -> *const c_void,
    stream_with: unsafe extern "C" fn(*const c_void, *const c_char) -> *const c_void,
    destroy_stream: unsafe extern "C" fn(*const c_void),
    accept: unsafe extern "C" fn(*const c_void, i32, *const f32, i32),
    ready: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    decode: unsafe extern "C" fn(*const c_void, *const c_void),
    result:
        unsafe extern "C" fn(*const c_void, *const c_void) -> *const ffi::OnlineRecognizerResult,
    destroy_result: unsafe extern "C" fn(*const ffi::OnlineRecognizerResult),
    /// Kept so that the functions above stay loaded.
    _library: Library,
}

impl Api {
    fn load(path: &Path) -> Result<Api, SherpaError> {
        let library = library::open(path, BESIDE).map_err(SherpaError::Library)?;
        let symbol = |error| SherpaError::Library(library::unloaded(&error, path));
        // SAFETY: the names and signatures are those of c-api.h; a version's string is static.
        unsafe {
            let version: unsafe extern "C" fn() -> *const c_char =
                *library.get(b"SherpaOnnxGetVersionStr\0").map_err(symbol)?;
            let version = CStr::from_ptr(version()).to_string_lossy().into_owned();
            if version != ffi::VERSION {
                return Err(SherpaError::Version(version));
            }
            Ok(Api {
                create: *library
                    .get(b"SherpaOnnxCreateOnlineRecognizer\0")
                    .map_err(symbol)?,
                destroy: *library
                    .get(b"SherpaOnnxDestroyOnlineRecognizer\0")
                    .map_err(symbol)?,
                stream: *library
                    .get(b"SherpaOnnxCreateOnlineStream\0")
                    .map_err(symbol)?,
                stream_with: *library
                    .get(b"SherpaOnnxCreateOnlineStreamWithHotwords\0")
                    .map_err(symbol)?,
                destroy_stream: *library
                    .get(b"SherpaOnnxDestroyOnlineStream\0")
                    .map_err(symbol)?,
                accept: *library
                    .get(b"SherpaOnnxOnlineStreamAcceptWaveform\0")
                    .map_err(symbol)?,
                ready: *library
                    .get(b"SherpaOnnxIsOnlineStreamReady\0")
                    .map_err(symbol)?,
                decode: *library
                    .get(b"SherpaOnnxDecodeOnlineStream\0")
                    .map_err(symbol)?,
                result: *library
                    .get(b"SherpaOnnxGetOnlineStreamResult\0")
                    .map_err(symbol)?,
                destroy_result: *library
                    .get(b"SherpaOnnxDestroyOnlineRecognizerResult\0")
                    .map_err(symbol)?,
                _library: library,
            })
        }
    }
}

/// The boost of each token of a hot word (measured: names heard rose, nothing was put into other speech).
const HOTWORDS_SCORE: f32 = 2.0;

/// The vocabulary that sherpa-onnx spells hot words with, written beside the model from its tokens.
fn vocabulary_of(folder: &Path) -> Result<CString, SherpaError> {
    let tokens = folder.join("tokens.txt");
    let wanted = std::fs::read_to_string(&tokens)
        .map(|text| hotwords::vocabulary(&text))
        .map_err(|_| SherpaError::Missing(tokens))?;
    let path = folder.join("bpe.vocab");
    if std::fs::read_to_string(&path).is_ok_and(|there| there == wanted) {
        return file(folder, "bpe.vocab");
    }
    std::fs::write(&path, wanted).map_err(|_| SherpaError::Missing(path))?;
    file(folder, "bpe.vocab")
}

struct Loaded {
    api: Api,
    raw: *const c_void,
}

// SAFETY: the recogniser is not changed once made; its streams are each used by one thread at a time, and sherpa-onnx
// decodes several of them at once.
unsafe impl Send for Loaded {}
unsafe impl Sync for Loaded {}

impl Drop for Loaded {
    fn drop(&mut self) {
        // SAFETY: made by SherpaOnnxCreateOnlineRecognizer, freed once, after its streams (which hold it).
        unsafe { (self.api.destroy)(self.raw) };
    }
}

/// The recogniser, loaded.
#[derive(Clone)]
pub struct Online {
    loaded: Arc<Loaded>,
}

impl Online {
    /// The model in `folder` (encoder.onnx, decoder.onnx, joiner.onnx, tokens.txt), with `library` sherpa-onnx's.
    pub fn load(library: &Path, folder: &Path, threads: i32) -> Result<Online, SherpaError> {
        let api = Api::load(library)?;
        let encoder = file(folder, "encoder.onnx")?;
        let decoder = file(folder, "decoder.onnx")?;
        let joiner = file(folder, "joiner.onnx")?;
        let tokens = file(folder, "tokens.txt")?;
        let vocabulary = vocabulary_of(folder)?;
        let mut config = ffi::OnlineRecognizerConfig::default();
        config.feat_config.sample_rate = 16_000;
        config.feat_config.feature_dim = 80;
        let model = &mut config.model_config;
        model.transducer.encoder = encoder.as_ptr();
        model.transducer.decoder = decoder.as_ptr();
        model.transducer.joiner = joiner.as_ptr();
        model.tokens = tokens.as_ptr();
        model.num_threads = threads;
        model.provider = c"cpu".as_ptr();
        // How hot words are spelled with the model's tokens.
        model.modeling_unit = c"bpe".as_ptr();
        model.bpe_vocab = vocabulary.as_ptr();
        config.decoding_method = c"modified_beam_search".as_ptr();
        config.max_active_paths = 4;
        config.hotwords_score = HOTWORDS_SCORE;
        // SAFETY: the config and the strings it points at are alive; the library copies them.
        let raw = unsafe { (api.create)(&config) };
        if raw.is_null() {
            return Err(SherpaError::Model(folder.to_path_buf()));
        }
        Ok(Online {
            loaded: Arc::new(Loaded { api, raw }),
        })
    }

    /// A stream whose words are biased to `hotwords` (phrases apart by "/"; see `beekeeper_core::hotwords`).
    pub fn stream(&self, hotwords: &str) -> Result<OnlineStream, SherpaError> {
        let hotwords = CString::new(hotwords).map_err(|_| SherpaError::Failed("take hot words"))?;
        let mut stream = OnlineStream {
            online: self.clone(),
            raw: null(),
            hotwords,
        };
        stream.raw = stream.open();
        if stream.raw.is_null() {
            return Err(SherpaError::Failed("make a stream"));
        }
        Ok(stream)
    }
}

pub struct OnlineStream {
    online: Online,
    raw: *const c_void,
    hotwords: CString,
}

// SAFETY: a stream is used by one thread at a time (every call takes &mut self), and may move to another.
unsafe impl Send for OnlineStream {}

impl OnlineStream {
    fn open(&self) -> *const c_void {
        let loaded = &self.online.loaded;
        // SAFETY: the recogniser is alive and the hot words NUL-terminated.
        unsafe {
            if self.hotwords.is_empty() {
                (loaded.api.stream)(loaded.raw)
            } else {
                (loaded.api.stream_with)(loaded.raw, self.hotwords.as_ptr())
            }
        }
    }

    fn close(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: made by the recogniser, freed once.
            unsafe { (self.online.loaded.api.destroy_stream)(self.raw) };
            self.raw = null();
        }
    }
}

impl Streaming for OnlineStream {
    fn accept(&mut self, samples: &[f32], rate: u32) -> String {
        if self.raw.is_null() {
            return String::new();
        }
        let loaded = &self.online.loaded;
        let rate = i32::try_from(rate).unwrap_or(16_000);
        let length = i32::try_from(samples.len()).unwrap_or(i32::MAX);
        // SAFETY: a live stream of this recogniser and `length` samples; the result is read and freed once.
        unsafe {
            (loaded.api.accept)(self.raw, rate, samples.as_ptr(), length);
            while (loaded.api.ready)(loaded.raw, self.raw) == 1 {
                (loaded.api.decode)(loaded.raw, self.raw);
            }
            let result = (loaded.api.result)(loaded.raw, self.raw);
            if result.is_null() {
                return String::new();
            }
            let text = (*result).text;
            let words = if text.is_null() {
                String::new()
            } else {
                CStr::from_ptr(text).to_string_lossy().trim().to_string()
            };
            (loaded.api.destroy_result)(result);
            words
        }
    }

    fn reset(&mut self) {
        self.close();
        self.raw = self.open();
    }
}

impl Drop for OnlineStream {
    fn drop(&mut self) {
        self.close();
    }
}
