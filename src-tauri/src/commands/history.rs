//! Commands for file history and blame.

use crate::error::{AppError, AppResult};
use crate::git::encoding::TextEncoding;
use crate::git::history::{self, BlameResult, HistoryPage};

fn join_error(e: tauri::Error) -> AppError {
    AppError::Other(e.to_string())
}

/// One page of the commits that changed a file, following renames.
#[tauri::command]
pub async fn get_file_history(
    path: String,
    file_path: String,
    start_sha: Option<String>,
    scanned: Option<u32>,
    tracked_path: Option<String>,
    limit: Option<u32>,
) -> AppResult<HistoryPage> {
    tauri::async_runtime::spawn_blocking(move || {
        history::file_history(
            &path,
            &file_path,
            start_sha.as_deref(),
            scanned.unwrap_or(0) as usize,
            tracked_path.as_deref(),
            limit.map_or(history::DEFAULT_PAGE, |l| l as usize),
        )
    })
    .await
    .map_err(join_error)?
}

/// Per-line authorship of a file as of a commit (HEAD by default).
#[tauri::command]
pub async fn get_blame(
    path: String,
    file_path: String,
    sha: Option<String>,
    encoding: Option<TextEncoding>,
) -> AppResult<BlameResult> {
    tauri::async_runtime::spawn_blocking(move || {
        history::blame_file_with(&path, &file_path, sha.as_deref(), encoding.as_ref())
    })
    .await
    .map_err(join_error)?
}

/// Paths of the files tracked at HEAD, for the file history picker.
#[tauri::command]
pub async fn list_repo_files(path: String) -> AppResult<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || history::list_files(&path))
        .await
        .map_err(join_error)?
}
