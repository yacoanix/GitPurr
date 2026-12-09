//! Commands for fetch, pull, push and remote management.

use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::blocking;
use crate::error::AppResult;
use crate::git::ops::OpResult;
use crate::git::remote::{
    self, ForceMode, PROGRESS_INTERVAL, Progress, PullMode, RemoteInfo, Throttle,
};

/// Tauri event carrying the progress of a network command.
pub const PROGRESS_EVENT: &str = "op://progress";

#[derive(Debug, Clone, Serialize)]
struct ProgressEvent {
    path: String,
    op: &'static str,
    phase: &'static str,
    percent: u8,
}

/// Builds a sink that emits throttled `op://progress` events.
pub(super) fn emitter(app: AppHandle, path: String, op: &'static str) -> impl FnMut(Progress) {
    let mut throttle = Throttle::new(PROGRESS_INTERVAL);
    move |p: Progress| {
        if throttle.allow(Instant::now(), &p) {
            let _ = app.emit(
                PROGRESS_EVENT,
                ProgressEvent {
                    path: path.clone(),
                    op,
                    phase: p.phase,
                    percent: p.percent,
                },
            );
        }
    }
}

#[tauri::command]
pub async fn fetch(
    app: AppHandle,
    path: String,
    remote: Option<String>,
    prune: bool,
) -> AppResult<()> {
    blocking(move || {
        let mut sink = emitter(app, path.clone(), "fetch");
        remote::fetch(&path, remote.as_deref(), prune, &mut sink)
    })
    .await
}

#[tauri::command]
pub async fn pull(app: AppHandle, path: String, mode: Option<PullMode>) -> AppResult<OpResult> {
    blocking(move || {
        let mut sink = emitter(app, path.clone(), "pull");
        remote::pull(&path, mode, &mut sink)
    })
    .await
}

#[tauri::command]
pub async fn push(
    app: AppHandle,
    path: String,
    branch: Option<String>,
    remote: Option<String>,
    set_upstream: bool,
    force: ForceMode,
) -> AppResult<()> {
    blocking(move || {
        let mut sink = emitter(app, path.clone(), "push");
        remote::push(
            &path,
            branch.as_deref(),
            remote.as_deref(),
            set_upstream,
            force,
            &mut sink,
        )
    })
    .await
}

#[tauri::command]
pub async fn push_tag(
    app: AppHandle,
    path: String,
    name: String,
    remote: Option<String>,
) -> AppResult<()> {
    blocking(move || {
        let mut sink = emitter(app, path.clone(), "push");
        remote::push_tag(&path, &name, remote.as_deref(), &mut sink)
    })
    .await
}

#[tauri::command]
pub async fn push_all_tags(app: AppHandle, path: String, remote: Option<String>) -> AppResult<()> {
    blocking(move || {
        let mut sink = emitter(app, path.clone(), "push");
        remote::push_all_tags(&path, remote.as_deref(), &mut sink)
    })
    .await
}

#[tauri::command]
pub async fn delete_remote_tag(
    app: AppHandle,
    path: String,
    name: String,
    remote: Option<String>,
) -> AppResult<()> {
    blocking(move || {
        let mut sink = emitter(app, path.clone(), "push");
        remote::delete_remote_tag(&path, &name, remote.as_deref(), &mut sink)
    })
    .await
}

#[tauri::command]
pub async fn list_remotes(path: String) -> AppResult<Vec<RemoteInfo>> {
    blocking(move || remote::list_remotes(&path)).await
}

#[tauri::command]
pub async fn add_remote(path: String, name: String, url: String) -> AppResult<()> {
    blocking(move || remote::add_remote(&path, &name, &url)).await
}

#[tauri::command]
pub async fn remove_remote(path: String, name: String) -> AppResult<()> {
    blocking(move || remote::remove_remote(&path, &name)).await
}

#[tauri::command]
pub async fn rename_remote(path: String, old: String, new: String) -> AppResult<()> {
    blocking(move || remote::rename_remote(&path, &old, &new)).await
}

#[tauri::command]
pub async fn set_remote_url(path: String, name: String, url: String) -> AppResult<()> {
    blocking(move || remote::set_remote_url(&path, &name, &url)).await
}
