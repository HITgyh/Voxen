//! Dynamically loaded native CTranslate2 bridge for CPU INT8 translation.
//!
//! The validated T1 bridge (`src-tauri/native/translation`) exposes a small C ABI.
//! Loading it at runtime with `libloading` keeps the Tauri executable free of a
//! load-time DLL import and lets the packaged installer place the translation
//! runtime under the Tauri resource directory without copying CUDA libraries.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::fmt;
use std::os::raw::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};

use crate::error::AppError;
use crate::paths::AppPaths;

pub const BRIDGE_DLL_NAME: &str = "voxen_translation_bridge.dll";
pub const CTRANSLATE2_DLL_NAME: &str = "ctranslate2.dll";
pub const INTEL_OPENMP_DLL_NAME: &str = "libiomp5md.dll";
pub const REQUIRED_RUNTIME_DLLS: [&str; 3] =
    [BRIDGE_DLL_NAME, CTRANSLATE2_DLL_NAME, INTEL_OPENMP_DLL_NAME];
pub const MAX_THREADS: u32 = 4;

pub const STATUS_OK: i32 = 0;
pub const STATUS_INVALID_ARGUMENT: i32 = 1;
pub const STATUS_MODEL_NOT_FOUND: i32 = 2;
pub const STATUS_MODEL_LOAD_FAILED: i32 = 3;
pub const STATUS_TOKENIZER_LOAD_FAILED: i32 = 4;
pub const STATUS_TRANSLATION_FAILED: i32 = 5;
pub const STATUS_OUT_OF_MEMORY: i32 = 6;

#[repr(C)]
pub struct VoxenTranslationModel {
    _private: [u8; 0],
}

type CreateFn = unsafe extern "C" fn(
    model_dir: *const c_char,
    target_language_token: *const c_char,
    intra_threads: c_int,
    beam_size: c_int,
    out_model: *mut *mut VoxenTranslationModel,
    out_error: *mut *mut c_char,
) -> c_int;
type TranslateFn = unsafe extern "C" fn(
    model: *mut VoxenTranslationModel,
    input_utf8: *const c_char,
    out_text: *mut *mut c_char,
    out_length: *mut usize,
    out_error: *mut *mut c_char,
) -> c_int;
type DestroyFn = unsafe extern "C" fn(model: *mut VoxenTranslationModel);
type FreeFn = unsafe extern "C" fn(pointer: *mut c_char);
type VersionFn = unsafe extern "C" fn() -> *const c_char;

#[derive(Clone, Copy)]
struct TranslationApi {
    create: CreateFn,
    translate: TranslateFn,
    destroy: DestroyFn,
    free: FreeFn,
    version: VersionFn,
}

pub struct TranslationRuntime {
    _library: libloading::Library,
    api: TranslationApi,
    version: String,
}

impl TranslationRuntime {
    pub fn version(&self) -> &str {
        &self.version
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationRuntimeInfo {
    pub found: bool,
    pub runtime_dir: Option<String>,
    pub dll_path: Option<String>,
    pub missing_dlls: Vec<String>,
    pub searched: Vec<String>,
    pub source: Option<String>,
}

fn runtime_files_present(dir: &Path) -> Vec<String> {
    REQUIRED_RUNTIME_DLLS
        .iter()
        .filter(|dll| !dir.join(dll).is_file())
        .map(|dll| (*dll).to_string())
        .collect()
}

pub fn locate_runtime(paths: &AppPaths) -> TranslationRuntimeInfo {
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    if let Some(env_dir) = std::env::var_os("VOXEN_TRANSLATION_RUNTIME_DIR") {
        candidates.push((
            "VOXEN_TRANSLATION_RUNTIME_DIR".to_string(),
            PathBuf::from(env_dir),
        ));
    }
    if let Some(resource_dir) = &paths.resource_dir {
        candidates.push((
            "bundled resources".to_string(),
            resource_dir.join("translation"),
        ));
        candidates.push((
            "bundled resources".to_string(),
            resource_dir.join("resources").join("translation"),
        ));
    }
    if paths.allow_dev_runtime_search {
        for start in dev_search_roots() {
            for ancestor in start.ancestors().take(7) {
                let resource_dir = ancestor
                    .join("src-tauri")
                    .join("resources")
                    .join("translation");
                if resource_dir.is_dir() {
                    candidates.push(("development bundled resources".to_string(), resource_dir));
                }
            }
        }
        let temp_bridge = std::env::temp_dir()
            .join("voxen_translation_poc")
            .join("native")
            .join("bridge-build");
        if temp_bridge.is_dir() {
            candidates.push(("development native bridge build".to_string(), temp_bridge));
        }
    }

    let mut searched = Vec::new();
    for (source, dir) in candidates {
        searched.push(format!("{source}: {}", dir.display()));
        let dll = dir.join(BRIDGE_DLL_NAME);
        if dll.is_file() {
            let missing = runtime_files_present(&dir);
            return TranslationRuntimeInfo {
                found: true,
                runtime_dir: Some(dir.to_string_lossy().to_string()),
                dll_path: Some(dll.to_string_lossy().to_string()),
                missing_dlls: missing,
                searched,
                source: Some(source),
            };
        }
    }
    TranslationRuntimeInfo {
        found: false,
        runtime_dir: None,
        dll_path: None,
        missing_dlls: REQUIRED_RUNTIME_DLLS
            .iter()
            .map(|dll| (*dll).to_string())
            .collect(),
        searched,
        source: None,
    }
}

fn dev_search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            roots.push(parent.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    roots
}

fn load_platform_library(path: &Path) -> Result<libloading::Library, String> {
    #[cfg(target_os = "windows")]
    {
        use libloading::os::windows::Library as WindowsLibrary;
        const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
        let windows_lib =
            unsafe { WindowsLibrary::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }
                .map_err(|error| error.to_string())?;
        Ok(windows_lib.into())
    }
    #[cfg(not(target_os = "windows"))]
    {
        unsafe { libloading::Library::new(path) }.map_err(|error| error.to_string())
    }
}

impl TranslationRuntime {
    pub fn load(dll_path: &Path) -> Result<Self, AppError> {
        let absolute = dll_path
            .canonicalize()
            .map_err(|error| AppError::io("Translation bridge DLL not found", error))?;
        let runtime_dir = absolute
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| absolute.clone());
        let missing = runtime_files_present(&runtime_dir);
        let _ = &runtime_dir;
        if !missing.is_empty() {
            return Err(AppError::new(
                "translation_runtime_missing_dlls",
                format!(
                    "Translation runtime is missing required DLLs: {}",
                    missing.join(", ")
                ),
            ));
        }
        let library = load_platform_library(&absolute).map_err(|message| {
            AppError::new(
                "translation_runtime_load_failed",
                format!(
                    "Failed to load native translation bridge from {}: {message}",
                    absolute.display()
                ),
            )
        })?;
        let api = unsafe { resolve_api(&library) }.map_err(|missing| {
            AppError::new(
                "translation_runtime_incompatible",
                format!(
                    "Native translation bridge {} is missing expected C ABI symbols: {}",
                    absolute.display(),
                    missing.join(", ")
                ),
            )
        })?;
        let version = unsafe {
            let ptr = (api.version)();
            if ptr.is_null() {
                "unknown".to_string()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        };
        Ok(Self {
            _library: library,
            api,
            version,
        })
    }
}

unsafe fn resolve_api(library: &libloading::Library) -> Result<TranslationApi, Vec<String>> {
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
    let create = resolve!("voxen_translation_model_create", CreateFn);
    let translate = resolve!("voxen_translation_translate", TranslateFn);
    let destroy = resolve!("voxen_translation_model_destroy", DestroyFn);
    let free = resolve!("voxen_translation_free", FreeFn);
    let version = resolve!("voxen_translation_bridge_version", VersionFn);
    if !missing.is_empty() {
        return Err(missing);
    }
    Ok(TranslationApi {
        create: create.expect("checked"),
        translate: translate.expect("checked"),
        destroy: destroy.expect("checked"),
        free: free.expect("checked"),
        version: version.expect("checked"),
    })
}

fn cached_runtime(dll_path: &Path) -> Result<Arc<TranslationRuntime>, AppError> {
    static RUNTIMES: OnceLock<Mutex<HashMap<PathBuf, Arc<TranslationRuntime>>>> = OnceLock::new();
    let cache = RUNTIMES.get_or_init(|| Mutex::new(HashMap::new()));
    let key = dll_path
        .canonicalize()
        .unwrap_or_else(|_| dll_path.to_path_buf());
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.get(&key) {
        return Ok(Arc::clone(existing));
    }
    let runtime = Arc::new(TranslationRuntime::load(&key)?);
    guard.insert(key, Arc::clone(&runtime));
    Ok(runtime)
}

/// Resolve and load the translation runtime once for this process.
pub fn shared_runtime(paths: &AppPaths) -> Result<Arc<TranslationRuntime>, AppError> {
    let info = locate_runtime(paths);
    if !info.found {
        return Err(AppError::new(
            "translation_runtime_not_found",
            format!(
                "Native translation runtime not found. Install the Voxen translation runtime or set VOXEN_TRANSLATION_RUNTIME_DIR. Searched: {}",
                info.searched.join("; ")
            ),
        ));
    }
    if !info.missing_dlls.is_empty() {
        return Err(AppError::new(
            "translation_runtime_missing_dlls",
            format!(
                "Translation runtime is missing required DLLs: {}",
                info.missing_dlls.join(", ")
            ),
        ));
    }
    let dll_path = info
        .dll_path
        .as_ref()
        .map(PathBuf::from)
        .ok_or_else(|| AppError::internal("Translation runtime path missing after locate."))?;
    cached_runtime(&dll_path)
}

/// Returns the native bridge/CTranslate2 version string if the runtime is available.
pub fn bridge_version(paths: &AppPaths) -> Option<String> {
    shared_runtime(paths)
        .ok()
        .map(|rt| rt.version().to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeError {
    pub code: i32,
    pub message: String,
}

impl BridgeError {
    pub fn to_app_error(&self, context: &str) -> AppError {
        let code = match self.code {
            STATUS_MODEL_NOT_FOUND => "translation_model_not_found",
            STATUS_MODEL_LOAD_FAILED => "translation_model_load_failed",
            STATUS_TOKENIZER_LOAD_FAILED => "translation_tokenizer_load_failed",
            STATUS_TRANSLATION_FAILED => "translation_failed",
            STATUS_OUT_OF_MEMORY => "translation_out_of_memory",
            STATUS_INVALID_ARGUMENT => "translation_invalid_input",
            _ => "translation_native_error",
        };
        AppError::new(code, format!("{context}: {}", self.message))
    }
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "native translation error {}: {}",
            self.code, self.message
        )
    }
}

impl std::error::Error for BridgeError {}

fn take_and_free(runtime: &TranslationRuntime, pointer: *mut c_char) -> String {
    if pointer.is_null() {
        return String::new();
    }
    let text = unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned();
    unsafe { (runtime.api.free)(pointer) };
    text
}

/// Rust-owned CTranslate2 model handle. It is owned by the single translation
/// worker thread and destroyed on drop.
pub struct NativeTranslationModel {
    runtime: Arc<TranslationRuntime>,
    pointer: *mut VoxenTranslationModel,
}

impl NativeTranslationModel {
    pub fn load(
        paths: &AppPaths,
        model_dir: &Path,
        target_language_token: Option<&str>,
        intra_threads: u32,
        beam_size: u32,
    ) -> Result<Self, AppError> {
        let runtime = shared_runtime(paths)?;
        let model_dir_str = model_dir.to_str().ok_or_else(|| {
            AppError::invalid_input("Native translation model path is not valid UTF-8.")
        })?;
        let model_dir_c = CString::new(model_dir_str).map_err(|_| {
            AppError::invalid_input("Native translation model path contains an interior NUL byte.")
        })?;
        let token_c = match target_language_token {
            Some(token) if !token.is_empty() => Some(CString::new(token).map_err(|_| {
                AppError::invalid_input(
                    "Native translation target token contains an interior NUL byte.",
                )
            })?),
            _ => None,
        };
        let threads = c_int::try_from(intra_threads.max(1))
            .map_err(|_| AppError::invalid_input("Invalid translation thread count."))?;
        let beam = c_int::try_from(beam_size.max(1))
            .map_err(|_| AppError::invalid_input("Invalid translation beam size."))?;
        let mut pointer: *mut VoxenTranslationModel = ptr::null_mut();
        let mut error_pointer: *mut c_char = ptr::null_mut();
        let token_ptr = token_c
            .as_ref()
            .map(|token| token.as_ptr())
            .unwrap_or(ptr::null());
        let status = unsafe {
            (runtime.api.create)(
                model_dir_c.as_ptr(),
                token_ptr,
                threads,
                beam,
                &mut pointer,
                &mut error_pointer,
            )
        };
        let error = take_and_free(&runtime, error_pointer);
        if status != STATUS_OK {
            if !pointer.is_null() {
                unsafe { (runtime.api.destroy)(pointer) };
            }
            return Err(BridgeError {
                code: status,
                message: if error.is_empty() {
                    "native model creation failed without an error message".to_string()
                } else {
                    error
                },
            }
            .to_app_error("Failed to initialize translation model"));
        }
        if pointer.is_null() {
            return Err(AppError::new(
                "translation_model_load_failed",
                "Native translation bridge returned OK with a null model handle.",
            ));
        }
        Ok(Self { runtime, pointer })
    }

    pub fn translate(&self, input: &str) -> Result<String, AppError> {
        if self.pointer.is_null() {
            return Err(AppError::new(
                "translation_invalid_input",
                "Native translation model handle is null.",
            ));
        }
        let input_c = CString::new(input).map_err(|_| {
            AppError::new(
                "translation_invalid_input",
                "Translation input contains an interior NUL byte.",
            )
        })?;
        let mut output_pointer: *mut c_char = ptr::null_mut();
        let mut output_length: usize = 0;
        let mut error_pointer: *mut c_char = ptr::null_mut();
        let status = unsafe {
            (self.runtime.api.translate)(
                self.pointer,
                input_c.as_ptr(),
                &mut output_pointer,
                &mut output_length,
                &mut error_pointer,
            )
        };
        let error = take_and_free(&self.runtime, error_pointer);
        if status != STATUS_OK {
            if !output_pointer.is_null() {
                unsafe { (self.runtime.api.free)(output_pointer) };
            }
            return Err(BridgeError {
                code: status,
                message: if error.is_empty() {
                    "native translation failed without an error message".to_string()
                } else {
                    error
                },
            }
            .to_app_error("Native translation failed"));
        }
        if output_pointer.is_null() {
            return Err(AppError::new(
                "translation_failed",
                "Native translation bridge returned OK with a null output buffer.",
            ));
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(output_pointer as *const u8, output_length) };
        let text = String::from_utf8(bytes.to_vec()).map_err(|_| {
            AppError::new(
                "translation_failed",
                "Native translation output was not valid UTF-8.",
            )
        });
        unsafe { (self.runtime.api.free)(output_pointer) };
        text
    }
}

impl Drop for NativeTranslationModel {
    fn drop(&mut self) {
        if !self.pointer.is_null() {
            unsafe { (self.runtime.api.destroy)(self.pointer) };
            self.pointer = ptr::null_mut();
        }
    }
}

impl fmt::Debug for NativeTranslationModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeTranslationModel")
            .field("pointer", &self.pointer)
            .finish()
    }
}

/// Load and immediately release one model to prove the files and tokenizer are
/// usable before Model Manager marks it ready/installed or verifies it.
pub fn verify_model_initializes(
    paths: &AppPaths,
    model_dir: &Path,
    spec: &crate::translation::routes::ModelLoadSpec,
) -> Result<(), AppError> {
    let model = NativeTranslationModel::load(
        paths,
        model_dir,
        spec.target_token,
        MAX_THREADS,
        spec.beam_size,
    )?;
    drop(model);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn locate_runtime_finds_bundled_translation_resources() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_dirs(tmp.path().join("config"), tmp.path().join("data"));
        let mut paths = paths;
        let resource_root = tmp.path().join("resources");
        paths.resource_dir = Some(resource_root.clone());
        let runtime_dir = resource_root.join("translation");
        fs::create_dir_all(&runtime_dir).expect("runtime dir");
        for dll in REQUIRED_RUNTIME_DLLS {
            fs::write(runtime_dir.join(dll), b"placeholder").expect("dll placeholder");
        }
        let info = locate_runtime(&paths);
        assert!(info.found);
        assert_eq!(info.source.as_deref(), Some("bundled resources"));
        assert!(info.missing_dlls.is_empty());
        assert!(info
            .dll_path
            .as_deref()
            .is_some_and(|path| path.ends_with(BRIDGE_DLL_NAME)));

        fs::remove_file(runtime_dir.join(INTEL_OPENMP_DLL_NAME)).expect("remove one dll");
        let info = locate_runtime(&paths);
        assert!(info.found);
        assert_eq!(info.missing_dlls, vec![INTEL_OPENMP_DLL_NAME.to_string()]);
    }
}
