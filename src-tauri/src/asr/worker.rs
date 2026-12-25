use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::oneshot;

use crate::asr::nemo::{NemoRecognizer, NemoResult, NemoRuntime};
use crate::asr::runtime::{locate_runtime, verify_runtime_files};
use crate::asr::types::{AsrErrorInfo, AsrMetrics, AsrState, AsrStatus, LiveAsrMetrics};
use crate::error::AppError;
use crate::events::SharedEventSink;
use crate::models::model_supports_inference;
use crate::models::verify::verify_model_file;
#[cfg(test)]
use crate::models::PRIMARY_MODEL_ID;
use crate::paths::AppPaths;
use crate::platform::{gpu_memory_used_mb, process_rss_mb};
use crate::settings::BackendPreference;
use crate::transcript::{TranscriptSession, TranscriptWord};

pub const CHUNK_MS: u64 = 160;

#[derive(Debug, Clone)]
pub struct ModelLoadSpec {
    pub model_id: String,
    pub path: PathBuf,
    pub expected_size: u64,
    pub expected_sha256: String,
    pub filename: String,
}

// Keep native library loading on the ASR thread. Only the file digest runs
// concurrently, under the same cross-edition lease used by the recognizer.
fn prepare_model<T>(
    spec: &ModelLoadSpec,
    load_runtime: impl FnOnce() -> Result<T, AppError>,
) -> Result<(T, std::fs::File, u64), AppError> {
    let lease = crate::models::lease::acquire(&spec.path, false)?;
    let verify = || {
        let started = Instant::now();
        let verification = verify_model_file(&spec.path, spec.expected_size, &spec.expected_sha256);
        (verification, started.elapsed().as_millis() as u64)
    };
    thread::scope(|scope| {
        let verifier = thread::Builder::new()
            .name("voxen-model-verify".into())
            .spawn_scoped(scope, verify);
        let runtime = load_runtime();
        let (verification, elapsed) = match verifier {
            Ok(handle) => handle
                .join()
                .map_err(|_| AppError::internal("Model verification thread failed"))?,
            Err(_) => verify(),
        };
        let runtime = runtime?;
        if !verification.valid {
            return Err(AppError::new(
                "model_corrupt",
                format!(
                    "{} Recovery: verify or remove the model on the Live page and download it again.",
                    verification.message
                ),
            ));
        }
        Ok((runtime, lease, elapsed))
    })
}

#[derive(Debug)]
pub struct WavJob {
    pub session_id: String,
    pub stream_id: String,
    pub wav_path: String,
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub model: ModelLoadSpec,
    pub recognition_language: String,
    pub backend: BackendPreference,
    pub device_index: u32,
    pub realtime_paced: bool,
    pub cancel: Arc<AtomicBool>,
}

/// Messages sent from the audio processing thread to the ASR worker for a live
/// capture session. The channel is bounded and may apply backpressure; the
/// capture thread itself never blocks on the ASR worker.
#[derive(Debug)]
pub enum LiveAudioInput {
    UtteranceStart {
        utterance_index: u64,
        start_sample: u64,
        start_ms: u64,
        /// Unix epoch ms of the first speech-above-threshold frame (excludes pre-roll).
        speech_onset_wall_ms: u64,
        samples: Vec<f32>,
    },
    Samples {
        utterance_index: u64,
        samples: Vec<f32>,
    },
    UtteranceEnd {
        utterance_index: u64,
        end_ms: u64,
        reason: String,
    },
    Finish,
}

/// Shared failure flag so the audio pipeline can stop capture when ASR fails.
#[derive(Default)]
pub struct LiveAsrControl {
    failure: Mutex<Option<AppError>>,
}

impl LiveAsrControl {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_failure(&self, error: AppError) {
        let mut guard = self.failure.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(error);
        }
    }

    pub fn failure(&self) -> Option<AppError> {
        self.failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

pub struct LiveJob {
    pub session_id: String,
    pub stream_id: String,
    pub model: ModelLoadSpec,
    pub recognition_language: String,
    pub backend: BackendPreference,
    pub device_index: u32,
    pub rx: Receiver<LiveAudioInput>,
    pub queue_depth: Arc<AtomicUsize>,
    pub cancel: Arc<AtomicBool>,
    /// Signaled once the worker has finished the live job (success or error).
    pub done: Option<Sender<()>>,
    pub control: Arc<LiveAsrControl>,
}

enum WorkerCommand {
    LoadModel {
        spec: ModelLoadSpec,
        backend: BackendPreference,
        device_index: u32,
        reply: oneshot::Sender<Result<AsrStatus, AppError>>,
    },
    UnloadModel {
        reply: oneshot::Sender<Result<AsrStatus, AppError>>,
    },
    StartWav {
        job: WavJob,
        reply: oneshot::Sender<Result<(), AppError>>,
    },
    StartLive {
        job: LiveJob,
        reply: oneshot::Sender<Result<(), AppError>>,
    },
    Shutdown,
}

struct LoadedEngine {
    _runtime: NemoRuntime,
    recognizer: NemoRecognizer,
    model_id: String,
    active_backend: String,
    runtime_version: String,
    runtime_load_ms: u64,
    _lease: std::fs::File,
    model_verify_ms: u64,
    model_load_ms: u64,
}

/// Choose backend attempts for a preference. `Auto` tries CUDA then an explicit
/// CPU fallback; explicit `Cuda`/`Cpu` never silently switch backends.
pub fn backend_attempt_plan(
    preference: BackendPreference,
    device_index: u32,
) -> Vec<(i32, &'static str)> {
    let gpu = device_index.min(i32::MAX as u32) as i32;
    match preference {
        BackendPreference::Cpu => vec![(-1, "cpu")],
        BackendPreference::Cuda => vec![(gpu, "cuda")],
        BackendPreference::Auto => vec![(gpu, "cuda"), (-1, "cpu")],
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn error_info(error: &AppError) -> AsrErrorInfo {
    AsrErrorInfo {
        code: error.code.clone(),
        message: error.message.clone(),
        at_ms: now_ms(),
    }
}

fn update_status(
    status: &Arc<RwLock<AsrStatus>>,
    sink: &SharedEventSink,
    mutate: impl FnOnce(&mut AsrStatus),
) -> AsrStatus {
    let snapshot = {
        let mut guard = status.write().unwrap_or_else(|e| e.into_inner());
        mutate(&mut guard);
        guard.updated_at_ms = now_ms();
        guard.clone()
    };
    sink.asr_status(&snapshot);
    snapshot
}

struct StreamCounters {
    partial_events: u64,
    final_events: u64,
    compute: Duration,
    first_text_latency_ms: Option<u64>,
    first_text_compute_ms: Option<u64>,
    processed_audio_ms: u64,
}

impl StreamCounters {
    fn new() -> Self {
        Self {
            partial_events: 0,
            final_events: 0,
            compute: Duration::ZERO,
            first_text_latency_ms: None,
            first_text_compute_ms: None,
            processed_audio_ms: 0,
        }
    }

    fn note_first_text(&mut self, stream_start: Instant) {
        if self.first_text_latency_ms.is_none() {
            self.first_text_latency_ms = Some(stream_start.elapsed().as_millis() as u64);
            self.first_text_compute_ms = Some(self.compute.as_millis() as u64);
        }
    }
}

fn process_native_result(
    result: NemoResult,
    transcript: &mut TranscriptSession,
    sink: &SharedEventSink,
    stream_start: Instant,
    counters: &mut StreamCounters,
) {
    let audio_ms = ((result.audio_processed_sec.max(0.0) as f64) * 1000.0).round() as u64;
    counters.processed_audio_ms = counters.processed_audio_ms.max(audio_ms);

    if result.is_final {
        let words: Vec<TranscriptWord> = result
            .words
            .into_iter()
            .map(|word| TranscriptWord {
                text: word.text,
                start_ms: word.start_ms.max(0) as u64,
                end_ms: word.end_ms.max(0) as u64,
                confidence: if word.confidence > 0.0 {
                    Some(word.confidence)
                } else {
                    None
                },
            })
            .collect();
        let confidence = if result.confidence > 0.0 {
            Some(result.confidence)
        } else {
            None
        };
        if let Some(event) = transcript.apply_final(&result.transcript, audio_ms, words, confidence)
        {
            counters.final_events += 1;
            counters.note_first_text(stream_start);
            sink.transcript(&event);
        }
    } else if let Some(event) = transcript.apply_partial(&result.transcript, audio_ms) {
        counters.partial_events += 1;
        counters.note_first_text(stream_start);
        sink.transcript(&event);
    }
}

pub struct AsrManager {
    tx: Mutex<Sender<WorkerCommand>>,
    status: Arc<RwLock<AsrStatus>>,
    busy: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
    sink: SharedEventSink,
}

impl AsrManager {
    pub fn new(
        paths: AppPaths,
        gpu_detected: bool,
        initial_backend: BackendPreference,
        sink: SharedEventSink,
    ) -> Self {
        let runtime = locate_runtime(&paths);
        let cuda_runtime_available = gpu_detected
            && runtime.found
            && runtime.required_dlls_present
            && runtime.cuda_runtime_available;
        let note = if !runtime.found {
            Some(
                "NeMo-Speech.cpp runtime not found. See docs/PHASE_2_REPORT.md for runtime setup."
                    .to_string(),
            )
        } else if !runtime.required_dlls_present {
            Some(format!(
                "Runtime is missing required DLLs: {}",
                runtime.missing_dlls.join(", ")
            ))
        } else if !runtime.cuda_runtime_available {
            Some(
                "CUDA runtime DLLs are missing from the NeMo runtime directory; CPU may be required."
                    .to_string(),
            )
        } else {
            None
        };
        let status = AsrStatus {
            state: AsrState::Unloaded,
            runtime_path: runtime.dll_path.clone(),
            runtime,
            runtime_loaded: false,
            runtime_version: None,
            gpu_detected,
            cuda_runtime_available,
            cuda_initialized: false,
            engine_loaded: false,
            model_ready: false,
            model_id: None,
            active_backend: None,
            backend_preference: initial_backend,
            load_time_ms: None,
            active_session_id: None,
            last_error: None,
            engine_note: note,
            updated_at_ms: now_ms(),
        };
        let status = Arc::new(RwLock::new(status));
        let busy = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<WorkerCommand>();

        let worker_status = Arc::clone(&status);
        let worker_busy = Arc::clone(&busy);
        let worker_sink = Arc::clone(&sink);
        let handle = thread::Builder::new()
            .name("voxen-asr-worker".to_string())
            .spawn(move || {
                let mut worker = Worker {
                    paths,
                    sink: worker_sink,
                    status: worker_status,
                    loaded: None,
                };
                worker.run(rx, worker_busy);
            })
            .expect("failed to spawn ASR worker thread");

        Self {
            tx: Mutex::new(tx),
            status,
            busy,
            cancel,
            worker: Mutex::new(Some(handle)),
            sink,
        }
    }

    pub fn status(&self) -> AsrStatus {
        self.status
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    fn try_acquire_busy(&self) -> Result<(), AppError> {
        self.busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| ())
            .map_err(|_| {
                AppError::new(
                    "engine_busy",
                    "The ASR engine is busy. Wait for the current operation to finish or stop transcription.",
                )
            })
    }

    fn send(&self, command: WorkerCommand) -> Result<(), AppError> {
        let sender = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        sender
            .send(command)
            .map_err(|_| AppError::new("engine_unavailable", "ASR worker thread is not running."))
    }

    pub fn load_model(
        &self,
        spec: ModelLoadSpec,
        backend: BackendPreference,
        device_index: u32,
    ) -> Result<oneshot::Receiver<Result<AsrStatus, AppError>>, AppError> {
        if !model_supports_inference(&spec.model_id) {
            return Err(AppError::unsupported(format!(
                "Inference is not implemented for '{}' in this build.",
                spec.model_id
            )));
        }
        self.try_acquire_busy()?;
        let (reply_tx, reply_rx) = oneshot::channel();
        if let Err(error) = self.send(WorkerCommand::LoadModel {
            spec,
            backend,
            device_index,
            reply: reply_tx,
        }) {
            self.busy.store(false, Ordering::SeqCst);
            return Err(error);
        }
        Ok(reply_rx)
    }

    pub fn unload_model(&self) -> Result<oneshot::Receiver<Result<AsrStatus, AppError>>, AppError> {
        if self.is_busy() {
            return Err(AppError::new(
                "engine_busy",
                "Stop transcription before unloading the model.",
            ));
        }
        self.try_acquire_busy()?;
        let (reply_tx, reply_rx) = oneshot::channel();
        if let Err(error) = self.send(WorkerCommand::UnloadModel { reply: reply_tx }) {
            self.busy.store(false, Ordering::SeqCst);
            return Err(error);
        }
        Ok(reply_rx)
    }

    pub fn start_wav(
        &self,
        job: WavJob,
    ) -> Result<oneshot::Receiver<Result<(), AppError>>, AppError> {
        if !model_supports_inference(&job.model.model_id) {
            return Err(AppError::unsupported(format!(
                "Inference is not implemented for '{}' in this build.",
                job.model.model_id
            )));
        }
        self.try_acquire_busy()?;
        let (reply_tx, reply_rx) = oneshot::channel();
        if let Err(error) = self.send(WorkerCommand::StartWav {
            job,
            reply: reply_tx,
        }) {
            self.busy.store(false, Ordering::SeqCst);
            return Err(error);
        }
        Ok(reply_rx)
    }

    pub fn start_live(
        &self,
        job: LiveJob,
    ) -> Result<oneshot::Receiver<Result<(), AppError>>, AppError> {
        if !model_supports_inference(&job.model.model_id) {
            return Err(AppError::unsupported(format!(
                "Inference is not implemented for '{}' in this build.",
                job.model.model_id
            )));
        }
        self.try_acquire_busy()?;
        self.cancel.store(false, Ordering::SeqCst);
        let (reply_tx, reply_rx) = oneshot::channel();
        if let Err(error) = self.send(WorkerCommand::StartLive {
            job,
            reply: reply_tx,
        }) {
            self.busy.store(false, Ordering::SeqCst);
            return Err(error);
        }
        Ok(reply_rx)
    }

    pub fn stop_transcription(&self) -> bool {
        if !self.is_busy() {
            return false;
        }
        self.cancel.store(true, Ordering::SeqCst);
        if self.status().state == AsrState::Streaming {
            update_status(&self.status, &self.sink, |status| {
                if status.state == AsrState::Streaming {
                    status.state = AsrState::Stopping;
                }
            });
        }
        true
    }

    pub fn cancel_token(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel)
    }
}

impl Drop for AsrManager {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Ok(sender) = self.tx.lock() {
            let _ = sender.send(WorkerCommand::Shutdown);
        }
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

struct Worker {
    paths: AppPaths,
    sink: SharedEventSink,
    status: Arc<RwLock<AsrStatus>>,
    loaded: Option<LoadedEngine>,
}

impl Worker {
    fn run(&mut self, rx: Receiver<WorkerCommand>, busy: Arc<AtomicBool>) {
        while let Ok(command) = rx.recv() {
            match command {
                WorkerCommand::LoadModel {
                    spec,
                    backend,
                    device_index,
                    reply,
                } => {
                    let result = self
                        .load_engine(&spec, backend, device_index)
                        .map(|_| self.status_snapshot());
                    busy.store(false, Ordering::SeqCst);
                    let _ = reply.send(result);
                }
                WorkerCommand::UnloadModel { reply } => {
                    self.unload_engine();
                    busy.store(false, Ordering::SeqCst);
                    let _ = reply.send(Ok(self.status_snapshot()));
                }
                WorkerCommand::StartWav { job, reply } => {
                    if reply.send(Ok(())).is_err() {
                        busy.store(false, Ordering::SeqCst);
                        continue;
                    }
                    self.run_wav_job(job);
                    busy.store(false, Ordering::SeqCst);
                }
                WorkerCommand::StartLive { mut job, reply } => {
                    let done = job.done.take();
                    if let Err(error) = self.load_engine(&job.model, job.backend, job.device_index)
                    {
                        let _ = reply.send(Err(error));
                        busy.store(false, Ordering::SeqCst);
                        if let Some(done) = done {
                            let _ = done.send(());
                        }
                        continue;
                    }
                    if reply.send(Ok(())).is_err() {
                        busy.store(false, Ordering::SeqCst);
                        if let Some(done) = done {
                            let _ = done.send(());
                        }
                        continue;
                    }
                    self.run_live_job(&mut job);
                    busy.store(false, Ordering::SeqCst);
                    if let Some(done) = done {
                        let _ = done.send(());
                    }
                }
                WorkerCommand::Shutdown => {
                    self.loaded = None;
                    break;
                }
            }
        }
    }

    fn status_snapshot(&self) -> AsrStatus {
        self.status
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn emit_error(&self, error: &AppError) -> AsrErrorInfo {
        let info = error_info(error);
        self.sink.asr_error(&info);
        info
    }

    fn set_status(&self, mutate: impl FnOnce(&mut AsrStatus)) -> AsrStatus {
        update_status(&self.status, &self.sink, mutate)
    }

    fn fail_load(&mut self, error: &AppError) -> AppError {
        self.loaded = None;
        let info = self.emit_error(error);
        self.set_status(|status| {
            status.state = AsrState::Error;
            status.runtime_loaded = false;
            status.cuda_initialized = false;
            status.engine_loaded = false;
            status.model_ready = false;
            status.active_backend = None;
            status.active_session_id = None;
            status.load_time_ms = None;
            status.last_error = Some(info.clone());
        });
        error.clone()
    }

    fn unload_engine(&mut self) {
        self.loaded = None;
        self.set_status(|status| {
            status.state = AsrState::Unloaded;
            status.runtime_loaded = false;
            status.runtime_version = None;
            status.cuda_initialized = false;
            status.engine_loaded = false;
            status.model_ready = false;
            status.model_id = None;
            status.active_backend = None;
            status.load_time_ms = None;
            status.active_session_id = None;
            status.last_error = None;
            status.engine_note = None;
        });
    }

    fn load_engine(
        &mut self,
        spec: &ModelLoadSpec,
        backend: BackendPreference,
        device_index: u32,
    ) -> Result<(), AppError> {
        if let Some(loaded) = self.loaded.as_ref() {
            let same_model = loaded.model_id == spec.model_id;
            let compatible = match backend {
                BackendPreference::Auto => true,
                BackendPreference::Cpu => loaded.active_backend == "cpu",
                BackendPreference::Cuda => loaded.active_backend == "cuda",
            };
            if same_model && compatible {
                self.set_status(|status| {
                    status.state = AsrState::Ready;
                    status.model_ready = true;
                    status.engine_loaded = true;
                    status.last_error = None;
                    status.backend_preference = backend;
                });
                return Ok(());
            }
        }
        self.loaded = None;
        let overall_start = Instant::now();
        let gpu_detected = self.status_snapshot().gpu_detected;
        let runtime_info = locate_runtime(&self.paths);
        let cuda_runtime_available = gpu_detected
            && runtime_info.found
            && runtime_info.required_dlls_present
            && runtime_info.cuda_runtime_available;

        self.set_status(|status| {
            status.state = AsrState::LoadingRuntime;
            status.runtime = runtime_info.clone();
            status.runtime_path = runtime_info.dll_path.clone();
            status.runtime_loaded = false;
            status.runtime_version = None;
            status.gpu_detected = gpu_detected;
            status.cuda_runtime_available = cuda_runtime_available;
            status.cuda_initialized = false;
            status.engine_loaded = false;
            status.model_ready = false;
            status.active_backend = None;
            status.model_id = None;
            status.load_time_ms = None;
            status.active_session_id = None;
            status.last_error = None;
            status.engine_note = None;
            status.backend_preference = backend;
        });

        if !runtime_info.found {
            let mut message = "NeMo-Speech.cpp runtime was not found. Place the Windows CUDA runtime in the app data runtime\\nemo-speech folder or set VOXEN_NEMO_RUNTIME_DIR.".to_string();
            if !runtime_info.notes.is_empty() {
                message.push(' ');
                message.push_str(&runtime_info.notes.join(" "));
            }
            return Err(self.fail_load(&AppError::new("runtime_not_found", message)));
        }
        let Some(bin_dir) = runtime_info.bin_dir.as_ref().map(PathBuf::from) else {
            return Err(self.fail_load(&AppError::new(
                "runtime_not_found",
                "Runtime directory was found but its bin directory is missing.",
            )));
        };
        if let Err(missing) = verify_runtime_files(&bin_dir) {
            return Err(self.fail_load(&AppError::new("runtime_missing_dlls", missing)));
        }
        let dll_path = PathBuf::from(
            runtime_info
                .dll_path
                .as_ref()
                .expect("dll path present when found"),
        );

        let ((runtime, runtime_load_ms), lease, model_verify_ms) = prepare_model(spec, || {
            let runtime_start = Instant::now();
            let runtime = NemoRuntime::load(&dll_path)?;
            let elapsed = runtime_start.elapsed().as_millis() as u64;
            self.set_status(|status| {
                status.state = AsrState::LoadingModel;
                status.runtime_loaded = true;
                status.runtime_version = Some(runtime.version().to_string());
                status.runtime_path = Some(runtime.path().to_string_lossy().to_string());
            });
            Ok((runtime, elapsed))
        })
        .map_err(|error| self.fail_load(&error))?;
        let runtime_version = runtime.version().to_string();

        let attempts = backend_attempt_plan(backend, device_index);
        let mut last_error: Option<AppError> = None;
        let mut fallback_note: Option<String> = None;

        for (gpu, backend_name) in attempts {
            let create_start = Instant::now();
            match runtime.create_recognizer(&spec.path, gpu) {
                Ok(recognizer) => {
                    let model_load_ms = create_start.elapsed().as_millis() as u64;
                    let total_load_ms = overall_start.elapsed().as_millis() as u64;
                    let cuda_initialized = gpu >= 0;
                    let note = if let Some(previous) = fallback_note {
                        Some(format!(
                            "CUDA initialization failed; running on CPU fallback. CUDA error: {previous}"
                        ))
                    } else if backend == BackendPreference::Cpu {
                        Some("CPU backend selected explicitly.".to_string())
                    } else {
                        None
                    };
                    let _ = &total_load_ms;
                    self.loaded = Some(LoadedEngine {
                        _lease: lease,
                        _runtime: runtime,
                        recognizer,
                        model_id: spec.model_id.clone(),
                        active_backend: backend_name.to_string(),
                        runtime_version: runtime_version.clone(),
                        runtime_load_ms,
                        model_verify_ms,
                        model_load_ms,
                    });
                    self.set_status(|status| {
                        status.state = AsrState::Ready;
                        status.runtime_loaded = true;
                        status.runtime_version = Some(runtime_version.clone());
                        status.cuda_initialized = cuda_initialized;
                        status.engine_loaded = true;
                        status.model_ready = true;
                        status.model_id = Some(spec.model_id.clone());
                        status.active_backend = Some(backend_name.to_string());
                        status.backend_preference = backend;
                        status.load_time_ms = Some(total_load_ms);
                        status.active_session_id = None;
                        status.last_error = None;
                        status.engine_note = note;
                    });
                    return Ok(());
                }
                Err(error) => {
                    if backend == BackendPreference::Auto && gpu >= 0 {
                        fallback_note = Some(error.message.clone());
                        last_error = Some(error);
                        continue;
                    }
                    last_error = Some(error);
                    break;
                }
            }
        }

        let error = last_error.unwrap_or_else(|| {
            AppError::new(
                "nemo_runtime_error",
                "No inference backend attempt was possible.",
            )
        });
        Err(self.fail_load(&error))
    }

    fn ensure_engine_for_job(&mut self, job: &WavJob) -> Result<(), AppError> {
        self.load_engine(&job.model, job.backend, job.device_index)
    }

    fn run_wav_job(&mut self, job: WavJob) {
        if job.samples.is_empty() {
            let error = AppError::invalid_input("WAV file contains no audio samples.");
            self.emit_error(&error);
            return;
        }
        if let Err(error) = self.ensure_engine_for_job(&job) {
            self.emit_error(&error);
            return;
        }

        let run_start = Instant::now();
        let started_at_ms = now_ms();
        let sample_rate = job.sample_rate.max(1) as u64;
        let audio_duration_ms = (job.samples.len() as u64 * 1000) / sample_rate;
        let chunk_samples = (16_000usize * CHUNK_MS as usize) / 1000;
        let mut transcript = TranscriptSession::with_recognition_language(
            job.session_id.clone(),
            job.stream_id.clone(),
            job.model.model_id.clone(),
            job.recognition_language.clone(),
        );
        let language_prompt = crate::language::runtime_language_prompt(
            &job.model.model_id,
            &job.recognition_language,
        );
        let mut counters = StreamCounters::new();
        let mut cancelled = false;
        let mut finalization_latency_ms: Option<u64> = None;
        let sink = Arc::clone(&self.sink);
        let status_lock = Arc::clone(&self.status);
        let cancel = Arc::clone(&job.cancel);
        let realtime = job.realtime_paced;

        let outcome: Result<u64, AppError> = 'job: {
            let Some(loaded) = self.loaded.as_ref() else {
                break 'job Err(AppError::internal("ASR engine was not loaded."));
            };
            let open_start = Instant::now();
            let stream = match loaded.recognizer.start_stream(true, language_prompt) {
                Ok(stream) => stream,
                Err(error) => break 'job Err(error),
            };
            let stream_open_ms = open_start.elapsed().as_millis() as u64;

            update_status(&status_lock, &sink, |status| {
                status.state = AsrState::Streaming;
                status.active_session_id = Some(job.session_id.clone());
                status.last_error = None;
            });

            let stream_start = Instant::now();
            let mut pushed_ms: u64 = 0;
            let mut last_audio_wall = stream_start;

            for chunk in job.samples.chunks(chunk_samples) {
                if cancel.load(Ordering::SeqCst) {
                    cancelled = true;
                    break;
                }
                let push_start = Instant::now();
                if let Err(error) = stream.push_f32(chunk) {
                    break 'job Err(error);
                }
                counters.compute += push_start.elapsed();

                let mut results = Vec::new();
                let next_start = Instant::now();
                if let Err(error) = stream.drain_results(&mut results) {
                    break 'job Err(error);
                }
                counters.compute += next_start.elapsed();
                for result in results {
                    process_native_result(
                        result,
                        &mut transcript,
                        &sink,
                        stream_start,
                        &mut counters,
                    );
                }
                pushed_ms += (chunk.len() as u64 * 1000) / sample_rate;
                last_audio_wall = Instant::now();

                if realtime {
                    let target = Duration::from_millis(pushed_ms.min(audio_duration_ms));
                    let elapsed = stream_start.elapsed();
                    if target > elapsed {
                        let remaining = target - elapsed;
                        thread::sleep(remaining.min(Duration::from_millis(CHUNK_MS)));
                    }
                }
            }

            let finish_start = Instant::now();
            let finish_call = Instant::now();
            if let Err(error) = stream.finish() {
                break 'job Err(error);
            }
            counters.compute += finish_call.elapsed();
            let mut tail = Vec::new();
            let tail_call = Instant::now();
            if let Err(error) = stream.drain_results(&mut tail) {
                break 'job Err(error);
            }
            counters.compute += tail_call.elapsed();
            for result in tail {
                process_native_result(result, &mut transcript, &sink, stream_start, &mut counters);
            }
            let finish_end = Instant::now();
            drop(stream);

            let audio_end_wall = if cancelled || !realtime {
                last_audio_wall
            } else {
                stream_start + Duration::from_millis(audio_duration_ms)
            };
            finalization_latency_ms = Some(
                finish_end
                    .saturating_duration_since(audio_end_wall.max(finish_start))
                    .as_millis() as u64,
            );
            break 'job Ok(stream_open_ms);
        };

        let finished_at_ms = now_ms();
        let (runtime_version, runtime_load_ms, model_verify_ms, model_load_ms, active_backend) =
            match self.loaded.as_ref() {
                Some(loaded) => (
                    Some(loaded.runtime_version.clone()),
                    Some(loaded.runtime_load_ms),
                    Some(loaded.model_verify_ms),
                    Some(loaded.model_load_ms),
                    loaded.active_backend.clone(),
                ),
                None => (None, None, None, None, "unknown".to_string()),
            };

        match outcome {
            Ok(stream_open_ms) => {
                let compute_ms = counters.compute.as_millis() as u64;
                let wall_time_ms = run_start.elapsed().as_millis() as u64;
                let rtf = if audio_duration_ms > 0 {
                    compute_ms as f64 / audio_duration_ms as f64
                } else {
                    0.0
                };
                let wall_rtf = if audio_duration_ms > 0 {
                    wall_time_ms as f64 / audio_duration_ms as f64
                } else {
                    0.0
                };
                let metrics = AsrMetrics {
                    session_id: job.session_id.clone(),
                    stream_id: job.stream_id.clone(),
                    model_id: job.model.model_id.clone(),
                    engine: "nemo-speech".to_string(),
                    active_backend,
                    runtime_version,
                    realtime_paced: realtime,
                    audio_duration_ms,
                    processed_audio_ms: counters.processed_audio_ms,
                    runtime_load_ms,
                    model_verify_ms,
                    model_load_ms,
                    stream_open_ms: Some(stream_open_ms),
                    wall_time_ms,
                    compute_ms,
                    rtf,
                    wall_rtf,
                    first_text_latency_ms: counters.first_text_latency_ms,
                    first_text_compute_ms: counters.first_text_compute_ms,
                    finalization_latency_ms,
                    partial_events: counters.partial_events,
                    final_events: counters.final_events,
                    process_rss_mb: process_rss_mb(),
                    gpu_memory_used_mb: gpu_memory_used_mb(),
                    cancelled,
                    started_at_ms,
                    finished_at_ms,
                };
                self.sink.asr_metrics(&metrics);
                self.set_status(|status| {
                    status.state = AsrState::Ready;
                    status.active_session_id = None;
                    status.last_error = None;
                });
            }
            Err(error) => {
                self.loaded = None;
                let info = self.emit_error(&error);
                self.set_status(|status| {
                    status.state = AsrState::Error;
                    status.runtime_loaded = false;
                    status.cuda_initialized = false;
                    status.engine_loaded = false;
                    status.model_ready = false;
                    status.active_backend = None;
                    status.active_session_id = None;
                    status.last_error = Some(info);
                });
            }
        }
    }

    fn run_live_job(&mut self, job: &mut LiveJob) {
        let sink = Arc::clone(&self.sink);
        let status_lock = Arc::clone(&self.status);
        let outcome = match self.loaded.as_ref() {
            Some(loaded) => Self::run_live_session(loaded, job, &sink, &status_lock),
            None => Err(AppError::internal("ASR engine was not loaded.")),
        };
        match outcome {
            Ok(()) => {
                self.set_status(|status| {
                    status.state = AsrState::Ready;
                    status.active_session_id = None;
                    status.last_error = None;
                });
            }
            Err(error) => {
                job.control.set_failure(error.clone());
                self.loaded = None;
                let info = self.emit_error(&error);
                self.set_status(|status| {
                    status.state = AsrState::Error;
                    status.runtime_loaded = false;
                    status.cuda_initialized = false;
                    status.engine_loaded = false;
                    status.model_ready = false;
                    status.active_backend = None;
                    status.active_session_id = None;
                    status.last_error = Some(info);
                });
            }
        }
    }

    fn run_live_session(
        loaded: &LoadedEngine,
        job: &mut LiveJob,
        sink: &SharedEventSink,
        status_lock: &Arc<RwLock<AsrStatus>>,
    ) -> Result<(), AppError> {
        let model_id = job.model.model_id.clone();
        update_status(status_lock, sink, |status| {
            status.state = AsrState::Streaming;
            status.active_session_id = Some(job.session_id.clone());
            status.last_error = None;
        });

        let mut transcript = TranscriptSession::with_recognition_language(
            job.session_id.clone(),
            job.stream_id.clone(),
            model_id.clone(),
            job.recognition_language.clone(),
        );
        let language_prompt =
            crate::language::runtime_language_prompt(&model_id, &job.recognition_language);
        let mut totals = LiveTotals::default();
        let mut current: Option<LiveUtterance<'_>> = None;
        let recognizer = &loaded.recognizer;

        let result = (|| -> Result<(), AppError> {
            loop {
                if job.cancel.load(Ordering::SeqCst) {
                    if let Some(mut utterance) = current.take() {
                        finalize_live_utterance(
                            &mut utterance,
                            Instant::now(),
                            "cancelled",
                            &mut transcript,
                            sink,
                            loaded,
                            &job.session_id,
                            &model_id,
                            &mut totals,
                        )?;
                    }
                    break;
                }
                let message = match job.rx.recv_timeout(Duration::from_millis(20)) {
                    Ok(message) => {
                        decrement_queue_depth(&job.queue_depth);
                        message
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        if let Some(mut utterance) = current.take() {
                            finalize_live_utterance(
                                &mut utterance,
                                Instant::now(),
                                "disconnected",
                                &mut transcript,
                                sink,
                                loaded,
                                &job.session_id,
                                &model_id,
                                &mut totals,
                            )?;
                        }
                        break;
                    }
                };
                match message {
                    LiveAudioInput::UtteranceStart {
                        utterance_index,
                        start_sample,
                        start_ms,
                        speech_onset_wall_ms,
                        samples,
                    } => {
                        if let Some(mut previous) = current.take() {
                            finalize_live_utterance(
                                &mut previous,
                                Instant::now(),
                                "interrupted",
                                &mut transcript,
                                sink,
                                loaded,
                                &job.session_id,
                                &model_id,
                                &mut totals,
                            )?;
                        }
                        let open_start = Instant::now();
                        let stream = recognizer.start_stream(true, language_prompt)?;
                        let stream_open_ms = open_start.elapsed().as_millis() as u64;
                        transcript.advance_timeline_to(start_ms);
                        let mut utterance = LiveUtterance {
                            index: utterance_index,
                            start_sample,
                            offset_ms: start_ms,
                            speech_onset_wall_ms,
                            stream,
                            pending: Vec::new(),
                            pushed_samples: 0,
                            compute: Duration::ZERO,
                            partial_events: 0,
                            final_events: 0,
                            first_text_latency_ms: None,
                            first_text_compute_ms: None,
                            stream_open_ms,
                        };
                        push_live_samples(&mut utterance, &samples, &mut transcript, sink)?;
                        current = Some(utterance);
                    }
                    LiveAudioInput::Samples {
                        utterance_index,
                        samples,
                    } => {
                        if let Some(utterance) = current.as_mut() {
                            if utterance.index == utterance_index {
                                push_live_samples(utterance, &samples, &mut transcript, sink)?;
                            }
                        }
                    }
                    LiveAudioInput::UtteranceEnd {
                        utterance_index,
                        end_ms,
                        reason,
                    } => {
                        if let Some(mut utterance) = current.take() {
                            if utterance.index == utterance_index {
                                let _ = end_ms;
                                finalize_live_utterance(
                                    &mut utterance,
                                    Instant::now(),
                                    &reason,
                                    &mut transcript,
                                    sink,
                                    loaded,
                                    &job.session_id,
                                    &model_id,
                                    &mut totals,
                                )?;
                            } else {
                                current = Some(utterance);
                            }
                        }
                    }
                    LiveAudioInput::Finish => {
                        if let Some(mut utterance) = current.take() {
                            finalize_live_utterance(
                                &mut utterance,
                                Instant::now(),
                                "finished",
                                &mut transcript,
                                sink,
                                loaded,
                                &job.session_id,
                                &model_id,
                                &mut totals,
                            )?;
                        }
                        break;
                    }
                }
            }
            Ok(())
        })();
        result
    }
}

#[derive(Default)]
struct LiveTotals {
    utterances: u64,
    partial_events: u64,
    final_events: u64,
    audio_ms: u64,
    compute_ms: u64,
}

struct LiveUtterance<'a> {
    index: u64,
    start_sample: u64,
    offset_ms: u64,
    speech_onset_wall_ms: u64,
    stream: crate::asr::nemo::NemoStream<'a>,
    pending: Vec<f32>,
    pushed_samples: u64,
    compute: Duration,
    partial_events: u64,
    final_events: u64,
    first_text_latency_ms: Option<u64>,
    first_text_compute_ms: Option<u64>,
    stream_open_ms: u64,
}

impl LiveUtterance<'_> {
    fn note_first_text(&mut self) {
        if self.first_text_latency_ms.is_none() {
            self.first_text_latency_ms = Some(now_ms().saturating_sub(self.speech_onset_wall_ms));
            self.first_text_compute_ms = Some(self.compute.as_millis() as u64);
        }
    }
}

fn push_live_samples(
    utterance: &mut LiveUtterance<'_>,
    samples: &[f32],
    transcript: &mut TranscriptSession,
    sink: &SharedEventSink,
) -> Result<(), AppError> {
    if samples.is_empty() {
        return Ok(());
    }
    utterance.pending.extend_from_slice(samples);
    let chunk_samples = (16_000usize * CHUNK_MS as usize) / 1000;
    while utterance.pending.len() >= chunk_samples {
        let chunk: Vec<f32> = utterance.pending.drain(..chunk_samples).collect();
        push_live_chunk(utterance, &chunk, transcript, sink)?;
    }
    Ok(())
}

fn push_live_chunk(
    utterance: &mut LiveUtterance<'_>,
    chunk: &[f32],
    transcript: &mut TranscriptSession,
    sink: &SharedEventSink,
) -> Result<(), AppError> {
    let push_start = Instant::now();
    utterance.stream.push_f32(chunk)?;
    utterance.compute += push_start.elapsed();
    utterance.pushed_samples += chunk.len() as u64;
    let next_start = Instant::now();
    let mut results = Vec::new();
    utterance.stream.drain_results(&mut results)?;
    utterance.compute += next_start.elapsed();
    for result in results {
        process_live_result(result, utterance, transcript, sink);
    }
    Ok(())
}

fn process_live_result(
    result: NemoResult,
    utterance: &mut LiveUtterance<'_>,
    transcript: &mut TranscriptSession,
    sink: &SharedEventSink,
) {
    let local_audio_ms = ((result.audio_processed_sec.max(0.0) as f64) * 1000.0).round() as u64;
    let global_audio_ms = utterance.offset_ms.saturating_add(local_audio_ms);
    if result.is_final {
        let words: Vec<TranscriptWord> = result
            .words
            .into_iter()
            .map(|word| TranscriptWord {
                text: word.text,
                start_ms: utterance
                    .offset_ms
                    .saturating_add(word.start_ms.max(0) as u64),
                end_ms: utterance
                    .offset_ms
                    .saturating_add(word.end_ms.max(0) as u64),
                confidence: if word.confidence > 0.0 {
                    Some(word.confidence)
                } else {
                    None
                },
            })
            .collect();
        let confidence = if result.confidence > 0.0 {
            Some(result.confidence)
        } else {
            None
        };
        if let Some(event) =
            transcript.apply_final(&result.transcript, global_audio_ms, words, confidence)
        {
            utterance.final_events += 1;
            utterance.note_first_text();
            sink.transcript(&event);
        }
    } else if let Some(event) = transcript.apply_partial(&result.transcript, global_audio_ms) {
        utterance.partial_events += 1;
        utterance.note_first_text();
        sink.transcript(&event);
    }
}

fn decrement_queue_depth(counter: &AtomicUsize) {
    let mut current = counter.load(Ordering::SeqCst);
    while current > 0 {
        match counter.compare_exchange_weak(
            current,
            current - 1,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn finalize_live_utterance(
    utterance: &mut LiveUtterance<'_>,
    endpoint_received: Instant,
    reason: &str,
    transcript: &mut TranscriptSession,
    sink: &SharedEventSink,
    loaded: &LoadedEngine,
    session_id: &str,
    model_id: &str,
    totals: &mut LiveTotals,
) -> Result<(), AppError> {
    if !utterance.pending.is_empty() {
        let chunk = std::mem::take(&mut utterance.pending);
        push_live_chunk(utterance, &chunk, transcript, sink)?;
    }
    let finish_call = Instant::now();
    utterance.stream.finish()?;
    utterance.compute += finish_call.elapsed();
    let tail_call = Instant::now();
    let mut tail = Vec::new();
    utterance.stream.drain_results(&mut tail)?;
    utterance.compute += tail_call.elapsed();
    for result in tail {
        process_live_result(result, utterance, transcript, sink);
    }
    let finalization_latency_ms = Some(endpoint_received.elapsed().as_millis() as u64);
    let audio_ms = utterance.pushed_samples.saturating_mul(1000) / 16_000;
    let compute_ms = utterance.compute.as_millis() as u64;
    let rtf = if audio_ms > 0 {
        compute_ms as f64 / audio_ms as f64
    } else {
        0.0
    };
    totals.utterances += 1;
    totals.partial_events += utterance.partial_events;
    totals.final_events += utterance.final_events;
    totals.audio_ms += audio_ms;
    totals.compute_ms += compute_ms;
    let total_rtf = if totals.audio_ms > 0 {
        totals.compute_ms as f64 / totals.audio_ms as f64
    } else {
        0.0
    };
    let metrics = LiveAsrMetrics {
        session_id: session_id.to_string(),
        utterance_index: utterance.index,
        model_id: model_id.to_string(),
        active_backend: loaded.active_backend.clone(),
        runtime_version: Some(loaded.runtime_version.clone()),
        reason: reason.to_string(),
        partial_events: utterance.partial_events,
        final_events: utterance.final_events,
        audio_ms,
        compute_ms,
        rtf,
        stream_open_ms: Some(utterance.stream_open_ms),
        first_text_latency_ms: utterance.first_text_latency_ms,
        first_text_compute_ms: utterance.first_text_compute_ms,
        finalization_latency_ms,
        total_utterances: totals.utterances,
        total_partial_events: totals.partial_events,
        total_final_events: totals.final_events,
        total_audio_ms: totals.audio_ms,
        total_compute_ms: totals.compute_ms,
        total_rtf,
        at_ms: now_ms(),
    };
    sink.live_asr_metrics(&metrics);
    let _ = utterance.start_sample;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preparation_keeps_lease_and_rechecks_same_size_replacements() {
        let dir = tempfile::tempdir().unwrap();
        let spec = ModelLoadSpec {
            model_id: "fixture".into(),
            filename: "fixture.gguf".into(),
            path: dir.path().join("fixture.gguf"),
            expected_size: 3,
            expected_sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
                .into(),
        };
        std::fs::write(&spec.path, b"abc").unwrap();
        let owner = thread::current().id();
        let (_, lease, _) = prepare_model(&spec, || {
            assert_eq!(thread::current().id(), owner);
            assert!(crate::models::lease::acquire(&spec.path, true).is_err());
            Ok(())
        })
        .unwrap();
        assert!(crate::models::lease::acquire(&spec.path, true).is_err());
        drop(lease);
        let failure =
            prepare_model(&spec, || Err::<(), _>(AppError::new("runtime", "fixture"))).unwrap_err();
        assert_eq!(failure.code, "runtime");
        let writer = crate::models::lease::acquire(&spec.path, true).unwrap();
        assert!(prepare_model(&spec, || Ok(())).is_err());
        std::fs::write(&spec.path, b"abd").unwrap();
        drop(writer);
        assert_eq!(
            prepare_model(&spec, || Ok(())).unwrap_err().code,
            "model_corrupt"
        );
        assert!(crate::models::lease::acquire(&spec.path, true).is_ok());
    }

    #[test]
    fn backend_attempt_plan_respects_explicit_preferences() {
        assert_eq!(
            backend_attempt_plan(BackendPreference::Auto, 0),
            vec![(0, "cuda"), (-1, "cpu")]
        );
        assert_eq!(
            backend_attempt_plan(BackendPreference::Cuda, 1),
            vec![(1, "cuda")]
        );
        assert_eq!(
            backend_attempt_plan(BackendPreference::Cpu, 0),
            vec![(-1, "cpu")]
        );
    }

    #[test]
    fn worker_rejects_missing_runtime_and_reports_error_status() {
        use crate::asr::types::AsrState;
        use crate::events::RecordingEventSink;

        let dir = tempfile::tempdir().expect("tempdir");
        let mut paths = AppPaths::from_dirs(dir.path().join("config"), dir.path().join("data"));
        paths.allow_dev_runtime_search = false;
        let sink = Arc::new(RecordingEventSink::new());
        let manager = AsrManager::new(
            paths,
            false,
            BackendPreference::Auto,
            Arc::clone(&sink) as SharedEventSink,
        );
        let spec = ModelLoadSpec {
            model_id: PRIMARY_MODEL_ID.to_string(),
            path: dir.path().join("missing.gguf"),
            expected_size: 1,
            expected_sha256: "0".repeat(64),
            filename: "missing.gguf".to_string(),
        };
        let receiver = manager
            .load_model(spec, BackendPreference::Auto, 0)
            .expect("accepted");
        let result = receiver.blocking_recv().expect("reply");
        let error = result.expect_err("runtime missing must fail");
        assert_eq!(error.code, "runtime_not_found");
        let status = manager.status();
        assert_eq!(status.state, AsrState::Error);
        assert!(!status.runtime_loaded);
        assert!(!status.engine_loaded);
        assert!(status.last_error.is_some());
        assert!(sink
            .errors
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.code == "runtime_not_found"));
        assert!(!manager.is_busy());
    }

    #[test]
    fn parakeet_is_registered_but_not_supported_for_inference() {
        use crate::events::NoopEventSink;
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_dirs(dir.path().join("config"), dir.path().join("data"));
        let manager = AsrManager::new(
            paths,
            false,
            BackendPreference::Auto,
            Arc::new(NoopEventSink) as SharedEventSink,
        );
        let spec = ModelLoadSpec {
            model_id: crate::models::COMPANION_MODEL_ID.to_string(),
            path: dir.path().join("parakeet.gguf"),
            expected_size: 1,
            expected_sha256: "0".repeat(64),
            filename: "parakeet.gguf".to_string(),
        };
        let error = manager
            .load_model(spec, BackendPreference::Auto, 0)
            .expect_err("unsupported");
        assert_eq!(error.code, "unsupported");
        assert!(!manager.is_busy());
    }

    #[test]
    fn multilingual_model_is_accepted_for_loading_and_fails_only_on_missing_runtime() {
        use crate::events::RecordingEventSink;
        let dir = tempfile::tempdir().expect("tempdir");
        let mut paths = AppPaths::from_dirs(dir.path().join("config"), dir.path().join("data"));
        paths.allow_dev_runtime_search = false;
        let sink = Arc::new(RecordingEventSink::new());
        let manager = AsrManager::new(
            paths,
            false,
            BackendPreference::Auto,
            Arc::clone(&sink) as SharedEventSink,
        );
        let spec = ModelLoadSpec {
            model_id: crate::models::MULTILINGUAL_MODEL_ID.to_string(),
            path: dir.path().join("multilingual.gguf"),
            expected_size: 1,
            expected_sha256: "0".repeat(64),
            filename: "multilingual.gguf".to_string(),
        };
        let receiver = manager
            .load_model(spec, BackendPreference::Auto, 0)
            .expect("multilingual model id must be accepted by the manager");
        let error = receiver
            .blocking_recv()
            .expect("reply")
            .expect_err("runtime is intentionally missing");
        assert_eq!(error.code, "runtime_not_found");
        assert!(!manager.is_busy());
    }

    #[test]
    #[ignore = "requires NeMo runtime + Nemotron 3.5 model + VOXEN_PHASE10_MANIFEST JSON"]
    fn manual_multilingual_real_audio_matrix() {
        use crate::audio::wav::read_mono_16k_wav;
        use crate::events::RecordingEventSink;
        use crate::models::{ModelRegistry, MULTILINGUAL_MODEL_ID};
        use crate::transcript::TranscriptEvent;

        let manifest_path = std::env::var("VOXEN_PHASE10_MANIFEST")
            .expect("set VOXEN_PHASE10_MANIFEST to a JSON fixture manifest");
        let multilingual_model_path = std::env::var("VOXEN_PHASE10_MODEL")
            .expect("set VOXEN_PHASE10_MODEL to the multilingual GGUF path");
        let english_model_path = std::env::var("VOXEN_PHASE10_EN_MODEL").ok();
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&manifest_path).expect("read manifest"))
                .expect("parse manifest");
        let cases = manifest["cases"].as_array().expect("manifest.cases array");

        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_dirs(dir.path().join("config"), dir.path().join("data"));
        paths.ensure_directories().expect("dirs");
        let sink = Arc::new(RecordingEventSink::new());
        let manager = AsrManager::new(
            paths,
            true,
            BackendPreference::Auto,
            Arc::clone(&sink) as SharedEventSink,
        );
        let registry = ModelRegistry::new(dir.path().join("models"));
        let validation_db =
            crate::storage::Database::open(&dir.path().join("phase10-validation.db"))
                .expect("open validation database");

        let mut results = Vec::new();
        for (index, case) in cases.iter().enumerate() {
            let id = case["id"].as_str().unwrap_or("case").to_string();
            let language = case["language"]
                .as_str()
                .expect("case.language")
                .to_string();
            let wav_path = PathBuf::from(case["wav"].as_str().expect("case.wav"));
            let backend = match case["backend"].as_str().unwrap_or("auto") {
                "cpu" => BackendPreference::Cpu,
                "cuda" => BackendPreference::Cuda,
                _ => BackendPreference::Auto,
            };
            let realtime_paced = case["realtime_paced"].as_bool().unwrap_or(true);
            // Default exercises real recognition-language routing. A manifest can
            // override the model to probe a specific model id explicitly.
            let routed_model_id = crate::language::model_id_for_recognition_language(&language);
            let model_id = match case["model"].as_str().unwrap_or("route") {
                "english" => crate::models::PRIMARY_MODEL_ID,
                "multilingual" => MULTILINGUAL_MODEL_ID,
                _ => routed_model_id,
            };
            let descriptor = registry
                .descriptor(model_id)
                .unwrap_or_else(|error| panic!("descriptor {model_id}: {}", error.message))
                .clone();
            let model_path = if model_id == crate::models::PRIMARY_MODEL_ID {
                english_model_path
                    .as_ref()
                    .unwrap_or_else(|| panic!("set VOXEN_PHASE10_EN_MODEL for English-model cases"))
                    .clone()
            } else {
                multilingual_model_path.clone()
            };
            let spec = ModelLoadSpec {
                model_id: descriptor.id.clone(),
                path: PathBuf::from(&model_path),
                expected_size: descriptor.size_bytes,
                expected_sha256: descriptor.sha256.clone(),
                filename: descriptor.filename.clone(),
            };
            let audio = read_mono_16k_wav(&wav_path)
                .unwrap_or_else(|error| panic!("read {}: {error}", wav_path.display()));
            let session_id = format!("phase10-{index}-{id}");
            let stream_id = format!("phase10-stream-{index}");
            let before_events = sink.transcripts.lock().unwrap().len();
            let before_metrics = sink.metrics.lock().unwrap().len();
            let before_errors = sink.errors.lock().unwrap().len();
            let job = WavJob {
                session_id: session_id.clone(),
                stream_id: stream_id.clone(),
                wav_path: wav_path.to_string_lossy().to_string(),
                samples: audio.samples,
                sample_rate: audio.sample_rate,
                model: spec,
                recognition_language: language.clone(),
                backend,
                device_index: 0,
                realtime_paced,
                cancel: manager.cancel_token(),
            };
            let ack = manager.start_wav(job).expect("start wav job");
            ack.blocking_recv()
                .expect("worker ack")
                .expect("worker accepted job");
            let mut waited_ms = 0u32;
            while manager.is_busy() && waited_ms < 180_000 {
                thread::sleep(Duration::from_millis(10));
                waited_ms += 10;
            }
            assert!(
                !manager.is_busy(),
                "case {id} did not finish within 180 seconds"
            );

            let events: Vec<TranscriptEvent> = sink.transcripts.lock().unwrap()[before_events..]
                .iter()
                .filter(|event| event.session_id == session_id)
                .cloned()
                .collect();
            let metrics = sink.metrics.lock().unwrap()[before_metrics..].to_vec();
            let errors = sink.errors.lock().unwrap()[before_errors..].to_vec();
            let finals: Vec<&TranscriptEvent> =
                events.iter().filter(|event| event.is_final).collect();
            let final_segments: Vec<String> =
                finals.iter().map(|event| event.text.clone()).collect();
            let partial_events = events.iter().filter(|event| !event.is_final).count();
            let word_count: usize = finals
                .iter()
                .filter_map(|event| event.words.as_ref())
                .map(Vec::len)
                .sum();
            let first_word_start_ms: Option<u64> = finals
                .iter()
                .filter_map(|event| event.words.as_ref())
                .flat_map(|words| words.first())
                .map(|word| word.start_ms)
                .min();
            let last_word_end_ms: Option<u64> = finals
                .iter()
                .filter_map(|event| event.words.as_ref())
                .flat_map(|words| words.last())
                .map(|word| word.end_ms)
                .max();
            let final_with_words = finals
                .iter()
                .filter(|event| event.words.as_ref().is_some_and(|words| !words.is_empty()))
                .count();
            let recognition_language = finals
                .iter()
                .find_map(|event| event.recognition_language.clone())
                .or_else(|| {
                    events
                        .iter()
                        .find_map(|event| event.recognition_language.clone())
                });
            let status = manager.status();
            let last_metrics = metrics.last();

            // Validate the real-audio transcript through the same SQLite
            // persistence and export renderers used by History, including
            // language metadata and Unicode text.
            let started_at = crate::platform::now_ms() as i64;
            validation_db
                .create_session(&crate::storage::NewSessionRecord {
                    id: session_id.clone(),
                    title: format!("Phase 10 validation {id}"),
                    source_application: Some("FLEURS validation".to_string()),
                    source_process_id: None,
                    source_microphone: None,
                    source_executable: None,
                    model_id: Some(model_id.to_string()),
                    recognition_language: Some(language.clone()),
                    engine_id: crate::storage::DEFAULT_ENGINE_ID.to_string(),
                    started_at,
                })
                .expect("create validation session");
            for event in &finals {
                validation_db
                    .insert_final_segment(event)
                    .expect("persist final segment");
            }
            let detail = validation_db
                .get_session_detail(&session_id)
                .expect("session detail");
            assert_eq!(detail.segments.len(), finals.len());
            assert_eq!(
                detail.session.recognition_language.as_deref(),
                Some(language.as_str())
            );
            // Manual-only sessions must never populate detection metadata.
            assert_eq!(detail.session.detected_language, None);
            assert_eq!(detail.session.model_id.as_deref(), Some(model_id));
            let exported_json = crate::export::render_json(&detail, started_at);
            let parsed_export: serde_json::Value =
                serde_json::from_str(&exported_json).expect("parse JSON export");
            assert_eq!(parsed_export["session"]["modelId"], model_id);
            assert_eq!(parsed_export["session"]["recognitionLanguage"], language);
            assert!(parsed_export["session"].get("detectedLanguage").is_none());
            assert_eq!(
                parsed_export["segments"].as_array().map(Vec::len),
                Some(finals.len())
            );
            let exported_txt =
                crate::export::render_txt(&detail, &crate::export::ExportOptions::default());
            let exported_srt = crate::export::render_srt(&detail);
            let exported_vtt = crate::export::render_vtt(&detail);
            assert!(exported_txt.contains(&format!("Recognition language: {language}")));
            assert!(!exported_txt.contains("Detected language"));
            assert!(exported_vtt.starts_with("WEBVTT\n\n"));
            for event in &finals {
                let text = event.text.trim();
                if text.is_empty() {
                    continue;
                }
                assert!(exported_txt.contains(text), "TXT missing {text}");
                assert!(exported_srt.contains(text), "SRT missing {text}");
                let escaped: String = text
                    .chars()
                    .map(|ch| match ch {
                        '&' => "&amp;".to_string(),
                        '<' => "&lt;".to_string(),
                        '>' => "&gt;".to_string(),
                        other => other.to_string(),
                    })
                    .collect();
                assert!(exported_vtt.contains(&escaped), "VTT missing {text}");
            }

            results.push(serde_json::json!({
                "id": id,
                "language": language,
                "routed_model_id": routed_model_id,
                "used_model_id": model_id,
                "backend_requested": format!("{backend:?}"),
                "realtime_paced": realtime_paced,
                "wav": wav_path.to_string_lossy(),
                "recognition_language": recognition_language,
                "reference": case["reference"],
                "final_segments": final_segments,
                "final_text": final_segments.join(" "),
                "final_events": finals.len(),
                "partial_events": partial_events,
                "word_count": word_count,
                "final_with_words": final_with_words,
                "first_word_start_ms": first_word_start_ms,
                "last_word_end_ms": last_word_end_ms,
                "event_count": events.len(),
                "metrics": last_metrics,
                "active_backend": status.active_backend,
                "status_model_id": status.model_id,
                "load_time_ms": status.load_time_ms,
                "model_load_ms": status.model_id.as_ref().and(status.load_time_ms),
                "process_rss_mb": crate::platform::process_rss_mb(),
                "gpu_memory_used_mb": crate::platform::gpu_memory_used_mb(),
                "errors": errors,
                "waited_ms": waited_ms,
                "history_segments": detail.segments.len(),
                "export_verified": true,
            }));
        }

        let report = serde_json::json!({
            "runtime_version": manager.status().runtime_version,
            "model_id": MULTILINGUAL_MODEL_ID,
            "model_path": multilingual_model_path,
            "results": results,
        });
        if let Ok(out_path) = std::env::var("VOXEN_PHASE10_REPORT_OUT") {
            std::fs::write(
                &out_path,
                serde_json::to_string_pretty(&report).expect("serialize report"),
            )
            .expect("write report");
        }
        eprintln!("{}", serde_json::to_string_pretty(&report).expect("report"));
        for result in report["results"].as_array().expect("results") {
            let text = result["final_text"].as_str().unwrap_or("");
            assert!(
                !text.trim().is_empty(),
                "case {} produced no final transcript: errors={}",
                result["id"],
                result["errors"]
            );
        }
        drop(manager);
    }

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repo root")
            .to_path_buf()
    }

    // Feed the same local speech fixture at real-time pace. Discard each
    // session's test events so the recorder cannot masquerade as an ASR leak.
    #[test]
    #[ignore = "Requires local English model, runtime, and a mono 16 kHz speech WAV"]
    fn sustained_model_reuse() {
        use crate::events::RecordingEventSink;
        use crate::models::ModelRegistry;
        let env_path = |key| PathBuf::from(std::env::var_os(key).expect(key));
        let path = env_path("VOXEN_SOAK_WAV");
        let audio = crate::audio::wav::read_mono_16k_wav(&path).expect("speech fixture");
        assert!(!audio.samples.is_empty());
        let rounds = std::env::var("VOXEN_SOAK_ROUNDS")
            .unwrap_or_else(|_| "250".into())
            .parse::<usize>()
            .unwrap();
        assert!(rounds > 0);
        let backend = std::env::var("VOXEN_SOAK_BACKEND").unwrap();
        let preference = match backend.as_str() {
            "cuda" => BackendPreference::Cuda,
            "cpu" => BackendPreference::Cpu,
            _ => panic!("select cpu or cuda"),
        };
        let dir = tempfile::tempdir().unwrap();
        let mut paths = AppPaths::from_dirs(dir.path().join("config"), dir.path().join("data"));
        paths.ensure_directories().unwrap();
        paths.models_dir = env_path("VOXEN_MODELS_DIR");
        let registry = ModelRegistry::new(paths.models_dir.clone());
        let descriptor = registry.descriptor(PRIMARY_MODEL_ID).unwrap();
        let spec = ModelLoadSpec {
            model_id: descriptor.id.clone(),
            path: registry.model_path(descriptor),
            expected_size: descriptor.size_bytes,
            expected_sha256: descriptor.sha256.clone(),
            filename: descriptor.filename.clone(),
        };
        let sink = Arc::new(RecordingEventSink::new());
        let manager = AsrManager::new(paths, true, preference, sink.clone());
        for i in 1..=rounds {
            let session_id = format!("soak-{i}");
            let job = WavJob {
                session_id: session_id.clone(),
                stream_id: format!("stream-{i}"),
                wav_path: path.to_string_lossy().into_owned(),
                samples: audio.samples.clone(),
                sample_rate: audio.sample_rate,
                model: spec.clone(),
                recognition_language: "en".into(),
                backend: preference,
                device_index: 0,
                realtime_paced: true,
                cancel: manager.cancel_token(),
            };
            manager
                .start_wav(job)
                .unwrap()
                .blocking_recv()
                .unwrap()
                .unwrap();
            let deadline =
                Instant::now() + Duration::from_secs(120 + audio.samples.len() as u64 / 8000);
            while manager.is_busy() {
                assert!(Instant::now() < deadline, "session {i} stalled");
                thread::sleep(Duration::from_millis(10));
            }
            assert!(sink.errors.lock().unwrap().is_empty(), "session {i} failed");
            let metrics = sink.metrics.lock().unwrap().pop().expect("ASR metrics");
            assert_eq!(metrics.active_backend, backend);
            assert_eq!(metrics.session_id, session_id);
            assert!(!metrics.cancelled && metrics.final_events > 0);
            assert_eq!(metrics.processed_audio_ms, metrics.audio_duration_ms);
            assert!(sink
                .transcripts
                .lock()
                .unwrap()
                .iter()
                .any(|e| e.is_final && !e.text.trim().is_empty()));
            println!(
                "SOAK {i} {} {} {} {}",
                metrics.wall_time_ms,
                metrics.first_text_latency_ms.unwrap(),
                metrics.finalization_latency_ms.unwrap(),
                metrics.final_events
            );
            sink.transcripts.lock().unwrap().clear();
            sink.statuses.lock().unwrap().clear();
            sink.metrics.lock().unwrap().clear();
        }
        let status = manager
            .unload_model()
            .unwrap()
            .blocking_recv()
            .unwrap()
            .unwrap();
        assert!(!status.engine_loaded && !status.model_ready);
        println!("UNLOADED {rounds}");
        // Allow external GPU counters to refresh before process teardown.
        thread::sleep(Duration::from_secs(5));
    }

    fn run_real_wav_worker(preference: BackendPreference) {
        use crate::audio::wav::read_mono_16k_wav;
        use crate::events::RecordingEventSink;
        use crate::models::ModelRegistry;

        let repo = repo_root();
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut paths = AppPaths::from_dirs(tmp.path().join("config"), tmp.path().join("data"));
        paths.models_dir = repo.join("research/benchmark/models/gguf");
        let wav_path =
            repo.join("research/benchmark/datasets/librispeech_subset/1089-134691-0001.wav");
        let audio = read_mono_16k_wav(&wav_path).expect("wav");
        let registry = ModelRegistry::new(paths.models_dir.clone());
        let descriptor = registry
            .descriptor(PRIMARY_MODEL_ID)
            .expect("descriptor")
            .clone();
        let spec = ModelLoadSpec {
            model_id: descriptor.id.clone(),
            path: registry.model_path(&descriptor),
            expected_size: descriptor.size_bytes,
            expected_sha256: descriptor.sha256.clone(),
            filename: descriptor.filename.clone(),
        };
        let sink = Arc::new(RecordingEventSink::new());
        let manager = AsrManager::new(
            paths,
            true,
            preference,
            Arc::clone(&sink) as SharedEventSink,
        );
        let session_id = "phase2-test-session".to_string();
        let stream_id = "phase2-test-stream".to_string();
        let job = WavJob {
            session_id: session_id.clone(),
            stream_id: stream_id.clone(),
            wav_path: wav_path.to_string_lossy().to_string(),
            samples: audio.samples,
            sample_rate: audio.sample_rate,
            model: spec,
            recognition_language: "en".to_string(),
            backend: preference,
            device_index: 0,
            realtime_paced: true,
            cancel: manager.cancel_token(),
        };
        let ack = manager.start_wav(job).expect("start job");
        ack.blocking_recv().expect("ack").expect("accepted");
        let mut waited = 0u32;
        while manager.is_busy() && waited < 400 {
            thread::sleep(Duration::from_millis(50));
            waited += 1;
        }
        assert!(!manager.is_busy(), "worker did not finish in time");
        let status = manager.status();
        eprintln!("STATUS: {status:#?}");
        let events = sink.transcripts.lock().unwrap().clone();
        let metrics = sink.metrics.lock().unwrap().clone();
        eprintln!("TRANSCRIPT EVENTS: {}", events.len());
        if let Some(first) = events.first() {
            eprintln!(
                "FIRST EVENT: seq={} final={} rev={} seg={} start={} end={} text={:?}",
                first.seq,
                first.is_final,
                first.revision,
                first.segment_id,
                first.start_ms,
                first.end_ms,
                first.text
            );
        }
        for event in events.iter().filter(|e| e.is_final) {
            eprintln!(
                "FINAL EVENT: seq={} rev={} seg={} start={} end={} words={} text={:?}",
                event.seq,
                event.revision,
                event.segment_id,
                event.start_ms,
                event.end_ms,
                event.words.as_ref().map_or(0, Vec::len),
                event.text
            );
            if let Some(words) = &event.words {
                for word in words.iter().take(4) {
                    eprintln!(
                        "  word {:?} {}..{}ms conf={:?}",
                        word.text, word.start_ms, word.end_ms, word.confidence
                    );
                }
            }
        }
        if let Some(metrics) = metrics.last() {
            eprintln!(
                "METRICS: {}",
                serde_json::to_string_pretty(metrics).expect("metrics json")
            );
        }
        let finals: Vec<_> = events.iter().filter(|e| e.is_final).collect();
        assert!(!finals.is_empty(), "no final transcript events");
        let combined: String = finals
            .iter()
            .map(|e| e.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let normalized = combined.to_lowercase().replace(['.', ','], "");
        assert!(
            normalized.contains(
                "for a full hour he had paced up and down waiting but he could wait no longer"
            ),
            "unexpected transcript: {combined}"
        );
        assert!(
            events.iter().any(|e| !e.is_final),
            "expected partial events"
        );
        let metrics = metrics.last().expect("metrics");
        assert!(metrics.partial_events > 0);
        assert!(metrics.final_events >= 1);
        assert!(metrics.first_text_latency_ms.is_some());
        assert!(metrics.finalization_latency_ms.is_some());
        assert!(metrics.processed_audio_ms >= 5000);
        if preference == BackendPreference::Cpu {
            assert_eq!(status.active_backend.as_deref(), Some("cpu"));
            assert!(!status.cuda_initialized);
        } else {
            assert_eq!(status.active_backend.as_deref(), Some("cuda"));
            assert!(status.cuda_initialized);
        }
        assert!(status.model_ready);
        drop(manager);
    }

    #[test]
    #[ignore = "requires installed NeMo runtime + Nemotron model; streams a real WAV on CUDA"]
    fn real_wav_cuda_end_to_end() {
        run_real_wav_worker(BackendPreference::Auto);
    }

    #[test]
    #[ignore = "requires installed NeMo runtime + Nemotron model; streams a real WAV on CPU"]
    fn real_wav_cpu_end_to_end() {
        run_real_wav_worker(BackendPreference::Cpu);
    }
}
