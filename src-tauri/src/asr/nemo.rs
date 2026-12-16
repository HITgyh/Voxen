//! Safe, RAII wrapper around the NeMo-Speech.cpp C ABI.
//!
//! All types here are intentionally `!Send`/`!Sync` where they hold raw native
//! handles; the ASR worker owns them on a single dedicated thread.

use std::collections::HashMap;
use std::ffi::CString;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::asr::nemo_sys::{
    c_string, status_to_error, BackendConfig, ModelConfig, NemoLibrary, NemoRecognizerOpaque,
    NemoResultOpaque, NemoStreamOpaque, RecognitionOptions, RecognizerConfig, NEMO_SPEECH_ASR_OK,
};
use crate::error::AppError;

pub const SAMPLE_RATE: i32 = 16_000;

#[derive(Debug, Clone, PartialEq)]
pub struct NemoWord {
    pub text: String,
    pub start_ms: i32,
    pub end_ms: i32,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NemoResult {
    pub is_final: bool,
    /// Seconds of audio decoded so far (from `nemo_speech_asr_result_audio_processed`).
    pub audio_processed_sec: f32,
    pub transcript: String,
    pub confidence: f32,
    pub words: Vec<NemoWord>,
}

pub struct NemoRuntime {
    library: Arc<NemoLibrary>,
}

/// Keep each NeMo runtime DLL mapped for the lifetime of the process.
///
/// The NeMo-Speech.cpp / ggml CUDA runtime cannot be safely unloaded with
/// `FreeLibrary` and loaded again in the same process: reloading re-runs static
/// initialization and ggml aborts (`GGML_ASSERT(prev != ggml_uncaught_exception)`).
/// Unloading a model destroys the recognizer and releases its model/GPU memory,
/// while the shared library mapping stays cached here so Load/Unload/Load works.
fn cached_library(dll_path: &Path) -> Result<Arc<NemoLibrary>, AppError> {
    static LIBRARIES: OnceLock<Mutex<HashMap<PathBuf, Arc<NemoLibrary>>>> = OnceLock::new();
    let cache = LIBRARIES.get_or_init(|| Mutex::new(HashMap::new()));
    let key = dll_path
        .canonicalize()
        .unwrap_or_else(|_| dll_path.to_path_buf());
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.get(&key) {
        return Ok(Arc::clone(existing));
    }
    let library = Arc::new(NemoLibrary::load(dll_path)?);
    guard.insert(key, Arc::clone(&library));
    Ok(library)
}

impl NemoRuntime {
    pub fn load(dll_path: &Path) -> Result<Self, AppError> {
        Ok(Self {
            library: cached_library(dll_path)?,
        })
    }

    pub fn version(&self) -> &str {
        &self.library.version
    }

    pub fn path(&self) -> &Path {
        &self.library.path
    }

    /// Create a recognizer and load the model. `gpu >= 0` asks for that CUDA device;
    /// `gpu = -1` selects CPU. Model loading/CUDA initialization happens here.
    pub fn create_recognizer(
        &self,
        model_path: &Path,
        gpu: i32,
    ) -> Result<NemoRecognizer, AppError> {
        let path_str = model_path.to_string_lossy();
        let model_c = CString::new(path_str.as_ref())
            .map_err(|_| AppError::invalid_input("Model path contains an interior NUL byte."))?;

        let backend = BackendConfig::new(gpu);
        let model = ModelConfig::new(model_c.as_ptr());
        let cfg = RecognizerConfig {
            size: std::mem::size_of::<RecognizerConfig>(),
            backend: &backend,
            model: &model,
            ..RecognizerConfig::default()
        };

        let mut ptr: *mut NemoRecognizerOpaque = std::ptr::null_mut();
        let status = unsafe { (self.library.api.create)(&cfg, &mut ptr) };
        if status != NEMO_SPEECH_ASR_OK {
            let message = self.library.last_error();
            return Err(status_to_error(
                status,
                &message,
                "Failed to create NeMo recognizer",
            ));
        }
        if ptr.is_null() {
            return Err(AppError::new(
                "nemo_runtime_error",
                "Native recognizer creation returned a null handle.",
            ));
        }

        Ok(NemoRecognizer {
            library: Arc::clone(&self.library),
            ptr,
        })
    }
}

pub struct NemoRecognizer {
    library: Arc<NemoLibrary>,
    ptr: *mut NemoRecognizerOpaque,
}

impl NemoRecognizer {
    /// Create a streaming recognition session. The returned stream borrows this
    /// recognizer, guaranteeing the recognizer outlives the native stream.
    ///
    /// `language_code` is the exact NeMo-Speech.cpp manual prompt key (for
    /// example `en-US`, `zh-CN`, `ja-JP`) or `None` to keep the runtime default.
    /// The English-only model ignores language prompts and is passed `None`;
    /// the multilingual model always receives an explicit manual locale.
    pub fn start_stream(
        &self,
        word_timestamps: bool,
        language_code: Option<&str>,
    ) -> Result<NemoStream<'_>, AppError> {
        let mut options: RecognitionOptions = self.library.default_recognition_options();
        options.interim_results = true;
        options.enable_word_time_offsets = word_timestamps;
        options.enable_automatic_punctuation = true;
        let language_c = match language_code.filter(|code| !code.trim().is_empty()) {
            Some(code) => Some(CString::new(code.trim()).map_err(|_| {
                AppError::invalid_input("Recognition language code contains an interior NUL byte.")
            })?),
            None => None,
        };
        options.language_code = language_c
            .as_ref()
            .map(|code| code.as_ptr())
            .unwrap_or(std::ptr::null());

        let mut ptr: *mut NemoStreamOpaque = std::ptr::null_mut();
        // The C ABI copies the options synchronously; `language_c` must stay alive
        // until the call returns.
        let status =
            unsafe { (self.library.api.streaming_recognize)(self.ptr, &options, &mut ptr) };
        drop(language_c);
        if status != NEMO_SPEECH_ASR_OK {
            let message = self.library.last_error();
            return Err(status_to_error(
                status,
                &message,
                "Failed to open ASR stream",
            ));
        }
        if ptr.is_null() {
            return Err(AppError::new(
                "nemo_runtime_error",
                "Native streaming session creation returned a null handle.",
            ));
        }
        Ok(NemoStream {
            library: Arc::clone(&self.library),
            ptr,
            _recognizer: PhantomData,
        })
    }
}

impl Drop for NemoRecognizer {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { (self.library.api.destroy)(self.ptr) };
            self.ptr = std::ptr::null_mut();
        }
    }
}

pub struct NemoStream<'a> {
    library: Arc<NemoLibrary>,
    ptr: *mut NemoStreamOpaque,
    _recognizer: PhantomData<&'a NemoRecognizer>,
}

impl NemoStream<'_> {
    /// Buffer one 16 kHz mono float32 chunk. Decoding is driven by `next_result`.
    pub fn push_f32(&self, samples: &[f32]) -> Result<(), AppError> {
        if samples.is_empty() {
            return Ok(());
        }
        let status = unsafe {
            (self.library.api.stream_push_f32)(
                self.ptr,
                samples.as_ptr(),
                samples.len(),
                SAMPLE_RATE,
            )
        };
        if status != NEMO_SPEECH_ASR_OK {
            let message = self.library.last_error();
            return Err(status_to_error(
                status,
                &message,
                "Failed to push audio to ASR stream",
            ));
        }
        Ok(())
    }

    /// Signal end of audio; the pending final result is returned by `next_result`.
    pub fn finish(&self) -> Result<(), AppError> {
        let status = unsafe { (self.library.api.stream_finish)(self.ptr) };
        if status != NEMO_SPEECH_ASR_OK {
            let message = self.library.last_error();
            return Err(status_to_error(
                status,
                &message,
                "Failed to finalize ASR stream",
            ));
        }
        Ok(())
    }

    /// Pull the next available result. `Ok(None)` means no result is ready yet.
    /// The native result is copied into owned Rust data and destroyed exactly once.
    pub fn next_result(&self) -> Result<Option<NemoResult>, AppError> {
        let mut ptr: *mut NemoResultOpaque = std::ptr::null_mut();
        let status = unsafe { (self.library.api.stream_next)(self.ptr, &mut ptr) };
        if status != NEMO_SPEECH_ASR_OK {
            let message = self.library.last_error();
            return Err(status_to_error(
                status,
                &message,
                "Failed to read ASR result",
            ));
        }
        if ptr.is_null() {
            return Ok(None);
        }
        let result = unsafe { copy_result(&self.library, ptr) };
        // Always destroy the native result, even if copying failed (copying only
        // allocates Rust Strings/Vecs and cannot leave the pointer owned elsewhere).
        unsafe { (self.library.api.result_destroy)(ptr) };
        result.map(Some)
    }

    /// Convenience helper: drain all currently available results.
    pub fn drain_results(&self, out: &mut Vec<NemoResult>) -> Result<(), AppError> {
        while let Some(result) = self.next_result()? {
            out.push(result);
        }
        Ok(())
    }
}

impl Drop for NemoStream<'_> {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { (self.library.api.stream_close)(self.ptr) };
            self.ptr = std::ptr::null_mut();
        }
    }
}

unsafe fn copy_result(
    library: &NemoLibrary,
    ptr: *const NemoResultOpaque,
) -> Result<NemoResult, AppError> {
    let api = &library.api;
    let is_final = unsafe { (api.result_is_final)(ptr) };
    let audio_processed_sec = unsafe { (api.result_audio_processed)(ptr) };
    let alternative_count = unsafe { (api.result_alternative_count)(ptr) };
    let (transcript, confidence) = if alternative_count > 0 {
        let transcript = unsafe { c_string((api.result_transcript)(ptr, 0)) }.unwrap_or_default();
        let confidence = unsafe { (api.result_confidence)(ptr, 0) };
        (transcript, confidence)
    } else {
        (String::new(), 0.0)
    };

    let word_count = unsafe { (api.result_word_count)(ptr, 0) };
    let mut words = Vec::with_capacity(word_count.min(4096));
    for i in 0..word_count {
        let text = unsafe { c_string((api.result_word_text)(ptr, 0, i)) }.unwrap_or_default();
        let start_ms = unsafe { (api.result_word_start_time)(ptr, 0, i) };
        let end_ms = unsafe { (api.result_word_end_time)(ptr, 0, i) };
        let word_confidence = unsafe { (api.result_word_confidence)(ptr, 0, i) };
        words.push(NemoWord {
            text,
            start_ms,
            end_ms,
            confidence: word_confidence,
        });
    }

    Ok(NemoResult {
        is_final,
        audio_processed_sec,
        transcript,
        confidence,
        words,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_reports_clear_error_for_missing_dll() {
        let error = NemoRuntime::load(Path::new("Z:/definitely/missing/nemo_speech_asr_c.dll"))
            .err()
            .expect("must fail");
        assert_eq!(error.code, "io_error");
        assert!(error.message.contains("NeMo runtime library not found"));
    }

    #[test]
    #[ignore = "requires the local NeMo runtime, Nemotron model, and research WAV"]
    fn real_wav_probe() {
        use crate::asr::runtime::locate_runtime;
        use crate::audio::wav::read_mono_16k_wav;
        use crate::paths::AppPaths;

        let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repo root")
            .to_path_buf();
        let tmp = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_dirs(tmp.path().join("config"), tmp.path().join("data"));
        let info = locate_runtime(&paths);
        assert!(info.found, "runtime not found: {:?}", info.notes);
        let dll = std::path::PathBuf::from(info.dll_path.expect("dll path"));
        let runtime = NemoRuntime::load(&dll).expect("load runtime");
        eprintln!("runtime version: {}", runtime.version());

        let model =
            repo.join("research/benchmark/models/gguf/nemotron-speech-streaming-en-0.6b.q8_0.gguf");
        let wav = repo.join("research/benchmark/datasets/librispeech_subset/1089-134691-0001.wav");
        let audio = read_mono_16k_wav(&wav).expect("wav");
        let recognizer = runtime
            .create_recognizer(&model, 0)
            .expect("create recognizer");
        let stream = recognizer.start_stream(true, None).expect("start stream");
        let chunk = 16_000usize * 160 / 1000;
        let mut all = Vec::new();
        for (index, piece) in audio.samples.chunks(chunk).enumerate() {
            stream.push_f32(piece).expect("push");
            let mut results = Vec::new();
            stream.drain_results(&mut results).expect("drain");
            for (r_index, result) in results.iter().enumerate() {
                eprintln!(
                    "chunk {index} result {r_index}: final={} processed={:.3}s conf={:.3} words={} text={:?}",
                    result.is_final,
                    result.audio_processed_sec,
                    result.confidence,
                    result.words.len(),
                    result.transcript
                );
                if let Some(first) = result.words.first() {
                    eprintln!(
                        "  first word: {:?} {}..{}ms",
                        first.text, first.start_ms, first.end_ms
                    );
                }
                all.push(result.clone());
            }
        }
        stream.finish().expect("finish");
        let mut tail = Vec::new();
        stream.drain_results(&mut tail).expect("drain tail");
        for result in &tail {
            eprintln!(
                "tail: final={} processed={:.3}s words={} text={:?}",
                result.is_final,
                result.audio_processed_sec,
                result.words.len(),
                result.transcript
            );
        }
        all.extend(tail);
        assert!(!all.is_empty(), "engine produced no results");
        drop(stream);
        drop(recognizer);
    }
}
