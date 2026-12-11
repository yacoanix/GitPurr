//! Commands for commit details, file diffs and commit search.

use tauri::State;

use crate::error::{AppError, AppResult};
use crate::git::diff::{self, CommitDetail, CompareDetail, DiffSettings, FileDiff};
use crate::git::encoding::TextEncoding;
use crate::git::graph::GraphCache;
use crate::git::search;

fn join_error(e: tauri::Error) -> AppError {
    AppError::Other(e.to_string())
}

/// Metadata, changed files and stats of a commit.
#[tauri::command]
pub async fn get_commit_detail(path: String, sha: String) -> AppResult<CommitDetail> {
    tauri::async_runtime::spawn_blocking(move || diff::commit_detail(&path, &sha))
        .await
        .map_err(join_error)?
}

/// Line diff of one file of a commit.
#[tauri::command]
pub async fn get_file_diff(
    path: String,
    sha: String,
    file_path: String,
    context_lines: Option<u32>,
    ignore_whitespace: Option<bool>,
    encoding: Option<TextEncoding>,
) -> AppResult<FileDiff> {
    let settings = DiffSettings::new(context_lines, ignore_whitespace).with_encoding(encoding);
    tauri::async_runtime::spawn_blocking(move || diff::file_diff(&path, &sha, &file_path, settings))
        .await
        .map_err(join_error)?
}

/// Files changed between two commits.
#[tauri::command]
pub async fn get_compare_detail(
    path: String,
    from: String,
    to: String,
) -> AppResult<CompareDetail> {
    tauri::async_runtime::spawn_blocking(move || diff::compare_detail(&path, &from, &to))
        .await
        .map_err(join_error)?
}

/// Line diff of one file between two commits.
#[tauri::command]
pub async fn get_compare_file_diff(
    path: String,
    from: String,
    to: String,
    file_path: String,
    context_lines: Option<u32>,
    ignore_whitespace: Option<bool>,
    encoding: Option<TextEncoding>,
) -> AppResult<FileDiff> {
    let settings = DiffSettings::new(context_lines, ignore_whitespace).with_encoding(encoding);
    tauri::async_runtime::spawn_blocking(move || {
        diff::compare_file_diff(&path, &from, &to, &file_path, settings)
    })
    .await
    .map_err(join_error)?
}

/// Row indices of the cached graph whose commit matches `query`.
#[tauri::command]
pub async fn search_commits(
    cache: State<'_, GraphCache>,
    path: String,
    query: String,
    limit: Option<u32>,
) -> AppResult<Vec<u32>> {
    let graph = cache.get(&path)?;
    let limit = limit.map_or(search::DEFAULT_LIMIT, |l| l as usize);
    tauri::async_runtime::spawn_blocking(move || {
        search::search_commits(&graph, &path, &query, limit)
    })
    .await
    .map_err(join_error)?
}
