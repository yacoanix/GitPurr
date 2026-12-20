//! Commands for the working tree: status, working diffs, staging, discard and patch selection.

use crate::error::{AppError, AppResult};
use crate::git::diff::{DiffSettings, FileDiff};
use crate::git::encoding::TextEncoding;
use crate::git::staging::{self, PatchAction};
use crate::git::status::{self, WorkingStatus};

fn join_error(e: tauri::Error) -> AppError {
    AppError::Other(e.to_string())
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(join_error)?
}

#[tauri::command]
pub async fn get_status(path: String) -> AppResult<WorkingStatus> {
    blocking(move || crate::diag::timed("get_status", &path, || status::get_status(&path))).await
}

#[tauri::command]
pub async fn get_working_diff(
    path: String,
    file_path: String,
    staged: bool,
    context_lines: Option<u32>,
    ignore_whitespace: Option<bool>,
    encoding: Option<TextEncoding>,
) -> AppResult<FileDiff> {
    let settings = DiffSettings::new(context_lines, ignore_whitespace).with_encoding(encoding);
    blocking(move || status::get_working_diff_with(&path, &file_path, staged, settings)).await
}

#[tauri::command]
pub async fn stage_files(path: String, paths: Vec<String>) -> AppResult<()> {
    blocking(move || staging::stage_files(&path, &paths)).await
}

#[tauri::command]
pub async fn unstage_files(path: String, paths: Vec<String>) -> AppResult<()> {
    blocking(move || staging::unstage_files(&path, &paths)).await
}

#[tauri::command]
pub async fn stage_all(path: String) -> AppResult<()> {
    blocking(move || staging::stage_all(&path)).await
}

#[tauri::command]
pub async fn unstage_all(path: String) -> AppResult<()> {
    blocking(move || staging::unstage_all(&path)).await
}

#[tauri::command]
pub async fn discard_files(path: String, paths: Vec<String>) -> AppResult<()> {
    blocking(move || staging::discard_files(&path, &paths)).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn apply_patch_selection(
    path: String,
    file_path: String,
    staged: bool,
    hunk_index: u32,
    hunk_header: Option<String>,
    line_indices: Option<Vec<u32>>,
    encoding: Option<TextEncoding>,
    action: PatchAction,
) -> AppResult<()> {
    blocking(move || {
        staging::apply_patch_selection_with(
            &path,
            &file_path,
            staged,
            hunk_index as usize,
            hunk_header.as_deref(),
            line_indices.as_deref(),
            encoding.as_ref(),
            action,
        )
    })
    .await
}

/// Removes a leftover `index.lock` after the user confirmed it is stale.
#[tauri::command]
pub async fn remove_index_lock(path: String) -> AppResult<()> {
    blocking(move || crate::git::cli::remove_index_lock(&path)).await
}
