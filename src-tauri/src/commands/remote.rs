//! Commands for fetch, pull, push and remote management.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use super::blocking;
use crate::error::AppResult;
use crate::git::ops::OpResult;
use crate::git::remote::{
    self, ForceMode, PROGRESS_INTERVAL, Progress, PullMode, RemoteInfo, Throttle, with_cancel,
};

/// Tauri event carrying the progress of a network command.
pub const PROGRESS_EVENT: &str = "op://progress";

/// Cancel flags of the network operations in flight, by the id the frontend chose.
#[derive(Clone, Default)]
pub struct NetJobs(Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>);

impl NetJobs {
    fn start(&self, id: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut map) = self.0.lock() {
            map.insert(id.to_string(), flag.clone());
        }
        flag
    }

    fn finish(&self, id: &str) {
        if let Ok(mut map) = self.0.lock() {
            map.remove(id);
        }
    }

    /// Asks the operation `id` to stop; false when it is not running.
    fn cancel(&self, id: &str) -> bool {
        let flag = self.0.lock().ok().and_then(|map| map.get(id).cloned());
        flag.map(|f| f.store(true, Ordering::SeqCst)).is_some()
    }

    /// Runs `f` on a blocking thread. With a `job_id` the operation can be cancelled.
    async fn run<T: Send + 'static>(
        &self,
        job_id: Option<String>,
        f: impl FnOnce() -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let flag = job_id.as_deref().map(|id| self.start(id));
        let result = blocking(move || with_cancel(flag, f)).await;
        if let Some(id) = job_id {
            self.finish(&id);
        }
        result
    }
}

/// Stops the running fetch, pull or push registered under `id`; false when it is not running.
#[tauri::command]
pub fn cancel_operation(jobs: State<'_, NetJobs>, id: String) -> bool {
    jobs.cancel(&id)
}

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
    jobs: State<'_, NetJobs>,
    path: String,
    remote: Option<String>,
    prune: bool,
    job_id: Option<String>,
) -> AppResult<()> {
    jobs.run(job_id, move || {
        let mut sink = emitter(app, path.clone(), "fetch");
        let result = remote::fetch(&path, remote.as_deref(), prune, &mut sink);
        if result.is_ok() {
            crate::git::graph::refresh_commit_graph(&path);
        }
        result
    })
    .await
}

#[tauri::command]
pub async fn pull(
    app: AppHandle,
    jobs: State<'_, NetJobs>,
    path: String,
    mode: Option<PullMode>,
    autostash: bool,
    job_id: Option<String>,
) -> AppResult<OpResult> {
    jobs.run(job_id, move || {
        let mut sink = emitter(app, path.clone(), "pull");
        let result = remote::pull(&path, mode, autostash, &mut sink);
        if result.is_ok() {
            crate::git::graph::refresh_commit_graph(&path);
        }
        result
    })
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn push(
    app: AppHandle,
    jobs: State<'_, NetJobs>,
    path: String,
    branch: Option<String>,
    remote: Option<String>,
    set_upstream: bool,
    force: ForceMode,
    job_id: Option<String>,
) -> AppResult<()> {
    jobs.run(job_id, move || {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_flags_follow_the_job_lifecycle() {
        let jobs = NetJobs::default();
        assert!(!jobs.cancel("a"));
        let flag = jobs.start("a");
        assert!(!flag.load(Ordering::SeqCst));
        assert!(!jobs.cancel("b"));
        assert!(jobs.cancel("a"));
        assert!(flag.load(Ordering::SeqCst));
        jobs.finish("a");
        assert!(!jobs.cancel("a"));
    }

    #[test]
    fn run_registers_the_job_only_while_it_runs() {
        let jobs = NetJobs::default();
        let seen = tauri::async_runtime::block_on(jobs.run(Some("x".into()), || Ok(1)));
        assert_eq!(seen.unwrap(), 1);
        assert!(!jobs.cancel("x"));
    }
}
