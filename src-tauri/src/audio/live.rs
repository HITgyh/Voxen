//! Live capture orchestration: a supervisor thread coordinates the Windows
//! process-loopback capture thread, a dedicated audio-processing/VAD thread,
//! and the existing ASR worker. All queues are bounded; capture never waits on
//! processing or inference.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::asr::worker::{AsrManager, LiveAsrControl, LiveAudioInput, LiveJob, ModelLoadSpec};
use crate::audio::capture::{
    capture_format, is_recoverable_capture_code, CaptureErrorInfo, CaptureMetrics,
    CaptureRecoveryDiagnostics, CaptureSnapshot, CaptureState, CaptureStatus, LiveSource,
    CAPTURE_SAMPLE_RATE,
};
use crate::audio::format::AudioConverter;
use crate::audio::ring::{default_ring, AudioRingConsumer, PopResult, RawAudioPacket, RingStats};
use crate::audio::vad::{
    locate_vad_runtime, SegmenterEvent, SileroVad, SpeechSegmenter, UtteranceEndReason, VadConfig,
    VadStatus, VAD_FRAME_SAMPLES,
};
#[cfg(target_os = "windows")]
use crate::audio::windows;
use crate::error::AppError;
use crate::events::SharedEventSink;
use crate::paths::AppPaths;
use crate::platform::now_ms;
use crate::sessions::SessionManager;
use crate::settings::BackendPreference;
use crate::storage::SessionStatus as StoredSessionStatus;

#[cfg(test)]
use crate::audio::capture::ApplicationSource;
pub const LIVE_QUEUE_CAPACITY: usize = 256;

#[derive(Debug, Clone)]
pub struct LiveSessionConfig {
    pub session_id: String,
    pub stream_id: String,
    pub source: LiveSource,
    pub model: ModelLoadSpec,
    pub recognition_language: String,
    pub backend: BackendPreference,
    pub device_index: u32,
    pub vad: VadConfig,
}

struct ActiveSession {
    stop: Arc<AtomicBool>,
    supervisor: JoinHandle<()>,
}

pub struct CaptureManager {
    pub(crate) start_guard: Mutex<()>,
    paths: AppPaths,
    asr: Arc<AsrManager>,
    sink: SharedEventSink,
    status: Arc<RwLock<CaptureStatus>>,
    metrics: Arc<RwLock<CaptureMetrics>>,
    active: Mutex<Option<ActiveSession>>,
    sessions: Option<Arc<SessionManager>>,
}

impl CaptureManager {
    pub fn new(paths: AppPaths, asr: Arc<AsrManager>, sink: SharedEventSink) -> Self {
        let vad_config = VadConfig::default();
        Self {
            start_guard: Mutex::new(()),
            paths,
            asr,
            sink,
            status: Arc::new(RwLock::new(CaptureStatus::idle())),
            metrics: Arc::new(RwLock::new(CaptureMetrics::empty(VadStatus::empty(
                &vad_config,
            )))),
            active: Mutex::new(None),
            sessions: None,
        }
    }

    /// Production constructor: wires the database-backed session manager into
    /// the capture lifecycle. `new` keeps Phase 3 tests/headless callers working
    /// without persistence side effects.
    pub fn with_session_manager(
        paths: AppPaths,
        asr: Arc<AsrManager>,
        sink: SharedEventSink,
        sessions: Arc<SessionManager>,
    ) -> Self {
        let mut manager = Self::new(paths, asr, sink);
        manager.sessions = Some(sessions);
        manager
    }

    pub fn status(&self) -> CaptureStatus {
        self.status
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn metrics(&self) -> CaptureMetrics {
        self.metrics
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn snapshot(&self) -> CaptureSnapshot {
        CaptureSnapshot {
            status: self.status(),
            metrics: self.metrics(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.reap_finished();
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    fn reap_finished(&self) {
        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = guard.as_ref() {
            if active.supervisor.is_finished() {
                if let Some(active) = guard.take() {
                    let _ = active.supervisor.join();
                }
            }
        }
    }

    pub fn start(&self, config: LiveSessionConfig) -> Result<CaptureSnapshot, AppError> {
        self.reap_finished();
        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_some() {
            return Err(AppError::new(
                "capture_busy",
                "A live capture session is already active. Stop it before starting another.",
            ));
        }
        if let Some(source) = config.source.app() {
            if !source.capture_supported {
                return Err(AppError::new(
                    "application_unavailable",
                    source.capture_support_reason.clone().unwrap_or_else(|| {
                        "The selected application cannot be captured.".to_string()
                    }),
                ));
            }
            #[cfg(target_os = "windows")]
            {
                if !windows::process_matches_source(source) {
                    return Err(AppError::new(
                    "application_unavailable",
                    format!(
                        "{} (PID {}) is no longer running or was replaced by another process. Refresh the application list and select it again.",
                        source.display_name, source.process_id
                    ),
                ));
                }
            }
        } else {
            crate::edition::require_microphone()?;
        }
        let session_id = config.session_id.clone();
        let stream_id = config.stream_id.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), AppError>>();

        {
            let mut status = self.status.write().unwrap_or_else(|e| e.into_inner());
            *status = CaptureStatus::idle();
            status.state = CaptureState::Starting;
            status.session_id = Some(session_id.clone());
            status.stream_id = Some(stream_id);
            match &config.source {
                LiveSource::Application(a) => status.application = Some(a.clone()),
                LiveSource::Microphone(m) => {
                    status.microphone = Some(m.clone());
                    status.scope = "microphone".into();
                    status.backend = "wasapi_input".into();
                }
            }
            status.started_at_ms = Some(now_ms());
            status.finished_at_ms = None;
            status.stop_reason = None;
            status.last_error = None;
            let snapshot = status.clone();
            drop(status);
            self.sink.capture_status(&snapshot);
        }
        {
            let mut metrics = self.metrics.write().unwrap_or_else(|e| e.into_inner());
            let mut vad = VadStatus::empty(&config.vad);
            vad.last_error = None;
            *metrics = CaptureMetrics::empty(vad);
            metrics.session_id = Some(session_id.clone());
            metrics.stream_id = Some(config.stream_id.clone());
            metrics.ring_capacity_frames = CAPTURE_SAMPLE_RATE as u64 * 30;
            metrics.asr_queue_capacity = LIVE_QUEUE_CAPACITY;
        }

        let ctx = SupervisorContext {
            paths: self.paths.clone(),
            asr: Arc::clone(&self.asr),
            sink: Arc::clone(&self.sink),
            status: Arc::clone(&self.status),
            metrics: Arc::clone(&self.metrics),
            config,
            stop: Arc::clone(&stop),
            ready_tx,
            sessions: self.sessions.clone(),
        };
        let supervisor = thread::Builder::new()
            .name("voxen-capture-session".to_string())
            .spawn(move || run_supervisor(ctx))
            .map_err(|error| {
                let failure = AppError::io("Failed to spawn capture supervisor thread", error);
                set_status(&self.status, &self.sink, |s| {
                    s.state = CaptureState::Error;
                    s.finished_at_ms = Some(now_ms());
                    s.last_error = Some(CaptureErrorInfo::new(
                        "capture_start_failed",
                        failure.message.clone(),
                        None,
                        false,
                    ));
                });
                failure
            })?;

        *guard = Some(ActiveSession {
            stop: stop.clone(),
            supervisor,
        });
        drop(guard);
        match ready_rx.recv_timeout(Duration::from_secs(25)) {
            Ok(Ok(())) => Ok(self.snapshot()),
            Ok(Err(error)) => Err(error),
            Err(_) => {
                stop.store(true, Ordering::SeqCst);
                Err(AppError::new(
                    "capture_start_timeout",
                    "Live capture did not become ready in time. The selected application or audio device may be unresponsive.",
                ))
            }
        }
    }

    #[cfg(target_os = "windows")]
    pub fn test_microphone(
        &self,
        mic: crate::audio::capture::Microphone,
    ) -> Result<CaptureSnapshot, AppError> {
        crate::edition::require_microphone()?;
        self.spawn_level_test(mic.clone(), move |cancel, ready, packet| {
            windows::mic::run(
                &mic,
                || cancel.load(Ordering::Acquire),
                |_| ready(),
                packet,
                Some(Duration::from_secs(5)),
            )
        })
    }

    // Keep the session lifecycle independent of device I/O so cancellation,
    // transient failures and immediate retries can be tested without audio.
    #[cfg(target_os = "windows")]
    fn spawn_level_test(
        &self,
        mic: crate::audio::capture::Microphone,
        run: impl FnOnce(
                &AtomicBool,
                &dyn Fn(),
                &mut dyn FnMut(RawAudioPacket),
            ) -> Result<(), CaptureErrorInfo>
            + Send
            + 'static,
    ) -> Result<CaptureSnapshot, AppError> {
        self.reap_finished();
        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_some() {
            return Err(AppError::new(
                "capture_busy",
                "Stop capture before testing.",
            ));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let status = self.status.clone();
        let sink = self.sink.clone();
        let metrics = self.metrics.clone();
        let mut initial = CaptureStatus::idle();
        initial.scope = "microphone_test".into();
        initial.backend = "wasapi_input".into();
        initial.microphone = Some(mic);
        initial.state = CaptureState::Starting;
        initial.started_at_ms = Some(now_ms());
        initial.stream_id = Some(uuid::Uuid::new_v4().to_string());
        let (tx, rx) = mpsc::channel();
        let supervisor = thread::Builder::new()
            .name("voxen-mic-test".into())
            .spawn(move || {
                if rx.recv().is_err() {
                    return;
                }
                let mut last = Instant::now();
                let mut peak = 0f32;
                let result = run(
                    &cancel,
                    &|| {
                        set_status(&status, &sink, |s| {
                            if !cancel.load(Ordering::Acquire) {
                                s.state = CaptureState::Capturing
                            }
                        });
                    },
                    &mut |packet| {
                        if cancel.load(Ordering::Acquire) {
                            return;
                        }
                        for pair in packet.data.as_chunks::<2>().0 {
                            peak = peak.max(
                                i16::from_le_bytes([pair[0], pair[1]]).unsigned_abs() as f32
                                    / 32768.,
                            );
                        }
                        if last.elapsed() >= Duration::from_millis(80) {
                            let mut m = metrics.write().unwrap_or_else(|e| e.into_inner());
                            m.peak_level = peak;
                            m.updated_at_ms = now_ms();
                            let snapshot = m.clone();
                            drop(m);
                            sink.capture_metrics(&snapshot);
                            last = Instant::now();
                            peak = 0.;
                        }
                    },
                );
                // Stop can race a final device read. Do not surface a disconnect
                // caused by cancellation as a new error on the next test.
                set_status(&status, &sink, |s| {
                    let error = result
                        .err()
                        .filter(|e| e.code != "mic_unavailable" || !cancel.load(Ordering::Acquire));
                    s.finished_at_ms = Some(now_ms());
                    s.state = if error.is_some() {
                        CaptureState::Error
                    } else {
                        CaptureState::Idle
                    };
                    s.last_error = error;
                });
            })
            .map_err(|e| AppError::io("Cannot start microphone test", e))?;
        *guard = Some(ActiveSession { stop, supervisor });
        let mut metrics = CaptureMetrics::empty(VadStatus::empty(&VadConfig::default()));
        metrics.stream_id = initial.stream_id.clone();
        *self.metrics.write().unwrap_or_else(|e| e.into_inner()) = metrics;
        set_status(&self.status, &self.sink, |s| *s = initial);
        let snapshot = self.snapshot();
        let _ = tx.send(());
        Ok(snapshot)
    }

    pub fn stop(&self) -> bool {
        let session_to_mark = {
            let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
            let Some(active) = guard.as_ref() else {
                return false;
            };
            active.stop.store(true, Ordering::SeqCst);
            let mut status = self.status.write().unwrap_or_else(|e| e.into_inner());
            if matches!(
                status.state,
                CaptureState::Starting | CaptureState::Capturing
            ) {
                status.state = CaptureState::Stopping;
                status.updated_at_ms = now_ms();
                let snapshot = status.clone();
                let session_id = status.session_id.clone();
                drop(status);
                self.sink.capture_status(&snapshot);
                session_id
            } else {
                None
            }
        };
        if let (Some(sessions), Some(session_id)) = (self.sessions.as_ref(), session_to_mark) {
            let _ = sessions.mark_stopping(&session_id);
        }
        true
    }

    /// Blocking wait used by tests and graceful shutdown.
    pub fn wait_until_idle(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            self.reap_finished();
            let active = self
                .active
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some();
            if !active {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for CaptureManager {
    fn drop(&mut self) {
        if let Ok(guard) = self.active.lock() {
            if let Some(active) = guard.as_ref() {
                active.stop.store(true, Ordering::SeqCst);
            }
        }
    }
}

struct SupervisorContext {
    paths: AppPaths,
    asr: Arc<AsrManager>,
    sink: SharedEventSink,
    status: Arc<RwLock<CaptureStatus>>,
    metrics: Arc<RwLock<CaptureMetrics>>,
    config: LiveSessionConfig,
    stop: Arc<AtomicBool>,
    ready_tx: mpsc::Sender<Result<(), AppError>>,
    sessions: Option<Arc<SessionManager>>,
}

fn set_status(
    status: &Arc<RwLock<CaptureStatus>>,
    sink: &SharedEventSink,
    mutate: impl FnOnce(&mut CaptureStatus),
) {
    let snapshot = {
        let mut guard = status.write().unwrap_or_else(|e| e.into_inner());
        mutate(&mut guard);
        guard.updated_at_ms = now_ms();
        guard.clone()
    };
    sink.capture_status(&snapshot);
}

fn fail_setup(
    status: &Arc<RwLock<CaptureStatus>>,
    sink: &SharedEventSink,
    error: AppError,
    ready_tx: &mpsc::Sender<Result<(), AppError>>,
) {
    let info = CaptureErrorInfo::new(error.code.clone(), error.message.clone(), None, false);
    set_status(status, sink, |s| {
        s.state = CaptureState::Error;
        s.finished_at_ms = Some(now_ms());
        s.stop_reason = Some(info.code.clone());
        s.last_error = Some(info);
    });
    let _ = ready_tx.send(Err(error));
}

const MAX_RECOVERY_ATTEMPTS: u32 = 4;

/// Bounded recovery backoff: attempt 1 immediately, then 1 s, 2 s, 4 s.
pub fn recovery_retry_delay_ms(attempt: u32) -> u64 {
    match attempt {
        0 | 1 => 0,
        2 => 1_000,
        3 => 2_000,
        _ => 4_000,
    }
}

fn sleep_interruptible(stop: &AtomicBool, duration: Duration) -> bool {
    if duration.is_zero() {
        return !stop.load(Ordering::SeqCst);
    }
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        if stop.load(Ordering::SeqCst) {
            return false;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        thread::sleep(remaining.min(Duration::from_millis(50)));
    }
    !stop.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoveryAction {
    Retry,
    Exhausted,
    TargetExited,
}

struct CancelOnExit(Arc<AtomicBool>);
impl Drop for CancelOnExit {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

fn run_supervisor(ctx: SupervisorContext) {
    // A detached endpoint worker must also stop if the supervisor unwinds.
    let _cancel_on_exit = CancelOnExit(ctx.stop.clone());
    let SupervisorContext {
        paths,
        asr,
        sink,
        status,
        metrics,
        config,
        stop,
        ready_tx,
        sessions,
    } = ctx;

    // 1. Locate the VAD runtime once. Each capture attempt loads a fresh VAD
    //    instance (resetting recurrent state) from these paths.
    let vad_runtime = match locate_vad_runtime(&paths) {
        Ok(runtime) => runtime,
        Err(error) => {
            fail_setup(&status, &sink, error, &ready_tx);
            return;
        }
    };

    // 2. Start the existing ASR worker in live mode once. The loaded model,
    //    CUDA runtime, recognizer and live job are preserved across recovery.
    let (tx, rx) = mpsc::sync_channel::<LiveAudioInput>(LIVE_QUEUE_CAPACITY);
    let queue_depth = Arc::new(AtomicUsize::new(0));
    let asr_control = Arc::new(LiveAsrControl::new());
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let job = LiveJob {
        session_id: config.session_id.clone(),
        stream_id: config.stream_id.clone(),
        model: config.model.clone(),
        recognition_language: config.recognition_language.clone(),
        backend: config.backend,
        device_index: config.device_index,
        rx,
        queue_depth: Arc::clone(&queue_depth),
        cancel: asr.cancel_token(),
        done: Some(done_tx),
        control: Arc::clone(&asr_control),
    };
    let ack = match asr.start_live(job) {
        Ok(receiver) => receiver,
        Err(error) => {
            fail_setup(&status, &sink, error, &ready_tx);
            return;
        }
    };
    match ack.blocking_recv() {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            let _ = done_rx.recv_timeout(Duration::from_secs(2));
            fail_setup(&status, &sink, error, &ready_tx);
            return;
        }
        Err(_) => {
            let error = AppError::internal("ASR worker did not acknowledge the live session.");
            fail_setup(&status, &sink, error, &ready_tx);
            return;
        }
    }

    let session_started_at_ms = now_ms();
    let mut timeline_sample: u64 = 0;
    let mut utterance_index: u64 = 0;
    let mut ring_base = RingStats::default();
    let mut recovery = CaptureRecoveryDiagnostics {
        max_attempts: MAX_RECOVERY_ATTEMPTS,
        selected_process_identity: config.source.app().map(|a| a.application_id.clone()),
        session_id: Some(config.session_id.clone()),
        asr_state: Some("streaming".to_string()),
        ..Default::default()
    };
    let mut recovery_active = false;
    let mut capture_lost_at_ms: Option<u64> = None;
    let mut timeline_gap_anchor_ms = session_started_at_ms;
    #[allow(unused_assignments)]
    let mut last_attempt_format = None;
    #[allow(unused_assignments)]
    let mut last_attempt_endpoint = None;
    let mut attempt_source = config.source.clone();
    let mut ready_sent = false;
    let mut pending_delay_ms: u64 = 0;
    let mut fatal_error: Option<CaptureErrorInfo> = None;
    let mut final_state = CaptureState::Idle;
    let mut processing_panicked = false;

    'capture_session: loop {
        if pending_delay_ms > 0 {
            if !sleep_interruptible(&stop, Duration::from_millis(pending_delay_ms)) {
                break 'capture_session;
            }
            pending_delay_ms = 0;
        }

        let vad = match SileroVad::load(&vad_runtime.model_path, &vad_runtime.onnxruntime_dll) {
            Ok(vad) => vad,
            Err(error) => {
                if !recovery_active && !ready_sent {
                    fail_setup(&status, &sink, error, &ready_tx);
                    close_live_queue(tx);
                    let _ = done_rx.recv_timeout(Duration::from_secs(3));
                    return;
                }
                fatal_error = Some(CaptureErrorInfo::new(
                    error.code,
                    error.message,
                    None,
                    false,
                ));
                final_state = if recovery_active {
                    CaptureState::ReconnectFailed
                } else {
                    CaptureState::Error
                };
                break 'capture_session;
            }
        };
        {
            let mut m = metrics.write().unwrap_or_else(|e| e.into_inner());
            m.vad.model_loaded = true;
            m.vad.model_path = Some(vad_runtime.model_path.to_string_lossy().to_string());
            m.vad.frame_ms = config.vad.frame_ms;
            m.vad.threshold = config.vad.threshold;
            m.vad.min_speech_ms = config.vad.min_speech_ms;
            m.vad.endpoint_silence_ms = config.vad.endpoint_silence_ms;
            m.vad.pre_roll_ms = config.vad.pre_roll_ms;
            m.vad.post_roll_ms = config.vad.post_roll_ms;
            m.vad.max_speech_ms = config.vad.max_speech_ms;
        }

        // Continue the global 16 kHz timeline monotonically across interruption
        // gaps without feeding fabricated samples into the recognizer.
        let spawn_now = now_ms();
        let gap_ms = if recovery_active {
            spawn_now.saturating_sub(timeline_gap_anchor_ms)
        } else {
            0
        };
        let timeline_start_sample = timeline_sample.saturating_add(gap_ms.saturating_mul(16));
        timeline_sample = timeline_start_sample;
        timeline_gap_anchor_ms = spawn_now;

        let (producer, consumer) = default_ring(CAPTURE_SAMPLE_RATE);
        let initial_metrics = metrics.read().unwrap_or_else(|e| e.into_inner()).clone();
        let processing_args = ProcessingArgs {
            consumer,
            vad,
            vad_config: config.vad.clone(),
            tx: tx.clone(),
            queue_depth: Arc::clone(&queue_depth),
            stop: Arc::clone(&stop),
            asr_control: Arc::clone(&asr_control),
            metrics: Arc::clone(&metrics),
            sink: Arc::clone(&sink),
            session_id: config.session_id.clone(),
            session_started_at_ms,
            initial_metrics,
            timeline_start_sample,
            utterance_index_start: utterance_index,
            ring_base: ring_base.clone(),
        };
        let processing_thread = match thread::Builder::new()
            .name("voxen-audio-processing".to_string())
            .spawn(move || Processor::new(processing_args).run())
        {
            Ok(handle) => handle,
            Err(error) => {
                fatal_error = Some(CaptureErrorInfo::new(
                    "processing_failed",
                    format!("Failed to spawn audio processing thread: {error}"),
                    Some("Restart capture."),
                    false,
                ));
                final_state = CaptureState::Error;
                break 'capture_session;
            }
        };

        #[cfg(target_os = "windows")]
        let capture = match windows::spawn_capture(attempt_source.clone(), producer, stop.clone()) {
            Ok(handle) => handle,
            Err(error) => {
                let _ = processing_thread.join();
                fatal_error = Some(CaptureErrorInfo::new(
                    error.code,
                    error.message,
                    Some("Restart capture."),
                    false,
                ));
                final_state = CaptureState::Error;
                break 'capture_session;
            }
        };
        #[cfg(not(target_os = "windows"))]
        {
            drop(producer);
            let _ = processing_thread.join();
            close_live_queue(tx);
            let _ = done_rx.recv_timeout(Duration::from_secs(5));
            fail_setup(
                &status,
                &sink,
                AppError::unsupported("Application audio capture is only implemented on Windows."),
                &ready_tx,
            );
            return;
        }

        #[cfg(target_os = "windows")]
        let setup = match capture.setup_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(setup)) => setup,
            Ok(Err(info)) => {
                let _ = stop_capture_processing(processing_thread, Some(capture));
                if !recovery_active && !ready_sent {
                    set_status(&status, &sink, |s| {
                        s.state = CaptureState::Error;
                        s.finished_at_ms = Some(now_ms());
                        s.stop_reason = Some(info.code.clone());
                        s.last_error = Some(info.clone());
                    });
                    close_live_queue(tx);
                    let _ = asr.stop_transcription();
                    let _ = done_rx.recv_timeout(Duration::from_secs(5));
                    let _ = ready_tx.send(Err(AppError::new(info.code, info.message)));
                    return;
                }
                match recovery_next(
                    &status,
                    &sink,
                    &config,
                    &mut recovery,
                    &mut capture_lost_at_ms,
                    &mut attempt_source,
                    &mut pending_delay_ms,
                    info,
                ) {
                    RecoveryAction::Retry => continue 'capture_session,
                    RecoveryAction::Exhausted => {
                        fatal_error = Some(reconnect_failed_error(&config, &recovery, None));
                        final_state = CaptureState::ReconnectFailed;
                        break 'capture_session;
                    }
                    RecoveryAction::TargetExited => {
                        fatal_error = Some(target_exited_error(&config));
                        final_state = CaptureState::TargetProcessExited;
                        break 'capture_session;
                    }
                }
            }
            Err(_) => {
                capture.stop.store(true, Ordering::SeqCst);
                let _ = stop_capture_processing(processing_thread, Some(capture));
                let info = CaptureErrorInfo::new(
                    "capture_start_timeout",
                    "Process-loopback activation did not complete in time.",
                    Some("Make sure the application is still playing audio, then select and confirm the source again."),
                    recovery_active,
                );
                if !recovery_active && !ready_sent {
                    set_status(&status, &sink, |s| {
                        s.state = CaptureState::Error;
                        s.finished_at_ms = Some(now_ms());
                        s.stop_reason = Some(info.code.clone());
                        s.last_error = Some(info.clone());
                    });
                    close_live_queue(tx);
                    let _ = asr.stop_transcription();
                    let _ = done_rx.recv_timeout(Duration::from_secs(5));
                    let _ = ready_tx.send(Err(AppError::new(info.code, info.message)));
                    return;
                }
                match recovery_next(
                    &status,
                    &sink,
                    &config,
                    &mut recovery,
                    &mut capture_lost_at_ms,
                    &mut attempt_source,
                    &mut pending_delay_ms,
                    info,
                ) {
                    RecoveryAction::Retry => continue 'capture_session,
                    RecoveryAction::Exhausted => {
                        fatal_error = Some(reconnect_failed_error(&config, &recovery, None));
                        final_state = CaptureState::ReconnectFailed;
                        break 'capture_session;
                    }
                    RecoveryAction::TargetExited => {
                        fatal_error = Some(target_exited_error(&config));
                        final_state = CaptureState::TargetProcessExited;
                        break 'capture_session;
                    }
                }
            }
        };

        #[cfg(target_os = "windows")]
        {
            let attempt_format = setup.system_mix_format;
            let attempt_endpoint = setup.endpoint_id.clone();
            last_attempt_format = attempt_format;
            last_attempt_endpoint = attempt_endpoint.clone();
            if recovery_active {
                recovery.audio_format_after = attempt_format;
                recovery.activation_result = Some("activated".to_string());
                recovery.audio_gap_ms =
                    now_ms().saturating_sub(capture_lost_at_ms.unwrap_or_else(now_ms));
                set_status(&status, &sink, |s| {
                    s.state = CaptureState::Resuming;
                    s.system_mix_format = setup.system_mix_format;
                    s.system_mix_format_note = setup.system_mix_format_note.clone();
                    s.last_error = None;
                    s.recovery = Some(recovery.clone());
                });
            } else {
                set_status(&status, &sink, |s| {
                    s.state = CaptureState::Capturing;
                    s.system_mix_format = setup.system_mix_format;
                    s.system_mix_format_note = setup.system_mix_format_note.clone();
                    s.last_error = None;
                    s.recovery = None;
                });
                if let Some(sessions) = sessions.as_ref() {
                    let _ = sessions.mark_recording(&config.session_id);
                }
                let _ = ready_tx.send(Ok(()));
                ready_sent = true;
            }

            let base_packets = {
                let m = metrics.read().unwrap_or_else(|e| e.into_inner());
                (m.packets_popped, m.silent_packets)
            };
            let mut confirmed = !recovery_active;
            while !processing_thread.is_finished() {
                // Live device diagnostics: Process Loopback may remain valid
                // across a default-output change. Record the observation
                // without rebuilding capture when packets keep flowing.
                while let Ok(notification) = capture.device_rx.try_recv() {
                    if let Some(previous) = notification.previous_endpoint_id.clone() {
                        recovery.previous_endpoint_id = Some(previous);
                    }
                    recovery.new_endpoint_id = notification.new_endpoint_id.clone();
                    recovery.notification_timestamp_ms = notification.notification_at_ms;
                    recovery.last_notification = Some(notification.last_kind.clone());
                    recovery.notification_mode = Some(notification.notification_mode.clone());
                    recovery.selected_process_identity =
                        config.source.app().map(|a| a.application_id.clone());
                    recovery.session_id = Some(config.session_id.clone());
                    if recovery.audio_format_before.is_none() {
                        recovery.audio_format_before = last_attempt_format;
                    }
                    recovery.audio_format_after = last_attempt_format;
                    if notification.capture_continued {
                        recovery.endpoint_change_observed_capture_continued = true;
                        recovery.rebuild_required = Some(false);
                        last_attempt_endpoint = notification.new_endpoint_id.clone();
                    }
                    set_status(&status, &sink, |s| {
                        if !recovery_active {
                            s.last_error = None;
                        }
                        s.recovery = Some(recovery.clone());
                    });
                }
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                if recovery_active && !confirmed {
                    let (popped, silent, dropped) = {
                        let m = metrics.read().unwrap_or_else(|e| e.into_inner());
                        (m.packets_popped, m.silent_packets, m.dropped_frames)
                    };
                    if popped > base_packets.0 {
                        let now = now_ms();
                        let elapsed = recovery
                            .reconnect_started_at_ms
                            .map(|start| now.saturating_sub(start))
                            .unwrap_or(0);
                        recovery.first_packet_after_recovery_ms = Some(elapsed);
                        recovery.reconnect_duration_ms = Some(elapsed);
                        recovery.audio_gap_ms = now.saturating_sub(
                            capture_lost_at_ms
                                .unwrap_or(recovery.reconnect_started_at_ms.unwrap_or(now)),
                        );
                        recovery.gap_frames = recovery
                            .audio_gap_ms
                            .saturating_mul(CAPTURE_SAMPLE_RATE as u64)
                            / 1000;
                        recovery.dropped_frames = dropped;
                        let base_nonsilent = base_packets.0.saturating_sub(base_packets.1);
                        if popped.saturating_sub(silent) > base_nonsilent {
                            recovery.first_nonsilent_packet_after_recovery_ms = Some(elapsed);
                        }
                        recovery.activation_result = Some("packets_received".to_string());
                        recovery.asr_state = Some("streaming".to_string());
                        confirmed = true;
                        set_status(&status, &sink, |s| {
                            s.state = CaptureState::Reconnected;
                            s.last_error = None;
                            s.recovery = Some(recovery.clone());
                        });
                    }
                }
                thread::sleep(Duration::from_millis(20));
            }
            let processing_exit = processing_thread.join();
            match processing_exit {
                Ok(exit) => {
                    timeline_sample = exit.timeline_sample;
                    utterance_index = exit.next_utterance_index;
                    ring_base = exit.ring_cumulative;
                }
                Err(_) => processing_panicked = true,
            }
            let capture_was_finished = capture.thread.is_finished();
            if !capture_was_finished {
                capture.stop.store(true, Ordering::SeqCst);
            }
            let capture_outcome = capture.outcome_rx.recv_timeout(Duration::from_secs(6)).ok();
            let _ = capture.thread.join();

            if let Some(outcome) = capture_outcome.as_ref() {
                if let Some(setup) = outcome.setup.as_ref() {
                    last_attempt_format = setup.system_mix_format;
                    last_attempt_endpoint = setup.endpoint_id.clone();
                }
                if let Some(notification) = outcome.device_notification.as_ref() {
                    recovery.last_notification = Some(notification.last_kind.clone());
                    recovery.new_endpoint_id = notification.new_endpoint_id.clone();
                    recovery.notification_timestamp_ms = notification.notification_at_ms;
                    recovery.notification_mode = Some(notification.notification_mode.clone());
                    if recovery.previous_endpoint_id.is_none() {
                        recovery.previous_endpoint_id = outcome
                            .setup
                            .as_ref()
                            .and_then(|setup| setup.endpoint_id.clone());
                    }
                    if notification.capture_continued {
                        recovery.endpoint_change_observed_capture_continued = true;
                        recovery.rebuild_required = Some(false);
                    }
                }
            }

            if stop.load(Ordering::SeqCst) {
                final_state = CaptureState::Idle;
                break 'capture_session;
            }
            if let Some(asr_error) = asr_control.failure() {
                fatal_error = Some(CaptureErrorInfo::new(
                    "asr_failed",
                    format!(
                        "Local ASR failed during live capture: {}",
                        asr_error.message
                    ),
                    Some("Check the engine status, then restart capture."),
                    false,
                ));
                final_state = CaptureState::Error;
                break 'capture_session;
            }
            if processing_panicked {
                fatal_error = Some(CaptureErrorInfo::new(
                    "processing_failed",
                    "The audio processing thread stopped unexpectedly.",
                    Some("Restart capture."),
                    false,
                ));
                final_state = CaptureState::Error;
                break 'capture_session;
            }

            let captured_error = capture_outcome
                .as_ref()
                .and_then(|outcome| outcome.error.clone());
            if captured_error
                .as_ref()
                .is_some_and(|error| error.code == "device_changed")
            {
                recovery.rebuild_required = Some(true);
                recovery.endpoint_change_observed_capture_continued = false;
                if recovery.new_endpoint_id.is_none() {
                    recovery.new_endpoint_id = windows::default_render_endpoint_id_inner().ok();
                }
            }
            let error = captured_error.unwrap_or_else(|| {
                CaptureErrorInfo::new(
                    "capture_thread_lost",
                    "The capture thread ended without reporting an outcome.",
                    Some("Restart capture."),
                    false,
                )
            });
            let Some(application) = config.source.app() else {
                fatal_error = Some(error);
                final_state = CaptureState::Error;
                break 'capture_session;
            };
            if error.code == "target_process_exited"
                || !windows::process_matches_source(application)
            {
                fatal_error = Some(if error.code == "target_process_exited" {
                    error
                } else {
                    target_exited_error(&config)
                });
                final_state = CaptureState::TargetProcessExited;
                break 'capture_session;
            }
            if !is_recoverable_capture_code(&error.code) {
                fatal_error = Some(error);
                final_state = CaptureState::Error;
                break 'capture_session;
            }

            if !recovery_active || confirmed {
                recovery.previous_endpoint_id = last_attempt_endpoint.clone();
                recovery.audio_format_before = last_attempt_format;
                recovery_active = true;
                let now = now_ms();
                recovery.reconnect_started_at_ms = Some(now);
                capture_lost_at_ms = Some(now);
                timeline_gap_anchor_ms = now;
                recovery.attempt_count = 0;
                recovery.audio_gap_ms = 0;
                recovery.gap_frames = 0;
                recovery.first_packet_after_recovery_ms = None;
                recovery.first_nonsilent_packet_after_recovery_ms = None;
                recovery.reconnect_duration_ms = None;
                recovery.audio_format_after = None;
                recovery.activation_result = None;
                if recovery.last_notification.is_none() && error.code == "device_changed" {
                    recovery.last_notification = Some("device_changed".to_string());
                }
                recovery.rebuild_required = Some(true);
                recovery.dropped_frames = metrics
                    .read()
                    .unwrap_or_else(|e| e.into_inner())
                    .dropped_frames;
                set_status(&status, &sink, |s| {
                    s.state = CaptureState::DeviceChanged;
                    s.last_error = Some(error.clone());
                    s.recovery = Some(recovery.clone());
                });
            }
            match recovery_next(
                &status,
                &sink,
                &config,
                &mut recovery,
                &mut capture_lost_at_ms,
                &mut attempt_source,
                &mut pending_delay_ms,
                error.clone(),
            ) {
                RecoveryAction::Retry => continue 'capture_session,
                RecoveryAction::Exhausted => {
                    fatal_error = Some(reconnect_failed_error(&config, &recovery, Some(&error)));
                    final_state = CaptureState::ReconnectFailed;
                    break 'capture_session;
                }
                RecoveryAction::TargetExited => {
                    fatal_error = Some(target_exited_error(&config));
                    final_state = CaptureState::TargetProcessExited;
                    break 'capture_session;
                }
            }
        }
    }

    // Close the ASR live job. If Processor already sent Finish this is harmless.
    close_live_queue(tx);
    let mut asr_done = done_rx.recv_timeout(Duration::from_secs(8)).is_ok();
    if !asr_done {
        let _ = asr.stop_transcription();
        asr_done = done_rx.recv_timeout(Duration::from_secs(4)).is_ok();
    }

    let mut final_error = fatal_error;
    if final_error.is_none() {
        if let Some(error) = asr_control.failure() {
            final_error = Some(CaptureErrorInfo::new(
                "asr_failed",
                format!("Local ASR failed during live capture: {}", error.message),
                Some("Check the engine status, then restart capture."),
                false,
            ));
        }
    }
    if final_error.is_none() && !asr_done {
        final_error = Some(CaptureErrorInfo::new(
            "asr_stop_timeout",
            "The ASR worker did not finish the live session in time.",
            Some("Unload and reload the model, then restart capture."),
            false,
        ));
    }

    queue_depth.store(0, Ordering::SeqCst);
    {
        let mut m = metrics.write().unwrap_or_else(|e| e.into_inner());
        m.asr_queue_depth = 0;
        m.updated_at_ms = now_ms();
        let snapshot = m.clone();
        drop(m);
        sink.capture_metrics(&snapshot);
    }

    if let Some(sessions) = sessions.as_ref() {
        let outcome = if final_error.is_some() {
            StoredSessionStatus::Failed
        } else {
            StoredSessionStatus::Completed
        };
        let ended_at_ms = now_ms() as i64;
        if let Err(error) = sessions.finalize_session(&config.session_id, outcome, ended_at_ms) {
            eprintln!(
                "[voxen] failed to finalize session {}: {}",
                config.session_id, error
            );
        }
    }

    let final_status_state = if final_error.is_some() {
        if final_state == CaptureState::Idle {
            CaptureState::Error
        } else {
            final_state
        }
    } else {
        CaptureState::Idle
    };
    if recovery_active {
        recovery.reconnect_duration_ms = recovery
            .reconnect_started_at_ms
            .map(|start| now_ms().saturating_sub(start));
        recovery.dropped_frames = metrics
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .dropped_frames;
    }
    set_status(&status, &sink, |s| {
        s.finished_at_ms = Some(now_ms());
        s.state = final_status_state;
        s.stop_reason = if let Some(error) = &final_error {
            Some(error.code.clone())
        } else {
            Some("user_stopped".to_string())
        };
        s.last_error = final_error.clone();
        if recovery_active {
            s.recovery = Some(recovery.clone());
        }
    });
}

fn target_exited_error(config: &LiveSessionConfig) -> CaptureErrorInfo {
    CaptureErrorInfo::new(
        "target_process_exited",
        format!(
            "The selected application {} (PID {}) exited or was replaced by another process, so capture stopped. Voxen did not switch to another source.",
            config.source.name(), config.source.app().map(|a|a.process_id).unwrap_or_default()
        ),
        Some("Start the application again, refresh the source list, and confirm the source."),
        false,
    )
}

fn reconnect_failed_error(
    config: &LiveSessionConfig,
    recovery: &CaptureRecoveryDiagnostics,
    last: Option<&CaptureErrorInfo>,
) -> CaptureErrorInfo {
    let detail = last
        .map(|error| error.message.clone())
        .unwrap_or_else(|| "audio activation failed".to_string());
    CaptureErrorInfo::new(
        "reconnect_failed",
        format!(
            "Voxen could not restore audio capture for {} after {} automatic attempts: {}",
            config.source.name(),
            recovery.attempt_count,
            detail
        ),
        Some("Keep the application running, then start transcription again to retry manually."),
        false,
    )
}

#[cfg(target_os = "windows")]
fn stop_capture_processing(
    processing: JoinHandle<ProcessorExit>,
    capture: Option<windows::LoopbackCaptureHandle>,
) -> Option<ProcessorExit> {
    let exit = processing.join().ok();
    if let Some(capture) = capture {
        if !capture.thread.is_finished() {
            capture.stop.store(true, Ordering::SeqCst);
        }
        let _ = capture.outcome_rx.recv_timeout(Duration::from_secs(4));
        let _ = capture.thread.join();
    }
    exit
}

#[allow(clippy::too_many_arguments)]
fn recovery_next(
    status: &Arc<RwLock<CaptureStatus>>,
    sink: &SharedEventSink,
    config: &LiveSessionConfig,
    recovery: &mut CaptureRecoveryDiagnostics,
    capture_lost_at_ms: &mut Option<u64>,
    attempt_source: &mut LiveSource,
    pending_delay_ms: &mut u64,
    error: CaptureErrorInfo,
) -> RecoveryAction {
    if recovery.attempt_count >= MAX_RECOVERY_ATTEMPTS {
        return RecoveryAction::Exhausted;
    }
    let Some(application) = config.source.app() else {
        return RecoveryAction::Exhausted;
    };
    if !windows::process_matches_source(application) {
        return RecoveryAction::TargetExited;
    }
    recovery.attempt_count += 1;
    *pending_delay_ms = recovery_retry_delay_ms(recovery.attempt_count);
    if let Some(lost) = capture_lost_at_ms {
        recovery.audio_gap_ms = now_ms().saturating_sub(*lost);
        recovery.gap_frames = recovery
            .audio_gap_ms
            .saturating_mul(CAPTURE_SAMPLE_RATE as u64)
            / 1000;
    }
    set_status(status, sink, |s| {
        s.state = CaptureState::Reconnecting;
        s.last_error = Some(error.clone());
        s.recovery = Some(recovery.clone());
    });
    // Re-enumerate audio sessions on every attempt while preserving the exact
    // selected identity (application id + PID + creation time).
    if let Ok(list) = windows::enumerate_sources() {
        if let Some(found) = list
            .sources
            .into_iter()
            .find(|source| source.application_id == application.application_id)
        {
            *attempt_source = LiveSource::Application(found);
        }
    }
    RecoveryAction::Retry
}

struct ProcessingArgs {
    consumer: AudioRingConsumer,
    vad: SileroVad,
    vad_config: VadConfig,
    tx: SyncSender<LiveAudioInput>,
    queue_depth: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    asr_control: Arc<LiveAsrControl>,
    metrics: Arc<RwLock<CaptureMetrics>>,
    sink: SharedEventSink,
    session_id: String,
    session_started_at_ms: u64,
    initial_metrics: CaptureMetrics,
    timeline_start_sample: u64,
    utterance_index_start: u64,
    ring_base: RingStats,
}

#[derive(Debug, Clone)]
struct ProcessorExit {
    timeline_sample: u64,
    next_utterance_index: u64,
    ring_cumulative: RingStats,
}

// Reserve before publishing: a fast worker can consume the message before
// try_send returns. Failed attempts must not contribute to queue depth.
fn try_queue_input(
    tx: &SyncSender<LiveAudioInput>,
    depth: &AtomicUsize,
    input: LiveAudioInput,
) -> Result<(), TrySendError<LiveAudioInput>> {
    depth.fetch_add(1, Ordering::SeqCst);
    let result = tx.try_send(input);
    if result.is_err() {
        depth.fetch_sub(1, Ordering::SeqCst);
    }
    result
}

// The processor has exited. If the queue is full, dropping the last sender
// lets the worker drain queued audio and finalize on Disconnected. Never
// block before the supervisor's bounded shutdown wait can start.
fn close_live_queue(tx: SyncSender<LiveAudioInput>) {
    let _ = tx.try_send(LiveAudioInput::Finish);
}

fn queue_stalled(waited: Duration, stopping: bool) -> bool {
    // Match the existing stop grace period and the capture ring horizon.
    waited >= Duration::from_secs(if stopping { 8 } else { 30 })
}

struct Processor {
    consumer: AudioRingConsumer,
    vad: SileroVad,
    segmenter: SpeechSegmenter,
    converter: AudioConverter,
    tx: SyncSender<LiveAudioInput>,
    queue_depth: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    asr_control: Arc<LiveAsrControl>,
    metrics_shared: Arc<RwLock<CaptureMetrics>>,
    sink: SharedEventSink,
    session_id: String,
    session_started_at_ms: u64,
    metrics: CaptureMetrics,
    pending: Vec<f32>,
    timeline_sample: u64,
    vad_base: VadStatus,
    ring_base: RingStats,
    ring_cumulative: RingStats,
    expected_frame: Option<u64>,
    last_seq: u64,
    latency_sum_ms: f64,
    latency_count: u64,
    latency_max_ms: f64,
    processed_samples: u64,
    last_publish: Instant,
    send_failed: bool,
}

impl Processor {
    fn new(args: ProcessingArgs) -> Self {
        let ProcessingArgs {
            consumer,
            vad,
            vad_config,
            tx,
            queue_depth,
            stop,
            asr_control,
            metrics,
            sink,
            session_id,
            session_started_at_ms,
            initial_metrics,
            timeline_start_sample,
            utterance_index_start,
            ring_base,
        } = args;
        let mut segmenter = SpeechSegmenter::new(vad_config);
        segmenter.set_next_utterance_index(utterance_index_start);
        let vad_base = initial_metrics.vad.clone();
        Self {
            consumer,
            vad,
            segmenter,
            converter: AudioConverter::new(capture_format()).expect("capture format is valid"),
            tx,
            queue_depth,
            stop,
            asr_control,
            metrics_shared: metrics,
            sink,
            session_id,
            session_started_at_ms,
            metrics: initial_metrics,
            pending: Vec::new(),
            timeline_sample: timeline_start_sample,
            vad_base,
            ring_base: ring_base.clone(),
            ring_cumulative: ring_base,
            expected_frame: None,
            last_seq: 0,
            latency_sum_ms: 0.0,
            latency_count: 0,
            latency_max_ms: 0.0,
            processed_samples: 0,
            last_publish: Instant::now() - Duration::from_secs(1),
            send_failed: false,
        }
    }

    fn run(mut self) -> ProcessorExit {
        loop {
            if self.stop.load(Ordering::SeqCst)
                || self.asr_control.failure().is_some()
                || self.send_failed
            {
                break;
            }
            match self.consumer.pop_timeout(Duration::from_millis(50)) {
                PopResult::Packet(packet) => {
                    self.process_packet(packet);
                    self.maybe_publish(false);
                }
                PopResult::Timeout => self.maybe_publish(false),
                PopResult::Closed => break,
            }
        }

        let user_stop = self.stop.load(Ordering::SeqCst);
        if self.asr_control.failure().is_none() && !self.send_failed {
            if user_stop {
                // User requested stop: flush the utterance and end the ASR job.
                self.finish();
            } else {
                // Capture ended unexpectedly (potential recovery): finalize the
                // current utterance but keep the ASR live job and loaded model
                // alive for the next capture attempt.
                self.finish_segment();
            }
        }
        self.publish_metrics(true);
        ProcessorExit {
            timeline_sample: self.timeline_sample,
            next_utterance_index: self.segmenter.next_utterance_index(),
            ring_cumulative: self.ring_cumulative.clone(),
        }
    }

    fn process_packet(&mut self, packet: RawAudioPacket) {
        let latency = now_ms().saturating_sub(packet.received_at_ms) as f64;
        self.latency_sum_ms += latency;
        self.latency_count += 1;
        self.latency_max_ms = self.latency_max_ms.max(latency);
        self.metrics.packets_popped += 1;
        self.metrics.silent_packets += u64::from(packet.silent);
        self.metrics.discontinuity_packets += u64::from(packet.discontinuity);

        if let Some(expected) = self.expected_frame {
            if packet.start_frame < expected {
                // Overlapping/duplicate packet (should not happen with a FIFO
                // ring); skip it rather than processing audio twice.
                return;
            }
            if packet.start_frame > expected {
                let gap = packet.start_frame - expected;
                self.metrics.sequence_gaps += 1;
                self.metrics.gap_frames += gap;
                self.handle_discontinuity(gap);
            }
        } else if self.last_seq != 0 && packet.sequence != self.last_seq + 1 {
            self.metrics.sequence_gaps += 1;
        }
        if self.last_seq != 0
            && packet.sequence != self.last_seq + 1
            && self.expected_frame == Some(packet.start_frame)
        {
            // Sequence gap without a frame gap (already counted above only if frames lined up).
        }
        self.last_seq = packet.sequence;
        self.metrics.last_sequence = packet.sequence;
        self.expected_frame = Some(packet.start_frame + packet.frames as u64);
        self.metrics.captured_frames = self
            .metrics
            .captured_frames
            .max(packet.start_frame + packet.frames as u64);

        match self.converter.process(&packet.data) {
            Ok(samples) => self.feed_samples(&samples),
            Err(_) => {
                // Malformed capture buffer: treat as a discontinuity of equal length.
                self.metrics.sequence_gaps += 1;
                self.metrics.gap_frames += packet.frames as u64;
                self.handle_discontinuity(packet.frames as u64);
            }
        }
    }

    fn handle_discontinuity(&mut self, gap_frames: u64) {
        // Flush the resampler tail, complete any partial VAD frame with zeros,
        // end the current utterance explicitly, then skip the missing timeline.
        let tail = self.converter.flush();
        self.feed_samples(&tail);
        if !self.pending.is_empty() {
            let frame = self.take_padded_pending_frame();
            let start_sample = self.timeline_sample;
            self.timeline_sample += VAD_FRAME_SAMPLES as u64;
            self.process_vad_frame(&frame, start_sample);
        }
        let events = self.segmenter.flush(UtteranceEndReason::AudioOverflow);
        self.forward_events(events);
        self.segmenter.reset_history();
        self.vad.reset();
        self.converter = AudioConverter::new(capture_format()).expect("capture format is valid");
        let gap_16k = gap_frames.saturating_mul(16_000) / CAPTURE_SAMPLE_RATE as u64;
        self.timeline_sample = self.timeline_sample.saturating_add(gap_16k);
        self.metrics.vad_model_resets += 1;
    }

    fn take_padded_pending_frame(&mut self) -> Vec<f32> {
        let mut frame = vec![0.0f32; VAD_FRAME_SAMPLES];
        let take = self.pending.len().min(VAD_FRAME_SAMPLES);
        frame[..take].copy_from_slice(&self.pending[..take]);
        self.pending.clear();
        frame
    }

    fn feed_samples(&mut self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        self.pending.extend_from_slice(samples);
        while self.pending.len() >= VAD_FRAME_SAMPLES {
            let frame: Vec<f32> = self.pending.drain(..VAD_FRAME_SAMPLES).collect();
            let start_sample = self.timeline_sample;
            self.timeline_sample += VAD_FRAME_SAMPLES as u64;
            self.process_vad_frame(&frame, start_sample);
            if self.asr_control.failure().is_some() || self.send_failed {
                break;
            }
        }
    }

    fn process_vad_frame(&mut self, frame: &[f32], start_sample: u64) {
        self.processed_samples += frame.len() as u64;
        let mut sum_sq = 0.0f64;
        let mut peak = 0.0f32;
        for value in frame {
            let a = value.abs();
            peak = peak.max(a);
            sum_sq += (*value as f64) * (*value as f64);
        }
        self.metrics.rms_level = (sum_sq / frame.len() as f64).sqrt() as f32;
        self.metrics.peak_level = peak;

        let started = Instant::now();
        let probability = match self.vad.infer(frame) {
            Ok(probability) => probability,
            Err(error) => {
                let mut guard = self
                    .metrics_shared
                    .write()
                    .unwrap_or_else(|e| e.into_inner());
                guard.vad.last_error = Some(error.message.clone());
                let snapshot = guard.clone();
                drop(guard);
                self.sink.capture_metrics(&snapshot);
                self.metrics.vad.last_error = Some(error.message);
                self.stop.store(true, Ordering::SeqCst);
                return;
            }
        };
        let inference_ms = started.elapsed().as_secs_f64() * 1000.0;
        let frames = self.metrics.vad.inference_frames + 1;
        let total_ms = self.metrics.vad.inference_total_ms + inference_ms;
        self.metrics.vad.inference_frames = frames;
        self.metrics.vad.inference_total_ms = total_ms;
        self.metrics.vad.inference_avg_ms = total_ms / frames as f64;

        let events = self.segmenter.push_frame(frame, start_sample, probability);
        self.forward_events(events);
    }

    fn forward_events(&mut self, events: Vec<SegmenterEvent>) {
        for event in events {
            if self.send_failed || self.asr_control.failure().is_some() {
                return;
            }
            match event {
                SegmenterEvent::SpeechStarted {
                    utterance_index,
                    start_sample,
                    start_ms,
                    speech_onset_ms,
                    samples,
                    ..
                } => {
                    let message = LiveAudioInput::UtteranceStart {
                        utterance_index,
                        start_sample,
                        start_ms,
                        speech_onset_wall_ms: self
                            .session_started_at_ms
                            .saturating_add(speech_onset_ms),
                        samples,
                    };
                    if !self.send_input(message) {
                        return;
                    }
                }
                SegmenterEvent::SpeechFrame {
                    utterance_index,
                    samples,
                    ..
                } => {
                    if !self.send_input(LiveAudioInput::Samples {
                        utterance_index,
                        samples,
                    }) {
                        return;
                    }
                }
                SegmenterEvent::SpeechEnded {
                    utterance_index,
                    end_ms,
                    reason,
                    tail_samples,
                    ..
                } => {
                    if !tail_samples.is_empty()
                        && !self.send_input(LiveAudioInput::Samples {
                            utterance_index,
                            samples: tail_samples,
                        })
                    {
                        return;
                    }
                    if !self.send_input(LiveAudioInput::UtteranceEnd {
                        utterance_index,
                        end_ms,
                        reason: reason.label().to_string(),
                    }) {
                        return;
                    }
                }
                SegmenterEvent::CandidateDiscarded { .. } => {}
            }
        }
    }

    /// Bounded queue send. If the ASR worker is slower than real time the
    /// processing thread waits here; the capture thread keeps pushing into the
    /// bounded ring, which reports explicit overflow if the backlog gets too deep.
    fn send_input(&mut self, message: LiveAudioInput) -> bool {
        let mut message = message;
        let mut waiting_since = None;
        loop {
            if self.asr_control.failure().is_some() || self.send_failed {
                return false;
            }
            match try_queue_input(&self.tx, &self.queue_depth, message) {
                Ok(()) => return true,
                Err(TrySendError::Full(returned)) => {
                    let elapsed = waiting_since.get_or_insert_with(Instant::now).elapsed();
                    if queue_stalled(elapsed, self.stop.load(Ordering::Acquire)) {
                        if matches!(
                            returned,
                            LiveAudioInput::Samples { .. } | LiveAudioInput::UtteranceStart { .. }
                        ) {
                            self.metrics.asr_queue_dropped_chunks += 1;
                        }
                        self.asr_control.set_failure(AppError::new(
                            "asr_queue_stalled",
                            "The speech recognition queue stopped draining. Restart transcription.",
                        ));
                        self.send_failed = true;
                        return false;
                    }
                    message = returned;
                    self.maybe_publish(false);
                    thread::sleep(Duration::from_millis(1));
                }
                Err(TrySendError::Disconnected(_)) => {
                    self.send_failed = true;
                    return false;
                }
            }
        }
    }

    fn finish(&mut self) {
        self.flush_utterance(UtteranceEndReason::Stopped);
        let _ = self.send_input(LiveAudioInput::Finish);
    }

    /// Flush the active VAD utterance at a capture interruption without ending
    /// the ASR live job, so the same loaded recognizer/session continues with a
    /// fresh utterance after recovery.
    fn finish_segment(&mut self) {
        self.flush_utterance(UtteranceEndReason::Interrupted);
    }

    fn flush_utterance(&mut self, reason: UtteranceEndReason) {
        let tail = self.converter.flush();
        self.feed_samples(&tail);
        if !self.pending.is_empty() {
            let frame = self.take_padded_pending_frame();
            let start_sample = self.timeline_sample;
            self.timeline_sample += VAD_FRAME_SAMPLES as u64;
            self.process_vad_frame(&frame, start_sample);
        }
        let events = self.segmenter.flush(reason);
        self.forward_events(events);
    }

    fn maybe_publish(&mut self, force: bool) {
        if force || self.last_publish.elapsed() >= Duration::from_millis(100) {
            self.publish_metrics(force);
        }
    }

    fn publish_metrics(&mut self, force: bool) {
        let ring = self.consumer.stats();
        let base = &self.ring_base;
        let cumulative = RingStats {
            capacity_frames: ring.capacity_frames,
            frame_rate: ring.frame_rate,
            buffered_frames: ring.buffered_frames,
            backlog_ms: ring.backlog_ms,
            peak_buffered_frames: self
                .metrics
                .peak_buffered_frames
                .max(ring.peak_buffered_frames),
            total_pushed_frames: base.total_pushed_frames + ring.total_pushed_frames,
            total_popped_frames: base.total_popped_frames + ring.total_popped_frames,
            pushed_packets: base.pushed_packets + ring.pushed_packets,
            popped_packets: base.popped_packets + ring.popped_packets,
            dropped_frames: base.dropped_frames + ring.dropped_frames,
            dropped_packets: base.dropped_packets + ring.dropped_packets,
            overflow_events: base.overflow_events + ring.overflow_events,
            contention_drops: base.contention_drops + ring.contention_drops,
            contention_dropped_frames: base.contention_dropped_frames
                + ring.contention_dropped_frames,
            contention_events: base.contention_events + ring.contention_events,
        };
        self.ring_cumulative = cumulative.clone();
        let m = &mut self.metrics;
        m.ring_capacity_frames = cumulative.capacity_frames;
        m.buffered_frames = cumulative.buffered_frames;
        m.backlog_ms = cumulative.backlog_ms;
        m.peak_buffered_frames = cumulative.peak_buffered_frames;
        m.dropped_frames = cumulative.dropped_frames;
        m.dropped_ms = cumulative.dropped_frames.saturating_mul(1000) / CAPTURE_SAMPLE_RATE as u64;
        m.overflow_events = cumulative.overflow_events;
        m.dropped_packets = cumulative.dropped_packets;
        m.contention_drops = cumulative.contention_drops;
        m.packets_pushed = cumulative.pushed_packets;
        m.packets_popped = cumulative.popped_packets;
        m.captured_frames = cumulative
            .total_pushed_frames
            .saturating_add(cumulative.dropped_frames);
        m.captured_duration_ms =
            m.captured_frames.saturating_mul(1000) / CAPTURE_SAMPLE_RATE as u64;
        m.processed_samples = self.processed_samples;
        m.processed_duration_ms = self.processed_samples.saturating_mul(1000) / 16_000;
        m.capture_to_process_ms_avg = if self.latency_count > 0 {
            self.latency_sum_ms / self.latency_count as f64
        } else {
            0.0
        };
        m.capture_to_process_ms_max = self.latency_max_ms;
        m.asr_queue_capacity = LIVE_QUEUE_CAPACITY;
        m.asr_queue_depth = self.queue_depth.load(Ordering::SeqCst);
        let template = m.vad.clone();
        let mut vad = self.segmenter.snapshot(&template);
        // Preserve cumulative VAD counters across recovery attempts.
        vad.frames_processed += self.vad_base.frames_processed;
        vad.speech_frames += self.vad_base.speech_frames;
        vad.utterances_started += self.vad_base.utterances_started;
        vad.utterances_ended += self.vad_base.utterances_ended;
        vad.discarded_candidates += self.vad_base.discarded_candidates;
        vad.max_length_cuts += self.vad_base.max_length_cuts;
        m.vad = vad;
        m.session_id = Some(self.session_id.clone());
        m.updated_at_ms = now_ms();
        let snapshot = m.clone();
        {
            let mut shared = self
                .metrics_shared
                .write()
                .unwrap_or_else(|e| e.into_inner());
            *shared = snapshot.clone();
        }
        if force || self.last_publish.elapsed() >= Duration::from_millis(100) {
            self.sink.capture_metrics(&snapshot);
            self.last_publish = Instant::now();
        }
    }
}

/// A minimal pure helper used by unit tests: maps segmenter events to
/// LiveAudioInput-like summaries without needing audio hardware.
#[cfg(test)]
pub(crate) fn summarize_segmenter_events(events: &[SegmenterEvent]) -> (usize, usize, usize) {
    let starts = events
        .iter()
        .filter(|e| matches!(e, SegmenterEvent::SpeechStarted { .. }))
        .count();
    let ends = events
        .iter()
        .filter(|e| matches!(e, SegmenterEvent::SpeechEnded { .. }))
        .count();
    let discarded = events
        .iter()
        .filter(|e| matches!(e, SegmenterEvent::CandidateDiscarded { .. }))
        .count();
    (starts, ends, discarded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::vad::UtteranceEndReason;

    #[test]
    fn segmenter_event_summary_counts_starts_ends_and_discards() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let mut all = Vec::new();
        for i in 0..8u64 {
            all.extend(seg.push_frame(&vec![0.0; VAD_FRAME_SAMPLES], i * 512, 0.9));
        }
        all.extend(seg.flush(UtteranceEndReason::Stopped));
        let (starts, ends, discarded) = summarize_segmenter_events(&all);
        assert_eq!(starts, 1);
        assert_eq!(ends, 1);
        assert_eq!(discarded, 0);
    }

    #[test]
    #[ignore = "requires installed NeMo runtime + Nemotron model + VAD resources + active Chrome/playback audio"]
    fn real_live_capture_chrome_transcribes_and_reports_metrics() {
        use crate::asr::worker::AsrManager;
        use crate::asr::worker::ModelLoadSpec;
        use crate::audio::windows::enumerate_sources;
        use crate::events::RecordingEventSink;
        use crate::models::ModelRegistry;
        use crate::models::PRIMARY_MODEL_ID;

        let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repo root")
            .to_path_buf();
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut paths = AppPaths::from_dirs(tmp.path().join("config"), tmp.path().join("data"));
        paths.models_dir = repo.join("research/benchmark/models/gguf");
        paths.ensure_directories().expect("dirs");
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
        let sources = enumerate_sources().expect("enumerate");
        eprintln!("SOURCES: {:#?}", sources.sources);
        let source = sources
            .sources
            .into_iter()
            .find(|s| s.is_audio_active && s.capture_supported)
            .expect("no active capturable source; start Chrome test page first");
        let sink = Arc::new(RecordingEventSink::new());
        let shared_sink: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
        let asr = Arc::new(AsrManager::new(
            paths.clone(),
            true,
            BackendPreference::Auto,
            Arc::clone(&shared_sink),
        ));
        let manager = CaptureManager::new(paths, Arc::clone(&asr), shared_sink);
        let session_id = "phase3-live-test".to_string();
        let stream_id = "phase3-live-stream".to_string();
        let snapshot = manager
            .start(LiveSessionConfig {
                session_id: session_id.clone(),
                stream_id: stream_id.clone(),
                source: LiveSource::Application(source.clone()),
                model: spec,
                recognition_language: "en".to_string(),
                backend: BackendPreference::Auto,
                device_index: 0,
                vad: VadConfig {
                    endpoint_silence_ms: 600,
                    ..VadConfig::default()
                },
            })
            .expect("start capture");
        eprintln!(
            "STARTED: {}",
            serde_json::to_string(&snapshot.status).unwrap()
        );

        let deadline = Instant::now() + Duration::from_secs(25);
        let mut relevant_finals = 0usize;
        while Instant::now() < deadline {
            let events = sink.transcripts.lock().unwrap().clone();
            relevant_finals = events
                .iter()
                .filter(|e| e.is_final && e.session_id == session_id)
                .filter(|e| e.text.to_lowercase().contains("full hour"))
                .count();
            if relevant_finals > 0 {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let stopped = manager.stop();
        assert!(stopped, "stop should report active capture");
        assert!(
            manager.wait_until_idle(Duration::from_secs(12)),
            "capture session did not finish"
        );

        let final_status = manager.status();
        let final_metrics = manager.metrics();
        let events = sink.transcripts.lock().unwrap().clone();
        let live_metrics = sink.live_asr_metrics.lock().unwrap().clone();
        let capture_statuses = sink.capture_statuses.lock().unwrap().clone();
        let capture_metrics = sink.capture_metrics.lock().unwrap().clone();
        eprintln!(
            "FINAL STATUS: {}",
            serde_json::to_string(&final_status).unwrap()
        );
        eprintln!(
            "FINAL METRICS: {}",
            serde_json::to_string(&final_metrics).unwrap()
        );
        eprintln!("TRANSCRIPT EVENTS: {} finals:", events.len());
        for event in events.iter().filter(|e| e.is_final) {
            eprintln!(
                "  FINAL seg={} range={}..{} text={:?}",
                event.segment_index, event.start_ms, event.end_ms, event.text
            );
        }
        eprintln!("LIVE ASR METRICS COUNT: {}", live_metrics.len());
        if let Some(m) = live_metrics.last() {
            eprintln!(
                "LAST LIVE ASR METRICS: {}",
                serde_json::to_string(m).unwrap()
            );
        }
        eprintln!("CAPTURE STATUS EVENTS: {}", capture_statuses.len());
        eprintln!("CAPTURE METRICS EVENTS: {}", capture_metrics.len());

        assert!(
            relevant_finals > 0,
            "expected live transcript containing 'full hour'"
        );
        assert_eq!(
            final_status.state,
            CaptureState::Idle,
            "unexpected error: {:?}",
            final_status.last_error
        );
        assert!(final_status.last_error.is_none());
        assert!(final_metrics.captured_frames > 48_000);
        assert!(final_metrics.dropped_frames == 0, "unexpected overflow");
        assert!(final_metrics.vad.utterances_started >= 1);
        assert!(final_metrics.vad.model_loaded);
        assert!(final_metrics.processed_samples > 16_000);
        assert!(final_metrics.capture_to_process_ms_max > 0.0);
        assert!(!live_metrics.is_empty(), "expected live ASR metrics");
        assert!(live_metrics
            .iter()
            .any(|m| m.first_text_latency_ms.is_some()));
        assert!(live_metrics
            .iter()
            .any(|m| m.finalization_latency_ms.is_some()));
        assert!(capture_statuses
            .iter()
            .any(|s| s.state == CaptureState::Capturing));
        assert!(!capture_metrics.is_empty());
        assert!(asr.status().model_ready);
        drop(manager);
        drop(asr);
    }

    use crate::audio::capture::CaptureState;
    use crate::audio::windows::enumerate_sources;
    use crate::events::RecordingEventSink;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    struct PlayerGuard(Child);
    impl Drop for PlayerGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    struct LiveHarness {
        _tmp: tempfile::TempDir,
        paths: AppPaths,
        sink: Arc<RecordingEventSink>,
        asr: Arc<AsrManager>,
        manager: CaptureManager,
        spec: ModelLoadSpec,
    }

    impl LiveHarness {
        fn new() -> Self {
            let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("repo root")
                .to_path_buf();
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut paths = AppPaths::from_dirs(tmp.path().join("config"), tmp.path().join("data"));
            paths.models_dir = repo.join("research/benchmark/models/gguf");
            paths.ensure_directories().expect("dirs");
            let registry = crate::models::ModelRegistry::new(paths.models_dir.clone());
            let descriptor = registry
                .descriptor(crate::models::PRIMARY_MODEL_ID)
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
            let shared_sink: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
            let asr = Arc::new(AsrManager::new(
                paths.clone(),
                true,
                BackendPreference::Auto,
                Arc::clone(&shared_sink),
            ));
            let manager = CaptureManager::new(paths.clone(), Arc::clone(&asr), shared_sink);
            Self {
                _tmp: tmp,
                paths,
                sink,
                asr,
                manager,
                spec,
            }
        }

        fn new_with_sessions() -> (Self, Arc<crate::sessions::SessionManager>) {
            let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("repo root")
                .to_path_buf();
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut paths = AppPaths::from_dirs(tmp.path().join("config"), tmp.path().join("data"));
            paths.models_dir = repo.join("research/benchmark/models/gguf");
            paths.ensure_directories().expect("dirs");
            let registry = crate::models::ModelRegistry::new(paths.models_dir.clone());
            let descriptor = registry
                .descriptor(crate::models::PRIMARY_MODEL_ID)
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
            let base_sink: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
            let sessions = Arc::new(
                crate::sessions::SessionManager::new(&paths, Arc::clone(&base_sink))
                    .expect("sessions"),
            );
            let events: SharedEventSink = Arc::new(crate::sessions::PersistingEventSink::new(
                Arc::clone(&base_sink),
                Arc::clone(&sessions),
            ));
            let asr = Arc::new(AsrManager::new(
                paths.clone(),
                true,
                BackendPreference::Auto,
                Arc::clone(&events),
            ));
            let manager = CaptureManager::with_session_manager(
                paths.clone(),
                Arc::clone(&asr),
                Arc::clone(&events),
                Arc::clone(&sessions),
            );
            let harness = Self {
                _tmp: tmp,
                paths,
                sink,
                asr,
                manager,
                spec,
            };
            (harness, sessions)
        }

        fn start(
            &self,
            source: ApplicationSource,
            session_id: &str,
        ) -> Result<CaptureSnapshot, AppError> {
            self.manager.start(LiveSessionConfig {
                session_id: session_id.to_string(),
                stream_id: format!("{session_id}-stream"),
                source: LiveSource::Application(source),
                model: self.spec.clone(),
                recognition_language: "en".to_string(),
                backend: BackendPreference::Auto,
                device_index: 0,
                vad: VadConfig {
                    endpoint_silence_ms: 600,
                    ..VadConfig::default()
                },
            })
        }
    }

    #[test]
    fn full_queue_shutdown_preserves_backlog_without_waiting_for_the_worker() {
        let (tx, rx) = mpsc::sync_channel(1);
        let depth = AtomicUsize::new(0);
        try_queue_input(
            &tx,
            &depth,
            LiveAudioInput::Samples {
                utterance_index: 7,
                samples: vec![0.25],
            },
        )
        .unwrap();
        for _ in 0..1000 {
            assert!(matches!(
                try_queue_input(&tx, &depth, LiveAudioInput::Finish),
                Err(TrySendError::Full(_))
            ));
        }
        assert_eq!(depth.load(Ordering::SeqCst), 1);
        let (done, wait) = mpsc::channel();
        let join = thread::spawn(move || {
            close_live_queue(tx);
            let _ = done.send(());
        });
        wait.recv_timeout(Duration::from_secs(2)).unwrap();
        join.join().unwrap();
        assert!(matches!(
            rx.recv(),
            Ok(LiveAudioInput::Samples {
                utterance_index: 7,
                ..
            })
        ));
        assert!(rx.recv().is_err());
        assert!(!queue_stalled(Duration::from_secs(7), true));
        assert!(queue_stalled(Duration::from_secs(8), true));
        assert!(!queue_stalled(Duration::from_secs(29), false));
        assert!(queue_stalled(Duration::from_secs(30), false));
    }

    #[test]
    fn fast_consumer_never_sees_an_unaccounted_message() {
        let (tx, rx) = mpsc::sync_channel(16);
        let depth = AtomicUsize::new(0);
        thread::scope(|scope| {
            let counter = &depth;
            let reader = scope.spawn(move || {
                for _ in 0..100000 {
                    rx.recv_timeout(Duration::from_secs(3)).unwrap();
                    assert!(counter.fetch_sub(1, Ordering::SeqCst) > 0);
                }
            });
            for _ in 0..100000 {
                loop {
                    match try_queue_input(&tx, &depth, LiveAudioInput::Finish) {
                        Ok(()) => break,
                        Err(TrySendError::Full(_)) => thread::yield_now(),
                        Err(TrySendError::Disconnected(_)) => panic!("reader disconnected"),
                    }
                }
            }
            reader.join().unwrap();
        });
        assert_eq!(depth.load(Ordering::SeqCst), 0);
        assert!(matches!(
            try_queue_input(&tx, &depth, LiveAudioInput::Finish),
            Err(TrySendError::Disconnected(_))
        ));
        assert_eq!(depth.load(Ordering::SeqCst), 0);
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn microphone_level_test_survives_repeated_stops_and_device_errors() {
        let h = LiveHarness::new();
        let manager = &h.manager;
        let mic = crate::audio::capture::Microphone {
            power_epoch: 0,
            id: "fixture".into(),
            name: "Fixture input".into(),
            is_default: false,
            available: true,
        };
        let mut streams = std::collections::HashSet::new();
        let timeout = Duration::from_secs(3);
        for i in 0..100 {
            let (started, wait) = mpsc::channel();
            let (finish, release) = mpsc::channel();
            let scenario = i % 5;
            let snapshot = manager
                .spawn_level_test(mic.clone(), move |cancel, ready, _| {
                    if scenario != 0 {
                        ready();
                    }
                    started.send(()).unwrap();
                    release.recv_timeout(timeout).unwrap();
                    if scenario == 0 {
                        ready();
                    }
                    assert_eq!(cancel.load(Ordering::Acquire), scenario < 2);
                    match scenario {
                        1 | 2 => Err(CaptureErrorInfo::new(
                            "mic_unavailable",
                            "Disconnected",
                            None,
                            false,
                        )),
                        3 => Err(CaptureErrorInfo::new("mic_denied", "Denied", None, false)),
                        _ => Ok(()),
                    }
                })
                .unwrap();
            assert_eq!(snapshot.status.stream_id, snapshot.metrics.stream_id);
            assert!(streams.insert(snapshot.status.stream_id.unwrap()));
            assert!(snapshot.status.session_id.is_none());
            assert_eq!(snapshot.metrics.peak_level, 0.);
            wait.recv_timeout(timeout).unwrap();
            assert!(manager
                .spawn_level_test(mic.clone(), |_, _, _| panic!("overlap"))
                .is_err());
            if scenario < 2 {
                assert!(manager.stop());
                assert_eq!(manager.status().state, CaptureState::Stopping);
            }
            finish.send(()).unwrap();
            assert!(manager.wait_until_idle(timeout));
            let status = manager.status();
            assert!(status.finished_at_ms.is_some());
            let expected = match scenario {
                2 => Some("mic_unavailable"),
                3 => Some("mic_denied"),
                _ => None,
            };
            assert_eq!(
                status.last_error.as_ref().map(|e| e.code.as_str()),
                expected
            );
            assert_eq!(
                status.state,
                if expected.is_some() {
                    CaptureState::Error
                } else {
                    CaptureState::Idle
                }
            );
            assert!(!manager.is_active());
        }
        assert!(h.sink.transcripts.lock().unwrap().is_empty());
    }

    #[test]
    #[ignore = "Opt-in Beta acoustic test. Opens the specified input and plays local speech."]
    fn beta_microphone_acoustic_round_trip() {
        let input = std::env::var("VOXEN_TEST_INPUT_ID").expect("explicit input endpoint ID");
        let output = std::env::var("VOXEN_TEST_SPEAKER").expect("explicit speaker name");
        assert!(!output.trim().is_empty());
        let edition = std::env::var("VOXEN_TEST_EDITION").unwrap();
        let identity = crate::edition::Edition::parse(&edition).unwrap();
        crate::edition::initialize(&edition, Some(identity.name)).unwrap();
        crate::edition::require_microphone().unwrap();
        let device = windows::mic::list()
            .unwrap()
            .into_iter()
            .find(|d| d.id.eq_ignore_ascii_case(&input) && d.available)
            .expect("selected microphone unavailable");
        let play = || {
            let mut player=PlayerGuard(Command::new("powershell.exe").creation_flags(CREATE_NO_WINDOW)
                .args(["-NoProfile","-NonInteractive","-Command",r#"
                    $ErrorActionPreference='Stop'
                    $v=New-Object -ComObject SAPI.SpVoice
                    $out=@($v.GetAudioOutputs()|Where-Object {$_.GetDescription() -eq $env:VOXEN_TEST_SPEAKER})
                    $english=@($v.GetVoices()|Where-Object {$_.GetAttribute('Language') -eq '409'})
                    if ($out.Count -ne 1 -or !$english.Count) {throw 'Speaker or voice missing'}
                    $v.AudioOutput=$out[0]
                    if ($v.AudioOutput.GetDescription() -ne $env:VOXEN_TEST_SPEAKER) {throw 'Wrong output'}
                    $v.Voice=$english[0]
                    $v.Volume=if ($env:VOXEN_TEST_VOLUME) { [Math]::Min(60,[Math]::Max(1,[int]$env:VOXEN_TEST_VOLUME)) } else { 35 }
                    [void]$v.Speak('The weather is sunny today. The sky is blue.')
                "#]).stdout(Stdio::null()).spawn().unwrap());
            let end = Instant::now() + Duration::from_secs(7);
            while Instant::now() < end {
                if let Some(status) = player.0.try_wait().unwrap() {
                    assert!(status.success());
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
            panic!("Speech playback timeout");
        };
        let mut h = LiveHarness::new();
        h.spec.path = std::path::PathBuf::from(std::env::var_os("VOXEN_MODELS_DIR").unwrap())
            .join(&h.spec.filename);
        assert!(h.spec.path.is_file());
        h.manager.test_microphone(device.clone()).unwrap();
        let until = Instant::now() + Duration::from_secs(3);
        while h.manager.status().state == CaptureState::Starting && Instant::now() < until {
            thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(
            h.manager.status().state,
            CaptureState::Capturing,
            "{:?}",
            h.manager.status().last_error
        );
        assert!(h.manager.test_microphone(device.clone()).is_err());
        play();
        h.manager.stop();
        assert!(h.manager.wait_until_idle(Duration::from_secs(4)));
        assert!(h.sink.transcripts.lock().unwrap().is_empty());
        let peak = h
            .sink
            .capture_metrics
            .lock()
            .unwrap()
            .iter()
            .map(|m| m.peak_level)
            .fold(0.0f32, f32::max);
        println!("Test peak={peak:.4}; input released");
        assert!(peak > 0.);
        let snapshot = h
            .manager
            .start(LiveSessionConfig {
                session_id: "microphone-test".into(),
                stream_id: "mic-stream".into(),
                source: LiveSource::Microphone(device),
                model: h.spec.clone(),
                recognition_language: "en".into(),
                backend: BackendPreference::Auto,
                device_index: 0,
                vad: VadConfig::default(),
            })
            .unwrap();
        assert!(snapshot.status.application.is_none());
        assert_eq!(snapshot.status.scope, "microphone");
        play();
        let until = Instant::now() + Duration::from_secs(4);
        while Instant::now() < until
            && !h
                .sink
                .transcripts
                .lock()
                .unwrap()
                .iter()
                .any(|e| e.is_final)
        {
            thread::sleep(Duration::from_millis(100));
        }
        h.manager.stop();
        assert!(h.manager.wait_until_idle(Duration::from_secs(12)));
        let status = h.manager.status();
        assert_eq!(status.state, CaptureState::Idle, "{:?}", status.last_error);
        let events = h.sink.transcripts.lock().unwrap();
        let finals = events.iter().filter(|e| e.is_final).count();
        let words = events
            .iter()
            .filter(|e| e.is_final)
            .map(|e| e.text.to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        let hits = ["weather", "sunny", "today", "sky", "blue"]
            .iter()
            .filter(|w| words.contains(**w))
            .count();
        println!(
            "Partial={}, final={finals}, reference words={hits}/5, input released",
            events.len() - finals
        );
        assert!(hits >= 2);
    }

    fn repo_file(relative: &str) -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repo root")
            .join(relative)
    }

    fn spawn_wav_player(relative_wav: &str, seconds: u32) -> PlayerGuard {
        let script = repo_file("validation/phase3/play_wav_loop.ps1");
        let wav = repo_file(relative_wav);
        let child = Command::new("powershell")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-File",
                script.to_str().expect("script path"),
                "-Path",
                wav.to_str().expect("wav path"),
                "-Seconds",
                &seconds.to_string(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn powershell wav player");
        PlayerGuard(child)
    }

    fn wait_for_source_by_pid(pid: u32, timeout: Duration) -> ApplicationSource {
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(response) = enumerate_sources() {
                if let Some(source) = response.sources.into_iter().find(|source| {
                    source.process_id == pid && source.is_audio_active && source.capture_supported
                }) {
                    return source;
                }
            }
            if Instant::now() >= deadline {
                panic!("timed out waiting for audio session of pid {pid}");
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn wait_for_active_chrome_source(timeout: Duration) -> ApplicationSource {
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(response) = enumerate_sources() {
                if let Some(source) = response.sources.into_iter().find(|source| {
                    source.is_audio_active
                        && source.capture_supported
                        && source.process_name.to_ascii_lowercase().contains("chrome")
                }) {
                    return source;
                }
            }
            if Instant::now() >= deadline {
                panic!("timed out waiting for active Chrome audio session (start validation/phase3/player_a.html in Chrome)");
            }
            thread::sleep(Duration::from_millis(150));
        }
    }

    fn wait_for_final_text(
        harness: &LiveHarness,
        session_id: &str,
        predicate: impl Fn(&str) -> bool,
        timeout: Duration,
    ) -> Vec<crate::transcript::TranscriptEvent> {
        let deadline = Instant::now() + timeout;
        loop {
            let finals: Vec<_> = harness
                .sink
                .transcripts
                .lock()
                .unwrap()
                .iter()
                .filter(|event| event.session_id == session_id && event.is_final)
                .cloned()
                .collect();
            if finals
                .iter()
                .any(|event| predicate(&event.text.to_lowercase()))
            {
                return finals;
            }
            if Instant::now() >= deadline {
                return finals;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    #[test]
    #[ignore = "requires Chrome playing validation/phase3/player_a.html and a running PowerShell WAV player; validates process-tree isolation"]
    fn real_live_capture_isolates_selected_chrome_from_second_app() {
        let player = spawn_wav_player(
            "research/benchmark/datasets/librispeech_subset/1089-134691-0020.wav",
            60,
        );
        let powershell_source = wait_for_source_by_pid(player.0.id(), Duration::from_secs(10));
        let chrome_source = wait_for_active_chrome_source(Duration::from_secs(5));
        assert_ne!(chrome_source.process_id, powershell_source.process_id);
        eprintln!(
            "sources: chrome pid={} ({}) and powershell pid={} ({}) both active",
            chrome_source.process_id,
            chrome_source.application_id,
            powershell_source.process_id,
            powershell_source.application_id
        );
        let harness = LiveHarness::new();
        let session_id = "phase3-isolation";
        harness
            .start(chrome_source.clone(), session_id)
            .expect("start chrome capture");
        let finals = wait_for_final_text(
            &harness,
            session_id,
            |text| text.contains("full hour"),
            Duration::from_secs(22),
        );
        assert!(harness.manager.stop());
        assert!(harness.manager.wait_until_idle(Duration::from_secs(12)));
        let status = harness.manager.status();
        let metrics = harness.manager.metrics();
        let all_finals: Vec<_> = finals.clone();
        let combined = all_finals
            .iter()
            .map(|event| event.text.to_lowercase())
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("isolated finals: {combined}");
        eprintln!(
            "isolation status={:?} captured={}ms dropped={} vad_utterances={}",
            status.state,
            metrics.captured_duration_ms,
            metrics.dropped_frames,
            metrics.vad.utterances_started
        );
        assert_eq!(
            status.state,
            CaptureState::Idle,
            "status error: {:?}",
            status.last_error
        );
        assert!(
            combined.contains("full hour"),
            "missing selected-app speech: {combined}"
        );
        for forbidden in ["stephanos", "dedalus", "here comes"] {
            assert!(
                !combined.contains(forbidden),
                "second app speech leaked into transcript ({forbidden}): {combined}"
            );
        }
        assert!(metrics.vad.utterances_started >= 1);
        drop(player);
    }

    #[test]
    #[ignore = "requires Chrome playing validation/phase3/player_a.html; launches and kills its own PowerShell WAV player"]
    fn real_live_capture_stops_on_target_exit_and_restart_requires_new_identity() {
        let mut player = spawn_wav_player(
            "research/benchmark/datasets/librispeech_subset/1089-134691-0020.wav",
            60,
        );
        let source = wait_for_source_by_pid(player.0.id(), Duration::from_secs(10));
        let old_id = source.application_id.clone();
        let old_pid = source.process_id;
        let harness = LiveHarness::new();
        let session_id = "phase3-exit";
        harness
            .start(source.clone(), session_id)
            .expect("start capture");
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            if harness.manager.metrics().captured_frames > 24_000 {
                break;
            }
            assert!(Instant::now() < deadline, "capture did not produce frames");
            thread::sleep(Duration::from_millis(50));
        }
        let hidden_chrome_texts: Vec<String> = harness
            .sink
            .transcripts
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.is_final)
            .map(|event| event.text.to_lowercase())
            .collect();
        eprintln!("before kill finals: {hidden_chrome_texts:?}");

        // Terminate the selected process only.
        let _ = player.0.kill();
        let _ = player.0.wait();
        assert!(
            harness.manager.wait_until_idle(Duration::from_secs(12)),
            "session did not stop after target exit"
        );
        let status = harness.manager.status();
        let metrics = harness.manager.metrics();
        eprintln!(
            "after kill: state={:?} code={:?} last_error={:?} captured={}ms asr_ready={} asr_busy={}",
            status.state,
            status.last_error.as_ref().map(|e| e.code.as_str()),
            status.last_error,
            metrics.captured_duration_ms,
            harness.asr.status().model_ready,
            harness.asr.is_busy()
        );
        assert_eq!(status.state, CaptureState::TargetProcessExited);
        let error = status
            .last_error
            .clone()
            .expect("expected target exit error");
        assert_eq!(error.code, "target_process_exited");
        assert!(error.notify_user);
        assert!(metrics.captured_frames > 0);
        assert!(!harness.manager.stop(), "no active capture after stop");
        // The ASR runtime/model stays loaded after capture ends.
        assert!(harness.asr.status().model_ready);
        assert!(!harness.asr.is_busy());

        // Restart the same application: identity must differ, and using the old selected source must be rejected.
        let player2 = spawn_wav_player(
            "research/benchmark/datasets/librispeech_subset/1089-134691-0020.wav",
            40,
        );
        let source2 = wait_for_source_by_pid(player2.0.id(), Duration::from_secs(10));
        eprintln!(
            "restarted: old_id={old_id} old_pid={old_pid} new_id={} new_pid={}",
            source2.application_id, source2.process_id
        );
        assert_ne!(source2.application_id, old_id);
        let old_attempt = harness.start(source.clone(), "phase3-stale");
        let old_error = old_attempt.expect_err("stale source must not be captured");
        assert_eq!(old_error.code, "application_unavailable");
        assert!(!harness.manager.is_active());

        // The new process identity can be captured and transcribed.
        let session2 = "phase3-restarted";
        harness
            .start(source2.clone(), session2)
            .expect("start restarted source");
        let finals = wait_for_final_text(
            &harness,
            session2,
            |text| text.contains("hello") || text.contains("comes"),
            Duration::from_secs(18),
        );
        let combined = finals
            .iter()
            .map(|event| event.text.to_lowercase())
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("restarted finals: {combined}");
        assert!(harness.manager.stop());
        assert!(harness.manager.wait_until_idle(Duration::from_secs(12)));
        let final_status = harness.manager.status();
        assert_eq!(
            final_status.state,
            CaptureState::Idle,
            "status error: {:?}",
            final_status.last_error
        );
        assert!(
            combined.contains("hello") || combined.contains("comes"),
            "expected restarted app transcript, got {combined}"
        );
        assert!(
            !combined.contains("full hour"),
            "Chrome audio leaked into PowerShell capture: {combined}"
        );
        drop(player2);
    }

    #[test]
    #[ignore = "requires validation/phase3/clip_a_silence.wav; launches its own PowerShell WAV player"]
    fn real_live_capture_handles_silent_period_without_fake_speech() {
        let player = spawn_wav_player("validation/phase3/clip_a_silence.wav", 45);
        let source = wait_for_source_by_pid(player.0.id(), Duration::from_secs(10));
        let harness = LiveHarness::new();
        let session_id = "phase3-silence";
        harness.start(source, session_id).expect("start capture");
        let deadline = Instant::now() + Duration::from_secs(24);
        let finals;
        loop {
            let current_finals: Vec<_> = harness
                .sink
                .transcripts
                .lock()
                .unwrap()
                .iter()
                .filter(|event| event.session_id == session_id && event.is_final)
                .cloned()
                .collect();
            let hour_count = current_finals
                .iter()
                .filter(|event| event.text.to_lowercase().contains("full hour"))
                .count();
            if hour_count >= 2 || Instant::now() >= deadline {
                finals = current_finals;
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        assert!(harness.manager.stop());
        assert!(harness.manager.wait_until_idle(Duration::from_secs(12)));
        let status = harness.manager.status();
        let metrics = harness.manager.metrics();
        let capture_metrics = harness.sink.capture_metrics.lock().unwrap().clone();
        let texts: Vec<String> = finals.iter().map(|e| e.text.to_lowercase()).collect();
        eprintln!("silence test finals ({:?}): {:?}", status.state, texts);
        eprintln!(
            "silence test metrics: captured={}ms processed={}ms utterances={} ended={} discarded={} vad_avg_ms={:.3}",
            metrics.captured_duration_ms,
            metrics.processed_duration_ms,
            metrics.vad.utterances_started,
            metrics.vad.utterances_ended,
            metrics.vad.discarded_candidates,
            metrics.vad.inference_avg_ms
        );
        assert_eq!(
            status.state,
            CaptureState::Idle,
            "status error: {:?}",
            status.last_error
        );
        assert!(status.last_error.is_none());
        let full_utterances = texts
            .iter()
            .filter(|text| text.contains("full hour"))
            .count();
        assert!(
            full_utterances >= 2,
            "expected two speech utterances across silence, got {texts:?}"
        );
        // No spurious extra segments during the 4 s silent gaps.
        assert!(
            texts.len() <= 4,
            "unexpected extra segments during silence: {texts:?}"
        );
        assert!(metrics.vad.utterances_started >= 2);
        assert!(metrics.vad.model_loaded);
        assert!(metrics.vad.inference_avg_ms < 10.0);
        // During silence the real VAD probability dropped and no speech was active.
        assert!(
            capture_metrics
                .iter()
                .any(|m| !m.vad.speech_active && m.vad.speech_probability < 0.2),
            "expected observed low VAD probability during silent period"
        );
        // Speech segments are separated by the inserted 4 s silence.
        let mut sorted = finals.clone();
        sorted.sort_by_key(|event| event.start_ms);
        let has_gap = sorted
            .windows(2)
            .any(|pair| pair[1].start_ms.saturating_sub(pair[0].end_ms) >= 2_000);
        assert!(
            has_gap,
            "expected a multi-second gap between utterances: {sorted:?}"
        );
        drop(player);
    }

    #[test]
    #[ignore = "requires installed NeMo runtime + Nemotron model + VAD resources; launches its own PowerShell WAV player"]
    fn real_live_capture_persists_final_segments_for_history_and_export() {
        use crate::export::{render_export, ExportFormat, ExportOptions};
        use crate::storage::{
            Database, HistoryQuery, NewSessionRecord, SessionStatus, DEFAULT_ENGINE_ID,
        };

        let player = spawn_wav_player(
            "research/benchmark/datasets/librispeech_subset/1089-134691-0020.wav",
            45,
        );
        let source = wait_for_source_by_pid(player.0.id(), Duration::from_secs(10));
        let (harness, sessions) = LiveHarness::new_with_sessions();
        let session_id = "phase4-persist-session";
        let started_at = crate::platform::now_ms() as i64;
        let created = sessions
            .create_session(NewSessionRecord {
                id: session_id.to_string(),
                title: "PowerShell — persistence test".to_string(),
                source_application: Some(source.display_name.clone()),
                source_process_id: Some(source.process_id as i64),
                source_microphone: None,
                source_executable: source.executable_path.clone(),
                model_id: Some(harness.spec.model_id.clone()),
                recognition_language: Some("en".to_string()),
                engine_id: DEFAULT_ENGINE_ID.to_string(),
                started_at,
            })
            .expect("create session");
        assert_eq!(created.status, SessionStatus::Created);

        harness
            .start(source.clone(), session_id)
            .expect("start capture");
        // Wait for real audio to be captured and streamed as partial
        // hypotheses, then stop: the stop path flushes the pending utterance.
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let partials_seen = harness
                .sink
                .transcripts
                .lock()
                .unwrap()
                .iter()
                .any(|event| event.session_id == session_id && !event.is_final);
            let captured_ms = harness.manager.metrics().captured_duration_ms;
            if captured_ms >= 4_500 && partials_seen {
                break;
            }
            if Instant::now() >= deadline {
                let status = harness.manager.status();
                panic!(
                    "timed out waiting for live audio: status={:?} error={:?} captured_ms={} partials_seen={}",
                    status.state, status.last_error, captured_ms, partials_seen
                );
            }
            thread::sleep(Duration::from_millis(100));
        }
        // Allow another final segment to commit, then stop and flush.
        thread::sleep(Duration::from_millis(400));
        assert!(harness.manager.stop());
        assert!(harness.manager.wait_until_idle(Duration::from_secs(12)));
        let persistence_metrics = harness.manager.metrics();
        assert_eq!(
            persistence_metrics.dropped_frames, 0,
            "database persistence must not induce audio backlog/drops"
        );
        let captured_finals: Vec<_> = harness
            .sink
            .transcripts
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.session_id == session_id && event.is_final)
            .cloned()
            .collect();
        let all_events = harness.sink.transcripts.lock().unwrap().clone();
        let partial_count = all_events
            .iter()
            .filter(|event| event.session_id == session_id && !event.is_final)
            .count();
        assert!(partial_count > 0, "expected streamed partial events");
        assert!(!captured_finals.is_empty());

        let db = Database::open(&harness.paths.database_file).expect("open db");
        let detail = db.get_session_detail(session_id).expect("detail");
        eprintln!(
            "PERSISTED SESSION: status={:?} duration={:?} segments={} words={} partial_events={} final_events={}",
            detail.session.status,
            detail.session.duration_ms,
            detail.session.segment_count,
            detail.session.word_count,
            partial_count,
            captured_finals.len()
        );
        for segment in &detail.segments {
            eprintln!(
                "  SEGMENT #{} {}..{} words={} text={:?}",
                segment.segment_index,
                segment.start_ms,
                segment.end_ms,
                segment.words.len(),
                segment.text
            );
        }
        assert_eq!(detail.session.status, SessionStatus::Completed);
        assert_eq!(
            detail.session.source_process_id,
            Some(source.process_id as i64)
        );
        assert_eq!(
            detail.session.model_id.as_deref(),
            Some(crate::models::PRIMARY_MODEL_ID)
        );
        assert_eq!(detail.session.engine_id.as_deref(), Some(DEFAULT_ENGINE_ID));
        assert_eq!(detail.segments.len(), captured_finals.len());
        assert_eq!(detail.session.segment_count as usize, captured_finals.len());
        assert!(detail.session.word_count > 0);
        assert!(detail.session.duration_ms.unwrap_or(0) > 0);
        assert!(detail.session.ended_at.is_some());
        // Partial revisions were never stored; only final texts exist, verbatim.
        for (persisted, final_event) in detail.segments.iter().zip(captured_finals.iter()) {
            assert_eq!(persisted.text, final_event.text);
            assert_eq!(persisted.start_ms as u64, final_event.start_ms);
            assert_eq!(persisted.end_ms as u64, final_event.end_ms);
            if let Some(words) = final_event.words.as_ref() {
                assert_eq!(persisted.words.len(), words.len());
                assert_eq!(persisted.words[0].text, words[0].text);
            }
        }
        assert!(partial_count > detail.segments.len());

        // Searchable through SQLite FTS5.
        let history = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("hello".to_string()),
                ..HistoryQuery::default()
            })
            .expect("search");
        assert_eq!(history.total, 1);
        assert_eq!(history.sessions[0].id, session_id);
        assert_eq!(history.search_engine, "fts5");
        let by_app = db
            .list_sessions_filtered(HistoryQuery {
                application: Some(source.display_name.clone()),
                ..HistoryQuery::default()
            })
            .expect("app filter");
        assert_eq!(by_app.total, 1);

        // Render all export formats from the real persisted session.
        let options = ExportOptions::default();
        for (format, needle) in [
            (ExportFormat::Txt, "Voxen Transcript"),
            (ExportFormat::Srt, "-->"),
            (ExportFormat::Vtt, "WEBVTT"),
            (ExportFormat::Json, "\"schemaVersion\""),
        ] {
            let rendered = render_export(&detail, format, &options);
            assert!(rendered.contains(needle), "missing {needle} in {format:?}");
            assert!(
                rendered.to_lowercase().contains("hello"),
                "missing transcript text in {format:?}"
            );
        }
        let json: serde_json::Value =
            serde_json::from_str(&render_export(&detail, ExportFormat::Json, &options))
                .expect("json");
        assert_eq!(json["session"]["id"], session_id);
        // Session events were emitted (created, recording, saving, stopping, completed).
        let session_events = harness.sink.session_events.lock().unwrap().clone();
        let statuses: Vec<_> = session_events.iter().map(|e| e.status).collect();
        assert!(statuses.contains(&SessionStatus::Created));
        assert!(statuses.contains(&SessionStatus::Recording));
        assert!(statuses.contains(&SessionStatus::Completed));
        assert!(session_events
            .iter()
            .any(|e| e.segment_count > 0 && e.saving));
        drop(db);
        drop(player);
    }

    #[test]
    #[ignore = "requires installed NeMo runtime + Nemotron model + VAD resources; launches and kills its own PowerShell WAV player"]
    fn real_live_capture_target_exit_finalizes_session_failed_and_preserves_segments() {
        use crate::storage::{Database, NewSessionRecord, SessionStatus, DEFAULT_ENGINE_ID};

        let mut player = spawn_wav_player(
            "research/benchmark/datasets/librispeech_subset/1089-134691-0020.wav",
            60,
        );
        let source = wait_for_source_by_pid(player.0.id(), Duration::from_secs(10));
        let (harness, sessions) = LiveHarness::new_with_sessions();
        let session_id = "phase4-exit-session";
        sessions
            .create_session(NewSessionRecord {
                id: session_id.to_string(),
                title: "PowerShell — failure test".to_string(),
                source_application: Some(source.display_name.clone()),
                source_process_id: Some(source.process_id as i64),
                source_microphone: None,
                source_executable: source.executable_path.clone(),
                model_id: Some(harness.spec.model_id.clone()),
                recognition_language: Some("en".to_string()),
                engine_id: DEFAULT_ENGINE_ID.to_string(),
                started_at: crate::platform::now_ms() as i64,
            })
            .expect("create");
        harness
            .start(source.clone(), session_id)
            .expect("start capture");
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let partials_seen = harness
                .sink
                .transcripts
                .lock()
                .unwrap()
                .iter()
                .any(|event| event.session_id == session_id && !event.is_final);
            if harness.manager.metrics().captured_duration_ms >= 4_500 && partials_seen {
                break;
            }
            assert!(Instant::now() < deadline, "timed out waiting for audio");
            thread::sleep(Duration::from_millis(100));
        }
        let _ = player.0.kill();
        let _ = player.0.wait();
        assert!(harness.manager.wait_until_idle(Duration::from_secs(12)));
        let status = harness.manager.status();
        let metrics = harness.manager.metrics();
        eprintln!(
            "EXIT SESSION: capture_state={:?} error={:?} dropped={}",
            status.state,
            status.last_error.as_ref().map(|e| e.code.as_str()),
            metrics.dropped_frames
        );
        assert_eq!(status.state, CaptureState::TargetProcessExited);
        assert_eq!(
            status.last_error.as_ref().map(|e| e.code.as_str()),
            Some("target_process_exited")
        );
        let db = Database::open(&harness.paths.database_file).expect("db");
        let detail = db.get_session_detail(session_id).expect("detail");
        eprintln!(
            "EXIT SESSION DB: status={:?} segments={} words={} duration={:?}",
            detail.session.status,
            detail.session.segment_count,
            detail.session.word_count,
            detail.session.duration_ms
        );
        assert_eq!(detail.session.status, SessionStatus::Failed);
        assert_eq!(detail.session.segment_count as usize, detail.segments.len());
        assert!(detail.session.ended_at.is_some());
        // The stop/error path flushes the active utterance as a final segment.
        assert!(!detail.segments.is_empty());
        assert!(detail.session.word_count > 0);
        assert!(detail
            .segments
            .iter()
            .any(|segment| segment.text.to_lowercase().contains("hello")));
        assert!(harness.asr.status().model_ready);
        let events = harness.sink.session_events.lock().unwrap().clone();
        assert!(events
            .iter()
            .any(|event| event.session_id == session_id && event.status == SessionStatus::Failed));
    }

    #[test]
    fn recovery_retry_delays_are_bounded_immediate_then_1_2_4_seconds() {
        assert_eq!(recovery_retry_delay_ms(0), 0);
        assert_eq!(recovery_retry_delay_ms(1), 0);
        assert_eq!(recovery_retry_delay_ms(2), 1_000);
        assert_eq!(recovery_retry_delay_ms(3), 2_000);
        assert_eq!(recovery_retry_delay_ms(4), 4_000);
        assert_eq!(recovery_retry_delay_ms(5), 4_000);
        assert_eq!(MAX_RECOVERY_ATTEMPTS, 4);

        assert!(sleep_interruptible(
            &AtomicBool::new(false),
            Duration::from_millis(5)
        ));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            stop_thread.store(true, Ordering::SeqCst);
        });
        assert!(!sleep_interruptible(&stop, Duration::from_secs(5)));
    }

    #[test]
    fn capture_errors_classify_recoverable_versus_terminal_failures() {
        assert!(is_recoverable_capture_code("device_changed"));
        assert!(is_recoverable_capture_code("buffer_error"));
        assert!(is_recoverable_capture_code("application_session_missing"));
        assert!(!is_recoverable_capture_code("target_process_exited"));
        assert!(!is_recoverable_capture_code("unsupported_format"));
        assert!(!is_recoverable_capture_code("access_denied"));
        let mapped = crate::audio::capture::map_hresult(0x8889_0004u32 as i32, "ctx");
        assert_eq!(mapped.code, "device_changed");
        assert!(mapped.recoverable);
        let missing = CaptureErrorInfo::new("target_process_exited", "x", None, false);
        assert!(!is_recoverable_capture_code(&missing.code));
    }
}
