//! Commands to create commits and read commit-related information.

use crate::error::{AppError, AppResult};
use crate::git::commit::{self, CommitIdentity};

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

/// Commits the index (or amends HEAD); returns the new commit sha.
#[tauri::command]
pub async fn commit(path: String, message: String, amend: bool) -> AppResult<String> {
    blocking(move || commit::commit(&path, &message, amend)).await
}

#[tauri::command]
pub async fn get_last_commit_message(path: String) -> AppResult<Option<String>> {
    blocking(move || commit::last_commit_message(&path)).await
}

#[tauri::command]
pub async fn get_commit_template_info(path: String) -> AppResult<CommitIdentity> {
    blocking(move || commit::commit_identity(&path)).await
}
