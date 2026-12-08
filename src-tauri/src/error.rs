use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

/// Single error type for the backend. Serialized to the frontend as `{ kind, message }`.
// TODO(v0.1): remove once git commands use every variant.
#[allow(dead_code)]
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("git error: {0}")]
    Git(String),
    #[error("{0}")]
    Other(String),
}

#[allow(dead_code)] // TODO(v0.1): same as above.
impl AppError {
    /// Stable machine-readable identifier for the frontend.
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::Io(_) => "io",
            AppError::Git(_) => "git",
            AppError::Other(_) => "other",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("kind", self.kind())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

// TODO(v0.1): remove once commands return AppResult.
#[allow(dead_code)]
pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_kind_and_message() {
        let json = serde_json::to_value(AppError::Git("boom".into())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "git", "message": "git error: boom" })
        );
    }
}
