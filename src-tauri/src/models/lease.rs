//! Coordinate Standard and Lite without locking unrelated models.
//! Keep the sidecar after closing it so all processes lock the same file.
use crate::error::AppError;
use std::{fs::File, path::Path};

pub fn acquire(path: &Path, exclusive: bool) -> Result<File, AppError> {
    let mut name = path.as_os_str().to_owned();
    name.push(".voxen-lock");
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(name)
        .map_err(|e| AppError::io("Cannot open the model lock", e))?;
    let lock = if exclusive {
        file.try_lock()
    } else {
        file.try_lock_shared()
    };
    lock.map_err(|_| {
        AppError::new(
            "model_in_use",
            "Finish the download or unload the model in Standard and Lite, then retry.",
        )
    })?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readers_share_but_writers_exclude_other_editions() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("model");
        let standard = acquire(&path, false).unwrap();
        let lite = acquire(&path, false).unwrap();
        assert!(acquire(&path, true).is_err());
        drop((standard, lite));
        let writer = acquire(&path, true).unwrap();
        assert!(acquire(&path, false).is_err());
        assert!(acquire(&path, true).is_err());
        assert!(acquire(&directory.path().join("other"), true).is_ok());
        drop(writer);
        assert!(acquire(&path, false).is_ok());
    }
}
