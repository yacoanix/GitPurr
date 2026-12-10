//! Commands for the optional AI commit message.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::State;

use super::blocking;
use crate::ai::providers::{self, ProviderStatus};
use crate::ai::{self, GenerateRequest, GeneratedMessage};
use crate::error::AppResult;

/// Cancel flags of the generations in flight, by job id.
#[derive(Clone, Default)]
pub struct AiJobs(Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>);

impl AiJobs {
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

    /// Asks the job `id` to stop; false when it is not running.
    fn cancel(&self, id: &str) -> bool {
        let flag = self.0.lock().ok().and_then(|map| map.get(id).cloned());
        flag.map(|f| f.store(true, Ordering::SeqCst)).is_some()
    }
}

/// Looks for the supported AI tools and local model servers.
#[tauri::command]
pub async fn ai_detect_providers(
    ollama_url: Option<String>,
    lmstudio_url: Option<String>,
) -> AppResult<Vec<ProviderStatus>> {
    blocking(move || {
        Ok(providers::detect_all(
            ollama_url.as_deref(),
            lmstudio_url.as_deref(),
        ))
    })
    .await
}

/// Generates a commit message for the staged changes of `path`.
#[tauri::command]
pub async fn ai_generate_commit_message(
    jobs: State<'_, AiJobs>,
    path: String,
    job_id: String,
    request: GenerateRequest,
) -> AppResult<GeneratedMessage> {
    let flag = jobs.start(&job_id);
    let jobs = jobs.inner().clone();
    let job = job_id.clone();
    let result = blocking(move || ai::generate(&path, &request, &flag)).await;
    jobs.finish(&job);
    result
}

/// Stops a running generation.
#[tauri::command]
pub async fn ai_cancel(jobs: State<'_, AiJobs>, job_id: String) -> AppResult<bool> {
    Ok(jobs.cancel(&job_id))
}
