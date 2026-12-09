//! Commands to start and stop the file watcher of a repository.

use std::path::PathBuf;

use tauri::{AppHandle, State};

use crate::error::{AppError, AppResult};
use crate::watcher::Watchers;

/// Starts watching the working tree of `path` (the repository root used as tab id).
#[tauri::command]
pub async fn watch_repo(
    app: AppHandle,
    watchers: State<'_, Watchers>,
    path: String,
) -> AppResult<()> {
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(AppError::Other(format!("not a directory: {path}")));
    }
    watchers.watch(app, path, &root)
}

#[tauri::command]
pub fn unwatch_repo(watchers: State<'_, Watchers>, path: String) {
    watchers.unwatch(&path);
}
