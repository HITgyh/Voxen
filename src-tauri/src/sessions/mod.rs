//! Session lifecycle management and asynchronous transcript persistence.
//!
//! `SessionManager` owns a dedicated persistence worker thread with its own
//! SQLite connection (WAL). Capture/audio/ASR threads only enqueue final
//! transcript events over a bounded channel and never perform database I/O.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::asr::types::{AsrErrorInfo, AsrMetrics, AsrStatus, LiveAsrMetrics};
use crate::audio::capture::{CaptureMetrics, CaptureStatus};
use crate::error::AppError;
use crate::events::{EventSink, SharedEventSink};
use crate::models::download::ModelDownloadEvent;
use crate::paths::AppPaths;
use crate::platform::now_ms;
use crate::storage::{Database, NewSessionRecord, SessionStatus, SessionSummary};
use crate::transcript::TranscriptEvent;

pub const PERSIST_QUEUE_CAPACITY: usize = 512;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionEvent {
    pub session_id: String,
    pub title: String,
    pub status: SessionStatus,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub duration_ms: Option<i64>,
    pub segment_count: i64,
    pub word_count: i64,
    pub source_microphone: Option<String>,
    pub source_application: Option<String>,
    pub source_process_id: Option<i64>,
    pub source_executable: Option<String>,
    pub model_id: Option<String>,
    pub recognition_language: Option<String>,
    pub engine_id: Option<String>,
    pub saving: bool,
    pub persistence_error: Option<String>,
    pub updated_at: i64,
}

impl SessionEvent {
    fn from_summary(summary: &SessionSummary, persistence_error: Option<String>) -> Self {
        let saving = summary.status.is_active() && persistence_error.is_none();
        Self {
            session_id: summary.id.clone(),
            title: summary.title.clone(),
            status: summary.status,
            started_at: summary.started_at,
            ended_at: summary.ended_at,
            duration_ms: summary.duration_ms,
            segment_count: summary.segment_count,
            word_count: summary.word_count,
            source_application: summary.source_application.clone(),
            source_process_id: summary.source_process_id,
            source_microphone: summary.source_microphone.clone(),
            source_executable: summary.source_executable.clone(),
            model_id: summary.model_id.clone(),
            recognition_language: summary.recognition_language.clone(),
            engine_id: summary.engine_id.clone(),
            saving,
            persistence_error,
            updated_at: summary.updated_at,
        }
    }
}

enum PersistCommand {
    CreateSession {
        record: NewSessionRecord,
        reply: Sender<Result<SessionEvent, AppError>>,
    },
    SetStatus {
        session_id: String,
        status: SessionStatus,
        reply: Option<Sender<Result<SessionEvent, AppError>>>,
    },
    FinalSegment {
        event: TranscriptEvent,
    },
    TranslationResult {
        session_id: String,
        segment_id: String,
        translated_text: String,
    },
    Finalize {
        session_id: String,
        status: SessionStatus,
        ended_at: i64,
        reply: Sender<Result<SessionEvent, AppError>>,
    },
    Recover {
        reply: Sender<Result<Vec<SessionSummary>, AppError>>,
    },
    Flush(Sender<Result<(), AppError>>),
    Shutdown,
}

pub struct SessionManager {
    retain_segments: bool,
    tx: Mutex<SyncSender<PersistCommand>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    sink: SharedEventSink,
    snapshot: Arc<RwLock<Option<SessionEvent>>>,
    active_id: Mutex<Option<String>>,
    write_failed: Arc<AtomicBool>,
}

impl SessionManager {
    pub fn new(paths: &AppPaths, sink: SharedEventSink) -> Result<Self, AppError> {
        let db = Database::open(&paths.database_file)?;
        let (tx, rx) = mpsc::sync_channel::<PersistCommand>(PERSIST_QUEUE_CAPACITY);
        let snapshot = Arc::new(RwLock::new(None));
        let worker_sink = Arc::clone(&sink);
        let worker_snapshot = Arc::clone(&snapshot);
        let write_failed = Arc::new(AtomicBool::new(false));
        let failed = write_failed.clone();
        let worker = thread::Builder::new()
            .name("voxen-persistence".to_string())
            .spawn(move || run_worker(db, rx, worker_sink, worker_snapshot, failed))
            .map_err(|error| AppError::io("Failed to spawn persistence worker", error))?;

        let (reply_tx, reply_rx) = mpsc::channel();
        if tx
            .send(PersistCommand::Recover { reply: reply_tx })
            .is_err()
        {
            let _ = worker.join();
            return Err(AppError::new(
                "persistence_unavailable",
                "The persistence worker stopped before recovery.",
            ));
        }
        let recovered = reply_rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| {
                AppError::new(
                    "persistence_timeout",
                    "Session recovery did not finish in time.",
                )
            })??;
        if !recovered.is_empty() {
            eprintln!(
                "[voxen] recovered {} interrupted session(s) on startup",
                recovered.len()
            );
        }

        Ok(Self {
            retain_segments: paths.database_file != std::path::Path::new(":memory:"),
            tx: Mutex::new(tx),
            worker: Mutex::new(Some(worker)),
            sink,
            snapshot,
            active_id: Mutex::new(None),
            write_failed,
        })
    }

    fn request<T>(
        &self,
        build: impl FnOnce(Sender<Result<T, AppError>>) -> PersistCommand,
    ) -> Result<T, AppError> {
        let (reply_tx, reply_rx) = mpsc::channel();
        {
            let sender = self.tx.lock().unwrap_or_else(|e| e.into_inner());
            sender.send(build(reply_tx)).map_err(|_| {
                AppError::new(
                    "persistence_unavailable",
                    "The persistence worker is not running.",
                )
            })?;
        }
        match reply_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(result) => result,
            Err(_) => Err(AppError::new(
                "persistence_timeout",
                "The persistence worker did not respond in time.",
            )),
        }
    }

    pub fn create_session(&self, record: NewSessionRecord) -> Result<SessionEvent, AppError> {
        let mut active = self.active_id.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(id) = active.as_ref() {
            return Err(AppError::new(
                "session_active",
                format!("Session {id} is still active. Stop it before starting another recording."),
            ));
        }
        let event = self.request(|reply| PersistCommand::CreateSession { record, reply })?;
        *active = Some(event.session_id.clone());
        Ok(event)
    }

    /// Non-blocking enqueue from the ASR/event path. Partials are never sent here.
    pub fn on_transcript_event(&self, event: &TranscriptEvent) {
        if !self.retain_segments || !event.is_final {
            return;
        }
        let active = self.active_id.lock().unwrap_or_else(|e| e.into_inner());
        if active.as_deref() != Some(event.session_id.as_str()) {
            return;
        }
        let command = PersistCommand::FinalSegment {
            event: event.clone(),
        };
        let result = {
            let sender = self.tx.lock().unwrap_or_else(|e| e.into_inner());
            sender.try_send(command)
        };
        match result {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => self.record_queue_error(
                &event.session_id,
                "The persistence queue is full; a final segment was not queued for saving.",
            ),
            Err(TrySendError::Disconnected(_)) => self.record_queue_error(
                &event.session_id,
                "The persistence worker is unavailable; a final segment was not saved.",
            ),
        }
    }

    /// Non-blocking enqueue of an optional translated segment association.
    /// Translation results never block the ASR/translation path on SQLite.
    pub fn on_translated_segment(&self, session_id: &str, segment_id: &str, translated_text: &str) {
        if !self.retain_segments || translated_text.trim().is_empty() {
            return;
        }
        let command = PersistCommand::TranslationResult {
            session_id: session_id.to_string(),
            segment_id: segment_id.to_string(),
            translated_text: translated_text.to_string(),
        };
        let result = {
            let sender = self.tx.lock().unwrap_or_else(|e| e.into_inner());
            sender.try_send(command)
        };
        match result {
            Ok(()) => {}
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                self.write_failed.store(true, Ordering::Release);
                eprintln!(
                    "[voxen] translation persistence queue unavailable; translated text for segment {segment_id} was not saved"
                );
            }
        }
    }

    fn record_queue_error(&self, session_id: &str, message: &str) {
        self.write_failed.store(true, Ordering::Release);
        let event = {
            let mut guard = self.snapshot.write().unwrap_or_else(|e| e.into_inner());
            match guard.as_mut() {
                Some(current) if current.session_id == session_id => {
                    current.saving = false;
                    current.persistence_error = Some(message.to_string());
                    current.updated_at = now_ms() as i64;
                    Some(current.clone())
                }
                _ => None,
            }
        };
        if let Some(event) = event {
            self.sink.session_event(&event);
        }
    }

    pub fn mark_recording(&self, session_id: &str) -> Result<SessionEvent, AppError> {
        self.set_status(session_id, SessionStatus::Recording)
    }

    pub fn mark_stopping(&self, session_id: &str) -> Result<SessionEvent, AppError> {
        self.set_status(session_id, SessionStatus::Stopping)
    }

    pub fn set_status(
        &self,
        session_id: &str,
        status: SessionStatus,
    ) -> Result<SessionEvent, AppError> {
        let session_id = session_id.to_string();
        self.request(move |reply| PersistCommand::SetStatus {
            session_id,
            status,
            reply: Some(reply),
        })
    }

    pub fn finalize_session(
        &self,
        session_id: &str,
        status: SessionStatus,
        ended_at: i64,
    ) -> Result<SessionEvent, AppError> {
        let result = self.request(|reply| PersistCommand::Finalize {
            session_id: session_id.to_string(),
            status,
            ended_at,
            reply,
        });
        {
            let mut active = self.active_id.lock().unwrap_or_else(|e| e.into_inner());
            if active.as_deref() == Some(session_id) {
                *active = None;
            }
        }
        match result {
            Ok(event) => Ok(event),
            Err(error) => {
                // Preserve the in-memory final state and surface the DB failure.
                let message = format!("{}: {}", error.code, error.message);
                let event = {
                    let mut guard = self.snapshot.write().unwrap_or_else(|e| e.into_inner());
                    match guard.as_mut() {
                        Some(current) if current.session_id == session_id => {
                            current.status = status;
                            current.ended_at = Some(ended_at);
                            current.saving = false;
                            current.persistence_error = Some(message);
                            current.updated_at = now_ms() as i64;
                            Some(current.clone())
                        }
                        _ => None,
                    }
                };
                if let Some(event) = event {
                    self.sink.session_event(&event);
                }
                Err(error)
            }
        }
    }

    pub(crate) fn mark_unsaved(&self) {
        self.write_failed.store(true, Ordering::Release);
    }

    pub fn flush(&self) -> Result<(), AppError> {
        let (reply, ack) = mpsc::channel();
        let tx = self.tx.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut marker = PersistCommand::Flush(reply);
        let timeout = || {
            AppError::new(
                "persistence_timeout",
                "Pending writes could not be confirmed. Retry exit.",
            )
        };
        loop {
            match tx.try_send(marker) {
                Ok(()) => break,
                Err(TrySendError::Full(pending)) if std::time::Instant::now() < deadline => {
                    marker = pending;
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => return Err(timeout()),
            }
        }
        ack.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .map_err(|_| timeout())??;
        if self.write_failed.swap(false, Ordering::AcqRel) {
            return Err(AppError::new(
                "exit_save_failed",
                "Some segments could not be saved.",
            ));
        }
        Ok(())
    }

    pub fn get_active_session(&self) -> Option<SessionEvent> {
        let guard = self.snapshot.read().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .filter(|event| event.status.is_active())
            .cloned()
    }

    pub fn is_active_session(&self, session_id: &str) -> bool {
        self.active_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_deref()
            == Some(session_id)
    }
}

impl Drop for SessionManager {
    fn drop(&mut self) {
        if let Ok(sender) = self.tx.lock() {
            let _ = sender.send(PersistCommand::Shutdown);
        }
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(worker) = guard.take() {
                let _ = worker.join();
            }
        }
    }
}

fn run_worker(
    db: Database,
    rx: Receiver<PersistCommand>,
    sink: SharedEventSink,
    snapshot: Arc<RwLock<Option<SessionEvent>>>,
    failed: Arc<AtomicBool>,
) {
    while let Ok(command) = rx.recv() {
        match command {
            PersistCommand::CreateSession { record, reply } => {
                let result = db
                    .create_session(&record)
                    .map(|summary| SessionEvent::from_summary(&summary, None));
                if let Ok(event) = &result {
                    publish_event(&sink, &snapshot, event);
                }
                let _ = reply.send(result);
            }
            PersistCommand::SetStatus {
                session_id,
                status,
                reply,
            } => {
                let result = db
                    .set_session_status(&session_id, status)
                    .map(|summary| SessionEvent::from_summary(&summary, None));
                match &result {
                    Ok(event) => publish_event(&sink, &snapshot, event),
                    Err(error) => publish_error(&sink, &snapshot, &session_id, error),
                }
                if let Some(reply) = reply {
                    let _ = reply.send(result);
                }
            }
            PersistCommand::FinalSegment { event } => match db.insert_final_segment(&event) {
                Ok(Some(summary)) => {
                    let session_event = SessionEvent::from_summary(&summary, None);
                    publish_event(&sink, &snapshot, &session_event);
                }
                Ok(None) => {}
                Err(error) => {
                    failed.store(true, Ordering::Release);
                    publish_error(&sink, &snapshot, &event.session_id, &error)
                }
            },
            PersistCommand::TranslationResult {
                session_id,
                segment_id,
                translated_text,
            } => {
                if let Err(error) =
                    db.update_segment_translation(&session_id, &segment_id, &translated_text)
                {
                    failed.store(true, Ordering::Release);
                    eprintln!("[voxen] failed to persist translated segment {segment_id}: {error}");
                }
            }
            PersistCommand::Finalize {
                session_id,
                status,
                ended_at,
                reply,
            } => {
                let result = db
                    .finalize_session(&session_id, status, ended_at)
                    .map(|summary| SessionEvent::from_summary(&summary, None));
                match &result {
                    Ok(event) => publish_event(&sink, &snapshot, event),
                    Err(error) => publish_error(&sink, &snapshot, &session_id, error),
                }
                let _ = reply.send(result);
            }
            PersistCommand::Recover { reply } => {
                let result = db.recover_interrupted_sessions();
                if let Ok(recovered) = &result {
                    for summary in recovered {
                        let event = SessionEvent::from_summary(summary, None);
                        sink.session_event(&event);
                    }
                }
                let _ = reply.send(result);
            }
            PersistCommand::Flush(reply) => {
                let _ = reply.send(Ok(()));
            }
            PersistCommand::Shutdown => {
                // Graceful Voxen shutdown: active recordings become interrupted,
                // preserving every committed segment.
                let _ = db.recover_interrupted_sessions();
                break;
            }
        }
    }
}

fn publish_event(
    sink: &SharedEventSink,
    snapshot: &Arc<RwLock<Option<SessionEvent>>>,
    event: &SessionEvent,
) {
    {
        let mut guard = snapshot.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(event.clone());
    }
    sink.session_event(event);
}

fn publish_error(
    sink: &SharedEventSink,
    snapshot: &Arc<RwLock<Option<SessionEvent>>>,
    session_id: &str,
    error: &AppError,
) {
    let event = {
        let mut guard = snapshot.write().unwrap_or_else(|e| e.into_inner());
        match guard.as_mut() {
            Some(current) if current.session_id == session_id => {
                current.saving = false;
                current.persistence_error = Some(format!("{}: {}", error.code, error.message));
                current.updated_at = now_ms() as i64;
                Some(current.clone())
            }
            _ => None,
        }
    };
    if let Some(event) = event {
        sink.session_event(&event);
    }
}

/// Event sink decorator: forwards every event to the UI/base sink and enqueues
/// final transcript events for asynchronous persistence.
pub struct PersistingEventSink {
    inner: SharedEventSink,
    sessions: Arc<SessionManager>,
    vocabulary: Option<Arc<RwLock<crate::vocabulary::VocabularyRuntime>>>,
    translation: Option<Arc<crate::translation::TranslationManager>>,
}

impl PersistingEventSink {
    #[cfg(test)]
    #[allow(dead_code)]
    pub fn new(inner: SharedEventSink, sessions: Arc<SessionManager>) -> Self {
        Self {
            inner,
            sessions,
            vocabulary: None,
            translation: None,
        }
    }

    #[cfg(test)]
    pub fn new_with_vocabulary(
        inner: SharedEventSink,
        sessions: Arc<SessionManager>,
        vocabulary: Arc<RwLock<crate::vocabulary::VocabularyRuntime>>,
    ) -> Self {
        Self {
            inner,
            sessions,
            vocabulary: Some(vocabulary),
            translation: None,
        }
    }

    pub fn new_with_runtime(
        inner: SharedEventSink,
        sessions: Arc<SessionManager>,
        vocabulary: Arc<RwLock<crate::vocabulary::VocabularyRuntime>>,
        translation: Arc<crate::translation::TranslationManager>,
    ) -> Self {
        Self {
            inner,
            sessions,
            vocabulary: Some(vocabulary),
            translation: Some(translation),
        }
    }
}

impl EventSink for PersistingEventSink {
    fn asr_status(&self, status: &AsrStatus) {
        self.inner.asr_status(status);
    }

    fn transcript(&self, event: &TranscriptEvent) {
        // Live UI receives conservative vocabulary corrections on finalized
        // segments when enabled; persistence always receives the untouched raw
        // ASR event so both versions are recorded.
        let corrected_event = if event.is_final {
            self.vocabulary.as_ref().and_then(|runtime| {
                let guard = runtime.read().unwrap_or_else(|e| e.into_inner());
                guard.correct_final(&event.text).map(|text| {
                    let mut copy = event.clone();
                    copy.text = text;
                    copy
                })
            })
        } else {
            None
        };
        self.inner
            .transcript(corrected_event.as_ref().unwrap_or(event));
        self.sessions.on_transcript_event(event);
        if let Some(translation) = self.translation.as_ref() {
            translation.submit(corrected_event.as_ref().unwrap_or(event));
        }
    }

    fn asr_metrics(&self, metrics: &AsrMetrics) {
        self.inner.asr_metrics(metrics);
    }

    fn asr_error(&self, error: &AsrErrorInfo) {
        self.inner.asr_error(error);
    }

    fn model_download(&self, event: &ModelDownloadEvent) {
        self.inner.model_download(event);
    }

    fn capture_status(&self, status: &CaptureStatus) {
        self.inner.capture_status(status);
    }

    fn capture_metrics(&self, metrics: &CaptureMetrics) {
        self.inner.capture_metrics(metrics);
    }

    fn live_asr_metrics(&self, metrics: &LiveAsrMetrics) {
        self.inner.live_asr_metrics(metrics);
    }

    fn session_event(&self, event: &SessionEvent) {
        self.inner.session_event(event);
    }

    fn translation(&self, event: &crate::translation::TranslationEvent) {
        self.inner.translation(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingEventSink;
    use crate::transcript::{TranscriptEvent, TranscriptWord};
    use tempfile::tempdir;

    fn test_paths(dir: &tempfile::TempDir) -> AppPaths {
        AppPaths::from_dirs(dir.path().join("config"), dir.path().join("data"))
    }

    fn final_event(session_id: &str, segment_id: &str, index: u32, text: &str) -> TranscriptEvent {
        TranscriptEvent {
            seq: index as u64 + 1,
            session_id: session_id.to_string(),
            stream_id: "stream".to_string(),
            segment_id: segment_id.to_string(),
            segment_index: index,
            revision: 2,
            is_final: true,
            text: text.to_string(),
            start_ms: index as u64 * 1000 + 200,
            end_ms: index as u64 * 1000 + 900,
            words: Some(vec![TranscriptWord {
                text: text.to_string(),
                start_ms: 200,
                end_ms: 900,
                confidence: Some(0.9),
            }]),
            confidence: None,
            engine: "nemo-speech".to_string(),
            model_id: "nemotron".to_string(),
            recognition_language: Some("en".to_string()),
            source: "native".to_string(),
            emitted_at_ms: 1_700_000_000_000 + index as u64,
        }
    }

    fn record(id: &str) -> NewSessionRecord {
        NewSessionRecord {
            id: id.to_string(),
            title: "Chrome — test".to_string(),
            source_application: Some("chrome".to_string()),
            source_process_id: Some(1234),
            source_microphone: None,
            source_executable: Some("C:\\Chrome\\chrome.exe".to_string()),
            model_id: Some("nemotron".to_string()),
            recognition_language: Some("en".to_string()),
            engine_id: crate::storage::DEFAULT_ENGINE_ID.to_string(),
            started_at: 10_000,
        }
    }

    #[test]
    fn manager_creates_persists_duplicates_and_finalizes_session() {
        let dir = tempdir().expect("tempdir");
        let paths = test_paths(&dir);
        paths.ensure_directories().expect("dirs");
        let sink = Arc::new(RecordingEventSink::new());
        let shared: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
        let manager = SessionManager::new(&paths, shared).expect("manager");

        let created = manager.create_session(record("sess-1")).expect("create");
        assert_eq!(created.status, SessionStatus::Created);
        assert!(created.saving);
        assert_eq!(
            manager.get_active_session().expect("active").session_id,
            "sess-1"
        );

        // A second session cannot be created while one is active.
        let active_error = manager
            .create_session(record("sess-2"))
            .expect_err("second active session rejected");
        assert_eq!(active_error.code, "session_active");

        let recording = manager.mark_recording("sess-1").expect("recording");
        assert_eq!(recording.status, SessionStatus::Recording);
        assert!(manager.is_active_session("sess-1"));

        // Partial events are never persisted.
        let mut partial = final_event("sess-1", "seg-partial", 0, "Provisional");
        partial.is_final = false;
        manager.on_transcript_event(&partial);
        // Final events belonging to other sessions (e.g. WAV tests) are ignored.
        manager.on_transcript_event(&final_event("not-active", "seg-other", 0, "Other"));
        manager.on_transcript_event(&final_event("sess-1", "seg-1", 0, "Hello world"));
        // Duplicate final event is safe.
        manager.on_transcript_event(&final_event("sess-1", "seg-1", 0, "Hello world"));
        manager.on_transcript_event(&final_event("sess-1", "seg-2", 1, "Second line"));

        let stopping = manager.mark_stopping("sess-1").expect("stopping");
        assert_eq!(stopping.status, SessionStatus::Stopping);
        let finalized = manager
            .finalize_session("sess-1", SessionStatus::Completed, 15_500)
            .expect("finalize");
        assert_eq!(finalized.status, SessionStatus::Completed);
        assert!(!finalized.saving);
        assert_eq!(finalized.segment_count, 2);
        assert_eq!(finalized.word_count, 2);
        assert!(manager.get_active_session().is_none());
        assert!(!manager.is_active_session("sess-1"));

        let db = Database::open(&paths.database_file).expect("open db");
        let detail = db.get_session_detail("sess-1").expect("detail");
        assert_eq!(detail.session.segment_count, 2);
        assert_eq!(detail.session.word_count, 2);
        assert_eq!(detail.session.status, SessionStatus::Completed);
        assert_eq!(detail.session.duration_ms, Some(5_500));
        assert_eq!(detail.segments[0].text, "Hello world");
        assert_eq!(detail.segments[1].text, "Second line");
        assert_eq!(detail.segments[0].words.len(), 1);
        // No partial or foreign-session segments were written.
        assert!(db.get_session_detail("not-active").is_err());
        assert_eq!(db.storage_info().expect("info").segment_count, 2);

        // After finalization the manager can be reused for a new session; the
        // same id cannot be inserted twice and both sessions coexist.
        let second = manager
            .create_session(record("sess-2"))
            .expect("second session");
        assert_eq!(second.status, SessionStatus::Created);
        manager.mark_recording("sess-2").expect("recording 2");
        manager
            .finalize_session("sess-2", SessionStatus::Completed, 20_000)
            .expect("finalize 2");
        let db = Database::open(&paths.database_file).expect("open db");
        assert_eq!(db.count_sessions().expect("count"), 2);
        let duplicate = db
            .create_session(&record("sess-1"))
            .expect_err("duplicate id rejected at database level");
        assert_eq!(duplicate.code, "session_exists");
    }

    #[test]
    fn startup_recovery_and_graceful_shutdown_preserve_committed_segments() {
        let dir = tempdir().expect("tempdir");
        let paths = test_paths(&dir);
        paths.ensure_directories().expect("dirs");

        // Simulate a crash: a Recording session with one committed final segment and no finalize.
        {
            let db = Database::open(&paths.database_file).expect("open");
            db.create_session(&record("crashed")).expect("create");
            db.set_session_status("crashed", SessionStatus::Recording)
                .expect("recording");
            db.insert_final_segment(&final_event(
                "crashed",
                "seg-crash",
                0,
                "Committed before crash",
            ))
            .expect("insert");
        }
        let sink = Arc::new(RecordingEventSink::new());
        let shared: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
        let manager = SessionManager::new(&paths, shared).expect("manager");
        assert!(manager.get_active_session().is_none());
        {
            let db = Database::open(&paths.database_file).expect("open");
            let detail = db.get_session_detail("crashed").expect("detail");
            assert_eq!(detail.session.status, SessionStatus::Interrupted);
            assert_eq!(detail.session.segment_count, 1);
            assert_eq!(detail.segments[0].text, "Committed before crash");
            assert!(detail.session.ended_at.is_some());
            assert!(detail.session.duration_ms.unwrap() >= 900);
        }

        // Graceful manager drop with an active session interrupts it as well.
        manager.create_session(record("active")).expect("create");
        manager.mark_recording("active").expect("recording");
        manager.on_transcript_event(&final_event(
            "active",
            "seg-active",
            0,
            "Saved during shutdown",
        ));
        drop(manager);
        let db = Database::open(&paths.database_file).expect("open");
        let detail = db.get_session_detail("active").expect("detail");
        assert_eq!(detail.session.status, SessionStatus::Interrupted);
        assert_eq!(detail.segments.len(), 1);
        assert_eq!(detail.segments[0].text, "Saved during shutdown");
    }

    #[test]
    fn persisting_sink_corrects_live_final_events_but_persists_raw_text_separately() {
        let dir = tempdir().expect("tempdir");
        let paths = test_paths(&dir);
        paths.ensure_directories().expect("dirs");
        {
            let db = Database::open(&paths.database_file).expect("prep db");
            db.create_vocabulary_entry(crate::vocabulary::VocabularyInput {
                term: "Transformer".to_string(),
                category: crate::vocabulary::VocabularyCategory::ArtificialIntelligence,
                enabled: true,
            })
            .expect("seed vocabulary");
        }
        let recording = Arc::new(RecordingEventSink::new());
        let shared: SharedEventSink = Arc::clone(&recording) as SharedEventSink;
        let manager = Arc::new(SessionManager::new(&paths, Arc::clone(&shared)).expect("manager"));
        let vocabulary = Arc::new(RwLock::new(crate::vocabulary::VocabularyRuntime {
            terms: vec!["Transformer".to_string()],
            correction_enabled: true,
        }));
        let sink = PersistingEventSink::new_with_vocabulary(
            shared,
            Arc::clone(&manager),
            Arc::clone(&vocabulary),
        );

        manager
            .create_session(record("vocab-session"))
            .expect("create");
        manager.mark_recording("vocab-session").expect("recording");

        let mut partial = final_event("vocab-session", "seg-1", 0, "the transformer");
        partial.is_final = false;
        partial.revision = 1;
        sink.transcript(&partial);
        sink.transcript(&final_event(
            "vocab-session",
            "seg-1",
            0,
            "the transformer works",
        ));
        manager
            .finalize_session("vocab-session", SessionStatus::Completed, 15_500)
            .expect("finalize");

        // UI sink saw the raw partial and the corrected final event.
        let emitted = recording.transcripts.lock().unwrap().clone();
        assert_eq!(emitted.len(), 2);
        assert_eq!(emitted[0].text, "the transformer");
        assert!(!emitted[0].is_final);
        assert_eq!(emitted[1].text, "the Transformer works");
        assert!(emitted[1].is_final);

        // Persistence recorded raw ASR text plus the corrected copy separately.
        let db = Database::open(&paths.database_file).expect("db");
        let corrected_view = db
            .get_session_detail_with_options("vocab-session", true, false)
            .expect("corrected view");
        assert_eq!(corrected_view.segments[0].text, "the Transformer works");
        assert_eq!(corrected_view.segments[0].raw_text, "the transformer works");
        assert_eq!(
            corrected_view.segments[0].corrected_text.as_deref(),
            Some("the Transformer works")
        );
        let raw_view = db
            .get_session_detail_with_options("vocab-session", false, true)
            .expect("raw view");
        assert_eq!(raw_view.segments[0].text, "the transformer works");

        // Disabling correction for live events stops UI rewriting while raw
        // persistence remains untouched.
        {
            let mut guard = vocabulary.write().unwrap();
            guard.correction_enabled = false;
        }
        manager
            .create_session(record("vocab-session-2"))
            .expect("create 2");
        manager
            .mark_recording("vocab-session-2")
            .expect("recording 2");
        sink.transcript(&final_event(
            "vocab-session-2",
            "seg-a",
            0,
            "another transformer",
        ));
        manager
            .finalize_session("vocab-session-2", SessionStatus::Completed, 25_000)
            .expect("finalize 2");
        let emitted = recording.transcripts.lock().unwrap().clone();
        assert_eq!(emitted.last().expect("last").text, "another transformer");
    }

    #[test]
    fn lite_sessions_finish_without_retaining_text_or_creating_history() {
        let dir = tempdir().unwrap();
        let mut paths = test_paths(&dir);
        let history = paths.database_file.clone();
        paths.database_file = ":memory:".into();
        let manager = SessionManager::new(&paths, Arc::new(RecordingEventSink::new())).unwrap();
        manager.create_session(record("lite")).unwrap();
        manager.mark_recording("lite").unwrap();
        manager.on_transcript_event(&final_event("lite", "seg", 0, "local"));
        manager.on_translated_segment("lite", "seg", "本地");
        let done = manager
            .finalize_session("lite", SessionStatus::Completed, 5000)
            .unwrap();
        assert_eq!(done.segment_count, 0);
        assert!(!history.exists());
    }

    #[test]
    fn exit_flush_keeps_last_translations_after_database_reopen() {
        let dir = tempdir().unwrap();
        let paths = test_paths(&dir);
        paths.ensure_directories().unwrap();
        let sink: SharedEventSink = Arc::new(RecordingEventSink::new());
        {
            let sessions = Arc::new(SessionManager::new(&paths, sink.clone()).unwrap());
            let translator = crate::translation::TranslationManager::new(
                paths.clone(),
                sink,
                Some(sessions.clone()),
                true,
                "zh-CN",
            );
            sessions.create_session(record("exit")).unwrap();
            sessions.mark_recording("exit").unwrap();
            for i in 0..5 {
                let mut event = final_event("exit", &format!("s{i}"), i, &format!("原文{i}"));
                event.recognition_language = Some("zh-CN".into());
                sessions.on_transcript_event(&event);
                translator.submit(&event);
            }
            sessions
                .finalize_session("exit", SessionStatus::Completed, 20_000)
                .unwrap();
            translator.flush(Duration::from_secs(3)).unwrap();
            sessions.flush().unwrap();
            sessions.mark_unsaved();
            assert_eq!(sessions.flush().unwrap_err().code, "exit_save_failed");
            sessions.flush().unwrap();
            translator.shutdown();
        }
        let db = Database::open(&paths.database_file).unwrap();
        let detail = db.get_session_detail("exit").unwrap();
        assert_eq!(detail.segments.len(), 5);
        let last = detail.segments.last().unwrap();
        assert_eq!(last.text, "原文4");
        assert_eq!(last.translated_text.as_deref(), Some("原文4"));
        assert_eq!((last.start_ms, last.end_ms), (4200, 4900));
    }

    #[test]
    fn translated_segment_is_persisted_by_id_without_replacing_original_text() {
        let dir = tempdir().expect("tempdir");
        let paths = test_paths(&dir);
        paths.ensure_directories().expect("dirs");
        let sink = Arc::new(RecordingEventSink::new());
        let shared: SharedEventSink = Arc::clone(&sink) as SharedEventSink;
        let manager = Arc::new(SessionManager::new(&paths, shared).expect("manager"));
        manager
            .create_session(record("tx-session"))
            .expect("create");
        manager.mark_recording("tx-session").expect("recording");

        manager.on_transcript_event(&final_event(
            "tx-session",
            "seg-tx-1",
            0,
            "The model runs locally.",
        ));
        manager.on_translated_segment("tx-session", "seg-tx-1", "模型在本地运行。");
        manager.flush().unwrap();
        // Unknown segment ids are ignored without affecting persistence.
        manager.on_translated_segment("tx-session", "missing-seg", "忽略");
        manager.on_translated_segment("not-active", "seg-tx-1", "错误会话");
        manager
            .finalize_session("tx-session", SessionStatus::Completed, 25_000)
            .expect("finalize");

        let db = Database::open(&paths.database_file).expect("db");
        let detail = db.get_session_detail("tx-session").expect("detail");
        assert_eq!(detail.segments.len(), 1);
        assert_eq!(detail.segments[0].text, "The model runs locally.");
        assert_eq!(detail.segments[0].raw_text, "The model runs locally.");
        assert_eq!(
            detail.segments[0].translated_text.as_deref(),
            Some("模型在本地运行。")
        );
        // A duplicate translation result is safe and keeps original text intact.
        manager.on_translated_segment("tx-session", "seg-tx-1", "模型在本地运行。");
        manager.on_translated_segment("tx-session", "seg-tx-1", "");
        manager.flush().unwrap();
        let after = db.get_session_detail("tx-session").expect("detail after");
        assert_eq!(
            after.segments[0].translated_text.as_deref(),
            Some("模型在本地运行。")
        );
    }
}
