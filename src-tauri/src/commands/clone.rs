//! Commands for cloning and creating repositories.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use super::blocking;
use crate::error::AppResult;
use crate::git::clone::{self, CloneOptions};
use crate::git::init::{self, InitOptions, TemplateInfo};
use crate::git::remote::{PROGRESS_INTERVAL, Progress, Throttle};

/// Tauri event carrying the progress of a running clone.
pub const CLONE_PROGRESS_EVENT: &str = "clone://progress";

#[derive(Debug, Clone, Serialize)]
struct CloneProgressEvent {
    id: String,
    phase: &'static str,
    percent: u8,
}

/// Cancel flags of the clones in flight, by job id.
#[derive(Clone, Default)]
pub struct CloneJobs(Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>);

impl CloneJobs {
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

    /// Asks the clone `id` to stop; false when it is not running.
    fn cancel(&self, id: &str) -> bool {
        let flag = self.0.lock().ok().and_then(|map| map.get(id).cloned());
        flag.map(|f| f.store(true, Ordering::SeqCst)).is_some()
    }
}

/// Clones a repository and returns the path of the new working directory.
#[tauri::command]
pub async fn clone_repository(
    app: AppHandle,
    jobs: State<'_, CloneJobs>,
    id: String,
    options: CloneOptions,
) -> AppResult<String> {
    let flag = jobs.start(&id);
    let jobs = jobs.inner().clone();
    let job = id.clone();
    let result = blocking(move || {
        let mut throttle = Throttle::new(PROGRESS_INTERVAL);
        let mut sink = |p: Progress| {
            if throttle.allow(Instant::now(), &p) {
                let _ = app.emit(
                    CLONE_PROGRESS_EVENT,
                    CloneProgressEvent {
                        id: job.clone(),
                        phase: p.phase,
                        percent: p.percent,
                    },
                );
            }
        };
        clone::clone_repository(&options, &flag, &mut sink)
    })
    .await;
    jobs.finish(&id);
    result
}

/// Stops the clone `id`; the partial folder is removed by the clone itself.
#[tauri::command]
pub fn cancel_clone(jobs: State<'_, CloneJobs>, id: String) -> bool {
    jobs.cancel(&id)
}

/// Initialises a repository in a folder and returns its working directory.
#[tauri::command]
pub async fn init_repository(options: InitOptions) -> AppResult<String> {
    blocking(move || init::init_repository(&options)).await
}

/// `.gitignore` templates of the "new repository" dialog.
#[tauri::command]
pub fn list_init_templates() -> Vec<TemplateInfo> {
    init::template_infos()
}

/// Initial branch name suggested by the user's git configuration.
#[tauri::command]
pub async fn default_branch_name() -> AppResult<String> {
    blocking(|| Ok(init::default_branch())).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_flags_follow_the_job_lifecycle() {
        let jobs = CloneJobs::default();
        assert!(!jobs.cancel("a"));
        let flag = jobs.start("a");
        assert!(!flag.load(Ordering::SeqCst));
        assert!(jobs.cancel("a"));
        assert!(flag.load(Ordering::SeqCst));
        jobs.finish("a");
        assert!(!jobs.cancel("a"));
    }
}
