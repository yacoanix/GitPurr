//! Commands for branch, tag, commit, merge/rebase operations and conflict handling.

use super::blocking;
use crate::error::AppResult;
use crate::git::cleanup::{self, BranchToDelete, CleanupList, DeleteResult};
use crate::git::gitignore::{self, IgnoreKind};
use crate::git::journal::{self, JournalKindResult, UndoInfo};
use crate::git::ops::{
    self, ConflictVersions, FastForward, NameCheck, OpResult, OperationState, ResetMode, Side,
};
use crate::git::rewrite::{self, QuickAction, RebasePlan, RewriteScope, TodoEntry};
use crate::git::tags::{self, TagDetails};

#[tauri::command]
pub async fn get_rebase_plan(path: String, base: Option<String>) -> AppResult<RebasePlan> {
    blocking(move || rewrite::get_rebase_plan(&path, base.as_deref())).await
}

#[tauri::command]
pub async fn rebase_interactive(
    path: String,
    base: Option<String>,
    entries: Vec<TodoEntry>,
    autostash: bool,
) -> AppResult<OpResult> {
    blocking(move || rewrite::rebase_interactive(&path, base.as_deref(), &entries, autostash)).await
}

#[tauri::command]
pub async fn quick_rewrite(
    path: String,
    sha: String,
    action: QuickAction,
    message: Option<String>,
    autostash: bool,
) -> AppResult<OpResult> {
    blocking(move || rewrite::quick_rewrite(&path, &sha, action, message.as_deref(), autostash))
        .await
}

#[tauri::command]
pub async fn get_rewrite_scope(path: String, sha: String) -> AppResult<RewriteScope> {
    blocking(move || rewrite::get_rewrite_scope(&path, &sha)).await
}

#[tauri::command]
pub async fn get_undo_info(path: String) -> AppResult<UndoInfo> {
    blocking(move || journal::get_undo_info(&path)).await
}

#[tauri::command]
pub async fn undo_last(path: String, force: bool) -> AppResult<JournalKindResult> {
    blocking(move || journal::undo_last(&path, force)).await
}

#[tauri::command]
pub async fn redo_last(path: String, force: bool) -> AppResult<JournalKindResult> {
    blocking(move || journal::redo_last(&path, force)).await
}

#[tauri::command]
pub async fn checkout_branch(path: String, name: String) -> AppResult<()> {
    blocking(move || ops::checkout_branch(&path, &name)).await
}

#[tauri::command]
pub async fn checkout_remote_branch(path: String, remote_ref: String) -> AppResult<()> {
    blocking(move || ops::checkout_remote_branch(&path, &remote_ref)).await
}

#[tauri::command]
pub async fn checkout_commit(path: String, sha: String) -> AppResult<()> {
    blocking(move || ops::checkout_commit(&path, &sha)).await
}

#[tauri::command]
pub async fn create_branch(
    path: String,
    name: String,
    start_point: String,
    checkout: bool,
) -> AppResult<()> {
    blocking(move || ops::create_branch(&path, &name, &start_point, checkout)).await
}

#[tauri::command]
pub async fn rename_branch(path: String, old: String, new: String) -> AppResult<()> {
    blocking(move || ops::rename_branch(&path, &old, &new)).await
}

#[tauri::command]
pub async fn delete_branch(path: String, name: String, force: bool) -> AppResult<()> {
    blocking(move || ops::delete_branch(&path, &name, force)).await
}

#[tauri::command]
pub async fn list_cleanup_candidates(path: String, base: Option<String>) -> AppResult<CleanupList> {
    blocking(move || cleanup::list_cleanup_candidates(&path, base.as_deref())).await
}

#[tauri::command]
pub async fn delete_branches(
    path: String,
    base: Option<String>,
    branches: Vec<BranchToDelete>,
) -> AppResult<Vec<DeleteResult>> {
    blocking(move || cleanup::delete_branches(&path, base.as_deref(), &branches)).await
}

#[tauri::command]
pub async fn delete_remote_branch(path: String, remote: String, name: String) -> AppResult<()> {
    blocking(move || ops::delete_remote_branch(&path, &remote, &name)).await
}

#[tauri::command]
pub async fn set_upstream(path: String, branch: String, upstream: String) -> AppResult<()> {
    blocking(move || ops::set_upstream(&path, &branch, &upstream)).await
}

#[tauri::command]
pub async fn create_tag(
    path: String,
    name: String,
    sha: String,
    message: Option<String>,
) -> AppResult<()> {
    blocking(move || ops::create_tag(&path, &name, &sha, message.as_deref())).await
}

#[tauri::command]
pub async fn delete_tag(path: String, name: String) -> AppResult<()> {
    blocking(move || ops::delete_tag(&path, &name)).await
}

#[tauri::command]
pub async fn get_tag_details(path: String, name: String) -> AppResult<TagDetails> {
    blocking(move || tags::get_tag_details(&path, &name)).await
}

/// Appends a pattern for `file` to `.gitignore`; returns the pattern written.
#[tauri::command]
pub async fn add_to_gitignore(path: String, kind: IgnoreKind, file: String) -> AppResult<String> {
    blocking(move || gitignore::add_to_gitignore(&path, kind, &file)).await
}

#[tauri::command]
pub async fn cherry_pick(path: String, sha: String) -> AppResult<OpResult> {
    blocking(move || ops::cherry_pick(&path, &sha)).await
}

#[tauri::command]
pub async fn revert(path: String, sha: String) -> AppResult<OpResult> {
    blocking(move || ops::revert(&path, &sha)).await
}

#[tauri::command]
pub async fn reset(path: String, sha: String, mode: ResetMode) -> AppResult<()> {
    blocking(move || ops::reset(&path, &sha, mode)).await
}

#[tauri::command]
pub async fn merge(path: String, target: String, ff: FastForward) -> AppResult<OpResult> {
    blocking(move || ops::merge(&path, &target, ff)).await
}

#[tauri::command]
pub async fn rebase(path: String, onto: String) -> AppResult<OpResult> {
    blocking(move || ops::rebase(&path, &onto)).await
}

#[tauri::command]
pub async fn get_operation_state(path: String) -> AppResult<OperationState> {
    blocking(move || ops::get_operation_state(&path)).await
}

#[tauri::command]
pub async fn continue_operation(path: String) -> AppResult<OpResult> {
    blocking(move || ops::continue_operation(&path)).await
}

#[tauri::command]
pub async fn abort_operation(path: String) -> AppResult<()> {
    blocking(move || ops::abort_operation(&path)).await
}

#[tauri::command]
pub async fn skip_operation(path: String) -> AppResult<OpResult> {
    blocking(move || ops::skip_operation(&path)).await
}

#[tauri::command]
pub async fn mark_resolved(path: String, paths: Vec<String>) -> AppResult<()> {
    blocking(move || ops::mark_resolved(&path, &paths)).await
}

#[tauri::command]
pub async fn resolve_with(path: String, file: String, side: Side) -> AppResult<()> {
    blocking(move || ops::resolve_with(&path, &file, side)).await
}

#[tauri::command]
pub async fn get_conflict_versions(path: String, file: String) -> AppResult<ConflictVersions> {
    blocking(move || ops::get_conflict_versions(&path, &file)).await
}

#[tauri::command]
pub async fn save_conflict_resolution(
    path: String,
    file: String,
    content: String,
) -> AppResult<()> {
    blocking(move || ops::save_conflict_resolution(&path, &file, &content)).await
}

#[tauri::command]
pub async fn validate_branch_name(path: String, name: String) -> AppResult<NameCheck> {
    blocking(move || ops::validate_branch_name(&path, &name)).await
}

#[tauri::command]
pub async fn validate_tag_name(path: String, name: String) -> AppResult<NameCheck> {
    blocking(move || ops::validate_tag_name(&path, &name)).await
}
