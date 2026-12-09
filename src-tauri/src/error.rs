use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

/// Single error type for the backend. Serialized to the frontend as `{ kind, message }`.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("git error: {0}")]
    Git(String),
    #[error("{0}")]
    Other(String),
    /// Uncommitted changes block the operation.
    #[error("{0}")]
    DirtyWorktree(String),
    /// A branch cannot be deleted because it has unmerged commits.
    #[error("{0}")]
    NotFullyMerged(String),
}

impl AppError {
    /// Stable machine-readable identifier for the frontend.
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::Io(_) => "io",
            AppError::Git(_) => "git",
            AppError::Other(_) => "other",
            AppError::DirtyWorktree(_) => "dirtyWorktree",
            AppError::NotFullyMerged(_) => "notFullyMerged",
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

impl From<git2::Error> for AppError {
    fn from(err: git2::Error) -> Self {
        AppError::Git(err.message().to_string())
    }
}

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
