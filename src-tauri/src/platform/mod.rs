use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "windows")]
pub mod windows;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CpuInfo {
    pub brand: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub memory_bytes: u64,
    pub driver_version: String,
    pub compute_capability: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentInfo {
    pub os: String,
    pub os_version: String,
    pub cpu: CpuInfo,
    pub total_memory_bytes: u64,
    pub gpus: Vec<GpuInfo>,
    pub cuda_device_detected: bool,
    pub backend_candidates: Vec<String>,
    pub probed_at_ms: u64,
    pub notes: Vec<String>,
}

/// Platform-independent boundary: Windows probes CUDA through nvidia-smi; future
/// platforms (e.g. macOS/Metal) return their own backend candidates.
pub trait EnvironmentProbe: Send + Sync {
    fn probe(&self) -> EnvironmentInfo;
}

#[derive(Debug, Default)]
pub struct SystemEnvironmentProbe;

impl EnvironmentProbe for SystemEnvironmentProbe {
    fn probe(&self) -> EnvironmentInfo {
        #[cfg(target_os = "windows")]
        {
            windows::probe()
        }
        #[cfg(not(target_os = "windows"))]
        {
            generic_probe()
        }
    }
}

/// Local wall-clock label (YYYY-MM-DD HH:MM) used for generated session titles.
pub fn local_datetime_label() -> String {
    #[cfg(target_os = "windows")]
    {
        windows::local_datetime_label()
    }
    #[cfg(not(target_os = "windows"))]
    {
        "session".to_string()
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(not(target_os = "windows"))]
fn generic_probe() -> EnvironmentInfo {
    use sysinfo::System;
    let mut sys = System::new_all().ok();
    if let Some(system) = sys.as_mut() {
        system.refresh_all();
    }
    let logical = sys.as_ref().map(|s| s.cpus().len()).unwrap_or(0);
    let cpu_brand = sys
        .as_ref()
        .and_then(|s| s.cpus().first())
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown CPU".to_string());
    EnvironmentInfo {
        os: System::name().unwrap_or_else(|_| "Unknown OS".to_string()),
        os_version: System::long_os_version().unwrap_or_else(|_| "Unknown".to_string()),
        cpu: CpuInfo {
            brand: cpu_brand,
            physical_cores: System::physical_core_count().unwrap_or(logical),
            logical_cores: logical,
        },
        total_memory_bytes: sys.as_ref().map(|s| s.total_memory()).unwrap_or(0),
        gpus: Vec::new(),
        cuda_device_detected: false,
        backend_candidates: vec!["cpu".to_string()],
        probed_at_ms: now_ms(),
        notes: vec![
            "No platform GPU probe is implemented for this operating system yet.".to_string(),
        ],
    }
}

/// Copy UTF-8 text to the Windows clipboard without a browser permission prompt.
pub fn copy_text_to_clipboard(text: &str) -> Result<(), crate::error::AppError> {
    #[cfg(target_os = "windows")]
    {
        windows::copy_text_to_clipboard(text)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Err(crate::error::AppError::unsupported(
            "Clipboard copy is only implemented on Windows.",
        ))
    }
}

pub fn open_in_file_manager(path: &std::path::Path) -> Result<(), crate::error::AppError> {
    if !path.exists() {
        return Err(crate::error::AppError::io(
            "Directory does not exist",
            path.display(),
        ));
    }
    #[cfg(target_os = "windows")]
    {
        windows::open_in_file_manager(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err(crate::error::AppError::unsupported(
            "Opening folders is only implemented on Windows in Phase 1",
        ))
    }
}

/// Current process resident set size in MiB (used by ASR metrics).
pub fn process_rss_mb() -> Option<f64> {
    #[cfg(target_os = "windows")]
    {
        windows::process_rss_mb()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Whole-GPU memory currently used in MiB (includes desktop/compositor baseline).
pub fn gpu_memory_used_mb() -> Option<f64> {
    #[cfg(target_os = "windows")]
    {
        windows::gpu_memory_used_mb()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Open an allow-listed https URL in the user's default browser (license pages).
pub fn open_url(url: &str) -> Result<(), crate::error::AppError> {
    if !url.starts_with("https://") {
        return Err(crate::error::AppError::invalid_input(
            "Only https URLs may be opened.",
        ));
    }
    #[cfg(target_os = "windows")]
    {
        windows::open_url(url)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
        Err(crate::error::AppError::unsupported(
            "Opening URLs is only implemented on Windows in this phase",
        ))
    }
}
