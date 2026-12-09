//! In-session journal of the history-rewriting operations GitPurr performed, used by
//! undo / redo. Positions are kept in memory only: nothing GitPurr did in a previous
//! session (or that was done outside the app) can be undone from here.
//!
//! An entry records where HEAD (and which branch) was before an operation and where it
//! ended up. Undo is only offered while the repository still sits exactly where the last
//! entry left it, so it can never clobber work done elsewhere.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use git2::Repository;
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::cli::run_git;
use crate::git::ops::{OperationKind, operation_kind};

/// Kind of operation an entry belongs to (the UI turns it into a label).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum JournalKind {
    Commit,
    Amend,
    Reset,
    Merge,
    Pull,
    Rebase,
    CherryPick,
    Revert,
    Rewrite,
}

impl JournalKind {
    /// Commits and amends are undone with `--soft` so their changes stay staged.
    fn soft(self) -> bool {
        matches!(self, JournalKind::Commit | JournalKind::Amend)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    kind: JournalKind,
    /// Branch HEAD pointed at (`None` when detached).
    branch: Option<String>,
    before: String,
    /// `None` while the operation is still in progress (conflicts, edit stop).
    after: Option<String>,
}

#[derive(Debug, Default)]
struct Journal {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
}

/// Longest history kept per repository.
const MAX_ENTRIES: usize = 50;

static JOURNALS: OnceLock<Mutex<HashMap<String, Journal>>> = OnceLock::new();

fn with_journal<T>(path: &str, f: impl FnOnce(&mut Journal) -> T) -> T {
    let mut map = JOURNALS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    f(map.entry(path.to_string()).or_default())
}

/// Where HEAD is: `(branch, sha)`; `None` for an unborn branch.
fn head_position(path: &str) -> Option<(Option<String>, String)> {
    let repo = Repository::open(path).ok()?;
    let head = repo.head().ok()?;
    let branch = head
        .is_branch()
        .then(|| head.shorthand().ok().map(str::to_string))
        .flatten();
    let sha = head.peel_to_commit().ok()?.id().to_string();
    Some((branch, sha))
}

/// Runs `f` and journals the HEAD movement it causes. An operation that stops (conflicts,
/// edit) leaves a pending entry that [`settle`] completes or [`discard_pending`] drops.
pub fn tracked<T>(path: &str, kind: JournalKind, f: impl FnOnce() -> AppResult<T>) -> AppResult<T> {
    let pending = with_journal(path, |j| j.undo.last().is_some_and(|e| e.after.is_none()));
    let running = operation_kind(path).is_ok_and(|k| k != OperationKind::None);
    if pending && !running {
        // The operation was finished outside the app: close its entry first.
        settle(path);
    }
    if pending && running {
        // Finishing an operation that is already in progress (e.g. committing a merge).
        let result = f();
        if result.is_ok() {
            settle(path);
        }
        return result;
    }
    let before = head_position(path);
    let result = f();
    if let Some((branch, before)) = before {
        let in_progress = operation_kind(path).is_ok_and(|k| k != OperationKind::None);
        let after = head_position(path).map(|(_, sha)| sha);
        if in_progress {
            push(path, kind, branch, before, None);
        } else if let Some(after) = after
            && after != before
        {
            push(path, kind, branch, before, Some(after));
        }
    }
    result
}

fn push(
    path: &str,
    kind: JournalKind,
    branch: Option<String>,
    before: String,
    after: Option<String>,
) {
    with_journal(path, |j| {
        j.redo.clear();
        j.undo.push(Entry {
            kind,
            branch,
            before,
            after,
        });
        if j.undo.len() > MAX_ENTRIES {
            j.undo.remove(0);
        }
    });
}

/// Completes the pending entry once its operation has finished (nothing left in progress).
pub fn settle(path: &str) {
    if operation_kind(path).is_ok_and(|k| k != OperationKind::None) {
        return;
    }
    let head = head_position(path).map(|(_, sha)| sha);
    with_journal(path, |j| {
        if let Some(entry) = j.undo.pop_if(|e| e.after.is_none())
            && let Some(after) = head
            && after != entry.before
        {
            j.undo.push(Entry {
                after: Some(after),
                ..entry
            });
        }
    });
    crate::git::rewrite::clear_scratch(path);
}

/// Drops the pending entry of an aborted operation.
pub fn discard_pending(path: &str) {
    with_journal(path, |j| {
        j.undo.pop_if(|e| e.after.is_none());
    });
    crate::git::rewrite::clear_scratch(path);
}

/// What an undo or redo would do, for the toolbar.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntryInfo {
    pub kind: JournalKind,
    pub branch: Option<String>,
    /// Position the step moves HEAD to.
    pub target: String,
    /// The step runs `reset --keep`: uncommitted changes need confirmation.
    pub keep: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UndoInfo {
    pub undo: Option<JournalEntryInfo>,
    pub redo: Option<JournalEntryInfo>,
    /// The working tree has uncommitted changes to tracked files.
    pub dirty: bool,
}

fn is_dirty(path: &str) -> bool {
    let Ok(repo) = Repository::open(path) else {
        return false;
    };
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(false).include_ignored(false);
    repo.statuses(Some(&mut opts))
        .is_ok_and(|s| s.iter().any(|e| e.status() != git2::Status::CURRENT))
}

pub fn get_undo_info(path: &str) -> AppResult<UndoInfo> {
    let here = head_position(path);
    let (undo, redo) = with_journal(path, |j| {
        let undo = j.undo.last().and_then(|e| {
            let after = e.after.as_ref()?;
            let valid = here
                .as_ref()
                .is_some_and(|(b, sha)| *b == e.branch && sha == after);
            valid.then(|| JournalEntryInfo {
                kind: e.kind,
                branch: e.branch.clone(),
                target: e.before.clone(),
                keep: !e.kind.soft(),
            })
        });
        let redo = j.redo.last().and_then(|e| {
            let after = e.after.as_ref()?;
            let valid = here
                .as_ref()
                .is_some_and(|(b, sha)| *b == e.branch && *sha == e.before);
            valid.then(|| JournalEntryInfo {
                kind: e.kind,
                branch: e.branch.clone(),
                target: after.clone(),
                keep: !e.kind.soft(),
            })
        });
        (undo, redo)
    });
    Ok(UndoInfo {
        undo,
        redo,
        dirty: is_dirty(path),
    })
}

fn reset_to(path: &str, target: &str, soft: bool, force: bool) -> AppResult<()> {
    if operation_kind(path)? != OperationKind::None {
        return Err(AppError::Other(
            "finish or abort the operation in progress first".into(),
        ));
    }
    let flag = if force {
        "--hard"
    } else if soft {
        "--soft"
    } else {
        "--keep"
    };
    run_git(path, &["reset", flag, target], None).map_err(|e| match e {
        // `--keep` refuses when local changes collide with the move.
        AppError::Git(m) if !soft && !force => AppError::DirtyWorktree(m),
        other => other,
    })?;
    Ok(())
}

/// Moves the branch back to where it was before the last journaled operation. `force`
/// uses `--hard` (discarding local changes) and must be confirmed by the user first.
pub fn undo_last(path: &str, force: bool) -> AppResult<JournalKindResult> {
    let info = get_undo_info(path)?;
    let Some(step) = info.undo else {
        return Err(AppError::Other("nothing to undo".into()));
    };
    reset_to(path, &step.target, !step.keep, force)?;
    with_journal(path, |j| {
        if let Some(entry) = j.undo.pop() {
            j.redo.push(entry);
        }
    });
    Ok(JournalKindResult { kind: step.kind })
}

/// Re-applies the operation that was just undone.
pub fn redo_last(path: &str, force: bool) -> AppResult<JournalKindResult> {
    let info = get_undo_info(path)?;
    let Some(step) = info.redo else {
        return Err(AppError::Other("nothing to redo".into()));
    };
    reset_to(path, &step.target, !step.keep, force)?;
    with_journal(path, |j| {
        if let Some(entry) = j.redo.pop() {
            j.undo.push(entry);
        }
    });
    Ok(JournalKindResult { kind: step.kind })
}

/// Kind of the step that was undone or redone.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct JournalKindResult {
    pub kind: JournalKind,
}

/// Test helper: forgets everything recorded for `path`.
#[cfg(test)]
pub fn clear(path: &str) {
    with_journal(path, |j| *j = Journal::default());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::commit::commit as app_commit;
    use crate::git::ops::{self, FastForward, ResetMode};
    use crate::git::test_utils::Fixture;

    fn g(fx: &Fixture, args: &[&str]) -> String {
        run_git(fx.path_str(), args, None).unwrap()
    }

    fn cli_commit(fx: &Fixture, file: &str, content: &str, msg: &str) -> String {
        std::fs::write(fx.dir.path().join(file), content).unwrap();
        g(fx, &["add", file]);
        g(fx, &["commit", "-m", msg]);
        head(fx)
    }

    fn head(fx: &Fixture) -> String {
        g(fx, &["rev-parse", "HEAD"]).trim().to_string()
    }

    fn fresh() -> Fixture {
        let fx = Fixture::new();
        cli_commit(&fx, "a.txt", "1\n", "one");
        clear(fx.path_str());
        fx
    }

    fn app_commit_with_file(fx: &Fixture, file: &str, msg: &str) {
        std::fs::write(fx.dir.path().join(file), "x\n").unwrap();
        g(fx, &["add", file]);
        app_commit(fx.path_str(), msg, false).unwrap();
    }

    #[test]
    fn nothing_to_undo_in_a_fresh_session() {
        let fx = fresh();
        cli_commit(&fx, "b.txt", "2\n", "outside the app");
        let info = get_undo_info(fx.path_str()).unwrap();
        assert!(info.undo.is_none() && info.redo.is_none());
        assert!(undo_last(fx.path_str(), false).is_err());
    }

    #[test]
    fn undoing_a_commit_keeps_its_changes_staged() {
        let fx = fresh();
        let before = head(&fx);
        app_commit_with_file(&fx, "b.txt", "two");
        let info = get_undo_info(fx.path_str()).unwrap();
        assert_eq!(info.undo.as_ref().unwrap().kind, JournalKind::Commit);
        assert!(!info.undo.unwrap().keep);
        undo_last(fx.path_str(), false).unwrap();
        assert_eq!(head(&fx), before);
        assert!(g(&fx, &["status", "--porcelain"]).contains("A  b.txt"));
        redo_last(fx.path_str(), false).unwrap();
        assert_eq!(g(&fx, &["log", "-1", "--format=%s"]).trim(), "two");
    }

    #[test]
    fn undoes_an_amend() {
        let fx = fresh();
        let before = head(&fx);
        app_commit(fx.path_str(), "reworded", true).unwrap();
        let info = get_undo_info(fx.path_str()).unwrap();
        assert_eq!(info.undo.unwrap().kind, JournalKind::Amend);
        undo_last(fx.path_str(), false).unwrap();
        assert_eq!(head(&fx), before);
    }

    #[test]
    fn undoes_reset_merge_and_cherry_pick() {
        let fx = fresh();
        let first = head(&fx);
        let second = cli_commit(&fx, "b.txt", "2\n", "two");
        clear(fx.path_str());
        ops::reset(fx.path_str(), &first, ResetMode::Hard).unwrap();
        assert!(!fx.dir.path().join("b.txt").exists());
        undo_last(fx.path_str(), false).unwrap();
        assert_eq!(head(&fx), second);

        g(&fx, &["switch", "-c", "dev", &first]);
        let dev = cli_commit(&fx, "c.txt", "3\n", "dev");
        g(&fx, &["switch", "main"]);
        clear(fx.path_str());
        ops::merge(fx.path_str(), "dev", FastForward::NoFf).unwrap();
        assert_ne!(head(&fx), second);
        undo_last(fx.path_str(), false).unwrap();
        assert_eq!(head(&fx), second);
        assert!(!fx.dir.path().join("c.txt").exists());

        clear(fx.path_str());
        ops::cherry_pick(fx.path_str(), &dev).unwrap();
        undo_last(fx.path_str(), false).unwrap();
        assert_eq!(head(&fx), second);
    }

    /// `main` and `feature` both change `a.txt`; HEAD is on `main`.
    fn conflicting() -> (Fixture, String) {
        let fx = fresh();
        g(&fx, &["switch", "-c", "feature"]);
        cli_commit(&fx, "a.txt", "feature\n", "feature change");
        g(&fx, &["switch", "main"]);
        let main_head = cli_commit(&fx, "a.txt", "main\n", "main change");
        clear(fx.path_str());
        (fx, main_head)
    }

    #[test]
    fn a_stopped_operation_is_journaled_once_it_completes() {
        let (fx, main_head) = conflicting();
        let r = ops::merge(fx.path_str(), "feature", FastForward::Ff).unwrap();
        assert_eq!(r.status, ops::OpStatus::Conflicts);
        assert!(get_undo_info(fx.path_str()).unwrap().undo.is_none());
        std::fs::write(fx.dir.path().join("a.txt"), "resolved\n").unwrap();
        ops::mark_resolved(fx.path_str(), &["a.txt".to_string()]).unwrap();
        ops::continue_operation(fx.path_str()).unwrap();
        let info = get_undo_info(fx.path_str()).unwrap();
        assert_eq!(info.undo.as_ref().unwrap().kind, JournalKind::Merge);
        undo_last(fx.path_str(), false).unwrap();
        assert_eq!(head(&fx), main_head);
    }

    #[test]
    fn aborting_leaves_no_entry() {
        let (fx, _) = conflicting();
        ops::merge(fx.path_str(), "feature", FastForward::Ff).unwrap();
        ops::abort_operation(fx.path_str()).unwrap();
        assert!(get_undo_info(fx.path_str()).unwrap().undo.is_none());
    }

    #[test]
    fn undo_is_unavailable_once_the_branch_moved_elsewhere() {
        let fx = fresh();
        let first = head(&fx);
        app_commit_with_file(&fx, "b.txt", "two");
        assert!(get_undo_info(fx.path_str()).unwrap().undo.is_some());
        cli_commit(&fx, "c.txt", "3\n", "outside the app");
        assert!(get_undo_info(fx.path_str()).unwrap().undo.is_none());
        g(&fx, &["reset", "--hard", &first]);
        assert!(get_undo_info(fx.path_str()).unwrap().undo.is_none());
    }

    #[test]
    fn keep_refuses_to_clobber_local_changes_and_force_discards_them() {
        let fx = fresh();
        let first = head(&fx);
        let second = cli_commit(&fx, "a.txt", "2\n", "two");
        clear(fx.path_str());
        ops::reset(fx.path_str(), &first, ResetMode::Hard).unwrap();
        // Local edit to a file the undo would rewrite.
        std::fs::write(fx.dir.path().join("a.txt"), "local edit\n").unwrap();
        let info = get_undo_info(fx.path_str()).unwrap();
        assert!(info.dirty && info.undo.as_ref().unwrap().keep);
        let err = undo_last(fx.path_str(), false).unwrap_err();
        assert!(matches!(err, AppError::DirtyWorktree(_)), "{err:?}");
        assert_eq!(head(&fx), first);
        undo_last(fx.path_str(), true).unwrap();
        assert_eq!(head(&fx), second);
    }

    #[test]
    fn a_new_operation_clears_redo() {
        let fx = fresh();
        app_commit_with_file(&fx, "b.txt", "two");
        undo_last(fx.path_str(), false).unwrap();
        assert!(get_undo_info(fx.path_str()).unwrap().redo.is_some());
        g(&fx, &["reset", "--hard"]);
        app_commit_with_file(&fx, "c.txt", "three");
        assert!(get_undo_info(fx.path_str()).unwrap().redo.is_none());
    }
}
