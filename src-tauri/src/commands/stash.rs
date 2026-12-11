//! Commands for stash operations.

use super::blocking;
use crate::error::AppResult;
use crate::git::diff::{DiffSettings, FileChange, FileDiff};
use crate::git::encoding::TextEncoding;
use crate::git::ops::OpResult;
use crate::git::stash;

#[tauri::command]
pub async fn stash_save(
    path: String,
    message: Option<String>,
    include_untracked: bool,
    keep_index: bool,
    staged_only: bool,
) -> AppResult<()> {
    blocking(move || {
        stash::stash_save(
            &path,
            message.as_deref(),
            include_untracked,
            keep_index,
            staged_only,
        )
    })
    .await
}

/// Saves everything in a backup stash, then resets the working tree to HEAD. Returns the
/// message of the backup stash.
#[tauri::command]
pub async fn discard_all_changes(path: String, include_untracked: bool) -> AppResult<String> {
    blocking(move || stash::discard_all(&path, include_untracked)).await
}

#[tauri::command]
pub async fn stash_apply(path: String, index: usize) -> AppResult<OpResult> {
    blocking(move || stash::stash_apply(&path, index)).await
}

#[tauri::command]
pub async fn stash_pop(path: String, index: usize) -> AppResult<OpResult> {
    blocking(move || stash::stash_pop(&path, index)).await
}

#[tauri::command]
pub async fn stash_drop(path: String, index: usize) -> AppResult<()> {
    blocking(move || stash::stash_drop(&path, index)).await
}

#[tauri::command]
pub async fn stash_branch(path: String, index: usize, branch_name: String) -> AppResult<()> {
    blocking(move || stash::stash_branch(&path, index, &branch_name)).await
}

/// Untracked files saved in the stash commit `sha`.
#[tauri::command]
pub async fn get_stash_untracked(path: String, sha: String) -> AppResult<Vec<FileChange>> {
    blocking(move || stash::stash_untracked_files(&path, &sha)).await
}

/// Line diff of one untracked file saved in the stash commit `sha`.
#[tauri::command]
pub async fn get_stash_untracked_diff(
    path: String,
    sha: String,
    file_path: String,
    context_lines: Option<u32>,
    ignore_whitespace: Option<bool>,
    encoding: Option<TextEncoding>,
) -> AppResult<FileDiff> {
    blocking(move || {
        stash::stash_untracked_diff(
            &path,
            &sha,
            &file_path,
            DiffSettings::new(context_lines, ignore_whitespace).with_encoding(encoding),
        )
    })
    .await
}
