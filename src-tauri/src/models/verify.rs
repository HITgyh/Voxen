use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelVerification {
    pub valid: bool,
    pub expected_size_bytes: u64,
    pub actual_size_bytes: Option<u64>,
    pub expected_sha256: String,
    pub actual_sha256: Option<String>,
    pub message: String,
}

pub fn sha256_file(path: &Path) -> Result<String, AppError> {
    let mut file = File::open(path).map_err(|e| AppError::io("Failed to open model file", e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| AppError::io("Failed to read model file", e))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Verify a model file by exact byte size first (cheap) and SHA-256 second.
pub fn verify_model_file(
    path: &Path,
    expected_size_bytes: u64,
    expected_sha256: &str,
) -> ModelVerification {
    let expected_sha256 = expected_sha256.to_lowercase();
    let actual_size = std::fs::metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len());

    let Some(actual_size_bytes) = actual_size else {
        return ModelVerification {
            valid: false,
            expected_size_bytes,
            actual_size_bytes: None,
            expected_sha256,
            actual_sha256: None,
            message: format!(
                "Model file not found at {}. Download it again or choose the correct model directory.",
                path.display()
            ),
        };
    };

    if actual_size_bytes != expected_size_bytes {
        return ModelVerification {
            valid: false,
            expected_size_bytes,
            actual_size_bytes: Some(actual_size_bytes),
            expected_sha256,
            actual_sha256: None,
            message: format!(
                "Model file size mismatch: expected {expected_size_bytes} bytes, found {actual_size_bytes}. Delete the file and download it again."
            ),
        };
    }

    match sha256_file(path) {
        Ok(actual_sha256) => {
            let valid = actual_sha256.eq_ignore_ascii_case(&expected_sha256);
            let message = if valid {
                "Model file verified (size and SHA-256 match).".to_string()
            } else {
                format!(
                    "Model file checksum mismatch (expected {expected_sha256}, got {actual_sha256}). The file is corrupt or incomplete; delete it and download it again."
                )
            };
            ModelVerification {
                valid,
                expected_size_bytes,
                actual_size_bytes: Some(actual_size_bytes),
                expected_sha256,
                actual_sha256: Some(actual_sha256),
                message,
            }
        }
        Err(error) => ModelVerification {
            valid: false,
            expected_size_bytes,
            actual_size_bytes: Some(actual_size_bytes),
            expected_sha256,
            actual_sha256: None,
            message: format!("Could not read model file for checksum verification: {error}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn sha256_matches_known_vector() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("abc.bin");
        std::fs::write(&path, b"abc").expect("write");
        assert_eq!(sha256_file(&path).expect("hash"), ABC_SHA256);
    }

    #[test]
    fn verifies_matching_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("model.gguf");
        std::fs::write(&path, b"abc").expect("write");
        let result = verify_model_file(&path, 3, ABC_SHA256);
        assert!(result.valid);
        assert_eq!(result.actual_size_bytes, Some(3));
        assert_eq!(result.actual_sha256.as_deref(), Some(ABC_SHA256));
    }

    #[test]
    fn detects_sha_mismatch() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("model.gguf");
        std::fs::write(&path, b"abc").expect("write");
        let result = verify_model_file(&path, 3, &"0".repeat(64));
        assert!(!result.valid);
        assert!(result.message.contains("checksum mismatch"));
    }

    #[test]
    fn detects_size_mismatch_before_hashing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("model.gguf");
        std::fs::write(&path, b"ab").expect("write");
        let result = verify_model_file(&path, 3, ABC_SHA256);
        assert!(!result.valid);
        assert_eq!(result.actual_size_bytes, Some(2));
        assert!(result.actual_sha256.is_none());
        assert!(result.message.contains("size mismatch"));
    }

    #[test]
    fn reports_missing_file_with_recovery_hint() {
        let dir = tempfile::tempdir().expect("tempdir");
        let result = verify_model_file(&dir.path().join("missing.gguf"), 3, ABC_SHA256);
        assert!(!result.valid);
        assert!(result.message.contains("not found"));
        assert!(result.message.contains("Download it again"));
    }
}
