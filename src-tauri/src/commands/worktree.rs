//! Commands for linked worktrees.

use super::blocking;
use crate::error::AppResult;
use crate::git::worktree::{self, WorktreeBranch, WorktreeInfo};

#[tauri::command]
pub async fn list_worktrees(path: String) -> AppResult<Vec<WorktreeInfo>> {
    blocking(move || worktree::list_worktrees(&path)).await
}

#[tauri::command]
pub async fn add_worktree(path: String, dir: String, branch: WorktreeBranch) -> AppResult<()> {
    blocking(move || worktree::add_worktree(&path, &dir, &branch)).await
}

#[tauri::command]
pub async fn remove_worktree(path: String, worktree: String, force: bool) -> AppResult<()> {
    blocking(move || worktree::remove_worktree(&path, &worktree, force)).await
}

#[tauri::command]
pub async fn prune_worktrees(path: String) -> AppResult<()> {
    blocking(move || worktree::prune_worktrees(&path)).await
}
