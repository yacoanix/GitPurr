//! File watcher: one recursive watcher per open repository, debounced and classified.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use git2::Repository;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};

/// Quiet period after the last event before a batch is emitted.
pub const DEBOUNCE: Duration = Duration::from_millis(300);
/// A batch is flushed after this long even if events keep arriving.
pub const MAX_WAIT: Duration = Duration::from_millis(1500);
/// Above this many distinct paths the ignore check is skipped for the batch.
const MAX_IGNORE_CHECKS: usize = 400;
/// Name of the Tauri event emitted on changes.
pub const EVENT: &str = "repo://changed";

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Workdir,
    Index,
    Refs,
    Head,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ChangeEvent {
    pub path: String,
    pub kind: ChangeKind,
}

/// Directories whose contents never matter to the status.
const IGNORED_DIRS: [&str; 2] = ["node_modules", "target"];

/// Classifies a path relative to the working tree; `None` means "ignore it".
pub fn classify(rel: &str) -> Option<ChangeKind> {
    let rel = rel.trim_start_matches('/');
    if rel.is_empty() || rel.ends_with(".lock") {
        return None;
    }
    if let Some(inside) = rel.strip_prefix(".git/") {
        return match inside {
            "index" => Some(ChangeKind::Index),
            "HEAD" | "MERGE_HEAD" | "CHERRY_PICK_HEAD" | "REVERT_HEAD" => Some(ChangeKind::Head),
            _ if inside.starts_with("rebase-merge/") || inside.starts_with("rebase-apply/") => {
                Some(ChangeKind::Head)
            }
            "packed-refs" => Some(ChangeKind::Refs),
            _ if inside.starts_with("refs/") => Some(ChangeKind::Refs),
            _ => None,
        };
    }
    if rel == ".git" {
        return None;
    }
    if rel.split('/').any(|part| IGNORED_DIRS.contains(&part)) {
        return None;
    }
    Some(ChangeKind::Workdir)
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    Some(rel.to_string_lossy().replace('\\', "/"))
}

fn interesting(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) | EventKind::Any
    )
}

/// Collects the kinds of one burst. `workdir` paths are checked against gitignore.
fn flush_kinds(
    root: &Path,
    repo: Option<&Repository>,
    paths: &BTreeSet<PathBuf>,
) -> BTreeSet<ChangeKind> {
    let mut kinds = BTreeSet::new();
    let check_ignore = paths.len() <= MAX_IGNORE_CHECKS;
    for path in paths {
        let Some(rel) = relative(root, path) else {
            continue;
        };
        let Some(kind) = classify(&rel) else {
            continue;
        };
        if kind == ChangeKind::Workdir
            && check_ignore
            && let Some(repo) = repo
            && repo.is_path_ignored(&rel).unwrap_or(false)
        {
            continue;
        }
        kinds.insert(kind);
    }
    kinds
}

/// A running watcher; dropping it stops watching and ends its thread.
pub struct RepoWatcher {
    _watcher: RecommendedWatcher,
}

/// Starts watching `root` and calls `emit` with each debounced batch of kinds.
pub fn start(
    root: &Path,
    emit: impl Fn(BTreeSet<ChangeKind>) + Send + 'static,
) -> AppResult<RepoWatcher> {
    let root = root.to_path_buf();
    let (tx, rx) = mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res
            && interesting(&event.kind)
        {
            for p in event.paths {
                let _ = tx.send(p);
            }
        }
    })
    .map_err(|e| AppError::Other(format!("cannot watch repository: {e}")))?;
    watcher
        .watch(&root, RecursiveMode::Recursive)
        .map_err(|e| AppError::Other(format!("cannot watch repository: {e}")))?;

    std::thread::spawn(move || {
        let repo = Repository::open(&root).ok();
        // Canonical root so event paths (which may be canonical) strip cleanly.
        let canon = root.canonicalize().unwrap_or_else(|_| root.clone());
        loop {
            let Ok(first) = rx.recv() else { return };
            let mut paths = BTreeSet::from([first]);
            let started = Instant::now();
            let mut closed = false;
            loop {
                let wait = DEBOUNCE.min(MAX_WAIT.saturating_sub(started.elapsed()));
                if wait.is_zero() {
                    break;
                }
                match rx.recv_timeout(wait) {
                    Ok(p) => {
                        paths.insert(p);
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => {
                        closed = true;
                        break;
                    }
                }
            }
            if closed {
                return;
            }
            let mut kinds = flush_kinds(&canon, repo.as_ref(), &paths);
            if kinds.is_empty() {
                kinds = flush_kinds(&root, repo.as_ref(), &paths);
            }
            if !kinds.is_empty() {
                emit(kinds);
            }
        }
    });
    Ok(RepoWatcher { _watcher: watcher })
}

/// Tauri state holding the watchers of the open repositories.
#[derive(Default)]
pub struct Watchers(Mutex<HashMap<String, RepoWatcher>>);

impl Watchers {
    /// Starts watching `path` (no-op when already watched). Events carry `key` as their path.
    pub fn watch(&self, app: AppHandle, key: String, root: &Path) -> AppResult<()> {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if map.contains_key(&key) {
            return Ok(());
        }
        let event_key = key.clone();
        let watcher = start(root, move |kinds| {
            for kind in kinds {
                let _ = app.emit(
                    EVENT,
                    ChangeEvent {
                        path: event_key.clone(),
                        kind,
                    },
                );
            }
        })?;
        map.insert(key, watcher);
        Ok(())
    }

    pub fn unwatch(&self, key: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;
    use std::sync::mpsc::channel;

    #[test]
    fn classifies_paths() {
        assert_eq!(classify("src/main.rs"), Some(ChangeKind::Workdir));
        assert_eq!(classify(".git/index"), Some(ChangeKind::Index));
        assert_eq!(classify(".git/HEAD"), Some(ChangeKind::Head));
        assert_eq!(classify(".git/MERGE_HEAD"), Some(ChangeKind::Head));
        assert_eq!(classify(".git/rebase-merge/done"), Some(ChangeKind::Head));
        assert_eq!(classify(".git/refs/heads/main"), Some(ChangeKind::Refs));
        assert_eq!(classify(".git/packed-refs"), Some(ChangeKind::Refs));
        assert_eq!(classify(".git/objects/ab/cdef"), None);
        assert_eq!(classify(".git/index.lock"), None);
        assert_eq!(classify(".git/FETCH_HEAD"), None);
        assert_eq!(classify("node_modules/x/y.js"), None);
        assert_eq!(classify("a/target/debug/b"), None);
        assert_eq!(classify(".gitignore"), Some(ChangeKind::Workdir));
        assert_eq!(classify(""), None);
    }

    #[test]
    fn skips_gitignored_workdir_paths() {
        let fx = Fixture::new();
        fx.commit(".gitignore", "*.log\n", "ignore");
        let root = fx.dir.path().canonicalize().unwrap();
        let repo = Repository::open(&root).unwrap();
        let paths = BTreeSet::from([root.join("debug.log")]);
        assert!(flush_kinds(&root, Some(&repo), &paths).is_empty());
        let paths = BTreeSet::from([root.join("debug.log"), root.join("src.txt")]);
        assert_eq!(
            flush_kinds(&root, Some(&repo), &paths),
            BTreeSet::from([ChangeKind::Workdir])
        );
    }

    #[test]
    fn emits_debounced_events_for_real_changes() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        let (tx, rx) = channel();
        let _watcher = start(fx.dir.path(), move |kinds| {
            let _ = tx.send(kinds);
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(200));
        for i in 0..5 {
            std::fs::write(fx.dir.path().join("a.txt"), format!("{i}\n")).unwrap();
        }
        let kinds = rx.recv_timeout(Duration::from_secs(10)).expect("event");
        assert!(kinds.contains(&ChangeKind::Workdir));
        // The burst was coalesced into a single batch.
        assert!(rx.recv_timeout(Duration::from_millis(600)).is_err());
    }
}
