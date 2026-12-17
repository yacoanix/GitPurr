//! Tauri commands exposed to the frontend.

pub mod ai;
pub mod app;
pub mod browser;
pub mod clone;
pub mod commit;
pub mod diagnostics;
pub mod diff;
pub mod graph;
pub mod history;
pub mod identity;
pub mod integrations;
pub mod ops;
pub mod pullrequest;
pub mod remote;
pub mod repo;
pub mod stash;
pub mod status;
pub mod submodule;
pub mod system;
pub mod updater;
pub mod watch;
pub mod worktree;

use crate::error::{AppError, AppResult};

/// Runs blocking (git) work off the async runtime threads.
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}
