use std::sync::Arc;

use serde::Serialize;
use tauri::Emitter;

use crate::asr::types::{AsrErrorInfo, AsrMetrics, AsrStatus, LiveAsrMetrics};
use crate::audio::capture::{CaptureMetrics, CaptureStatus};
use crate::models::download::ModelDownloadEvent;
use crate::sessions::SessionEvent;
use crate::transcript::TranscriptEvent;
use crate::translation::TranslationEvent;

/// Event sink abstraction so the ASR worker and model downloader can run headlessly in
/// tests/validation without a Tauri runtime, while production emits Tauri events.
pub trait EventSink: Send + Sync {
    fn asr_status(&self, status: &AsrStatus);
    fn transcript(&self, event: &TranscriptEvent);
    fn asr_metrics(&self, metrics: &AsrMetrics);
    fn asr_error(&self, error: &AsrErrorInfo);
    fn model_download(&self, event: &ModelDownloadEvent);
    fn capture_status(&self, status: &CaptureStatus);
    fn capture_metrics(&self, metrics: &CaptureMetrics);
    fn live_asr_metrics(&self, metrics: &LiveAsrMetrics);
    fn session_event(&self, event: &SessionEvent);
    /// Optional translation result associated with one finalized segment.
    fn translation(&self, _event: &TranslationEvent) {}
}

/// Production sink: emits Tauri events consumed by the React frontend.
pub struct TauriEventSink {
    app: tauri::AppHandle,
}

impl TauriEventSink {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

fn emit<T: Serialize + Clone>(app: &tauri::AppHandle, event: &str, payload: &T) {
    if let Err(error) = app.emit(event, payload.clone()) {
        eprintln!("[voxen] failed to emit Tauri event '{event}': {error}");
    }
}

impl EventSink for TauriEventSink {
    fn asr_status(&self, status: &AsrStatus) {
        emit(&self.app, "asr-status", status);
    }

    fn transcript(&self, event: &TranscriptEvent) {
        emit(&self.app, "transcript-event", event);
    }

    fn asr_metrics(&self, metrics: &AsrMetrics) {
        emit(&self.app, "asr-metrics", metrics);
    }

    fn asr_error(&self, error: &AsrErrorInfo) {
        emit(&self.app, "asr-error", error);
    }

    fn model_download(&self, event: &ModelDownloadEvent) {
        emit(&self.app, "model-download", event);
    }

    fn capture_status(&self, status: &CaptureStatus) {
        if let Some(input) = &status.microphone {
            use tauri::Manager;
            if let Some(window) = self.app.get_webview_window("main") {
                let name = crate::edition::current().name;
                let title = if status.finished_at_ms.is_none() {
                    format!("{name} · 🎙 {}", input.name)
                } else {
                    name.to_owned()
                };
                let _ = window.set_title(&title);
            }
        }
        emit(&self.app, "capture-status", status);
    }

    fn capture_metrics(&self, metrics: &CaptureMetrics) {
        emit(&self.app, "capture-metrics", metrics);
    }

    fn live_asr_metrics(&self, metrics: &LiveAsrMetrics) {
        emit(&self.app, "live-asr-metrics", metrics);
    }

    fn session_event(&self, event: &SessionEvent) {
        emit(&self.app, "session-event", event);
    }

    fn translation(&self, event: &TranslationEvent) {
        emit(&self.app, "translation-event", event);
    }
}

pub struct NoopEventSink;

impl EventSink for NoopEventSink {
    fn asr_status(&self, _status: &AsrStatus) {}
    fn transcript(&self, _event: &TranscriptEvent) {}
    fn asr_metrics(&self, _metrics: &AsrMetrics) {}
    fn asr_error(&self, _error: &AsrErrorInfo) {}
    fn model_download(&self, _event: &ModelDownloadEvent) {}
    fn capture_status(&self, _status: &CaptureStatus) {}
    fn capture_metrics(&self, _metrics: &CaptureMetrics) {}
    fn live_asr_metrics(&self, _metrics: &LiveAsrMetrics) {}
    fn session_event(&self, _event: &SessionEvent) {}
}

pub type SharedEventSink = Arc<dyn EventSink>;

#[cfg(test)]
pub struct RecordingEventSink {
    pub statuses: std::sync::Mutex<Vec<AsrStatus>>,
    pub transcripts: std::sync::Mutex<Vec<TranscriptEvent>>,
    pub metrics: std::sync::Mutex<Vec<AsrMetrics>>,
    pub errors: std::sync::Mutex<Vec<AsrErrorInfo>>,
    pub downloads: std::sync::Mutex<Vec<ModelDownloadEvent>>,
    pub capture_statuses: std::sync::Mutex<Vec<CaptureStatus>>,
    pub capture_metrics: std::sync::Mutex<Vec<CaptureMetrics>>,
    pub live_asr_metrics: std::sync::Mutex<Vec<LiveAsrMetrics>>,
    pub session_events: std::sync::Mutex<Vec<SessionEvent>>,
    pub translation_events: std::sync::Mutex<Vec<TranslationEvent>>,
}

#[cfg(test)]
impl RecordingEventSink {
    pub fn new() -> Self {
        Self {
            statuses: std::sync::Mutex::new(Vec::new()),
            transcripts: std::sync::Mutex::new(Vec::new()),
            metrics: std::sync::Mutex::new(Vec::new()),
            errors: std::sync::Mutex::new(Vec::new()),
            downloads: std::sync::Mutex::new(Vec::new()),
            capture_statuses: std::sync::Mutex::new(Vec::new()),
            capture_metrics: std::sync::Mutex::new(Vec::new()),
            live_asr_metrics: std::sync::Mutex::new(Vec::new()),
            session_events: std::sync::Mutex::new(Vec::new()),
            translation_events: std::sync::Mutex::new(Vec::new()),
        }
    }
}

#[cfg(test)]
impl Default for RecordingEventSink {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
impl EventSink for RecordingEventSink {
    fn asr_status(&self, status: &AsrStatus) {
        self.statuses.lock().unwrap().push(status.clone());
    }

    fn transcript(&self, event: &TranscriptEvent) {
        self.transcripts.lock().unwrap().push(event.clone());
    }

    fn asr_metrics(&self, metrics: &AsrMetrics) {
        self.metrics.lock().unwrap().push(metrics.clone());
    }

    fn asr_error(&self, error: &AsrErrorInfo) {
        self.errors.lock().unwrap().push(error.clone());
    }

    fn model_download(&self, event: &ModelDownloadEvent) {
        self.downloads.lock().unwrap().push(event.clone());
    }

    fn capture_status(&self, status: &CaptureStatus) {
        self.capture_statuses.lock().unwrap().push(status.clone());
    }

    fn capture_metrics(&self, metrics: &CaptureMetrics) {
        self.capture_metrics.lock().unwrap().push(metrics.clone());
    }

    fn live_asr_metrics(&self, metrics: &LiveAsrMetrics) {
        self.live_asr_metrics.lock().unwrap().push(metrics.clone());
    }

    fn session_event(&self, event: &SessionEvent) {
        self.session_events.lock().unwrap().push(event.clone());
    }

    fn translation(&self, event: &TranslationEvent) {
        self.translation_events.lock().unwrap().push(event.clone());
    }
}
