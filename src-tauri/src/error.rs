use serde::Serialize;
use std::fmt;

/// Structured error returned to the frontend as `{ code, message }`.
/// Keeping a stable `code` lets the UI branch on error classes without parsing text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: String,
    pub message: String,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn io(context: &str, error: impl fmt::Display) -> Self {
        Self::new("io_error", format!("{context}: {error}"))
    }

    pub fn database(context: &str, error: impl fmt::Display) -> Self {
        Self::new("database_error", format!("{context}: {error}"))
    }

    pub fn settings(message: impl Into<String>) -> Self {
        Self::new("settings_error", message)
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new("invalid_input", message)
    }

    pub fn unknown_model(model_id: &str) -> Self {
        Self::new("unknown_model", format!("Unknown model id: {model_id}"))
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new("unsupported", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("internal_error", message)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::io("I/O error", error)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        Self::settings(format!("JSON error: {error}"))
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(error: rusqlite::Error) -> Self {
        Self::database("SQLite error", error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_code_and_message() {
        let err = AppError::unknown_model("does-not-exist");
        let value = serde_json::to_value(&err).expect("serialize");
        assert_eq!(value["code"], "unknown_model");
        assert!(value["message"]
            .as_str()
            .unwrap_or_default()
            .contains("does-not-exist"));
    }

    #[test]
    fn constructors_set_expected_codes() {
        assert_eq!(AppError::invalid_input("x").code, "invalid_input");
        assert_eq!(AppError::settings("x").code, "settings_error");
        assert_eq!(AppError::database("ctx", "boom").code, "database_error");
        assert_eq!(AppError::unsupported("x").code, "unsupported");
    }
}
