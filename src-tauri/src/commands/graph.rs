//! Commands for the commit graph (paged rows over a cached layout).

use std::sync::Arc;

use tauri::State;

use super::blocking;
use crate::error::{AppError, AppResult};
use crate::git::graph::{self, CommitRow, GraphCache, GraphFilter, GraphMeta, GraphPreview};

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
    let filter = filter.unwrap_or_default();
    let cached = cache.peek(&path);
    let (key, graph) = tauri::async_runtime::spawn_blocking(move || {
        let label = path.clone();
        crate::diag::timed("load_graph", &label, move || {
            let fingerprint = graph::fingerprint(&path, &filter).ok();
            // Refs, HEAD, stashes and filter unchanged: the cached graph is still exact
            // (commit objects are immutable), so skip the full history walk.
            if let Some(graph) = cached
                && fingerprint.is_some()
                && fingerprint == Some(graph.fingerprint())
            {
                return Ok::<_, AppError>((path, graph));
            }
            let graph = Arc::new(graph::build_graph_with_fingerprint(
                &path,
                &filter,
                fingerprint,
            )?);
            // Big repository without a commit-graph: write one so the next load is much faster.
            graph::ensure_commit_graph(&path, graph.ids().len());
            Ok((path, graph))
        })
    })
    .await
    .map_err(join_error)??;
    let meta = graph.meta();
    cache.insert(&key, graph);
    Ok(meta)
}

/// The first `limit` rows of the graph, computed without walking the whole history (needs a
/// commit-graph). `None` when unavailable; the frontend then waits for [`load_graph`].
#[tauri::command]
pub async fn load_graph_preview(
    path: String,
    filter: Option<GraphFilter>,
    limit: u32,
) -> AppResult<Option<GraphPreview>> {
    let filter = filter.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        graph::build_graph_preview(&path, &filter, limit as usize)
    })
    .await
    .map_err(join_error)?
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
pub async fn find_commit_row(
    cache: State<'_, GraphCache>,
    path: String,
    sha: String,
) -> AppResult<Option<u32>> {
    let graph = cache.get(&path)?;
    blocking(move || Ok(graph.find_row(&sha))).await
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
