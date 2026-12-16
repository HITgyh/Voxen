//! Raw FFI bindings to the NeMo-Speech.cpp C ABI (`nemo_speech/asr.h`, v0.3.1).
//!
//! The header is the authoritative contract. Struct layouts were verified against the
//! installed header with MSVC (`sizeof`/`offsetof`); tests below pin the same sizes on
//! x86_64 so an accidental field drift fails before any native call is made.
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_void, CStr};
use std::path::{Path, PathBuf};

use crate::error::AppError;

pub const NEMO_SPEECH_ASR_OK: c_int = 0;
pub const NEMO_SPEECH_ASR_ERROR_INVALID_ARGUMENT: c_int = 1;
pub const NEMO_SPEECH_ASR_ERROR_OUT_OF_MEMORY: c_int = 2;
pub const NEMO_SPEECH_ASR_ERROR_RUNTIME: c_int = 3;
pub const NEMO_SPEECH_ASR_ERROR_CANCELLED: c_int = 4;
pub const NEMO_SPEECH_ASR_ERROR_RESOURCE_EXHAUSTED: c_int = 5;
pub const NEMO_SPEECH_ASR_ERROR_UNAVAILABLE: c_int = 6;

#[repr(C)]
pub struct NemoRecognizerOpaque {
    _private: [u8; 0],
}

#[repr(C)]
pub struct NemoStreamOpaque {
    _private: [u8; 0],
}

#[repr(C)]
pub struct NemoResultOpaque {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BackendConfig {
    pub size: usize,
    /// -1 = CPU, >= 0 = CUDA device index.
    pub gpu: i32,
}

impl BackendConfig {
    pub fn new(gpu: i32) -> Self {
        Self {
            size: std::mem::size_of::<Self>(),
            gpu,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ModelConfig {
    pub size: usize,
    pub path: *const c_char,
    pub name: *const c_char,
}

impl ModelConfig {
    pub fn new(path: *const c_char) -> Self {
        Self {
            size: std::mem::size_of::<Self>(),
            path,
            name: std::ptr::null(),
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct StreamingConfig {
    pub size: usize,
    pub chunk_size: f32,
    pub ctc_left_padding: f32,
    pub ctc_right_padding: f32,
    pub rnnt_right_context: i32,
}

impl Default for StreamingConfig {
    fn default() -> Self {
        Self {
            size: std::mem::size_of::<Self>(),
            chunk_size: 0.0,
            ctc_left_padding: 0.0,
            ctc_right_padding: 0.0,
            rnnt_right_context: -1,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct EndpointingConfig {
    pub size: usize,
    pub enable: bool,
    pub vad_based: bool,
    pub stop_history_eou_ms: i32,
}

#[repr(C)]
pub struct RecognizerConfig {
    pub size: usize,
    pub backend: *const BackendConfig,
    pub model: *const ModelConfig,
    pub streaming: *const StreamingConfig,
    pub decoder: *const c_void,
    pub vad: *const c_void,
    pub endpointing: *const EndpointingConfig,
    pub postproc: *const c_void,
    pub diar: *const c_void,
    pub batching: *const c_void,
    pub salm: *const c_void,
}

impl Default for RecognizerConfig {
    fn default() -> Self {
        Self {
            size: std::mem::size_of::<Self>(),
            backend: std::ptr::null(),
            model: std::ptr::null(),
            streaming: std::ptr::null(),
            decoder: std::ptr::null(),
            vad: std::ptr::null(),
            endpointing: std::ptr::null(),
            postproc: std::ptr::null(),
            diar: std::ptr::null(),
            batching: std::ptr::null(),
            salm: std::ptr::null(),
        }
    }
}

/// Must remain layout-compatible with `nemo_speech_asr_recognition_options`.
/// Prefer obtaining a default-initialized value from the library.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct RecognitionOptions {
    pub size: usize,
    pub request_id: *const c_char,
    pub language_code: *const c_char,
    pub interim_results: bool,
    pub enable_word_time_offsets: bool,
    pub enable_automatic_punctuation: bool,
    pub verbatim_transcripts: bool,
    pub profanity_filter: bool,
    pub stop_history_eou_ms: i32,
    pub speech_contexts: *const c_void,
    pub speech_context_count: usize,
    pub max_alternatives: i32,
    pub enable_speaker_diarization: bool,
    pub max_speaker_count: i32,
}

type CreateFn =
    unsafe extern "C" fn(*const RecognizerConfig, *mut *mut NemoRecognizerOpaque) -> c_int;
type DestroyFn = unsafe extern "C" fn(*mut NemoRecognizerOpaque);
type StreamingRecognizeFn = unsafe extern "C" fn(
    *mut NemoRecognizerOpaque,
    *const RecognitionOptions,
    *mut *mut NemoStreamOpaque,
) -> c_int;
type StreamPushF32Fn = unsafe extern "C" fn(*mut NemoStreamOpaque, *const f32, usize, i32) -> c_int;
type StreamFinishFn = unsafe extern "C" fn(*mut NemoStreamOpaque) -> c_int;
type StreamNextFn =
    unsafe extern "C" fn(*mut NemoStreamOpaque, *mut *mut NemoResultOpaque) -> c_int;
type StreamCloseFn = unsafe extern "C" fn(*mut NemoStreamOpaque);
type RecognitionOptionsDefaultFn = unsafe extern "C" fn() -> RecognitionOptions;
type ResultIsFinalFn = unsafe extern "C" fn(*const NemoResultOpaque) -> bool;
type ResultAudioProcessedFn = unsafe extern "C" fn(*const NemoResultOpaque) -> f32;
type ResultAlternativeCountFn = unsafe extern "C" fn(*const NemoResultOpaque) -> usize;
type ResultTranscriptFn = unsafe extern "C" fn(*const NemoResultOpaque, usize) -> *const c_char;
type ResultConfidenceFn = unsafe extern "C" fn(*const NemoResultOpaque, usize) -> f32;
type ResultWordCountFn = unsafe extern "C" fn(*const NemoResultOpaque, usize) -> usize;
type ResultWordTextFn =
    unsafe extern "C" fn(*const NemoResultOpaque, usize, usize) -> *const c_char;
type ResultWordTimeFn = unsafe extern "C" fn(*const NemoResultOpaque, usize, usize) -> i32;
type ResultWordConfidenceFn = unsafe extern "C" fn(*const NemoResultOpaque, usize, usize) -> f32;
type ResultDestroyFn = unsafe extern "C" fn(*mut NemoResultOpaque);
type LastErrorFn = unsafe extern "C" fn() -> *const c_char;
type VersionFn = unsafe extern "C" fn() -> *const c_char;

/// Resolved function table. Function pointers are copied out of `libloading::Symbol`
/// while the owning `Library` stays loaded inside `NemoLibrary`.
#[derive(Clone, Copy)]
pub struct NemoApi {
    pub create: CreateFn,
    pub destroy: DestroyFn,
    pub streaming_recognize: StreamingRecognizeFn,
    pub stream_push_f32: StreamPushF32Fn,
    pub stream_finish: StreamFinishFn,
    pub stream_next: StreamNextFn,
    pub stream_close: StreamCloseFn,
    pub recognition_options_default: RecognitionOptionsDefaultFn,
    pub result_is_final: ResultIsFinalFn,
    pub result_audio_processed: ResultAudioProcessedFn,
    pub result_alternative_count: ResultAlternativeCountFn,
    pub result_transcript: ResultTranscriptFn,
    pub result_confidence: ResultConfidenceFn,
    pub result_word_count: ResultWordCountFn,
    pub result_word_text: ResultWordTextFn,
    pub result_word_start_time: ResultWordTimeFn,
    pub result_word_end_time: ResultWordTimeFn,
    pub result_word_confidence: ResultWordConfidenceFn,
    pub result_destroy: ResultDestroyFn,
    pub last_error: LastErrorFn,
    pub version: VersionFn,
}

pub struct NemoLibrary {
    _library: libloading::Library,
    pub api: NemoApi,
    pub path: PathBuf,
    pub version: String,
}

impl NemoLibrary {
    /// Load `nemo_speech_asr_c.dll` from an absolute path. On Windows the DLL's own
    /// directory is used to resolve runtime-local dependencies first
    /// (`LOAD_WITH_ALTERED_SEARCH_PATH`).
    pub fn load(dll_path: &Path) -> Result<Self, AppError> {
        let absolute = dll_path
            .canonicalize()
            .map_err(|e| AppError::io("NeMo runtime library not found", e))?;
        let library = load_platform_library(&absolute).map_err(|message| {
            AppError::new(
                "nemo_runtime_load_failed",
                format!(
                    "Failed to load NeMo-Speech.cpp runtime from {}: {message}",
                    absolute.display()
                ),
            )
        })?;

        let api = unsafe { resolve_api(&library) }.map_err(|missing| {
            AppError::new(
                "nemo_runtime_incompatible",
                format!(
                    "NeMo runtime {} is missing expected C ABI symbols: {}",
                    absolute.display(),
                    missing.join(", ")
                ),
            )
        })?;

        let version = unsafe {
            let ptr = (api.version)();
            c_string(ptr).unwrap_or_else(|| "unknown".to_string())
        };

        Ok(Self {
            _library: library,
            api,
            path: absolute,
            version,
        })
    }

    pub fn last_error(&self) -> String {
        unsafe {
            let ptr = (self.api.last_error)();
            c_string(ptr).unwrap_or_default()
        }
    }

    pub fn default_recognition_options(&self) -> RecognitionOptions {
        unsafe { (self.api.recognition_options_default)() }
    }
}

#[cfg(target_os = "windows")]
fn load_platform_library(path: &Path) -> Result<libloading::Library, String> {
    use libloading::os::windows::Library as WindowsLibrary;
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
    let windows_lib =
        unsafe { WindowsLibrary::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }
            .map_err(|e| e.to_string())?;
    Ok(windows_lib.into())
}

#[cfg(not(target_os = "windows"))]
fn load_platform_library(path: &Path) -> Result<libloading::Library, String> {
    unsafe { libloading::Library::new(path) }.map_err(|e| e.to_string())
}

unsafe fn resolve_api(library: &libloading::Library) -> Result<NemoApi, Vec<String>> {
    let mut missing = Vec::new();

    macro_rules! resolve {
        ($name:literal, $ty:ty) => {
            match unsafe { library.get::<$ty>(concat!($name, "\0").as_bytes()) } {
                Ok(symbol) => Some(*symbol),
                Err(_) => {
                    missing.push($name.to_string());
                    None
                }
            }
        };
    }

    let create = resolve!("nemo_speech_asr_create", CreateFn);
    let destroy = resolve!("nemo_speech_asr_destroy", DestroyFn);
    let streaming_recognize = resolve!("nemo_speech_asr_streaming_recognize", StreamingRecognizeFn);
    let stream_push_f32 = resolve!("nemo_speech_asr_stream_push_f32", StreamPushF32Fn);
    let stream_finish = resolve!("nemo_speech_asr_stream_finish", StreamFinishFn);
    let stream_next = resolve!("nemo_speech_asr_stream_next", StreamNextFn);
    let stream_close = resolve!("nemo_speech_asr_stream_close", StreamCloseFn);
    let recognition_options_default = resolve!(
        "nemo_speech_asr_recognition_options_default",
        RecognitionOptionsDefaultFn
    );
    let result_is_final = resolve!("nemo_speech_asr_result_is_final", ResultIsFinalFn);
    let result_audio_processed = resolve!(
        "nemo_speech_asr_result_audio_processed",
        ResultAudioProcessedFn
    );
    let result_alternative_count = resolve!(
        "nemo_speech_asr_result_alternative_count",
        ResultAlternativeCountFn
    );
    let result_transcript = resolve!("nemo_speech_asr_result_transcript", ResultTranscriptFn);
    let result_confidence = resolve!("nemo_speech_asr_result_confidence", ResultConfidenceFn);
    let result_word_count = resolve!("nemo_speech_asr_result_word_count", ResultWordCountFn);
    let result_word_text = resolve!("nemo_speech_asr_result_word_text", ResultWordTextFn);
    let result_word_start_time =
        resolve!("nemo_speech_asr_result_word_start_time", ResultWordTimeFn);
    let result_word_end_time = resolve!("nemo_speech_asr_result_word_end_time", ResultWordTimeFn);
    let result_word_confidence = resolve!(
        "nemo_speech_asr_result_word_confidence",
        ResultWordConfidenceFn
    );
    let result_destroy = resolve!("nemo_speech_asr_result_destroy", ResultDestroyFn);
    let last_error = resolve!("nemo_speech_asr_last_error", LastErrorFn);
    let version = resolve!("nemo_speech_asr_version", VersionFn);

    if !missing.is_empty() {
        return Err(missing);
    }

    Ok(NemoApi {
        create: create.expect("checked"),
        destroy: destroy.expect("checked"),
        streaming_recognize: streaming_recognize.expect("checked"),
        stream_push_f32: stream_push_f32.expect("checked"),
        stream_finish: stream_finish.expect("checked"),
        stream_next: stream_next.expect("checked"),
        stream_close: stream_close.expect("checked"),
        recognition_options_default: recognition_options_default.expect("checked"),
        result_is_final: result_is_final.expect("checked"),
        result_audio_processed: result_audio_processed.expect("checked"),
        result_alternative_count: result_alternative_count.expect("checked"),
        result_transcript: result_transcript.expect("checked"),
        result_confidence: result_confidence.expect("checked"),
        result_word_count: result_word_count.expect("checked"),
        result_word_text: result_word_text.expect("checked"),
        result_word_start_time: result_word_start_time.expect("checked"),
        result_word_end_time: result_word_end_time.expect("checked"),
        result_word_confidence: result_word_confidence.expect("checked"),
        result_destroy: result_destroy.expect("checked"),
        last_error: last_error.expect("checked"),
        version: version.expect("checked"),
    })
}

/// Convert a native C string pointer into an owned String. Null or invalid UTF-8 is
/// handled without panicking (`to_string_lossy`).
pub unsafe fn c_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let text = CStr::from_ptr(ptr).to_string_lossy().trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Map a native status code + last_error text into a structured, actionable error.
pub fn status_to_error(status: c_int, native_message: &str, context: &str) -> AppError {
    let (code, kind) = match status {
        NEMO_SPEECH_ASR_ERROR_INVALID_ARGUMENT => ("nemo_invalid_argument", "invalid argument"),
        NEMO_SPEECH_ASR_ERROR_OUT_OF_MEMORY => ("nemo_out_of_memory", "out of memory"),
        NEMO_SPEECH_ASR_ERROR_RUNTIME => ("nemo_runtime_error", "runtime error"),
        NEMO_SPEECH_ASR_ERROR_CANCELLED => ("nemo_cancelled", "operation cancelled"),
        NEMO_SPEECH_ASR_ERROR_RESOURCE_EXHAUSTED => {
            ("nemo_resource_exhausted", "resource exhausted")
        }
        NEMO_SPEECH_ASR_ERROR_UNAVAILABLE => ("nemo_unavailable", "engine unavailable"),
        NEMO_SPEECH_ASR_OK => ("nemo_ok", "ok"),
        _ => ("nemo_unknown_error", "unknown native status"),
    };
    let message = if native_message.trim().is_empty() {
        format!("{context}: {kind} (status {status})")
    } else {
        format!("{context}: {kind} — {}", native_message.trim())
    };
    AppError::new(code, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_layout_matches_msvc_header_probe() {
        // Verified with MSVC against include/nemo_speech/asr.h (v0.3.1):
        // backend=16 model=24 streaming=24 endpointing=16 recognizer_cfg=88 options=72
        assert_eq!(std::mem::size_of::<BackendConfig>(), 16);
        assert_eq!(std::mem::size_of::<ModelConfig>(), 24);
        assert_eq!(std::mem::size_of::<StreamingConfig>(), 24);
        assert_eq!(std::mem::size_of::<EndpointingConfig>(), 16);
        assert_eq!(std::mem::size_of::<RecognizerConfig>(), 88);
        assert_eq!(std::mem::size_of::<RecognitionOptions>(), 72);

        assert_eq!(std::mem::offset_of!(RecognizerConfig, size), 0);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, backend), 8);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, model), 16);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, streaming), 24);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, decoder), 32);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, vad), 40);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, endpointing), 48);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, postproc), 56);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, diar), 64);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, batching), 72);
        assert_eq!(std::mem::offset_of!(RecognizerConfig, salm), 80);

        assert_eq!(std::mem::offset_of!(RecognitionOptions, size), 0);
        assert_eq!(std::mem::offset_of!(RecognitionOptions, request_id), 8);
        assert_eq!(std::mem::offset_of!(RecognitionOptions, language_code), 16);
        assert_eq!(
            std::mem::offset_of!(RecognitionOptions, interim_results),
            24
        );
        assert_eq!(
            std::mem::offset_of!(RecognitionOptions, enable_word_time_offsets),
            25
        );
        assert_eq!(
            std::mem::offset_of!(RecognitionOptions, enable_automatic_punctuation),
            26
        );
        assert_eq!(
            std::mem::offset_of!(RecognitionOptions, stop_history_eou_ms),
            32
        );
        assert_eq!(
            std::mem::offset_of!(RecognitionOptions, speech_contexts),
            40
        );
        assert_eq!(
            std::mem::offset_of!(RecognitionOptions, max_alternatives),
            56
        );
        assert_eq!(
            std::mem::offset_of!(RecognitionOptions, enable_speaker_diarization),
            60
        );
        assert_eq!(
            std::mem::offset_of!(RecognitionOptions, max_speaker_count),
            64
        );
    }

    #[test]
    fn constructors_set_size_fields() {
        let backend = BackendConfig::new(-1);
        assert_eq!(backend.size, std::mem::size_of::<BackendConfig>());
        assert_eq!(backend.gpu, -1);
        let cfg = RecognizerConfig::default();
        assert_eq!(cfg.size, std::mem::size_of::<RecognizerConfig>());
        assert!(cfg.backend.is_null());
        let ep = EndpointingConfig {
            size: std::mem::size_of::<EndpointingConfig>(),
            enable: true,
            vad_based: false,
            stop_history_eou_ms: 800,
        };
        assert_eq!(ep.size, 16);
        let stream = StreamingConfig::default();
        assert_eq!(stream.rnnt_right_context, -1);
    }

    #[test]
    fn maps_native_errors_to_structured_codes() {
        let e = status_to_error(
            NEMO_SPEECH_ASR_ERROR_RUNTIME,
            "CUDA initialization failed",
            "create recognizer",
        );
        assert_eq!(e.code, "nemo_runtime_error");
        assert!(e.message.contains("CUDA initialization failed"));
        assert!(e.message.contains("create recognizer"));

        let e = status_to_error(NEMO_SPEECH_ASR_ERROR_INVALID_ARGUMENT, "", "push audio");
        assert_eq!(e.code, "nemo_invalid_argument");
        assert!(e.message.contains("status 1"));

        for (status, code) in [
            (NEMO_SPEECH_ASR_ERROR_OUT_OF_MEMORY, "nemo_out_of_memory"),
            (NEMO_SPEECH_ASR_ERROR_CANCELLED, "nemo_cancelled"),
            (
                NEMO_SPEECH_ASR_ERROR_RESOURCE_EXHAUSTED,
                "nemo_resource_exhausted",
            ),
            (NEMO_SPEECH_ASR_ERROR_UNAVAILABLE, "nemo_unavailable"),
            (99, "nemo_unknown_error"),
        ] {
            assert_eq!(status_to_error(status, "x", "ctx").code, code);
        }
    }

    #[test]
    fn c_string_handles_null_and_utf8_lossy() {
        unsafe {
            assert_eq!(c_string(std::ptr::null()), None);
            let value = b"hello\0";
            assert_eq!(
                c_string(value.as_ptr() as *const c_char),
                Some("hello".to_string())
            );
        }
    }
}
