use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::AppPaths;

pub const RUNTIME_VERSION: &str = "v0.3.1";
pub const RUNTIME_DIR_NAME: &str = "nemo-speech-0.3.1-windows-x86_64-cuda";
pub const ASR_DLL_NAME: &str = "nemo_speech_asr_c.dll";

/// DLLs required for the CUDA runtime build to load the ASR C ABI.
/// (Verified with `dumpbin /dependents` on the v0.3.1 Windows CUDA archive.)
pub const CORE_DLLS: &[&str] = &[
    "nemo_speech_asr_c.dll",
    "nemo_speech_asr.dll",
    "nemo_speech_speechlm.dll",
    "ggml.dll",
    "ggml-base.dll",
    "ggml-cpu.dll",
    "llama.dll",
    "llama-common.dll",
    "vcomp140.dll",
    "concrt140.dll",
    "msvcp140.dll",
    "msvcp140_1.dll",
    "msvcp140_2.dll",
    "msvcp140_atomic_wait.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
];

/// CUDA-specific DLLs that must exist alongside the core runtime for GPU inference.
pub const CUDA_DLLS: &[&str] = &["ggml-cuda.dll", "cublas64_13.dll", "cublasLt64_13.dll"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub found: bool,
    pub root_dir: Option<String>,
    pub bin_dir: Option<String>,
    pub dll_path: Option<String>,
    pub source: Option<String>,
    pub searched: Vec<String>,
    pub required_dlls_present: bool,
    pub missing_dlls: Vec<String>,
    pub cuda_runtime_available: bool,
    pub missing_cuda_dlls: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RuntimeCandidate {
    pub label: String,
    pub root: PathBuf,
}

impl RuntimeInfo {
    fn not_found(searched: Vec<String>, notes: Vec<String>) -> Self {
        Self {
            found: false,
            root_dir: None,
            bin_dir: None,
            dll_path: None,
            source: None,
            searched,
            required_dlls_present: false,
            missing_dlls: CORE_DLLS.iter().map(|s| s.to_string()).collect(),
            cuda_runtime_available: false,
            missing_cuda_dlls: CUDA_DLLS.iter().map(|s| s.to_string()).collect(),
            notes,
        }
    }
}

/// Resolve the runtime in this order:
/// 1. `VOXEN_NEMO_RUNTIME_DIR` (development/enterprise override)
/// 2. App data `runtime/nemo-speech`
/// 3. Tauri bundled resources (`resource_dir/nemo-speech` or `resource_dir/resources/nemo-speech`)
/// 4. Development workspace fallback (existing research runtime archive, if present)
pub fn locate_runtime(paths: &AppPaths) -> RuntimeInfo {
    let mut candidates = Vec::new();
    let mut notes = Vec::new();

    if let Some(env_dir) = std::env::var_os("VOXEN_NEMO_RUNTIME_DIR").map(PathBuf::from) {
        candidates.push(RuntimeCandidate {
            label: "VOXEN_NEMO_RUNTIME_DIR".to_string(),
            root: normalize_root(env_dir),
        });
    }

    candidates.push(RuntimeCandidate {
        label: "app data runtime directory".to_string(),
        root: paths.data_dir.join("runtime").join("nemo-speech"),
    });

    if let Some(resource_dir) = &paths.resource_dir {
        candidates.push(RuntimeCandidate {
            label: "bundled resources".to_string(),
            root: resource_dir.join("nemo-speech"),
        });
        candidates.push(RuntimeCandidate {
            label: "bundled resources".to_string(),
            root: resource_dir.join("resources").join("nemo-speech"),
        });
    }

    if paths.allow_dev_runtime_search {
        for start in dev_search_roots() {
            for ancestor in start.ancestors().take(7) {
                let research_root = ancestor
                    .join("research")
                    .join("benchmark")
                    .join("tools")
                    .join("nemo-speech")
                    .join(RUNTIME_DIR_NAME);
                if research_root.exists() {
                    candidates.push(RuntimeCandidate {
                        label: "development workspace (research runtime)".to_string(),
                        root: research_root,
                    });
                }
                let bundled_dev = ancestor
                    .join("src-tauri")
                    .join("resources")
                    .join("nemo-speech");
                if bundled_dev.exists() {
                    candidates.push(RuntimeCandidate {
                        label: "development bundled resources".to_string(),
                        root: bundled_dev,
                    });
                }
            }
        }
    }

    let info = locate_runtime_with(&candidates);
    if info.found {
        notes.extend(info.notes.clone());
    } else {
        notes.push(format!(
            "NeMo-Speech.cpp runtime {RUNTIME_VERSION} not found. Place the Windows CUDA runtime in the app data 'runtime\\nemo-speech' folder, set VOXEN_NEMO_RUNTIME_DIR, or bundle it as a resource."
        ));
    }
    let mut final_info = info;
    final_info.notes = notes;
    final_info
}

pub fn locate_runtime_with(candidates: &[RuntimeCandidate]) -> RuntimeInfo {
    let mut searched = Vec::new();
    for candidate in candidates {
        let bin_dir = normalize_bin_dir(&candidate.root);
        searched.push(format!("{}: {}", candidate.label, candidate.root.display()));
        let dll_path = bin_dir.join(ASR_DLL_NAME);
        if dll_path.is_file() {
            let missing_dlls = collect_missing_dlls(&bin_dir, CORE_DLLS);
            let missing_cuda_dlls = collect_missing_dlls(&bin_dir, CUDA_DLLS);
            let notes = if missing_dlls.is_empty() {
                Vec::new()
            } else {
                vec![format!(
                    "Runtime directory is missing core DLLs: {}",
                    missing_dlls.join(", ")
                )]
            };
            return RuntimeInfo {
                found: true,
                root_dir: Some(root_of_bin(&bin_dir).to_string_lossy().to_string()),
                bin_dir: Some(bin_dir.to_string_lossy().to_string()),
                dll_path: Some(dll_path.to_string_lossy().to_string()),
                source: Some(candidate.label.clone()),
                searched,
                required_dlls_present: missing_dlls.is_empty(),
                missing_dlls,
                cuda_runtime_available: missing_cuda_dlls.is_empty(),
                missing_cuda_dlls,
                notes,
            };
        }
    }
    RuntimeInfo::not_found(searched, Vec::new())
}

fn collect_missing_dlls(bin_dir: &Path, required: &[&str]) -> Vec<String> {
    required
        .iter()
        .filter(|name| !bin_dir.join(name).is_file())
        .map(|name| (*name).to_string())
        .collect()
}

/// Accept either the runtime root (containing `bin/`) or the `bin` directory itself.
fn normalize_root(path: PathBuf) -> PathBuf {
    if path.join("bin").is_dir() {
        path
    } else if path.join(ASR_DLL_NAME).is_file()
        || path.file_name().and_then(|n| n.to_str()) == Some("bin")
    {
        path.parent().map(Path::to_path_buf).unwrap_or(path)
    } else {
        path
    }
}

fn normalize_bin_dir(root: &Path) -> PathBuf {
    if root.join(ASR_DLL_NAME).is_file() || root.file_name().and_then(|n| n.to_str()) == Some("bin")
    {
        root.to_path_buf()
    } else {
        root.join("bin")
    }
}

fn root_of_bin(bin_dir: &Path) -> PathBuf {
    if bin_dir.file_name().and_then(|n| n.to_str()) == Some("bin") {
        bin_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| bin_dir.to_path_buf())
    } else {
        bin_dir.to_path_buf()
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

/// Validate that a runtime directory has all required files before loading.
pub fn verify_runtime_files(bin_dir: &Path) -> Result<(), String> {
    if !bin_dir.is_dir() {
        return Err(format!(
            "Runtime bin directory does not exist: {}",
            bin_dir.display()
        ));
    }
    let missing = collect_missing_dlls(bin_dir, CORE_DLLS);
    if !missing.is_empty() {
        return Err(format!("Missing runtime DLLs: {}", missing.join(", ")));
    }
    Ok(())
}

/// Quick filesystem check used by tests.
#[cfg(test)]
pub fn runtime_file_exists(root: &Path) -> bool {
    std::fs::metadata(root.join("bin").join(ASR_DLL_NAME))
        .map(|m| m.is_file())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use tempfile::tempdir;

    fn fake_runtime(root: &Path, dlls: &[&str]) {
        let bin = root.join("bin");
        fs::create_dir_all(&bin).expect("mkdir");
        for dll in dlls {
            File::create(bin.join(dll)).expect("create dll placeholder");
        }
    }

    #[test]
    fn locates_runtime_with_all_required_dlls() {
        let dir = tempdir().expect("tempdir");
        let root = dir.path().join("runtime");
        fake_runtime(&root, CORE_DLLS);
        fake_runtime(&root, CUDA_DLLS);
        assert!(runtime_file_exists(&root));
        let info = locate_runtime_with(&[RuntimeCandidate {
            label: "test".to_string(),
            root: root.clone(),
        }]);
        assert!(info.found);
        assert!(info.required_dlls_present);
        assert!(info.missing_dlls.is_empty());
        assert!(info.cuda_runtime_available);
        assert!(info.missing_cuda_dlls.is_empty());
        assert_eq!(info.source.as_deref(), Some("test"));
        assert!(info.dll_path.expect("dll path").ends_with(ASR_DLL_NAME));
    }

    #[test]
    fn reports_missing_dlls_and_cuda_unavailable() {
        let dir = tempdir().expect("tempdir");
        let root = dir.path().join("runtime");
        fake_runtime(&root, &["nemo_speech_asr_c.dll", "nemo_speech_asr.dll"]);
        let info = locate_runtime_with(&[RuntimeCandidate {
            label: "partial".to_string(),
            root,
        }]);
        assert!(info.found);
        assert!(!info.required_dlls_present);
        assert!(info.missing_dlls.iter().any(|d| d == "ggml.dll"));
        assert!(!info.cuda_runtime_available);
        assert!(info
            .missing_cuda_dlls
            .iter()
            .any(|d| d == "cublasLt64_13.dll"));
    }

    #[test]
    fn skips_candidates_without_the_asr_dll() {
        let dir = tempdir().expect("tempdir");
        let empty = dir.path().join("empty");
        fs::create_dir_all(empty.join("bin")).expect("mkdir");
        let good = dir.path().join("good");
        fake_runtime(&good, CORE_DLLS);
        let info = locate_runtime_with(&[
            RuntimeCandidate {
                label: "empty".to_string(),
                root: empty,
            },
            RuntimeCandidate {
                label: "good".to_string(),
                root: good,
            },
        ]);
        assert!(info.found);
        assert_eq!(info.source.as_deref(), Some("good"));
        assert_eq!(info.searched.len(), 2);
    }

    #[test]
    fn not_found_returns_diagnostic_search_list() {
        let dir = tempdir().expect("tempdir");
        let info = locate_runtime_with(&[RuntimeCandidate {
            label: "none".to_string(),
            root: dir.path().join("missing"),
        }]);
        assert!(!info.found);
        assert_eq!(info.searched.len(), 1);
        assert!(info.dll_path.is_none());
    }

    #[test]
    fn verify_runtime_files_checks_core_dlls() {
        let dir = tempdir().expect("tempdir");
        let root = dir.path().join("runtime");
        fake_runtime(&root, CORE_DLLS);
        assert!(verify_runtime_files(&root.join("bin")).is_ok());
        fs::remove_file(root.join("bin").join("ggml.dll")).expect("remove");
        let err = verify_runtime_files(&root.join("bin")).expect_err("missing");
        assert!(err.contains("ggml.dll"));
    }

    #[test]
    fn accepts_bin_directory_directly() {
        let dir = tempdir().expect("tempdir");
        let root = dir.path().join("runtime");
        fake_runtime(&root, CORE_DLLS);
        fake_runtime(&root, CUDA_DLLS);
        let info = locate_runtime_with(&[RuntimeCandidate {
            label: "bin".to_string(),
            root: root.join("bin"),
        }]);
        assert!(info.found);
        assert!(info.cuda_runtime_available);
    }
}
