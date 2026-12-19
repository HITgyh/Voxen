//! Independent translation worker: a single background thread, a bounded FIFO
//! queue, reusable native model instances, and segment-ID-associated results.
//!
//! ASR never calls into this worker synchronously. Final transcript events are
//! enqueued with `try_send`; a full queue produces a translation error event
//! for that segment rather than backpressure on transcription.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::events::SharedEventSink;
use crate::models::{translation_descriptor, verify_translation_model, ModelKind};
use crate::paths::AppPaths;
use crate::sessions::SessionManager;
use crate::transcript::TranscriptEvent;
use crate::translation::native::{self, NativeTranslationModel};
use crate::translation::normalize::normalize_source_text;
use crate::translation::routes::{
    model_load_spec, required_models, route_for_language, RouteSpec, TRANSLATION_TARGET_LANGUAGE,
};

pub const TRANSLATION_QUEUE_CAPACITY: usize = 64;
const WORKER_POLL_MS: u64 = 40;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TranslationStatusKind {
    Completed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TranslationErrorInfo {
    pub code: String,
    pub message: String,
}

impl From<&AppError> for TranslationErrorInfo {
    fn from(error: &AppError) -> Self {
        Self {
            code: error.code.clone(),
            message: error.message.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TranslationEvent {
    pub session_id: String,
    pub segment_id: String,
    pub revision_id: u64,
    pub is_final: bool,
    pub segment_index: u32,
    pub source_language: String,
    pub target_language: String,
    pub original_text: String,
    pub translated_text: Option<String>,
    pub status: TranslationStatusKind,
    pub passthrough: bool,
    pub route: String,
    pub error: Option<TranslationErrorInfo>,
    pub duration_ms: u64,
    pub emitted_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TranslationStatus {
    pub enabled: bool,
    pub recognition_language: String,
    pub target_language: String,
    pub route_supported: bool,
    pub passthrough: bool,
    pub available: bool,
    pub required_models: Vec<String>,
    pub missing_models: Vec<String>,
    pub corrupt_models: Vec<String>,
    pub runtime_available: bool,
    pub runtime_version: Option<String>,
    pub backend: String,
    pub intra_threads: u32,
    pub loaded_models: Vec<String>,
    pub last_error: Option<TranslationErrorInfo>,
}

#[derive(Debug, Clone)]
struct TranslationJob {
    revision_id: u64,
    is_final: bool,
    session_id: String,
    segment_id: String,
    segment_index: u32,
    text: String,
    source_language: String,
}

// The transcript has one open segment. Keep the latest hypothesis even
// after dispatch for deduplication and in-flight result validation.
struct PartialSlot {
    latest: TranslationJob,
    pending: bool,
    due: Instant,
}

impl PartialSlot {
    fn matches(&self, job: &TranslationJob) -> bool {
        self.latest.session_id == job.session_id && self.latest.segment_id == job.segment_id
    }
}

type LiveSlot = Arc<Mutex<Option<PartialSlot>>>;

enum WorkerMessage {
    Flush(Sender<()>),
    Job(TranslationJob),
    Preload { language: String },
}

enum ControlMessage {
    Unload {
        reply: Sender<()>,
    },
    Prepare {
        language: String,
        reply: Sender<Result<(), AppError>>,
    },
}

pub trait TranslationBackend {
    fn load_model(&mut self, model_id: &str, model_dir: &Path) -> Result<(), AppError>;
    fn translate(&mut self, model_id: &str, input: &str) -> Result<String, AppError>;
    fn unload_all(&mut self);
}

type BackendFactory = Box<dyn FnOnce() -> Box<dyn TranslationBackend> + Send>;

struct NativeBackend {
    paths: AppPaths,
    models: HashMap<String, (NativeTranslationModel, std::fs::File)>,
    loaded_models: Arc<Mutex<HashSet<String>>>,
}

impl NativeBackend {
    fn new(paths: AppPaths, loaded_models: Arc<Mutex<HashSet<String>>>) -> Self {
        Self {
            paths,
            models: HashMap::new(),
            loaded_models,
        }
    }
}

impl TranslationBackend for NativeBackend {
    fn load_model(&mut self, model_id: &str, model_dir: &Path) -> Result<(), AppError> {
        if self.models.contains_key(model_id) {
            return Ok(());
        }
        let spec = model_load_spec(model_id).ok_or_else(|| {
            AppError::new(
                "translation_model_unknown",
                format!("No native load configuration exists for translation model {model_id}."),
            )
        })?;
        let lease = crate::models::lease::acquire(model_dir, false)?;
        let model = NativeTranslationModel::load(
            &self.paths,
            model_dir,
            spec.target_token,
            native::MAX_THREADS,
            spec.beam_size,
        )?;
        self.models.insert(model_id.to_string(), (model, lease));
        self.loaded_models
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(model_id.to_string());
        Ok(())
    }

    fn translate(&mut self, model_id: &str, input: &str) -> Result<String, AppError> {
        let (model, _) = self.models.get(model_id).ok_or_else(|| {
            AppError::new(
                "translation_model_not_loaded",
                format!("Translation model {model_id} was not initialized."),
            )
        })?;
        model.translate(input)
    }

    fn unload_all(&mut self) {
        self.models.clear();
        self.loaded_models
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

impl Drop for NativeBackend {
    fn drop(&mut self) {
        self.unload_all();
    }
}

#[derive(Debug, Clone)]
struct ReadyCacheEntry {
    fingerprint: String,
    ready: bool,
    message: Option<String>,
}

enum ModelAvailability {
    Ready,
    Missing(String),
    Corrupt(String),
}

pub struct TranslationManager {
    paths: AppPaths,
    tx: Mutex<SyncSender<WorkerMessage>>,
    control_tx: Mutex<Sender<ControlMessage>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    stop: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    route_language: Arc<RwLock<String>>,
    live: LiveSlot,
    final_indices: Mutex<std::collections::VecDeque<(String, u32)>>,
    loaded_models: Arc<Mutex<HashSet<String>>>,
    ready_cache: Mutex<HashMap<String, ReadyCacheEntry>>,
    sink: SharedEventSink,
    sessions: Option<Arc<SessionManager>>,
}

impl TranslationManager {
    pub fn new(
        paths: AppPaths,
        sink: SharedEventSink,
        sessions: Option<Arc<SessionManager>>,
        initial_enabled: bool,
        initial_language: &str,
    ) -> Self {
        let paths_for_factory = paths.clone();
        let loaded_for_factory = Arc::new(Mutex::new(HashSet::new()));
        let loaded_for_backend = Arc::clone(&loaded_for_factory);
        let factory: BackendFactory = Box::new(move || {
            Box::new(NativeBackend::new(
                paths_for_factory.clone(),
                loaded_for_backend,
            )) as Box<dyn TranslationBackend>
        });
        Self::new_with_factory(
            paths,
            sink,
            sessions,
            initial_enabled,
            initial_language,
            TRANSLATION_QUEUE_CAPACITY,
            loaded_for_factory,
            factory,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn new_with_factory(
        paths: AppPaths,
        sink: SharedEventSink,
        sessions: Option<Arc<SessionManager>>,
        initial_enabled: bool,
        initial_language: &str,
        queue_capacity: usize,
        loaded_models: Arc<Mutex<HashSet<String>>>,
        factory: BackendFactory,
    ) -> Self {
        let (tx, rx) = mpsc::sync_channel::<WorkerMessage>(queue_capacity.max(1));
        let (control_tx, control_rx) = mpsc::channel::<ControlMessage>();
        let stop = Arc::new(AtomicBool::new(false));
        let enabled = Arc::new(AtomicBool::new(initial_enabled));
        let route_language = Arc::new(RwLock::new(initial_language.to_string()));

        let live = Arc::new(Mutex::new(None));
        let worker_live = live.clone();
        let worker_paths = paths.clone();
        let worker_stop = Arc::clone(&stop);
        let worker_enabled = Arc::clone(&enabled);
        let worker_loaded = Arc::clone(&loaded_models);
        let worker_sink = Arc::clone(&sink);
        let worker_sessions = sessions.clone();
        let handle = thread::Builder::new()
            .name("voxen-translation-worker".to_string())
            .spawn(move || {
                let backend = factory();
                run_worker(WorkerContext {
                    live: worker_live,
                    paths: worker_paths,
                    rx,
                    control_rx,
                    stop: worker_stop,
                    enabled: worker_enabled,
                    loaded_models: worker_loaded,
                    sink: worker_sink,
                    sessions: worker_sessions,
                    backend,
                });
            })
            .expect("failed to spawn translation worker thread");

        let manager = Self {
            paths,
            tx: Mutex::new(tx),
            control_tx: Mutex::new(control_tx),
            worker: Mutex::new(Some(handle)),
            stop,
            enabled,
            route_language,
            live,
            final_indices: Mutex::default(),
            loaded_models,
            ready_cache: Mutex::new(HashMap::new()),
            sink,
            sessions,
        };
        if initial_enabled {
            manager.send_preload(initial_language);
        }
        manager
    }

    /// Notify the worker of the persisted toggle and manual recognition language.
    /// Queued submissions are only created while enabled; already-running work
    /// completes safely.
    pub fn configure(&self, enabled: bool, language: &str) {
        self.enabled.store(enabled, Ordering::SeqCst);
        if !enabled {
            self.live.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
        *self
            .route_language
            .write()
            .unwrap_or_else(|e| e.into_inner()) = language.to_string();
        if enabled {
            self.send_preload(language);
        }
    }

    fn send_preload(&self, language: &str) {
        let sender = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        let _ = sender.try_send(WorkerMessage::Preload {
            language: language.to_string(),
        });
    }

    pub fn submit(&self, event: &TranscriptEvent) {
        if !self.is_enabled() && !event.is_final {
            return;
        }

        let language = event.recognition_language.clone().unwrap_or_else(|| {
            self.route_language
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        });
        let job = TranslationJob {
            revision_id: event.revision,
            is_final: event.is_final,
            session_id: event.session_id.clone(),
            segment_id: event.segment_id.clone(),
            segment_index: event.segment_index,
            text: event.text.clone(),
            source_language: language,
        };
        {
            let mut indices = self.final_indices.lock().unwrap_or_else(|e| e.into_inner());
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            // TranscriptSession assigns monotonically increasing indices. Retain
            // one watermark per recent session, including while disabled.
            let last = indices.iter_mut().find(|(id, _)| id == &event.session_id);
            if last
                .as_ref()
                .is_some_and(|(_, index)| *index >= event.segment_index)
            {
                return;
            }
            if event.is_final {
                if let Some((_, index)) = last {
                    *index = event.segment_index;
                } else {
                    if indices.len() >= 32 {
                        indices.pop_front();
                    }
                    indices.push_back((event.session_id.clone(), event.segment_index));
                }
                if live.as_ref().is_some_and(|slot| slot.matches(&job)) {
                    live.take();
                }
                if !self.is_enabled() {
                    return;
                }
            } else {
                if !self.is_enabled() || job.text.trim().is_empty() {
                    return;
                }
                if let Some(slot) = live.as_mut().filter(|slot| slot.matches(&job)) {
                    if job.revision_id <= slot.latest.revision_id
                        || job.text.trim() == slot.latest.text.trim()
                    {
                        return;
                    }
                    slot.latest = job;
                    slot.pending = true;
                } else {
                    *live = Some(PartialSlot {
                        latest: job,
                        pending: true,
                        due: Instant::now() + Duration::from_millis(300),
                    });
                }
                return;
            }
        }
        let result = {
            let sender = self.tx.lock().unwrap_or_else(|e| e.into_inner());
            sender.try_send(WorkerMessage::Job(job.clone()))
        };
        match result {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                let error = AppError::new(
                    "translation_queue_full",
                    "The translation queue is full; this segment was not translated.",
                );
                let event = build_event(
                    &job,
                    "not translated",
                    TranslationStatusKind::Failed,
                    None,
                    false,
                    Some(&error),
                    0,
                );
                self.emit_failure(&event);
            }
            Err(TrySendError::Disconnected(_)) => {
                let error = AppError::new(
                    "translation_worker_unavailable",
                    "The translation worker is unavailable; this segment was not translated.",
                );
                let event = build_event(
                    &job,
                    "not translated",
                    TranslationStatusKind::Failed,
                    None,
                    false,
                    Some(&error),
                    0,
                );
                self.emit_failure(&event);
            }
        }
    }

    fn emit_failure(&self, event: &TranslationEvent) {
        if let Some(sessions) = &self.sessions {
            sessions.mark_unsaved();
        }
        self.sink.translation(event);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    pub fn loaded_models(&self) -> Vec<String> {
        let mut values: Vec<String> = self
            .loaded_models
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect();
        values.sort();
        values
    }

    pub fn is_model_loaded(&self, model_id: &str) -> bool {
        self.loaded_models
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(model_id)
    }

    /// Release all loaded translation models (used before removing model files).
    pub fn unload_models(&self) -> Result<(), AppError> {
        let (reply_tx, reply_rx) = mpsc::channel();
        {
            let sender = self.control_tx.lock().unwrap_or_else(|e| e.into_inner());
            sender
                .send(ControlMessage::Unload { reply: reply_tx })
                .map_err(|_| {
                    AppError::new(
                        "translation_worker_unavailable",
                        "The translation worker is not running.",
                    )
                })?;
        }
        reply_rx.recv_timeout(Duration::from_secs(8)).map_err(|_| {
            AppError::new(
                "translation_unload_timeout",
                "The translation worker did not release its models in time.",
            )
        })
    }

    /// Initialize the models required for `language` on the translation worker
    /// and keep them loaded for reuse. Called before a translation toggle may
    /// be enabled; Chinese passthrough and already-loaded models are no-ops.
    pub fn prepare_route(&self, language: &str) -> Result<(), AppError> {
        let (reply_tx, reply_rx) = mpsc::channel();
        {
            let sender = self.control_tx.lock().unwrap_or_else(|e| e.into_inner());
            sender
                .send(ControlMessage::Prepare {
                    language: language.to_string(),
                    reply: reply_tx,
                })
                .map_err(|_| {
                    AppError::new(
                        "translation_worker_unavailable",
                        "The translation worker is not running.",
                    )
                })?;
        }
        match reply_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(result) => result,
            Err(_) => Err(AppError::new(
                "translation_initialize_timeout",
                "The translation worker did not initialize the required models in time.",
            )),
        }
    }

    /// True if all required files for `language` pass full size + SHA-256
    /// verification, the native runtime is present, and shared en→zh is reused
    /// by pivot routes. Models are initialized once by the translation worker
    /// when translation is enabled (and by Model Manager download/verify) so
    /// disabled application startup allocates no translation models.
    pub fn route_status(&self, language: &str, enabled: bool) -> TranslationStatus {
        let route = route_for_language(language);
        let runtime_info = native::locate_runtime(&self.paths);
        let runtime_available = runtime_info.found && runtime_info.missing_dlls.is_empty();
        let runtime_version = if runtime_available {
            native::bridge_version(&self.paths)
        } else {
            None
        };
        let base = TranslationStatus {
            enabled,
            recognition_language: language.to_string(),
            target_language: TRANSLATION_TARGET_LANGUAGE.to_string(),
            route_supported: route.is_some(),
            passthrough: route.is_some_and(|r| r.passthrough),
            available: false,
            required_models: Vec::new(),
            missing_models: Vec::new(),
            corrupt_models: Vec::new(),
            runtime_available,
            runtime_version,
            backend: "cpu_int8".to_string(),
            intra_threads: native::MAX_THREADS,
            loaded_models: self.loaded_models(),
            last_error: None,
        };
        let Some(route) = route else {
            return TranslationStatus {
                last_error: Some(TranslationErrorInfo {
                    code: "translation_language_unavailable".to_string(),
                    message: format!(
                        "Translation from {language} to Simplified Chinese is not available."
                    ),
                }),
                ..base
            };
        };
        if route.passthrough {
            return TranslationStatus {
                available: true,
                ..base
            };
        }
        let required: Vec<String> = required_models(route)
            .into_iter()
            .map(str::to_string)
            .collect();
        let mut missing_models = Vec::new();
        let mut corrupt_models = Vec::new();
        let mut messages = Vec::new();
        for model_id in &required {
            match self.check_model_ready(model_id) {
                ModelAvailability::Ready => {}
                ModelAvailability::Missing(message) => {
                    missing_models.push(model_id.clone());
                    messages.push(message);
                }
                ModelAvailability::Corrupt(message) => {
                    corrupt_models.push(model_id.clone());
                    messages.push(message);
                }
            }
        }
        let models_available = missing_models.is_empty() && corrupt_models.is_empty();
        let available = models_available && runtime_available;
        let last_error = if available {
            None
        } else if !runtime_available {
            Some(TranslationErrorInfo {
                code: "translation_runtime_unavailable".to_string(),
                message: if runtime_info.found {
                    format!(
                        "Translation runtime is missing DLLs: {}",
                        runtime_info.missing_dlls.join(", ")
                    )
                } else {
                    "Native translation runtime was not found. Reinstall Voxen or set VOXEN_TRANSLATION_RUNTIME_DIR."
                        .to_string()
                },
            })
        } else {
            Some(TranslationErrorInfo {
                code: if corrupt_models.is_empty() {
                    "translation_models_missing".to_string()
                } else {
                    "translation_models_corrupt".to_string()
                },
                message: messages.join(" "),
            })
        };
        TranslationStatus {
            available,
            required_models: required,
            missing_models,
            corrupt_models,
            last_error,
            ..base
        }
    }

    /// Validate that translation can be enabled for the selected language.
    pub fn validate_route_ready(&self, language: &str) -> Result<(), AppError> {
        let status = self.route_status(language, true);
        if status.available {
            return Ok(());
        }
        let error = status.last_error.unwrap_or_else(|| TranslationErrorInfo {
            code: "translation_unavailable".to_string(),
            message: "Translation is not available for the selected recognition language."
                .to_string(),
        });
        Err(AppError::new(error.code, error.message))
    }

    fn check_model_ready(&self, model_id: &str) -> ModelAvailability {
        let Some(descriptor) = translation_descriptor(model_id) else {
            return ModelAvailability::Corrupt(format!(
                "Translation model {model_id} is not registered."
            ));
        };
        if descriptor.kind != ModelKind::Translation {
            return ModelAvailability::Corrupt(format!(
                "Model {model_id} is not a translation model."
            ));
        }
        let directory = self.paths.translation_models_dir.join(&descriptor.filename);
        if !directory.is_dir() {
            return ModelAvailability::Missing(format!(
                "Translation model {} is not installed. Download it in Model Manager.",
                descriptor.name
            ));
        }
        let Ok(_lease) = crate::models::lease::acquire(&directory, false) else {
            return ModelAvailability::Missing(format!("Translation model {model_id} is busy or inaccessible. Retry after the model operation finishes."));
        };
        let mut fingerprint_parts = vec![directory.to_string_lossy().to_string()];
        for file in &descriptor.files {
            match fs::metadata(directory.join(&file.filename)) {
                Ok(meta) if meta.is_file() => {
                    let modified = meta
                        .modified()
                        .ok()
                        .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
                        .map(|duration| duration.as_nanos())
                        .unwrap_or(0);
                    fingerprint_parts.push(format!(
                        "{}:{}:{}",
                        file.filename,
                        meta.len(),
                        modified
                    ));
                    if meta.len() != file.size_bytes {
                        return ModelAvailability::Corrupt(format!(
                            "Model {} file {} has an unexpected size; verify or remove and re-download it in Model Manager.",
                            descriptor.name, file.filename
                        ));
                    }
                }
                _ => {
                    return ModelAvailability::Missing(format!(
                        "Translation model {} is incomplete ({} missing). Remove and re-download it in Model Manager.",
                        descriptor.name, file.filename
                    ));
                }
            }
        }
        let fingerprint = fingerprint_parts.join("|");
        {
            let cache = self.ready_cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(entry) = cache.get(model_id) {
                if entry.fingerprint == fingerprint {
                    return if entry.ready {
                        ModelAvailability::Ready
                    } else {
                        ModelAvailability::Corrupt(entry.message.clone().unwrap_or_else(|| {
                            format!("Model {} could not be verified.", descriptor.name)
                        }))
                    };
                }
            }
        }
        let verification = verify_translation_model(&descriptor, &directory);
        if !verification.valid {
            let message = format!(
                "Model {} failed verification: {}",
                descriptor.name, verification.message
            );
            self.ready_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    model_id.to_string(),
                    ReadyCacheEntry {
                        fingerprint,
                        ready: false,
                        message: Some(message.clone()),
                    },
                );
            return ModelAvailability::Corrupt(message);
        }
        // File integrity is verified here without loading CTranslate2 models.
        // Models are initialized once by the translation worker when translation
        // is enabled (and by Model Manager download/verify), keeping idle/disabled
        // application startup free of translation model allocations.
        self.ready_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                model_id.to_string(),
                ReadyCacheEntry {
                    fingerprint,
                    ready: true,
                    message: None,
                },
            );
        ModelAvailability::Ready
    }

    /// Release worker and native model handles. Idempotent.
    // The marker shares the final FIFO, so its reply follows all earlier
    // inference and persistence submissions. Never hold a lock while waiting.
    pub fn flush(&self, timeout: Duration) -> Result<(), AppError> {
        self.live.lock().unwrap_or_else(|e| e.into_inner()).take();
        let tx = self.tx.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let (reply, rx) = mpsc::channel();
        let deadline = Instant::now() + timeout;
        let error = || {
            AppError::new(
                "translation_flush_timeout",
                "Final translations are still pending. Voxen remains open. Retry exit.",
            )
        };
        let mut message = WorkerMessage::Flush(reply);
        loop {
            match tx.try_send(message) {
                Ok(()) => break,
                Err(TrySendError::Full(returned)) if Instant::now() < deadline => {
                    message = returned;
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => return Err(error()),
            }
        }
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| error())
    }

    pub fn shutdown(&self) {
        self.enabled.store(false, Ordering::SeqCst);
        self.stop.store(true, Ordering::SeqCst);
        let handle = {
            let mut guard = self.worker.lock().unwrap_or_else(|e| e.into_inner());
            guard.take()
        };
        if let Some(handle) = handle {
            let _ = handle.join();
        }
        self.loaded_models
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

impl Drop for TranslationManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct WorkerContext {
    live: LiveSlot,
    paths: AppPaths,
    rx: Receiver<WorkerMessage>,
    control_rx: Receiver<ControlMessage>,
    stop: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    loaded_models: Arc<Mutex<HashSet<String>>>,
    sink: SharedEventSink,
    sessions: Option<Arc<SessionManager>>,
    backend: Box<dyn TranslationBackend>,
}

fn run_worker(ctx: WorkerContext) {
    let WorkerContext {
        live,
        paths,
        rx,
        control_rx,
        stop,
        enabled,
        loaded_models,
        sink,
        sessions,
        mut backend,
    } = ctx;
    loop {
        process_control(&control_rx, &paths, &mut backend, &loaded_models);
        if stop.load(Ordering::SeqCst) {
            break;
        }
        // Only dispatch speculative work when the final FIFO is idle.
        let message = rx
            .recv_timeout(Duration::from_millis(WORKER_POLL_MS))
            .or_else(|err| {
                if err != mpsc::RecvTimeoutError::Timeout {
                    return Err(err);
                }
                let mut live = live.lock().unwrap_or_else(|e| e.into_inner());
                let slot = live
                    .as_mut()
                    .filter(|slot| slot.pending && Instant::now() >= slot.due)
                    .ok_or(err)?;
                slot.pending = false;
                slot.due = Instant::now() + Duration::from_millis(300);
                Ok(WorkerMessage::Job(slot.latest.clone()))
            });
        match message {
            Ok(WorkerMessage::Flush(reply)) => {
                let _ = reply.send(());
            }
            Ok(WorkerMessage::Preload { language }) => {
                process_control(&control_rx, &paths, &mut backend, &loaded_models);
                if enabled.load(Ordering::SeqCst) {
                    preload_route(&paths, &language, &mut backend);
                }
            }
            Ok(WorkerMessage::Job(job)) => {
                process_control(&control_rx, &paths, &mut backend, &loaded_models);
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                if !enabled.load(Ordering::SeqCst) {
                    let event = build_event(
                        &job,
                        "cancelled",
                        TranslationStatusKind::Skipped,
                        None,
                        false,
                        None,
                        0,
                    );
                    sink.translation(&event);
                    continue;
                }
                let current = || {
                    job.is_final
                        || live
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .as_ref()
                            .is_some_and(|slot| {
                                slot.matches(&job) && slot.latest.revision_id == job.revision_id
                            })
                };
                let event = translate_job(&paths, &job, &mut backend, || {
                    enabled.load(Ordering::SeqCst) && current()
                });
                if !current() {
                    continue;
                }
                sink.translation(&event);
                if job.is_final && event.status == TranslationStatusKind::Failed {
                    if let Some(sessions) = &sessions {
                        sessions.mark_unsaved();
                    }
                }
                if job.is_final && event.status == TranslationStatusKind::Completed {
                    if let (Some(sessions), Some(text)) =
                        (sessions.as_ref(), event.translated_text.as_ref())
                    {
                        sessions.on_translated_segment(&event.session_id, &event.segment_id, text);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    backend.unload_all();
    loaded_models
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

fn process_control(
    control_rx: &Receiver<ControlMessage>,
    paths: &AppPaths,
    backend: &mut Box<dyn TranslationBackend>,
    loaded_models: &Arc<Mutex<HashSet<String>>>,
) {
    while let Ok(message) = control_rx.try_recv() {
        match message {
            ControlMessage::Unload { reply } => {
                backend.unload_all();
                loaded_models
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clear();
                let _ = reply.send(());
            }
            ControlMessage::Prepare { language, reply } => {
                let result = prepare_route_for_enable(paths, &language, backend);
                let _ = reply.send(result);
            }
        }
    }
}

fn prepare_route_for_enable(
    paths: &AppPaths,
    language: &str,
    backend: &mut Box<dyn TranslationBackend>,
) -> Result<(), AppError> {
    let Some(route) = route_for_language(language) else {
        return Err(AppError::new(
            "translation_language_unavailable",
            format!("Translation from {language} to Simplified Chinese is not available."),
        ));
    };
    if route.passthrough {
        return Ok(());
    }
    for stage in route.stages {
        let directory = paths.translation_models_dir.join(stage.model_id);
        backend
            .load_model(stage.model_id, &directory)
            .map_err(|error| {
                AppError::new(
                    "translation_model_initialize_failed",
                    format!(
                        "Failed to initialize translation model {}: {}",
                        stage.model_id, error.message
                    ),
                )
            })?;
    }
    Ok(())
}

fn preload_route(paths: &AppPaths, language: &str, backend: &mut Box<dyn TranslationBackend>) {
    let Some(route) = route_for_language(language) else {
        return;
    };
    for stage in route.stages {
        let directory = paths.translation_models_dir.join(stage.model_id);
        let _ = backend.load_model(stage.model_id, &directory);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn build_event(
    job: &TranslationJob,
    route: &str,
    status: TranslationStatusKind,
    translated_text: Option<String>,
    passthrough: bool,
    error: Option<&AppError>,
    duration_ms: u64,
) -> TranslationEvent {
    TranslationEvent {
        session_id: job.session_id.clone(),
        segment_id: job.segment_id.clone(),
        revision_id: job.revision_id,
        is_final: job.is_final,
        segment_index: job.segment_index,
        source_language: job.source_language.clone(),
        target_language: TRANSLATION_TARGET_LANGUAGE.to_string(),
        original_text: job.text.clone(),
        translated_text,
        status,
        passthrough,
        route: route.to_string(),
        error: error.map(TranslationErrorInfo::from),
        duration_ms,
        emitted_at_ms: now_ms(),
    }
}

fn translate_job(
    paths: &AppPaths,
    job: &TranslationJob,
    backend: &mut Box<dyn TranslationBackend>,
    active: impl Fn() -> bool,
) -> TranslationEvent {
    let started = Instant::now();
    let Some(route): Option<&RouteSpec> = route_for_language(&job.source_language) else {
        let error = AppError::new(
            "translation_language_unavailable",
            format!(
                "Translation from {} to Simplified Chinese is not available.",
                job.source_language
            ),
        );
        return build_event(
            job,
            "unavailable",
            TranslationStatusKind::Failed,
            None,
            false,
            Some(&error),
            started.elapsed().as_millis() as u64,
        );
    };
    if route.passthrough {
        return build_event(
            job,
            route.label,
            TranslationStatusKind::Completed,
            Some(job.text.clone()),
            true,
            None,
            started.elapsed().as_millis() as u64,
        );
    }
    let mut current = job.text.clone();
    for stage in route.stages {
        let directory = paths.translation_models_dir.join(stage.model_id);
        if let Err(error) = backend.load_model(stage.model_id, &directory) {
            return build_event(
                job,
                route.label,
                TranslationStatusKind::Failed,
                None,
                false,
                Some(&error),
                started.elapsed().as_millis() as u64,
            );
        }
        let normalized = normalize_source_text(&current, stage.normalization_language);
        if normalized.trim().is_empty() {
            let error = AppError::new(
                "translation_empty_input",
                "The transcript segment is empty after text normalization.",
            );
            return build_event(
                job,
                route.label,
                TranslationStatusKind::Failed,
                None,
                false,
                Some(&error),
                started.elapsed().as_millis() as u64,
            );
        }
        if !active() {
            return build_event(
                job,
                route.label,
                TranslationStatusKind::Skipped,
                None,
                false,
                None,
                0,
            );
        }
        match backend.translate(stage.model_id, &normalized) {
            Ok(output) if !output.trim().is_empty() => {
                current = output.trim().to_string();
            }
            Ok(_) => {
                let error = AppError::new(
                    "translation_empty_output",
                    "The translation model returned an empty result.",
                );
                return build_event(
                    job,
                    route.label,
                    TranslationStatusKind::Failed,
                    None,
                    false,
                    Some(&error),
                    started.elapsed().as_millis() as u64,
                );
            }
            Err(error) => {
                return build_event(
                    job,
                    route.label,
                    TranslationStatusKind::Failed,
                    None,
                    false,
                    Some(&error),
                    started.elapsed().as_millis() as u64,
                );
            }
        }
    }
    build_event(
        job,
        route.label,
        TranslationStatusKind::Completed,
        Some(current),
        false,
        None,
        started.elapsed().as_millis() as u64,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{RecordingEventSink, SharedEventSink};
    use std::sync::Condvar;

    #[derive(Default)]
    struct FakeState {
        loaded_calls: Mutex<Vec<String>>,
        translates: Mutex<Vec<(String, String)>>,
        fail_load: Mutex<HashSet<String>>,
        fail_translate: Mutex<HashSet<String>>,
        block_input: Mutex<Option<String>>,
        block_entered: Condvar,
        block_release: Condvar,
        blocked: Mutex<bool>,
    }

    struct FakeBackend {
        state: Arc<FakeState>,
        loaded_models: Arc<Mutex<HashSet<String>>>,
        loaded: HashSet<String>,
    }

    impl TranslationBackend for FakeBackend {
        fn load_model(&mut self, model_id: &str, _model_dir: &Path) -> Result<(), AppError> {
            if self.loaded.contains(model_id) {
                return Ok(());
            }
            self.state
                .loaded_calls
                .lock()
                .unwrap()
                .push(model_id.to_string());
            if self.state.fail_load.lock().unwrap().contains(model_id) {
                return Err(AppError::new(
                    "translation_model_load_failed",
                    format!("injected load failure for {model_id}"),
                ));
            }
            self.loaded.insert(model_id.to_string());
            self.loaded_models
                .lock()
                .unwrap()
                .insert(model_id.to_string());
            Ok(())
        }

        fn translate(&mut self, model_id: &str, input: &str) -> Result<String, AppError> {
            {
                let block_target = self.state.block_input.lock().unwrap().clone();
                if block_target.as_deref() == Some(input) {
                    *self.state.blocked.lock().unwrap() = true;
                    self.state.block_entered.notify_all();
                    let mut blocked = self.state.blocked.lock().unwrap();
                    while *blocked {
                        blocked = self.state.block_release.wait(blocked).unwrap();
                    }
                }
            }
            self.state
                .translates
                .lock()
                .unwrap()
                .push((model_id.to_string(), input.to_string()));
            if let Some(input) = input.strip_prefix("FAIL:") {
                return Err(AppError::new(
                    "translation_failed",
                    format!("injected translation failure for {input}"),
                ));
            }
            if self.state.fail_translate.lock().unwrap().contains(model_id) {
                return Err(AppError::new(
                    "translation_failed",
                    format!("injected translate failure for {model_id}"),
                ));
            }
            if self.loaded.contains(model_id) {
                // Deterministic fake output that identifies the stage.
                Ok(format!("[{model_id}] {input}"))
            } else {
                Err(AppError::new(
                    "translation_model_not_loaded",
                    "fake backend received translation before loading a model",
                ))
            }
        }

        fn unload_all(&mut self) {
            self.loaded.clear();
            self.loaded_models.lock().unwrap().clear();
        }
    }

    struct Harness {
        _tmp: tempfile::TempDir,
        paths: AppPaths,
        sink: Arc<RecordingEventSink>,
        state: Arc<FakeState>,
        manager: TranslationManager,
    }

    fn create_harness(initial_enabled: bool, language: &str, capacity: usize) -> Harness {
        let tmp = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_dirs(tmp.path().join("config"), tmp.path().join("data"));
        paths.ensure_directories().expect("dirs");
        let sink = Arc::new(RecordingEventSink::new());
        let shared_sink: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
        let state = Arc::new(FakeState::default());
        let loaded_for_manager = Arc::new(Mutex::new(HashSet::new()));
        let loaded_for_factory = Arc::clone(&loaded_for_manager);
        let state_for_factory = Arc::clone(&state);
        let factory: BackendFactory = Box::new(move || {
            Box::new(FakeBackend {
                state: state_for_factory,
                loaded_models: loaded_for_factory,
                loaded: HashSet::new(),
            }) as Box<dyn TranslationBackend>
        });
        let manager = TranslationManager::new_with_factory(
            paths.clone(),
            shared_sink,
            None,
            initial_enabled,
            language,
            capacity,
            Arc::clone(&loaded_for_manager),
            factory,
        );
        Harness {
            _tmp: tmp,
            paths,
            sink,
            state,
            manager,
        }
    }

    fn final_event(
        session: &str,
        segment_id: &str,
        index: u32,
        language: &str,
        text: &str,
    ) -> TranscriptEvent {
        TranscriptEvent {
            seq: index as u64 + 1,
            session_id: session.to_string(),
            stream_id: "stream".to_string(),
            segment_id: segment_id.to_string(),
            segment_index: index,
            revision: 2,
            is_final: true,
            text: text.to_string(),
            start_ms: index as u64 * 1000,
            end_ms: index as u64 * 1000 + 800,
            words: None,
            confidence: None,
            engine: "nemo-speech".to_string(),
            model_id: "nemotron".to_string(),
            recognition_language: Some(language.to_string()),
            source: "native".to_string(),
            emitted_at_ms: 1_700_000_000_000 + index as u64,
        }
    }

    fn wait_for_events(
        sink: &Arc<RecordingEventSink>,
        expected: usize,
        timeout: Duration,
    ) -> Vec<TranslationEvent> {
        let deadline = Instant::now() + timeout;
        loop {
            let events = sink.translation_events.lock().unwrap().clone();
            if events.len() >= expected || Instant::now() >= deadline {
                return events;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn direct_pivot_and_chinese_passthrough_preserve_segment_ids_and_order() {
        let harness = create_harness(true, "en", TRANSLATION_QUEUE_CAPACITY);
        harness.manager.submit(&final_event(
            "s1",
            "seg-en",
            0,
            "en",
            "The development of AI.",
        ));
        harness
            .manager
            .submit(&final_event("s1", "seg-ja", 1, "ja", "今夜買い物"));
        harness.manager.submit(&final_event(
            "s1",
            "seg-zh",
            2,
            "zh-CN",
            "人工智能正在改变科学研究。",
        ));
        let events = wait_for_events(&harness.sink, 3, Duration::from_secs(3));
        assert_eq!(events.len(), 3);
        let ids: Vec<_> = events.iter().map(|e| e.segment_id.as_str()).collect();
        assert_eq!(ids, vec!["seg-en", "seg-ja", "seg-zh"]);

        // en route: direct en→zh model.
        assert_eq!(events[0].status, TranslationStatusKind::Completed);
        assert_eq!(events[0].route, "en→zh");
        assert_eq!(
            events[0].translated_text.as_deref(),
            Some("[opus-mt-en-zh] The development of AI.")
        );
        assert_eq!(events[0].original_text, "The development of AI.");

        // ja route: two stages in order, second stage feeds the first output.
        assert_eq!(events[1].status, TranslationStatusKind::Completed);
        assert_eq!(events[1].route, "ja→en→zh");
        assert_eq!(
            events[1].translated_text.as_deref(),
            Some("[opus-mt-en-zh] [opus-mt-ja-en] 今夜買い物")
        );

        // Chinese passthrough: unchanged, no model invocation.
        assert_eq!(events[2].status, TranslationStatusKind::Completed);
        assert!(events[2].passthrough);
        assert_eq!(
            events[2].translated_text.as_deref(),
            Some("人工智能正在改变科学研究。")
        );
        let translates = harness.state.translates.lock().unwrap().clone();
        assert_eq!(translates.len(), 3, "en 1 + ja 2 stages; zh none");
        assert_eq!(translates[0].0, "opus-mt-en-zh");
        assert_eq!(translates[1].0, "opus-mt-ja-en");
        assert_eq!(translates[2].0, "opus-mt-en-zh");

        // Models loaded are reused for both en and ja routes (shared en-zh once).
        let loads = harness.state.loaded_calls.lock().unwrap().clone();
        assert_eq!(
            loads
                .iter()
                .filter(|id| id.as_str() == "opus-mt-en-zh")
                .count(),
            1,
            "shared en-zh model must be loaded once: {loads:?}"
        );
        assert_eq!(
            loads
                .iter()
                .filter(|id| id.as_str() == "opus-mt-ja-en")
                .count(),
            1
        );
        assert!(harness
            .manager
            .loaded_models()
            .contains(&"opus-mt-en-zh".to_string()));
        assert!(harness
            .manager
            .loaded_models()
            .contains(&"opus-mt-ja-en".to_string()));
        harness.manager.shutdown();
        assert!(harness.manager.loaded_models().is_empty());
    }

    #[test]
    fn all_supported_routes_and_korean_unavailability() {
        let harness = create_harness(true, "en", 32);
        let cases = [
            ("de", "Hallo Welt"),
            ("es", "Hola mundo"),
            ("pt", "Olá mundo"),
            ("fr", "Bonjour le monde"),
        ];
        for (index, (lang, text)) in cases.iter().enumerate() {
            harness.manager.submit(&final_event(
                "s-routes",
                &format!("seg-{lang}"),
                index as u32,
                lang,
                text,
            ));
        }
        let events = wait_for_events(&harness.sink, cases.len(), Duration::from_secs(3));
        assert_eq!(events.len(), cases.len());
        let by_id: HashMap<_, _> = events
            .iter()
            .map(|event| (event.segment_id.as_str(), event))
            .collect();
        assert_eq!(by_id["seg-de"].route, "de→zh");
        assert_eq!(
            by_id["seg-de"].translated_text.as_deref(),
            Some("[opus-mt-de-ZH] Hallo Welt")
        );
        assert_eq!(by_id["seg-es"].route, "es→zh");
        assert_eq!(
            by_id["seg-es"].translated_text.as_deref(),
            Some("[opus-tatoeba-es-zh] Hola mundo")
        );
        assert_eq!(by_id["seg-pt"].route, "pt→en→zh");
        assert_eq!(
            by_id["seg-pt"].translated_text.as_deref(),
            Some("[opus-mt-en-zh] [opus-mt-ROMANCE-en] Olá mundo")
        );
        assert_eq!(by_id["seg-fr"].route, "fr→en→zh");
        assert_eq!(
            by_id["seg-fr"].translated_text.as_deref(),
            Some("[opus-mt-en-zh] [opus-mt-fr-en] Bonjour le monde")
        );
        // de/es use beam 4 in the native spec; model ids are cached once.
        let loads = harness.state.loaded_calls.lock().unwrap().clone();
        for id in [
            "opus-mt-de-ZH",
            "opus-tatoeba-es-zh",
            "opus-mt-ROMANCE-en",
            "opus-mt-fr-en",
            "opus-mt-en-zh",
        ] {
            assert!(loads.iter().any(|loaded| loaded == id), "{id}: {loads:?}");
        }

        // Korean has no route; a job that somehow arrives reports an error and
        // the worker remains available for subsequent supported work.
        harness
            .manager
            .submit(&final_event("s-routes", "seg-ko", 90, "ko", "안녕하세요"));
        harness.manager.submit(&final_event(
            "s-routes",
            "seg-after",
            91,
            "en",
            "Still working",
        ));
        let events = wait_for_events(&harness.sink, cases.len() + 2, Duration::from_secs(3));
        let ko = events
            .iter()
            .find(|event| event.segment_id == "seg-ko")
            .expect("ko event");
        assert_eq!(ko.status, TranslationStatusKind::Failed);
        assert_eq!(
            ko.error.as_ref().map(|error| error.code.as_str()),
            Some("translation_language_unavailable")
        );
        let after = events
            .iter()
            .find(|event| event.segment_id == "seg-after")
            .expect("after event");
        assert_eq!(after.status, TranslationStatusKind::Completed);
        harness.manager.shutdown();
    }

    #[test]
    fn duplicate_requests_are_ignored_and_queue_is_fifo() {
        let harness = create_harness(true, "en", TRANSLATION_QUEUE_CAPACITY);
        let first = final_event("s1", "seg-0", 0, "en", "zero");
        harness.manager.submit(&first);
        harness.manager.submit(&first);
        for index in 1..6u32 {
            harness.manager.submit(&final_event(
                "s1",
                &format!("seg-{index}"),
                index,
                "en",
                &format!("text {index}"),
            ));
        }
        harness.manager.submit(&first);
        let events = wait_for_events(&harness.sink, 6, Duration::from_secs(3));
        assert_eq!(events.len(), 6);
        let ids: Vec<_> = events
            .iter()
            .map(|event| event.segment_id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec!["seg-0", "seg-1", "seg-2", "seg-3", "seg-4", "seg-5"]
        );
        let calls = harness.state.translates.lock().unwrap().clone();
        assert_eq!(calls.len(), 6);
        harness.manager.shutdown();
    }

    #[test]
    fn incremental_updates() {
        let h = create_harness(true, "fr", 2);
        let mut p = final_event("s", "a", 0, "fr", "bonjour");
        p.is_final = false;
        let start = Instant::now();
        h.manager.submit(&p);
        let events = wait_for_events(&h.sink, 1, Duration::from_secs(3));
        eprintln!("first partial {:?}", start.elapsed());
        assert!(start.elapsed() >= Duration::from_millis(300));
        assert!(!events[0].is_final);
        assert_eq!(events[0].status, TranslationStatusKind::Completed);
        p.revision += 1;
        h.manager.submit(&p);
        assert!(!h.manager.live.lock().unwrap().as_ref().unwrap().pending);
        assert_eq!(h.sink.translation_events.lock().unwrap().len(), 1);
        for i in 4..1000 {
            p.revision = i;
            p.text = format!("bonjour {i}");
            h.manager.submit(&p);
        }
        let events = wait_for_events(&h.sink, 2, Duration::from_secs(3));
        assert_eq!(events.last().unwrap().revision_id, 999);
        p.revision += 1;
        p.text = "fin".into();
        h.manager.submit(&p);
        p.is_final = true;
        let start = Instant::now();
        h.manager.submit(&p);
        let events = wait_for_events(&h.sink, 3, Duration::from_secs(3));
        eprintln!("final {:?}", start.elapsed());
        assert!(events[2].is_final);
        p.is_final = false;
        p.revision += 1;
        h.manager.submit(&p);
        assert!(h.manager.live.lock().unwrap().is_none());
    }

    #[test]
    fn watermark_is_bounded_and_rejects_late_partials_after_reenable() {
        let h = create_harness(false, "en", 4);
        for i in 0..1000 {
            h.manager
                .submit(&final_event(&format!("s{i}"), "a", i, "en", "done"));
        }
        assert_eq!(h.manager.final_indices.lock().unwrap().len(), 32);
        h.manager.configure(true, "en");
        let mut p = final_event("s999", "a", 999, "en", "late");
        p.is_final = false;
        h.manager.submit(&p);
        assert!(h.manager.live.lock().unwrap().is_none());
    }

    #[test]
    fn flush_cancels_partial_and_waits_for_finals() {
        let h = create_harness(true, "en", 8);
        let mut p = final_event("s", "a", 0, "en", "pending");
        p.is_final = false;
        h.manager.submit(&p);
        for i in 1..=3 {
            h.manager
                .submit(&final_event("s", &i.to_string(), i, "en", "done"));
        }
        h.manager.flush(Duration::from_secs(3)).unwrap();
        assert_eq!(h.sink.translation_events.lock().unwrap().len(), 3);
        assert!(h.manager.live.lock().unwrap().is_none());
    }

    #[test]
    fn stale_in_flight_partial_is_discarded() {
        let harness = create_harness(true, "en", TRANSLATION_QUEUE_CAPACITY);
        *harness.state.block_input.lock().unwrap() = Some("block".to_string());
        let mut p = final_event("s", "a", 0, "en", "block");
        p.is_final = false;
        harness.manager.submit(&p);
        // Wait until the first job is actively running on the worker.
        {
            let mut blocked = harness.state.blocked.lock().unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            while !*blocked {
                let remaining = deadline.saturating_duration_since(Instant::now());
                assert!(!remaining.is_zero(), "worker did not enter blocked job");
                let (guard, _) = harness
                    .state
                    .block_release
                    .wait_timeout(blocked, Duration::from_millis(50))
                    .unwrap();
                blocked = guard;
            }
        }

        p.revision += 1;
        p.text = "updated".into();
        harness.manager.submit(&p);
        *harness.state.blocked.lock().unwrap() = false;
        harness.state.block_release.notify_all();
        let events = wait_for_events(&harness.sink, 1, Duration::from_secs(3));
        assert_eq!(events[0].original_text, "updated");
    }

    #[test]
    fn disabled_translation_stops_new_submissions_and_cancels_queued_jobs_safely() {
        let harness = create_harness(true, "en", TRANSLATION_QUEUE_CAPACITY);
        *harness.state.block_input.lock().unwrap() = Some("block".to_string());
        harness
            .manager
            .submit(&final_event("s1", "seg-block", 0, "en", "block"));
        // Wait until the first job is actively running on the worker.
        {
            let mut blocked = harness.state.blocked.lock().unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            while !*blocked {
                let remaining = deadline.saturating_duration_since(Instant::now());
                assert!(!remaining.is_zero(), "worker did not enter blocked job");
                let (guard, _) = harness
                    .state
                    .block_release
                    .wait_timeout(blocked, Duration::from_millis(50))
                    .unwrap();
                blocked = guard;
            }
        }
        harness
            .manager
            .submit(&final_event("s1", "seg-queued", 1, "en", "queued"));
        harness.manager.configure(false, "en");
        // New submissions are not accepted while disabled.
        harness
            .manager
            .submit(&final_event("s1", "seg-disabled", 2, "en", "ignored"));
        // Release the in-flight job; it completes safely. The queued job sees
        // disabled and is skipped without invoking the backend.
        *harness.state.blocked.lock().unwrap() = false;
        harness.state.block_release.notify_all();
        let events = wait_for_events(&harness.sink, 2, Duration::from_secs(3));
        assert_eq!(events.len(), 2, "disabled submission must not be queued");
        assert_eq!(events[0].segment_id, "seg-block");
        assert_eq!(events[0].status, TranslationStatusKind::Completed);
        assert_eq!(events[1].segment_id, "seg-queued");
        assert_eq!(events[1].status, TranslationStatusKind::Skipped);
        assert!(events
            .iter()
            .all(|event| event.segment_id != "seg-disabled"));
        let calls = harness.state.translates.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        // Re-enabling resumes using the cached model.
        harness.manager.configure(true, "en");
        harness
            .manager
            .submit(&final_event("s1", "seg-resumed", 3, "en", "resumed"));
        let events = wait_for_events(&harness.sink, 3, Duration::from_secs(3));
        assert_eq!(events.len(), 3);
        assert_eq!(events[2].segment_id, "seg-resumed");
        assert_eq!(events[2].status, TranslationStatusKind::Completed);
        harness.manager.shutdown();
    }

    #[test]
    fn bounded_queue_never_blocks_submitter_and_reports_queue_full() {
        let harness = create_harness(true, "en", 1);
        // Let the initial preload command drain before filling the single slot.
        thread::sleep(Duration::from_millis(150));
        *harness.state.block_input.lock().unwrap() = Some("block".to_string());
        harness
            .manager
            .submit(&final_event("s1", "seg-running", 0, "en", "block"));
        {
            let mut blocked = harness.state.blocked.lock().unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            while !*blocked {
                let remaining = deadline.saturating_duration_since(Instant::now());
                assert!(!remaining.is_zero(), "worker did not start first job");
                let (guard, _) = harness
                    .state
                    .block_release
                    .wait_timeout(blocked, Duration::from_millis(50))
                    .unwrap();
                blocked = guard;
            }
        }
        // One queue slot is available.
        harness
            .manager
            .submit(&final_event("s1", "seg-queued", 1, "en", "queued"));
        let timed_out = harness.manager.flush(Duration::from_millis(20)).is_err();
        let start = Instant::now();
        harness
            .manager
            .submit(&final_event("s1", "seg-overflow", 2, "en", "overflow"));
        assert!(
            start.elapsed() < Duration::from_millis(200),
            "submission must never block on the translation queue"
        );
        assert!(timed_out);
        // The overflow segment produced an immediate error event while the
        // worker was still blocked.
        let events = wait_for_events(&harness.sink, 1, Duration::from_secs(1));
        assert!(events.iter().any(|event| event.segment_id == "seg-overflow"
            && event.error.as_ref().map(|e| e.code.as_str()) == Some("translation_queue_full")));
        *harness.state.blocked.lock().unwrap() = false;
        harness.state.block_release.notify_all();
        harness.manager.flush(Duration::from_secs(3)).unwrap();
        assert_eq!(harness.sink.translation_events.lock().unwrap().len(), 3);
        harness.manager.shutdown();
    }

    #[test]
    fn translation_failures_do_not_stop_the_worker_or_affect_subsequent_segments() {
        let harness = create_harness(true, "en", 32);
        // Model load failure.
        harness
            .state
            .fail_load
            .lock()
            .unwrap()
            .insert("opus-mt-de-ZH".to_string());
        harness
            .manager
            .submit(&final_event("s1", "seg-de-fail", 0, "de", "Hallo"));
        // Translation failure.
        harness
            .manager
            .submit(&final_event("s1", "seg-fail", 1, "en", "FAIL:boom"));
        // Following supported segment still succeeds and keeps model loaded.
        harness
            .manager
            .submit(&final_event("s1", "seg-ok", 2, "en", "Hello"));
        let events = wait_for_events(&harness.sink, 3, Duration::from_secs(3));
        assert_eq!(events.len(), 3);
        let by_id: HashMap<_, _> = events
            .iter()
            .map(|event| (event.segment_id.as_str(), event))
            .collect();
        assert_eq!(by_id["seg-de-fail"].status, TranslationStatusKind::Failed);
        assert_eq!(
            by_id["seg-de-fail"].error.as_ref().map(|e| e.code.as_str()),
            Some("translation_model_load_failed")
        );
        assert_eq!(by_id["seg-fail"].status, TranslationStatusKind::Failed);
        assert_eq!(by_id["seg-ok"].status, TranslationStatusKind::Completed);
        assert_eq!(
            by_id["seg-ok"].translated_text.as_deref(),
            Some("[opus-mt-en-zh] Hello")
        );
        // Fix the German model; no reload of en-zh needed for subsequent en jobs.
        harness.state.fail_load.lock().unwrap().clear();
        harness
            .manager
            .submit(&final_event("s1", "seg-de-ok", 3, "de", "Hallo"));
        let events = wait_for_events(&harness.sink, 4, Duration::from_secs(3));
        assert_eq!(events[3].status, TranslationStatusKind::Completed);
        let loads = harness.state.loaded_calls.lock().unwrap().clone();
        assert_eq!(
            loads
                .iter()
                .filter(|id| id.as_str() == "opus-mt-en-zh")
                .count(),
            1
        );
        harness.manager.shutdown();
    }

    #[test]
    fn route_status_reports_missing_corrupt_passthrough_and_korean() {
        let harness = create_harness(false, "en", 8);
        let zh = harness.manager.route_status("zh-CN", true);
        assert!(zh.route_supported);
        assert!(zh.passthrough);
        assert!(zh.available);
        assert!(zh.required_models.is_empty());

        let ko = harness.manager.route_status("ko", true);
        assert!(!ko.route_supported);
        assert!(!ko.available);
        assert_eq!(
            ko.last_error.as_ref().map(|e| e.code.as_str()),
            Some("translation_language_unavailable")
        );

        let en_missing = harness.manager.route_status("en", false);
        assert!(en_missing.route_supported);
        assert!(!en_missing.available);
        assert_eq!(en_missing.required_models, vec!["opus-mt-en-zh"]);
        assert_eq!(en_missing.missing_models, vec!["opus-mt-en-zh"]);

        // Pivot routes list both required models; shared en-zh is required once.
        let ja_missing = harness.manager.route_status("ja", false);
        assert_eq!(
            ja_missing.required_models,
            vec!["opus-mt-ja-en", "opus-mt-en-zh"]
        );
        assert_eq!(ja_missing.missing_models.len(), 2);
        assert!(harness.manager.validate_route_ready("en").is_err());
        assert!(harness.manager.validate_route_ready("zh-CN").is_ok());
        assert!(harness.manager.validate_route_ready("ko").is_err());

        // Corrupt (wrong-size) model directory is rejected without invoking native code.
        let descriptor = translation_descriptor("opus-mt-en-zh").unwrap();
        let dir = harness
            .paths
            .translation_models_dir
            .join(&descriptor.filename);
        fs::create_dir_all(&dir).unwrap();
        for file in &descriptor.files {
            fs::write(dir.join(&file.filename), b"x").unwrap();
        }
        let en_corrupt = harness.manager.route_status("en", false);
        assert!(!en_corrupt.available);
        assert_eq!(en_corrupt.corrupt_models, vec!["opus-mt-en-zh"]);
        assert!(en_corrupt.missing_models.is_empty());
        // Source-only CI has no staged DLLs. Runtime errors take precedence
        // without suppressing the model corruption reported above.
        let runtime = native::locate_runtime(&harness.paths);
        let runtime_available = runtime.found && runtime.missing_dlls.is_empty();
        assert_eq!(en_corrupt.runtime_available, runtime_available);
        let expected_error = if runtime_available {
            "translation_models_corrupt"
        } else {
            "translation_runtime_unavailable"
        };
        assert_eq!(
            en_corrupt.last_error.as_ref().map(|e| e.code.as_str()),
            Some(expected_error)
        );
    }

    #[test]
    fn prepare_route_initializes_before_enable_and_reuses_loaded_models() {
        let harness = create_harness(false, "en", 16);
        assert!(!harness.manager.is_enabled());
        harness.manager.prepare_route("en").expect("prepare en");
        // Initialization does not enable translation by itself.
        assert!(!harness.manager.is_enabled());
        assert_eq!(
            harness.manager.loaded_models(),
            vec!["opus-mt-en-zh".to_string()]
        );
        let loads_after_prepare = harness.state.loaded_calls.lock().unwrap().clone();
        assert_eq!(
            loads_after_prepare
                .iter()
                .filter(|id| id.as_str() == "opus-mt-en-zh")
                .count(),
            1
        );

        harness.manager.configure(true, "en");
        harness
            .manager
            .submit(&final_event("s1", "seg-1", 0, "en", "Hello"));
        let events = wait_for_events(&harness.sink, 1, Duration::from_secs(3));
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].status, TranslationStatusKind::Completed);
        let loads_after_job = harness.state.loaded_calls.lock().unwrap().clone();
        assert_eq!(
            loads_after_job
                .iter()
                .filter(|id| id.as_str() == "opus-mt-en-zh")
                .count(),
            1,
            "prepare + first job must not reload the model: {loads_after_job:?}"
        );

        // Chinese passthrough requires no model; Korean cannot be prepared.
        harness
            .manager
            .prepare_route("zh-CN")
            .expect("zh passthrough");
        let ko_error = harness
            .manager
            .prepare_route("ko")
            .expect_err("ko unavailable");
        assert_eq!(ko_error.code, "translation_language_unavailable");

        // Load failure is reported to the caller before a toggle could enable.
        harness
            .state
            .fail_load
            .lock()
            .unwrap()
            .insert("opus-mt-de-ZH".to_string());
        let de_error = harness
            .manager
            .prepare_route("de")
            .expect_err("de init failure");
        assert_eq!(de_error.code, "translation_model_initialize_failed");
        assert!(de_error.message.contains("opus-mt-de-ZH"));
        harness.manager.shutdown();
    }
}

#[cfg(test)]
mod native_real_tests {
    use super::*;
    use crate::events::{RecordingEventSink, SharedEventSink};
    use crate::transcript::TranscriptEvent;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    fn real_model_root() -> Option<PathBuf> {
        let candidate = std::env::var_os("VOXEN_TRANSLATION_MODELS_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("LOCALAPPDATA")
                    .map(PathBuf::from)
                    .map(|local| local.join("VoxenTranslationModels"))
            })?;
        if candidate.join("opus-mt-en-zh").is_dir() {
            Some(candidate)
        } else {
            None
        }
    }

    fn real_paths(root: &Path) -> (tempfile::TempDir, AppPaths) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut paths = AppPaths::from_dirs(tmp.path().join("config"), tmp.path().join("data"));
        paths.ensure_directories().expect("dirs");
        paths.translation_models_dir = root.to_path_buf();
        (tmp, paths)
    }

    fn event(
        session: &str,
        segment_id: &str,
        index: u32,
        language: &str,
        text: &str,
    ) -> TranscriptEvent {
        TranscriptEvent {
            seq: index as u64 + 1,
            session_id: session.to_string(),
            stream_id: "stream".to_string(),
            segment_id: segment_id.to_string(),
            segment_index: index,
            revision: 2,
            is_final: true,
            text: text.to_string(),
            start_ms: index as u64 * 1000,
            end_ms: index as u64 * 1000 + 800,
            words: None,
            confidence: None,
            engine: "nemo-speech".to_string(),
            model_id: "nemotron".to_string(),
            recognition_language: Some(language.to_string()),
            source: "native".to_string(),
            emitted_at_ms: 1_700_000_000_000 + index as u64,
        }
    }

    fn wait_events(
        sink: &Arc<RecordingEventSink>,
        expected: usize,
        timeout: Duration,
    ) -> Vec<TranslationEvent> {
        let deadline = Instant::now() + timeout;
        loop {
            let events = sink.translation_events.lock().unwrap().clone();
            if events.len() >= expected || Instant::now() >= deadline {
                return events;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }

    fn has_cjk(text: &str) -> bool {
        text.chars()
            .any(|ch| ('\u{4E00}'..='\u{9FFF}').contains(&ch))
    }

    #[test]
    #[ignore = "requires the six installed OPUS-MT models and staged native translation runtime"]
    fn native_real_all_routes_chinese_passthrough_and_shutdown_release() {
        let Some(root) = real_model_root() else {
            panic!(
                "translation models not found; set VOXEN_TRANSLATION_MODELS_DIR or install models under %LOCALAPPDATA%\\VoxenTranslationModels"
            );
        };
        let (_tmp, paths) = real_paths(&root);
        let sink = Arc::new(RecordingEventSink::new());
        let shared: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
        let manager = TranslationManager::new(paths, shared, None, true, "en");
        let mut live = event(
            "live",
            "incremental",
            0,
            "en",
            "The development of artificial intelligence",
        );
        for (i, text) in [
            "The development of artificial intelligence",
            "The development of artificial intelligence is changing science",
            "The development of artificial intelligence is changing science.",
        ]
        .iter()
        .enumerate()
        {
            live.revision = i as u64 + 1;
            live.text = text.to_string();
            live.is_final = i == 2;
            let start = Instant::now();
            manager.submit(&live);
            let results = wait_events(&sink, i + 1, Duration::from_secs(30));
            let result = &results[i];
            eprintln!(
                "live revision {} elapsed {:?}, inference {} ms",
                live.revision,
                start.elapsed(),
                result.duration_ms
            );
            assert_eq!(result.revision_id, live.revision);
            assert_eq!(result.is_final, live.is_final);
            assert!(has_cjk(
                result.translated_text.as_deref().unwrap_or_default()
            ));
        }
        sink.translation_events.lock().unwrap().clear();
        let cases = [
            (
                "en",
                "The development of artificial intelligence is changing scientific research.",
            ),
            (
                "de",
                "Künstliche Intelligenz verändert die wissenschaftliche Forschung.",
            ),
            (
                "es",
                "La inteligencia artificial está cambiando la investigación científica.",
            ),
            ("ja", "今夜帰りにパンと牛乳を買ってきてくれる？"),
            (
                "pt",
                "A inteligência artificial está mudando a pesquisa científica.",
            ),
            (
                "fr",
                "L'intelligence artificielle transforme la recherche scientifique.",
            ),
        ];
        for (index, (lang, text)) in cases.iter().enumerate() {
            manager.submit(&event(
                "real",
                &format!("seg-{lang}"),
                index as u32,
                lang,
                text,
            ));
        }
        let zh_output = "人工智能正在改变科学研究。";
        manager.submit(&event("real", "seg-zh", 10, "zh-CN", zh_output));
        manager.submit(&event("real", "seg-ko", 11, "ko", "안녕하세요."));
        let events = wait_events(&sink, 8, Duration::from_secs(60));
        assert_eq!(events.len(), 8, "events={events:?}");
        for (lang, text) in cases {
            let event = events
                .iter()
                .find(|event| event.segment_id == format!("seg-{lang}"))
                .unwrap_or_else(|| panic!("missing event for {lang}"));
            assert_eq!(
                event.status,
                TranslationStatusKind::Completed,
                "{} failed: {:?}",
                event.segment_id,
                event.error
            );
            let translated = event.translated_text.as_deref().unwrap_or("");
            assert!(!translated.trim().is_empty(), "{}", event.segment_id);
            assert!(
                has_cjk(translated),
                "{} output is not Chinese: {translated}",
                event.segment_id
            );
            assert_eq!(event.original_text, text, "{lang}");
        }
        let by_id: HashMap<_, _> = events
            .iter()
            .map(|event| (event.segment_id.as_str(), event))
            .collect();
        let zh = by_id["seg-zh"];
        assert_eq!(zh.status, TranslationStatusKind::Completed);
        assert!(zh.passthrough);
        assert_eq!(zh.translated_text.as_deref(), Some(zh_output));
        let ko = by_id["seg-ko"];
        assert_eq!(ko.status, TranslationStatusKind::Failed);
        assert_eq!(
            ko.error.as_ref().map(|e| e.code.as_str()),
            Some("translation_language_unavailable")
        );
        let loaded = manager.loaded_models();
        for model in [
            "opus-mt-en-zh",
            "opus-mt-de-ZH",
            "opus-tatoeba-es-zh",
            "opus-mt-ja-en",
            "opus-mt-ROMANCE-en",
            "opus-mt-fr-en",
        ] {
            assert!(
                loaded.iter().any(|id| id == model),
                "{model} not loaded: {loaded:?}"
            );
        }
        manager.shutdown();
        assert!(manager.loaded_models().is_empty());
    }

    #[test]
    #[ignore = "requires the six installed OPUS-MT models and staged native translation runtime"]
    fn native_real_route_status_verifies_all_supported_routes() {
        let Some(root) = real_model_root() else {
            panic!("translation models not found");
        };
        let (_tmp, paths) = real_paths(&root);
        let sink = Arc::new(RecordingEventSink::new());
        let shared: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
        let manager = TranslationManager::new(paths, shared, None, false, "en");
        for lang in ["en", "de", "es", "ja", "pt", "fr", "zh-CN"] {
            let status = manager.route_status(lang, false);
            assert!(status.route_supported, "{lang}");
            assert!(status.available, "{lang}: {:?}", status.last_error);
            assert!(status.missing_models.is_empty(), "{lang}");
            assert!(status.corrupt_models.is_empty(), "{lang}");
            if lang == "zh-CN" {
                assert!(status.passthrough);
                assert!(status.required_models.is_empty());
            } else {
                assert!(status.runtime_available);
                assert!(status.runtime_version.is_some());
                assert!(manager.validate_route_ready(lang).is_ok(), "{lang}");
            }
        }
        let ko = manager.route_status("ko", false);
        assert!(!ko.route_supported);
        assert!(!ko.available);
        assert!(manager.validate_route_ready("ko").is_err());
        manager.shutdown();
    }

    #[test]
    #[ignore = "requires staged native translation runtime; copies one installed model to a temp directory"]
    fn native_real_corrupt_model_is_rejected_without_touching_installed_model() {
        let Some(root) = real_model_root() else {
            panic!("translation models not found");
        };
        let (_tmp, mut paths) = real_paths(&root);
        let temp_root = tempfile::tempdir().expect("temp models");
        let source = root.join("opus-mt-en-zh");
        let target = temp_root.path().join("opus-mt-en-zh");
        std::fs::create_dir_all(&target).unwrap();
        for entry in std::fs::read_dir(&source).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_file() {
                std::fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
            }
        }
        // Same-size corruption is caught by the full SHA-256 verification.
        let config_path = target.join("config.json");
        let mut bytes = std::fs::read(&config_path).unwrap();
        if let Some(first) = bytes.first_mut() {
            *first = if *first == b'{' { b'[' } else { b'{' };
        }
        std::fs::write(&config_path, bytes).unwrap();
        paths.translation_models_dir = temp_root.path().to_path_buf();
        let sink = Arc::new(RecordingEventSink::new());
        let shared: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
        let manager = TranslationManager::new(paths, shared, None, false, "en");
        let status = manager.route_status("en", false);
        assert!(!status.available);
        assert_eq!(status.corrupt_models, vec!["opus-mt-en-zh"]);
        assert!(status.missing_models.is_empty());
        assert_eq!(
            status.last_error.as_ref().map(|e| e.code.as_str()),
            Some("translation_models_corrupt")
        );
        // The original installed model directory remains untouched and valid.
        let original = root.join("opus-mt-en-zh").join("config.json");
        assert_eq!(std::fs::read(&original).unwrap().first(), Some(&b'{'));
        manager.shutdown();
    }
}
