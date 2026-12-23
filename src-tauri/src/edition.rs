//! Resolve the process identity before opening settings, databases or windows.
use crate::error::AppError;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug)]
pub struct Edition {
    pub name: &'static str,
    pub lite: bool,
    pub preview: bool,
}

static CURRENT: OnceLock<Edition> = OnceLock::new();

impl Edition {
    pub fn parse(id: &str) -> Result<Self, AppError> {
        let (name, lite, preview) = match id {
            "com.voxen.desktop" => ("Voxen", false, false),
            "com.voxen.lite" => ("Voxen Lite", true, false),
            "com.voxen.desktop.beta" => ("Voxen Beta", false, true),
            "com.voxen.lite.beta" => ("Voxen Lite Beta", true, true),
            _ => return Err(AppError::internal("Unknown application identifier")),
        };
        Ok(Self {
            name,
            lite,
            preview,
        })
    }

    pub fn validate(self, product: Option<&str>, preview: bool) -> Result<Self, AppError> {
        if product != Some(self.name) || self.preview != preview {
            return Err(AppError::internal(
                "Voxen channel mismatch. Build with the edition script.",
            ));
        }
        Ok(self)
    }
}

pub fn initialize(id: &str, product: Option<&str>) -> Result<(), AppError> {
    let edition =
        Edition::parse(id)?.validate(product, !env!("CARGO_PKG_VERSION_PRE").is_empty())?;
    CURRENT
        .set(edition)
        .map_err(|_| AppError::internal("Edition already initialized"))
}

pub fn current() -> Edition {
    // Library tests can initialize settings without a Tauri process.
    CURRENT.get().copied().unwrap_or(Edition {
        name: "Voxen",
        lite: false,
        preview: false,
    })
}

fn allows_microphone(edition: Edition, channel: &str) -> bool {
    edition.preview
        && channel.strip_prefix("beta.").is_some_and(|n| {
            !n.starts_with('0') && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())
        })
}

pub fn require_microphone() -> Result<(), AppError> {
    if allows_microphone(current(), env!("CARGO_PKG_VERSION_PRE")) {
        Ok(())
    } else {
        Err(AppError::new(
            "mic_beta_only",
            "Microphone input requires Voxen Beta.",
        ))
    }
}
#[test]
fn stable_cannot_open_microphone() {
    assert!(require_microphone().is_err());
}

#[test]
fn microphone_is_exclusive_to_both_beta_editions() {
    for id in [
        "com.voxen.desktop",
        "com.voxen.lite",
        "com.voxen.desktop.beta",
        "com.voxen.lite.beta",
    ] {
        let e = Edition::parse(id).unwrap();
        for channel in ["", "rc.1", "alpha.1", "beta.0", "beta.", "beta.bad"] {
            assert!(!allows_microphone(e, channel));
        }
        assert_eq!(allows_microphone(e, "beta.1"), id.ends_with(".beta"));
    }
}
