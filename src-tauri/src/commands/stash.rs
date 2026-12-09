//! Commands for stash operations.

use super::blocking;
use crate::error::AppResult;
use crate::git::ops::OpResult;
use crate::git::stash;

#[tauri::command]
pub async fn stash_save(
    path: String,
    message: Option<String>,
    include_untracked: bool,
    keep_index: bool,
) -> AppResult<()> {
    blocking(move || stash::stash_save(&path, message.as_deref(), include_untracked, keep_index))
        .await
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
