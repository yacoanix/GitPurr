//! Commands for the commit graph (paged rows over a cached layout).

use std::sync::Arc;

use tauri::State;

use super::blocking;
use crate::error::{AppError, AppResult};
use crate::git::graph::{self, CommitRow, GraphCache, GraphFilter, GraphMeta};

fn join_error(e: tauri::Error) -> AppError {
    AppError::Other(e.to_string())
}

/// Recomputes the graph of `path` (showing only what `filter` allows), caches it and returns
/// its summary.
#[tauri::command]
pub async fn load_graph(
    cache: State<'_, GraphCache>,
    path: String,
    filter: Option<GraphFilter>,
) -> AppResult<GraphMeta> {
    let key = path.clone();
    let filter = filter.unwrap_or_default();
    let graph =
        tauri::async_runtime::spawn_blocking(move || graph::build_graph_filtered(&path, &filter))
            .await
            .map_err(join_error)??;
    let meta = graph.meta();
    cache.insert(&key, Arc::new(graph));
    Ok(meta)
}

/// Returns rows `offset..offset + limit` (clamped) of the cached graph.
#[tauri::command]
pub async fn get_graph_rows(
    cache: State<'_, GraphCache>,
    path: String,
    offset: u32,
    limit: u32,
) -> AppResult<Vec<CommitRow>> {
    let graph = cache.get(&path)?;
    tauri::async_runtime::spawn_blocking(move || graph.rows(&path, offset as usize, limit as usize))
        .await
        .map_err(join_error)?
}

/// Row index of the commit whose id starts with `sha`.
#[tauri::command]
pub fn find_commit_row(
    cache: State<'_, GraphCache>,
    path: String,
    sha: String,
) -> AppResult<Option<u32>> {
    Ok(cache.get(&path)?.find_row(&sha))
}

/// Full id of the commit a sha prefix, branch or tag name points to (`None` when unknown).
#[tauri::command]
pub async fn resolve_commit(path: String, query: String) -> AppResult<Option<String>> {
    blocking(move || graph::resolve_commit(&path, &query)).await
}

/// Drops the cached graph of `path` (called when its tab closes).
#[tauri::command]
pub fn unload_graph(cache: State<'_, GraphCache>, path: String) {
    cache.remove(&path);
}
