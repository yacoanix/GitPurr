//! Linked worktrees: listing (git2) and add / remove / prune (system git CLI).

use std::path::Path;

use git2::{Repository, WorktreeLockStatus};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::cli::run_git;
use crate::git::repo::normalize_path;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeInfo {
    /// Absolute path (forward slashes).
    pub path: String,
    /// Checked-out branch; `None` when HEAD is detached.
    pub branch: Option<String>,
    pub head_sha: Option<String>,
    /// The repository's own working directory (not a linked worktree).
    pub is_main: bool,
    /// The worktree the tab is showing.
    pub is_current: bool,
    pub locked: bool,
    pub lock_reason: Option<String>,
    /// Its directory is gone: `git worktree prune` removes the entry.
    pub prunable: bool,
}

fn head_of(repo: &Repository) -> (Option<String>, Option<String>) {
    let Ok(head) = repo.head() else {
        return (None, None);
    };
    let branch = head
        .is_branch()
        .then(|| head.shorthand().ok().map(str::to_string))
        .flatten();
    let sha = head.peel_to_commit().ok().map(|c| c.id().to_string());
    (branch, sha)
}

/// The main working directory, whichever worktree `repo` was opened from.
fn main_workdir(repo: &Repository) -> Option<std::path::PathBuf> {
    let common = repo.commondir();
    let name = common.file_name()?;
    if name == ".git" {
        common.parent().map(Path::to_path_buf)
    } else {
        None
    }
}

/// Lists the main working directory and every linked worktree.
pub fn list_worktrees(path: &str) -> AppResult<Vec<WorktreeInfo>> {
    let repo = Repository::open(path)?;
    let current = repo
        .workdir()
        .map(normalize_path)
        .unwrap_or_else(|| normalize_path(Path::new(path)));
    let mut out = Vec::new();

    if let Some(dir) = main_workdir(&repo) {
        let main_path = normalize_path(&dir);
        let (branch, head_sha) = Repository::open(&dir)
            .map(|r| head_of(&r))
            .unwrap_or((None, None));
        out.push(WorktreeInfo {
            is_current: main_path == current,
            path: main_path,
            branch,
            head_sha,
            is_main: true,
            locked: false,
            lock_reason: None,
            prunable: false,
        });
    }

    for name in repo.worktrees()?.iter().flatten().flatten() {
        let Ok(wt) = repo.find_worktree(name) else {
            continue;
        };
        let wt_path = normalize_path(wt.path());
        let (locked, lock_reason) = match wt.is_locked() {
            Ok(WorktreeLockStatus::Locked(reason)) => (
                true,
                reason
                    .map(|r| r.trim().to_string())
                    .filter(|r| !r.is_empty()),
            ),
            _ => (false, None),
        };
        let prunable = wt.is_prunable(None).unwrap_or(false);
        let (branch, head_sha) = if prunable {
            (None, None)
        } else {
            Repository::open_from_worktree(&wt)
                .map(|r| head_of(&r))
                .unwrap_or((None, None))
        };
        out.push(WorktreeInfo {
            is_current: wt_path == current,
            path: wt_path,
            branch,
            head_sha,
            is_main: false,
            locked,
            lock_reason,
            prunable,
        });
    }
    out.sort_by(|a, b| b.is_main.cmp(&a.is_main).then_with(|| a.path.cmp(&b.path)));
    Ok(out)
}

/// How the branch of a new worktree is chosen.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorktreeBranch {
    /// Create `name` from `start` (default: HEAD) and check it out there.
    New { name: String, start: Option<String> },
    /// Check out an existing local branch (it must not be checked out elsewhere).
    Existing { name: String },
}

/// Adds a worktree at `dir`.
pub fn add_worktree(path: &str, dir: &str, branch: &WorktreeBranch) -> AppResult<()> {
    if dir.trim().is_empty() || dir.starts_with('-') {
        return Err(AppError::Other("the worktree path is not valid".into()));
    }
    match branch {
        WorktreeBranch::New { name, start } => {
            let mut args = vec!["worktree", "add", "-b", name.as_str(), "--", dir];
            if let Some(s) = start.as_deref().filter(|s| !s.is_empty()) {
                args.push(s);
            }
            run_git(path, &args, None).map(|_| ())
        }
        WorktreeBranch::Existing { name } => {
            run_git(path, &["worktree", "add", "--", dir, name], None).map(|_| ())
        }
    }
}

/// Removes the linked worktree at `worktree`; `force` also drops one with local changes or
/// a lock.
pub fn remove_worktree(path: &str, worktree: &str, force: bool) -> AppResult<()> {
    let key = path_key(worktree);
    let Some(known) = list_worktrees(path)?
        .into_iter()
        .find(|w| !w.is_main && path_key(&w.path) == key)
    else {
        return Err(AppError::Other(format!(
            "not a linked worktree: {worktree}"
        )));
    };
    let worktree = known.path.as_str();
    let mut args = vec!["worktree", "remove"];
    if force {
        // Twice: a locked worktree needs a second --force.
        args.extend(["--force", "--force"]);
    }
    args.extend(["--", worktree]);
    run_git(path, &args, None).map(|_| ())
}

/// A comparable form of a path: resolved through the filesystem when it exists (which
/// expands Windows 8.3 short names such as `RUNNER~1`), with forward slashes, and
/// case-folded on Windows.
fn path_key(p: &str) -> String {
    let resolved = std::fs::canonicalize(p)
        .map(|c| {
            let s = c.to_string_lossy().into_owned();
            s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
        })
        .unwrap_or_else(|_| p.to_string());
    let n = normalize_path(Path::new(&resolved));
    if cfg!(windows) { n.to_lowercase() } else { n }
}

/// Forgets worktrees whose directory no longer exists.
pub fn prune_worktrees(path: &str) -> AppResult<()> {
    run_git(path, &["worktree", "prune"], None).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;

    fn setup() -> (Fixture, tempfile::TempDir) {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "one");
        (fx, tempfile::tempdir().unwrap())
    }

    fn dir_in(tmp: &tempfile::TempDir, name: &str) -> String {
        tmp.path().join(name).to_str().unwrap().to_string()
    }

    #[test]
    fn lists_only_the_main_worktree_at_first() {
        let (fx, _tmp) = setup();
        let list = list_worktrees(fx.path_str()).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].is_main && list[0].is_current);
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert!(list[0].head_sha.is_some());
    }

    #[test]
    fn adds_a_worktree_with_a_new_branch() {
        let (fx, tmp) = setup();
        let dir = dir_in(&tmp, "wt-new");
        let branch = WorktreeBranch::New {
            name: "feature".into(),
            start: None,
        };
        add_worktree(fx.path_str(), &dir, &branch).unwrap();
        assert!(Path::new(&dir).join("a.txt").exists());
        let list = list_worktrees(fx.path_str()).unwrap();
        assert_eq!(list.len(), 2);
        let wt = list.iter().find(|w| !w.is_main).unwrap();
        assert_eq!(wt.branch.as_deref(), Some("feature"));
        assert_eq!(path_key(&wt.path), path_key(&dir));
        assert!(!wt.locked && !wt.prunable && !wt.is_current);
    }

    #[test]
    fn adds_a_worktree_for_an_existing_branch() {
        let (fx, tmp) = setup();
        run_git(fx.path_str(), &["branch", "topic"], None).unwrap();
        let dir = dir_in(&tmp, "wt-topic");
        add_worktree(
            fx.path_str(),
            &dir,
            &WorktreeBranch::Existing {
                name: "topic".into(),
            },
        )
        .unwrap();
        let list = list_worktrees(fx.path_str()).unwrap();
        assert_eq!(
            list.iter().find(|w| !w.is_main).unwrap().branch.as_deref(),
            Some("topic")
        );
        // The branch is taken now.
        let err = add_worktree(
            fx.path_str(),
            &dir_in(&tmp, "again"),
            &WorktreeBranch::Existing {
                name: "topic".into(),
            },
        );
        assert!(err.is_err());
    }

    #[test]
    fn linked_worktree_lists_the_same_set_and_marks_itself_current() {
        let (fx, tmp) = setup();
        let dir = dir_in(&tmp, "wt");
        let branch = WorktreeBranch::New {
            name: "feature".into(),
            start: None,
        };
        add_worktree(fx.path_str(), &dir, &branch).unwrap();
        let list = list_worktrees(&dir).unwrap();
        assert_eq!(list.len(), 2);
        assert!(
            list.iter()
                .find(|w| w.is_main)
                .is_some_and(|w| !w.is_current)
        );
        assert!(list.iter().find(|w| !w.is_main).unwrap().is_current);
    }

    #[test]
    fn removes_a_worktree_and_refuses_dirty_ones_without_force() {
        let (fx, tmp) = setup();
        let dir = dir_in(&tmp, "wt");
        let branch = WorktreeBranch::New {
            name: "feature".into(),
            start: None,
        };
        add_worktree(fx.path_str(), &dir, &branch).unwrap();
        std::fs::write(Path::new(&dir).join("a.txt"), "dirty\n").unwrap();
        assert!(remove_worktree(fx.path_str(), &dir, false).is_err());
        assert!(Path::new(&dir).exists());
        remove_worktree(fx.path_str(), &dir, true).unwrap();
        assert!(!Path::new(&dir).exists());
        assert_eq!(list_worktrees(fx.path_str()).unwrap().len(), 1);
    }

    #[test]
    fn cannot_remove_the_main_worktree_or_strangers() {
        let (fx, tmp) = setup();
        assert!(remove_worktree(fx.path_str(), fx.path_str(), true).is_err());
        assert!(remove_worktree(fx.path_str(), &dir_in(&tmp, "nope"), false).is_err());
    }

    #[test]
    fn reports_locked_and_prunes_missing_worktrees() {
        let (fx, tmp) = setup();
        let dir = dir_in(&tmp, "wt");
        let branch = WorktreeBranch::New {
            name: "feature".into(),
            start: None,
        };
        add_worktree(fx.path_str(), &dir, &branch).unwrap();
        run_git(
            fx.path_str(),
            &["worktree", "lock", "--reason", "usb drive", &dir],
            None,
        )
        .unwrap();
        let wt = list_worktrees(fx.path_str())
            .unwrap()
            .into_iter()
            .find(|w| !w.is_main)
            .unwrap();
        assert!(wt.locked);
        assert_eq!(wt.lock_reason.as_deref(), Some("usb drive"));
        run_git(fx.path_str(), &["worktree", "unlock", &dir], None).unwrap();

        // The directory disappears behind git's back.
        std::fs::remove_dir_all(&dir).unwrap();
        let wt = list_worktrees(fx.path_str())
            .unwrap()
            .into_iter()
            .find(|w| !w.is_main)
            .unwrap();
        assert!(wt.prunable);
        prune_worktrees(fx.path_str()).unwrap();
        assert_eq!(list_worktrees(fx.path_str()).unwrap().len(), 1);
    }
}
