use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System,
};

use crate::error::AppError;
use crate::platform::{now_ms, CpuInfo, EnvironmentInfo, GpuInfo};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn probe() -> EnvironmentInfo {
    // Startup only needs CPU topology and installed RAM. Never enumerate
    // processes or collect their command lines on the main window's path.
    let sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing())
            .with_memory(MemoryRefreshKind::nothing().with_ram()),
    )
    .ok();

    let logical_cores = sys.as_ref().map(|s| s.cpus().len()).unwrap_or(0);
    let brand = sys
        .as_ref()
        .and_then(|s| s.cpus().first())
        .map(|cpu| cpu.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "Unknown CPU".to_string())
        });
    let physical_cores = System::physical_core_count().unwrap_or(logical_cores);

    let os = System::name().unwrap_or_else(|_| "Windows".to_string());
    let os_version = System::long_os_version()
        .or_else(|_| System::os_version())
        .unwrap_or_else(|_| "Windows 11".to_string());

    let mut notes = Vec::new();
    let gpus = match run_nvidia_smi() {
        Ok(output) => parse_nvidia_smi_csv(&output),
        Err(note) => {
            notes.push(note);
            Vec::new()
        }
    };
    if gpus.is_empty() && notes.is_empty() {
        notes.push("No NVIDIA GPU reported by nvidia-smi; CPU backend will be used.".to_string());
    }

    let cuda_device_detected = !gpus.is_empty();
    let backend_candidates = if cuda_device_detected {
        vec!["cuda".to_string(), "cpu".to_string()]
    } else {
        vec!["cpu".to_string()]
    };

    EnvironmentInfo {
        os,
        os_version,
        cpu: CpuInfo {
            brand,
            physical_cores,
            logical_cores,
        },
        total_memory_bytes: sys.as_ref().map(|s| s.total_memory()).unwrap_or(0),
        gpus,
        cuda_device_detected,
        backend_candidates,
        probed_at_ms: now_ms(),
        notes,
    }
}

fn run_nvidia_smi() -> Result<String, String> {
    let output = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,driver_version,compute_cap",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| {
            format!(
                "NVIDIA GPU probe unavailable (nvidia-smi could not be started: {error}). CPU fallback will be used."
            )
        })?;
    if !output.status.success() {
        return Err(
            "NVIDIA GPU probe unavailable (nvidia-smi exited with an error). CPU fallback will be used."
                .to_string(),
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub(crate) fn parse_nvidia_smi_csv(output: &str) -> Vec<GpuInfo> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let parts: Vec<&str> = line.split(',').map(str::trim).collect();
            if parts.len() < 4 || parts[0].is_empty() {
                return None;
            }
            let memory_mib: f64 = parts[1].parse().ok()?;
            let memory_bytes = (memory_mib * 1024.0 * 1024.0).round() as u64;
            let compute_capability = if parts[3].is_empty() || parts[3].eq_ignore_ascii_case("n/a")
            {
                None
            } else {
                Some(parts[3].to_string())
            };
            Some(GpuInfo {
                name: parts[0].to_string(),
                memory_bytes,
                driver_version: parts[2].to_string(),
                compute_capability,
            })
        })
        .collect()
}

pub fn open_in_file_manager(path: &Path) -> Result<(), AppError> {
    Command::new("explorer")
        .arg(path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| AppError::io("Failed to open data directory", e))?;
    Ok(())
}

/// Current process resident set size in MiB.
pub fn process_rss_mb() -> Option<f64> {
    let mut sys = System::new().ok()?;
    let pid = sysinfo::Pid::from_u32(std::process::id());
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        false,
        ProcessRefreshKind::nothing().with_memory(),
    );
    sys.process(pid)
        .map(|process| process.memory() as f64 / (1024.0 * 1024.0))
}

/// Whole-GPU memory currently used in MiB (includes desktop baseline).
pub fn gpu_memory_used_mb() -> Option<f64> {
    let output = Command::new("nvidia-smi")
        .args(["--query-gpu=memory.used", "--format=csv,noheader,nounits"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().next()?.trim().parse::<f64>().ok()
}

pub fn open_url(url: &str) -> Result<(), AppError> {
    Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| AppError::io("Failed to open URL in browser", e))?;
    Ok(())
}

/// Local wall-clock label "YYYY-MM-DD HH:MM" using the Windows local time API.
pub fn local_datetime_label() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute
    )
}

/// Copy UTF-8 text to the clipboard as CF_UNICODETEXT (format 13).
pub fn copy_text_to_clipboard(text: &str) -> Result<(), crate::error::AppError> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * 2;
    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }
    unsafe {
        OpenClipboard(None).map_err(|error| {
            crate::error::AppError::new(
                "clipboard_unavailable",
                format!("Could not open the Windows clipboard: {error}"),
            )
        })?;
        let _guard = ClipboardGuard;
        EmptyClipboard().map_err(|error| {
            crate::error::AppError::new(
                "clipboard_unavailable",
                format!("Could not clear the Windows clipboard: {error}"),
            )
        })?;
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|error| {
            crate::error::AppError::new(
                "clipboard_unavailable",
                format!("Could not allocate clipboard memory: {error}"),
            )
        })?;
        let pointer = GlobalLock(memory);
        if pointer.is_null() {
            let _ = GlobalFree(Some(memory));
            return Err(crate::error::AppError::new(
                "clipboard_unavailable",
                "Could not lock clipboard memory.",
            ));
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, pointer as *mut u8, bytes);
        let _ = GlobalUnlock(memory);
        match SetClipboardData(CF_UNICODETEXT, Some(HANDLE(memory.0))) {
            Ok(_) => Ok(()),
            Err(error) => {
                let _ = GlobalFree(Some(HGLOBAL(memory.0)));
                Err(crate::error::AppError::new(
                    "clipboard_unavailable",
                    format!("Could not set clipboard text: {error}"),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_gpu_csv() {
        let gpus = parse_nvidia_smi_csv("NVIDIA GeForce RTX 4060, 8188, 616.92, 8.9\n");
        assert_eq!(gpus.len(), 1);
        assert_eq!(gpus[0].name, "NVIDIA GeForce RTX 4060");
        assert_eq!(gpus[0].memory_bytes, 8188 * 1024 * 1024);
        assert_eq!(gpus[0].driver_version, "616.92");
        assert_eq!(gpus[0].compute_capability.as_deref(), Some("8.9"));
    }

    #[test]
    fn parses_multiple_gpus_and_ignores_bad_lines() {
        let gpus = parse_nvidia_smi_csv(
            "GPU A, 24576, 550.1, 8.9\n\nnot a gpu line\nGPU B, 8192, 550.1, N/A\n",
        );
        assert_eq!(gpus.len(), 2);
        assert_eq!(gpus[1].name, "GPU B");
        assert_eq!(gpus[1].compute_capability, None);
    }

    #[test]
    fn reports_resident_memory_for_current_process() {
        assert!(process_rss_mb().is_some_and(|memory| memory > 0.0));
    }

    #[test]
    fn probe_never_panics() {
        let info = probe();
        assert!(!info.os.is_empty());
        assert!(info.cpu.logical_cores > 0);
        assert!(info.total_memory_bytes > 0);
        assert!(info.backend_candidates.contains(&"cpu".to_string()));
        if info.cuda_device_detected {
            assert!(!info.gpus.is_empty());
            assert!(info.backend_candidates.contains(&"cuda".to_string()));
        }
    }
}
