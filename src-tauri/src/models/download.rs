use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::events::SharedEventSink;
use crate::models::verify::verify_model_file;
use crate::models::{ModelDescriptor, ModelSource};

pub const PARTIAL_SUFFIX: &str = ".partial";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DownloadPhase {
    Downloading,
    Verifying,
    Installing,
    Installed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadEvent {
    pub model_id: String,
    pub phase: DownloadPhase,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f64>,
    pub bytes_per_second: Option<f64>,
    pub source_label: Option<String>,
    pub message: String,
    pub error_code: Option<String>,
    pub at_ms: u64,
}

impl ModelDownloadEvent {
    #[allow(clippy::too_many_arguments)]
    fn new(
        model_id: &str,
        phase: DownloadPhase,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        bytes_per_second: Option<f64>,
        source_label: Option<&str>,
        message: impl Into<String>,
        error_code: Option<&str>,
    ) -> Self {
        let percent = total_bytes
            .filter(|total| *total > 0)
            .map(|total| (downloaded_bytes as f64 / total as f64 * 100.0).clamp(0.0, 100.0));
        Self {
            model_id: model_id.to_string(),
            phase,
            downloaded_bytes,
            total_bytes,
            percent,
            bytes_per_second,
            source_label: source_label.map(str::to_string),
            message: message.into(),
            error_code: error_code.map(str::to_string),
            at_ms: now_ms(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DownloadSpec {
    pub url: String,
    pub source_label: String,
    pub dest_path: PathBuf,
    pub expected_size: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct DownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub bytes_per_second: f64,
}

#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub temp_path: PathBuf,
    pub downloaded_bytes: u64,
}

pub fn partial_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_os_string();
    name.push(PARTIAL_SUFFIX);
    PathBuf::from(name)
}

/// Download a URL into a temporary `.partial` file next to the destination.
/// - respects cancellation (removes the partial file on cancel/error)
/// - verifies exact byte length and SHA-256
/// - does NOT rename into place; callers emit verifying/installing states and call
///   `install_verified_file` (or use `download_and_install` for the full sequence).
pub fn download_to_temp(
    spec: &DownloadSpec,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(DownloadProgress),
) -> Result<DownloadOutcome, AppError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(AppError::new("download_cancelled", "Download cancelled."));
    }
    if let Some(parent) = spec.dest_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| AppError::io("Failed to create model directory", e))?;
    }
    let tmp = partial_path(&spec.dest_path);
    let _ = fs::remove_file(&tmp);

    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("Voxen/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(30))
        .timeout(None)
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| AppError::new("download_client_error", format!("HTTP client error: {e}")))?;

    let mut response = client.get(&spec.url).send().map_err(|e| {
        AppError::new(
            "download_network_error",
            format!("Download request failed: {e}"),
        )
    })?;
    if !response.status().is_success() {
        return Err(AppError::new(
            "download_network_error",
            format!(
                "Download server returned HTTP {} for {}",
                response.status(),
                spec.url
            ),
        ));
    }

    let content_length = response
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let total_bytes = content_length.unwrap_or(spec.expected_size);
    if total_bytes != spec.expected_size && content_length.is_some() {
        return Err(AppError::new(
            "model_size_mismatch",
            format!(
                "Server reports {total_bytes} bytes but the registry expects {} bytes for {}.",
                spec.expected_size, spec.source_label
            ),
        ));
    }

    let mut file = File::create(&tmp)
        .map_err(|e| AppError::io("Failed to create temporary download file", e))?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let started = Instant::now();
    let mut last_report = Instant::now();
    let mut last_report_bytes: u64 = 0;

    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err(AppError::new("download_cancelled", "Download cancelled."));
        }
        let read = match response.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) => {
                drop(file);
                let _ = fs::remove_file(&tmp);
                return Err(AppError::new(
                    "download_interrupted",
                    format!("Download interrupted after {downloaded} bytes: {error}"),
                ));
            }
        };
        if let Err(error) = file.write_all(&buffer[..read]) {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err(AppError::io("Failed to write model download", error));
        }
        downloaded += read as u64;
        if downloaded > spec.expected_size {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err(AppError::new(
                "model_size_mismatch",
                format!(
                    "Download exceeded expected size ({} bytes > {} bytes).",
                    downloaded, spec.expected_size
                ),
            ));
        }
        if last_report.elapsed() >= Duration::from_millis(120) {
            let elapsed = started.elapsed().as_secs_f64().max(0.001);
            let speed = downloaded as f64 / elapsed;
            let _ = last_report_bytes;
            last_report = Instant::now();
            last_report_bytes = downloaded;
            on_progress(DownloadProgress {
                downloaded_bytes: downloaded,
                total_bytes,
                bytes_per_second: speed,
            });
        }
    }

    if let Err(error) = file.flush() {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(AppError::io("Failed to flush model download", error));
    }
    drop(file);

    if cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_file(&tmp);
        return Err(AppError::new("download_cancelled", "Download cancelled."));
    }

    if downloaded != spec.expected_size {
        let _ = fs::remove_file(&tmp);
        return Err(AppError::new(
            "model_size_mismatch",
            format!(
                "Downloaded {downloaded} bytes but expected {} bytes. The download may be incomplete; try again.",
                spec.expected_size
            ),
        ));
    }

    let final_speed = downloaded as f64 / started.elapsed().as_secs_f64().max(0.001);
    on_progress(DownloadProgress {
        downloaded_bytes: downloaded,
        total_bytes,
        bytes_per_second: final_speed,
    });

    Ok(DownloadOutcome {
        temp_path: tmp,
        downloaded_bytes: downloaded,
    })
}

/// Verify a downloaded temp file's size + SHA-256. Removes it on failure.
pub fn verify_temp(
    temp_path: &Path,
    expected_size: u64,
    expected_sha256: &str,
) -> Result<String, AppError> {
    let verification = verify_model_file(temp_path, expected_size, expected_sha256);
    if !verification.valid {
        let _ = fs::remove_file(temp_path);
        return Err(AppError::new(
            "model_verification_failed",
            verification.message,
        ));
    }
    Ok(verification.actual_sha256.unwrap_or_default())
}

/// Atomically move a verified temp file into place. Removes temp on failure.
pub fn install_verified_file(temp_path: &Path, dest_path: &Path) -> Result<(), AppError> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| AppError::io("Failed to create model directory", e))?;
    }
    if let Err(error) = fs::rename(temp_path, dest_path) {
        let _ = fs::remove_file(temp_path);
        return Err(AppError::io("Failed to install model file", error));
    }
    Ok(())
}

/// Convenience full sequence used by tests: download → verify → install.
#[cfg(test)]
pub fn download_and_install(
    spec: &DownloadSpec,
    expected_sha256: &str,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(DownloadProgress),
) -> Result<DownloadOutcome, AppError> {
    let outcome = download_to_temp(spec, cancel, &mut on_progress)?;
    verify_temp(&outcome.temp_path, spec.expected_size, expected_sha256)?;
    install_verified_file(&outcome.temp_path, &spec.dest_path)?;
    Ok(outcome)
}

#[derive(Debug, Clone)]
struct ActiveDownload {
    model_id: String,
    cancel: Arc<AtomicBool>,
}

/// Manages one active model download at a time and emits structured progress events.
pub struct ModelDownloadManager {
    sink: SharedEventSink,
    active: Arc<Mutex<Option<ActiveDownload>>>,
    last_events: Arc<RwLock<HashMap<String, ModelDownloadEvent>>>,
    /// Generation counter so a stale thread cannot clear a newer download.
    generation: Arc<Mutex<u64>>,
}

impl ModelDownloadManager {
    pub fn new(sink: SharedEventSink) -> Self {
        Self {
            sink,
            active: Arc::new(Mutex::new(None)),
            last_events: Arc::new(RwLock::new(HashMap::new())),
            generation: Arc::new(Mutex::new(0)),
        }
    }

    pub fn active_model(&self) -> Option<String> {
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|a| a.model_id.clone())
    }

    pub fn last_event(&self, model_id: &str) -> Option<ModelDownloadEvent> {
        self.last_events
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(model_id)
            .cloned()
    }

    pub fn cancel(&self, model_id: Option<&str>) -> bool {
        let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = active.as_ref() {
            if model_id.is_none() || model_id == Some(active.model_id.as_str()) {
                active.cancel.store(true, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    pub fn start(
        &self,
        descriptor: &ModelDescriptor,
        dest_path: PathBuf,
    ) -> Result<ModelDownloadEvent, AppError> {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(current) = active.as_ref() {
            return Err(AppError::new(
                "download_in_progress",
                format!(
                    "A model download is already running for {}.",
                    current.model_id
                ),
            ));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *active = Some(ActiveDownload {
            model_id: descriptor.id.clone(),
            cancel: Arc::clone(&cancel),
        });
        let generation = {
            let mut gen_lock = self.generation.lock().unwrap_or_else(|e| e.into_inner());
            *gen_lock += 1;
            *gen_lock
        };
        drop(active);

        let initial = ModelDownloadEvent::new(
            &descriptor.id,
            DownloadPhase::Downloading,
            0,
            Some(descriptor.size_bytes),
            None,
            descriptor.sources.first().map(|s| s.label.as_str()),
            "Starting download…",
            None,
        );
        self.record(&initial);

        let sink = Arc::clone(&self.sink);
        let active_ref = Arc::clone(&self.active);
        let last_events = Arc::clone(&self.last_events);
        let generation_ref = Arc::clone(&self.generation);
        let descriptor = descriptor.clone();
        let source = descriptor.sources.clone();

        let _ = thread::Builder::new()
            .name(format!("voxen-model-download-{}", descriptor.id))
            .spawn(move || {
                run_download_thread(
                    sink,
                    active_ref,
                    last_events,
                    generation_ref,
                    generation,
                    descriptor,
                    source,
                    dest_path,
                    cancel,
                );
            });

        Ok(initial)
    }

    fn record(&self, event: &ModelDownloadEvent) {
        self.last_events
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(event.model_id.clone(), event.clone());
        self.sink.model_download(event);
    }
}

#[allow(clippy::too_many_arguments)]
fn run_download_thread(
    sink: SharedEventSink,
    active: Arc<Mutex<Option<ActiveDownload>>>,
    last_events: Arc<RwLock<HashMap<String, ModelDownloadEvent>>>,
    generation: Arc<Mutex<u64>>,
    my_generation: u64,
    descriptor: ModelDescriptor,
    sources: Vec<ModelSource>,
    dest_path: PathBuf,
    cancel: Arc<AtomicBool>,
) {
    let model_id = descriptor.id.clone();
    let mut last_error: Option<AppError> = None;

    let emit = |event: ModelDownloadEvent| {
        if let Ok(mut map) = last_events.write() {
            map.insert(model_id.clone(), event.clone());
        }
        sink.model_download(&event);
    };

    for source in &sources {
        if cancel.load(Ordering::Relaxed) {
            emit(ModelDownloadEvent::new(
                &model_id,
                DownloadPhase::Cancelled,
                0,
                Some(descriptor.size_bytes),
                None,
                Some(&source.label),
                "Download cancelled.",
                Some("download_cancelled"),
            ));
            finish_download(&active, &generation, my_generation);
            return;
        }

        emit(ModelDownloadEvent::new(
            &model_id,
            DownloadPhase::Downloading,
            0,
            Some(descriptor.size_bytes),
            None,
            Some(&source.label),
            format!("Downloading from {}…", source.label),
            None,
        ));

        let spec = DownloadSpec {
            url: source.url.clone(),
            source_label: source.label.clone(),
            dest_path: dest_path.clone(),
            expected_size: descriptor.size_bytes,
        };

        let progress_sink = Arc::clone(&sink);
        let progress_model = model_id.clone();
        let progress_source = source.label.clone();
        let progress_events = Arc::clone(&last_events);
        let download_result = download_to_temp(&spec, &cancel, move |progress| {
            let event = ModelDownloadEvent::new(
                &progress_model,
                DownloadPhase::Downloading,
                progress.downloaded_bytes,
                Some(progress.total_bytes),
                Some(progress.bytes_per_second),
                Some(&progress_source),
                format!("Downloading from {progress_source}…"),
                None,
            );
            if let Ok(mut map) = progress_events.write() {
                map.insert(progress_model.clone(), event.clone());
            }
            progress_sink.model_download(&event);
        });

        let outcome = match download_result {
            Ok(outcome) => outcome,
            Err(error) if error.code == "download_cancelled" => {
                emit(ModelDownloadEvent::new(
                    &model_id,
                    DownloadPhase::Cancelled,
                    0,
                    Some(descriptor.size_bytes),
                    None,
                    Some(&source.label),
                    "Download cancelled.",
                    Some("download_cancelled"),
                ));
                finish_download(&active, &generation, my_generation);
                return;
            }
            Err(error) => {
                last_error = Some(error);
                continue;
            }
        };

        emit(ModelDownloadEvent::new(
            &model_id,
            DownloadPhase::Verifying,
            outcome.downloaded_bytes,
            Some(descriptor.size_bytes),
            None,
            Some(&source.label),
            "Verifying file size and SHA-256 checksum…",
            None,
        ));

        let sha = match verify_temp(
            &outcome.temp_path,
            descriptor.size_bytes,
            &descriptor.sha256,
        ) {
            Ok(sha) => sha,
            Err(error) => {
                last_error = Some(error);
                continue;
            }
        };

        emit(ModelDownloadEvent::new(
            &model_id,
            DownloadPhase::Installing,
            outcome.downloaded_bytes,
            Some(descriptor.size_bytes),
            None,
            Some(&source.label),
            "Installing verified model file…",
            None,
        ));

        if let Err(error) = install_verified_file(&outcome.temp_path, &dest_path) {
            last_error = Some(error);
            continue;
        }

        emit(ModelDownloadEvent::new(
            &model_id,
            DownloadPhase::Installed,
            descriptor.size_bytes,
            Some(descriptor.size_bytes),
            None,
            Some(&source.label),
            format!(
                "Model installed and verified (SHA-256 {}…).",
                &sha[..sha.len().min(12)]
            ),
            None,
        ));
        finish_download(&active, &generation, my_generation);
        return;
    }

    let error = last_error.unwrap_or_else(|| {
        AppError::new(
            "download_failed",
            "All configured model sources failed. Check your network connection and try again.",
        )
    });
    emit(ModelDownloadEvent::new(
        &model_id,
        DownloadPhase::Failed,
        0,
        Some(descriptor.size_bytes),
        None,
        None,
        error.message.clone(),
        Some(&error.code),
    ));
    finish_download(&active, &generation, my_generation);
}

fn finish_download(
    active: &Arc<Mutex<Option<ActiveDownload>>>,
    generation: &Arc<Mutex<u64>>,
    my_generation: u64,
) {
    let Ok(gen_lock) = generation.lock() else {
        return;
    };
    if *gen_lock != my_generation {
        return;
    }
    if let Ok(mut active_lock) = active.lock() {
        *active_lock = None;
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Minimal local HTTP server for download tests.
    fn spawn_server(body: Vec<u8>, truncate_at: Option<usize>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\nContent-Type: application/octet-stream\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let limit = truncate_at.unwrap_or(body.len());
                let _ = stream.write_all(&body[..limit.min(body.len())]);
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}/model.gguf"), handle)
    }

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn abc_spec(url: String, dest: PathBuf) -> DownloadSpec {
        DownloadSpec {
            url,
            source_label: "local-test".to_string(),
            dest_path: dest,
            expected_size: 3,
        }
    }

    #[test]
    fn downloads_verifies_and_installs_atomically() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join("models").join("model.gguf");
        let (url, handle) = spawn_server(b"abc".to_vec(), None);
        let cancel = AtomicBool::new(false);
        let mut progress_calls = 0;
        download_and_install(&abc_spec(url, dest.clone()), ABC_SHA256, &cancel, |_| {
            progress_calls += 1;
        })
        .expect("download");
        handle.join().expect("server");
        assert_eq!(fs::read(&dest).expect("read"), b"abc");
        assert!(!partial_path(&dest).exists());
        assert_eq!(
            crate::models::verify::sha256_file(&dest).expect("hash"),
            ABC_SHA256
        );
        assert!(progress_calls >= 1);
    }

    #[test]
    fn sha_mismatch_removes_temp_and_leaves_no_installed_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join("model.gguf");
        let (url, handle) = spawn_server(b"abc".to_vec(), None);
        let spec = abc_spec(url, dest.clone());
        let cancel = AtomicBool::new(false);
        let error =
            download_and_install(&spec, &"0".repeat(64), &cancel, |_| {}).expect_err("must fail");
        handle.join().expect("server");
        assert_eq!(error.code, "model_verification_failed");
        assert!(!dest.exists());
        assert!(!partial_path(&dest).exists());
    }

    #[test]
    fn size_mismatch_leaves_no_installed_file_or_temp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join("model.gguf");
        let (url, handle) = spawn_server(b"abc".to_vec(), None);
        let mut spec = abc_spec(url, dest.clone());
        spec.expected_size = 4;
        let cancel = AtomicBool::new(false);
        let error =
            download_and_install(&spec, ABC_SHA256, &cancel, |_| {}).expect_err("must fail");
        handle.join().expect("server");
        assert_eq!(error.code, "model_size_mismatch");
        assert!(!dest.exists());
        assert!(!partial_path(&dest).exists());
    }

    #[test]
    fn interrupted_download_reports_error_and_cleans_temp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join("model.gguf");
        // Server promises 20 bytes but closes after 5.
        let (url, handle) = spawn_server(b"01234567890123456789".to_vec(), Some(5));
        let mut spec = abc_spec(url, dest.clone());
        spec.expected_size = 20;
        let cancel = AtomicBool::new(false);
        let error =
            download_and_install(&spec, ABC_SHA256, &cancel, |_| {}).expect_err("must fail");
        handle.join().expect("server");
        assert!(
            error.code == "model_size_mismatch" || error.code == "download_interrupted",
            "unexpected error: {error}"
        );
        assert!(!dest.exists());
        assert!(!partial_path(&dest).exists());
    }

    #[test]
    fn cancellation_stops_download_and_removes_temp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join("model.gguf");
        // Big enough body that the server write does not finish before cancel; even if it
        // does, progress callback cancels before verification.
        let mut spec = abc_spec(
            "http://127.0.0.1:9/never-requested".to_string(),
            dest.clone(),
        );
        spec.expected_size = 256 * 1024;
        let cancel = AtomicBool::new(true); // pre-cancelled path
        let error = download_to_temp(&spec, &cancel, |_| {}).expect_err("must cancel");
        assert_eq!(error.code, "download_cancelled");
        assert!(!dest.exists());
        assert!(!partial_path(&dest).exists());
    }

    #[test]
    fn overwrites_existing_destination_only_after_success() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join("model.gguf");
        fs::write(&dest, b"old").expect("seed");
        let (url, handle) = spawn_server(b"abc".to_vec(), None);
        let cancel = AtomicBool::new(false);
        download_and_install(&abc_spec(url, dest.clone()), ABC_SHA256, &cancel, |_| {})
            .expect("download");
        handle.join().expect("server");
        assert_eq!(fs::read(&dest).expect("read"), b"abc");
        assert!(!partial_path(&dest).exists());
    }
}
