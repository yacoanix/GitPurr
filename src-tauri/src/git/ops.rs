//! Branch, tag, commit, merge and rebase operations plus conflict handling.
//! Every write goes through the system git CLI.

use std::path::Path;

use git2::{BranchType, Oid, Repository};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::cli::{run_git, run_git_env, run_git_paths};
use crate::git::graph::lossy;
use crate::git::journal::{self, JournalKind};
use crate::git::status::conflicted_paths;

/// Never open an editor: the app has no terminal.
pub(crate) const NO_EDITOR: [(&str, &str); 2] =
    [("GIT_EDITOR", "true"), ("GIT_SEQUENCE_EDITOR", "true")];

/// Outcome of an operation that may stop on conflicts.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OpStatus {
    Ok,
    Conflicts,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct OpResult {
    pub status: OpStatus,
}

impl OpResult {
    pub(crate) const OK: OpResult = OpResult {
        status: OpStatus::Ok,
    };
    pub(crate) const CONFLICTS: OpResult = OpResult {
        status: OpStatus::Conflicts,
    };
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OperationKind {
    None,
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OperationState {
    pub kind: OperationKind,
    pub conflicted_files: Vec<String>,
    /// Current branch (the one being merged into or rebased); `None` when unknown.
    pub head: Option<String>,
    /// The other side: merged ref, rebase target or picked/reverted commit.
    pub onto: Option<String>,
}

/// How `git reset` treats the index and working tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FastForward {
    Ff,
    NoFf,
    FfOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Ours,
    Theirs,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConflictVersions {
    /// Common ancestor; `None` when the file did not exist there.
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    /// Working file including conflict markers.
    pub merged: String,
    pub is_binary: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NameCheck {
    pub valid: bool,
    /// A ref with that name already exists.
    pub exists: bool,
    pub error: Option<String>,
}

/// Maps well-known git failures to dedicated error kinds.
pub(crate) fn friendly(err: AppError) -> AppError {
    let AppError::Git(msg) = err else {
        return err;
    };
    let lower = msg.to_lowercase();
    if lower.contains("would be overwritten")
        || lower.contains("please commit your changes or stash them")
        || lower.contains("you have unstaged changes")
        || lower.contains("your index contains uncommitted changes")
        || lower.contains("cannot rebase:")
        || lower.contains("cannot pull with rebase")
    {
        AppError::DirtyWorktree(msg)
    } else if lower.contains("not fully merged") {
        AppError::NotFullyMerged(msg)
    } else {
        AppError::Git(msg)
    }
}

pub(crate) fn git(path: &str, args: &[&str]) -> AppResult<()> {
    run_git_env(path, args, None, &NO_EDITOR)
        .map(|_| ())
        .map_err(friendly)
}

/// Runs an operation that may stop with conflicts. A failure that leaves a new
/// merge/rebase/cherry-pick/revert in progress is reported as `Conflicts`.
fn git_sequencer(path: &str, args: &[&str]) -> AppResult<OpResult> {
    git_sequencer_env(path, args, &NO_EDITOR)
}

/// [`git_sequencer`] with a custom environment (e.g. a scripted sequence editor).
pub(crate) fn git_sequencer_env(
    path: &str,
    args: &[&str],
    env: &[(&str, &str)],
) -> AppResult<OpResult> {
    let was_idle = operation_kind(path)? == OperationKind::None;
    match run_git_env(path, args, None, env) {
        Ok(_) => Ok(OpResult::OK),
        Err(e) => {
            if was_idle && operation_kind(path)? != OperationKind::None {
                Ok(OpResult::CONFLICTS)
            } else {
                Err(friendly(e))
            }
        }
    }
}

// ---------------------------------------------------------------- branches

pub fn checkout_branch(path: &str, name: &str) -> AppResult<()> {
    git(path, &["switch", name])
}

/// Local branch whose upstream is `remote_ref`, if any (preferring one named like the remote).
fn tracking_branch(repo: &Repository, remote_ref: &str, preferred: &str) -> Option<String> {
    let mut found: Vec<String> = Vec::new();
    for entry in repo.branches(Some(BranchType::Local)).ok()? {
        let Ok((branch, _)) = entry else { continue };
        let Ok(Some(name)) = branch.name().map(|n| n.map(str::to_string)) else {
            continue;
        };
        let upstream = branch
            .upstream()
            .ok()
            .and_then(|u| u.name().ok().flatten().map(str::to_string));
        if upstream.as_deref() == Some(remote_ref) {
            found.push(name);
        }
    }
    found
        .iter()
        .find(|n| n.as_str() == preferred)
        .or(found.first())
        .cloned()
}

/// Switches to the local branch tracking `remote_ref` (`origin/feature`): an existing one that
/// tracks it, else one with the same name, else a new tracking branch.
pub fn checkout_remote_branch(path: &str, remote_ref: &str) -> AppResult<()> {
    let repo = Repository::open(path)?;
    let (_, name) = remote_ref
        .split_once('/')
        .ok_or_else(|| AppError::Other(format!("not a remote branch: {remote_ref}")))?;
    let existing = tracking_branch(&repo, remote_ref, name).or_else(|| {
        repo.find_branch(name, BranchType::Local)
            .is_ok()
            .then(|| name.to_string())
    });
    drop(repo);
    match existing {
        Some(local) => checkout_branch(path, &local),
        None => git(path, &["switch", "--track", remote_ref]),
    }
}

/// Detaches HEAD at `sha`.
pub fn checkout_commit(path: &str, sha: &str) -> AppResult<()> {
    git(path, &["switch", "--detach", sha])
}

pub fn create_branch(path: &str, name: &str, start_point: &str, checkout: bool) -> AppResult<()> {
    if checkout {
        git(path, &["switch", "-c", name, start_point])
    } else {
        git(path, &["branch", name, start_point])
    }
}

pub fn rename_branch(path: &str, old: &str, new: &str) -> AppResult<()> {
    git(path, &["branch", "-m", old, new])
}

/// Deletes a local branch. Unmerged branches fail with `NotFullyMerged` unless `force`.
pub fn delete_branch(path: &str, name: &str, force: bool) -> AppResult<()> {
    let repo = Repository::open(path)?;
    if repo
        .find_branch(name, BranchType::Local)
        .is_ok_and(|b| b.is_head())
    {
        return Err(AppError::Other(format!(
            "cannot delete the checked-out branch '{name}'"
        )));
    }
    drop(repo);
    git(path, &["branch", if force { "-D" } else { "-d" }, name])
}

/// `git push <remote> --delete <name>`; network, may fail.
pub fn delete_remote_branch(path: &str, remote: &str, name: &str) -> AppResult<()> {
    git(path, &["push", remote, "--delete", name])
}

pub fn set_upstream(path: &str, branch: &str, upstream: &str) -> AppResult<()> {
    let flag = format!("--set-upstream-to={upstream}");
    git(path, &["branch", &flag, branch])
}

// -------------------------------------------------------------------- tags

/// Creates a tag at `sha`; annotated when `message` is non-empty.
pub fn create_tag(path: &str, name: &str, sha: &str, message: Option<&str>) -> AppResult<()> {
    match message.map(str::trim).filter(|m| !m.is_empty()) {
        Some(m) => git(path, &["tag", "-a", name, "-m", m, sha]),
        None => git(path, &["tag", name, sha]),
    }
}

pub fn delete_tag(path: &str, name: &str) -> AppResult<()> {
    git(path, &["tag", "-d", name])
}

// ------------------------------------------------------------- commit ops

fn is_merge_commit(path: &str, sha: &str) -> AppResult<bool> {
    let repo = Repository::open(path)?;
    let oid = repo.revparse_single(sha)?.peel_to_commit()?.id();
    Ok(repo.find_commit(oid)?.parent_count() > 1)
}

pub fn cherry_pick(path: &str, sha: &str) -> AppResult<OpResult> {
    let merge = is_merge_commit(path, sha)?;
    journal::tracked(path, JournalKind::CherryPick, || {
        if merge {
            git_sequencer(path, &["cherry-pick", "-m", "1", sha])
        } else {
            git_sequencer(path, &["cherry-pick", sha])
        }
    })
}

pub fn revert(path: &str, sha: &str) -> AppResult<OpResult> {
    let merge = is_merge_commit(path, sha)?;
    journal::tracked(path, JournalKind::Revert, || {
        if merge {
            git_sequencer(path, &["revert", "--no-edit", "-m", "1", sha])
        } else {
            git_sequencer(path, &["revert", "--no-edit", sha])
        }
    })
}

pub fn reset(path: &str, sha: &str, mode: ResetMode) -> AppResult<()> {
    let flag = match mode {
        ResetMode::Soft => "--soft",
        ResetMode::Mixed => "--mixed",
        ResetMode::Hard => "--hard",
    };
    journal::tracked(path, JournalKind::Reset, || {
        git(path, &["reset", flag, sha])
    })
}

// ------------------------------------------------------- merge and rebase

/// Merges `target` into the current branch.
pub fn merge(path: &str, target: &str, ff: FastForward) -> AppResult<OpResult> {
    let flag = match ff {
        FastForward::Ff => "--ff",
        FastForward::NoFf => "--no-ff",
        FastForward::FfOnly => "--ff-only",
    };
    journal::tracked(path, JournalKind::Merge, || {
        git_sequencer(path, &["merge", "--no-edit", flag, target])
    })
}

/// Rebases the current branch onto `onto` (non-interactive).
pub fn rebase(path: &str, onto: &str) -> AppResult<OpResult> {
    journal::tracked(path, JournalKind::Rebase, || {
        git_sequencer(path, &["rebase", onto])
    })
}

// -------------------------------------------------------- sequencer state

fn operation_kind_in(git_dir: &Path) -> OperationKind {
    if git_dir.join("rebase-merge").is_dir() || git_dir.join("rebase-apply").is_dir() {
        OperationKind::Rebase
    } else if git_dir.join("MERGE_HEAD").is_file() {
        OperationKind::Merge
    } else if git_dir.join("CHERRY_PICK_HEAD").is_file() {
        OperationKind::CherryPick
    } else if git_dir.join("REVERT_HEAD").is_file() {
        OperationKind::Revert
    } else {
        OperationKind::None
    }
}

pub(crate) fn operation_kind(path: &str) -> AppResult<OperationKind> {
    let repo = Repository::open(path)?;
    Ok(operation_kind_in(repo.path()))
}

/// Friendly name of a commit: a local branch, else a remote branch, else the short sha.
fn describe_oid(repo: &Repository, oid: Oid) -> String {
    for kind in [BranchType::Local, BranchType::Remote] {
        if let Ok(branches) = repo.branches(Some(kind)) {
            for (branch, _) in branches.flatten() {
                if branch.get().target() == Some(oid)
                    && let Ok(Some(name)) = branch.name()
                {
                    return name.to_string();
                }
            }
        }
    }
    oid.to_string().chars().take(7).collect()
}

fn read_trimmed(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// `'x'` quoted name of a "Merge branch 'x'" message.
fn merged_name_from_message(message: &str) -> Option<String> {
    let first = message.lines().next()?;
    let start = first.find('\'')? + 1;
    let len = first[start..].find('\'')?;
    Some(first[start..start + len].to_string())
}

fn current_branch(repo: &Repository) -> Option<String> {
    let head = repo.head().ok()?;
    if head.is_branch() {
        head.shorthand().ok().map(str::to_string)
    } else {
        None
    }
}

/// Detects an in-progress merge, rebase, cherry-pick or revert with its conflicted files.
pub fn get_operation_state(path: &str) -> AppResult<OperationState> {
    let repo = Repository::open(path)?;
    let git_dir = repo.path().to_path_buf();
    let kind = operation_kind_in(&git_dir);
    let conflicted_files: Vec<String> = conflicted_paths(&repo)?.into_iter().collect();
    let oid_of = |file: &str| {
        read_trimmed(&git_dir.join(file)).and_then(|s| Oid::from_str(s.lines().next()?).ok())
    };
    let (head, onto) = match kind {
        OperationKind::None => (None, None),
        OperationKind::Merge => {
            let from_msg =
                read_trimmed(&git_dir.join("MERGE_MSG")).and_then(|m| merged_name_from_message(&m));
            let onto = from_msg.or_else(|| oid_of("MERGE_HEAD").map(|o| describe_oid(&repo, o)));
            (current_branch(&repo), onto)
        }
        OperationKind::CherryPick => (
            current_branch(&repo),
            oid_of("CHERRY_PICK_HEAD").map(|o| describe_oid(&repo, o)),
        ),
        OperationKind::Revert => (
            current_branch(&repo),
            oid_of("REVERT_HEAD").map(|o| describe_oid(&repo, o)),
        ),
        OperationKind::Rebase => {
            let dir = ["rebase-merge", "rebase-apply"]
                .into_iter()
                .map(|d| git_dir.join(d))
                .find(|d| d.is_dir());
            let head = dir
                .as_ref()
                .and_then(|d| read_trimmed(&d.join("head-name")))
                .map(|n| n.strip_prefix("refs/heads/").unwrap_or(&n).to_string());
            let onto = dir
                .as_ref()
                .and_then(|d| read_trimmed(&d.join("onto")))
                .and_then(|s| Oid::from_str(&s).ok())
                .map(|o| describe_oid(&repo, o));
            (head, onto)
        }
    };
    Ok(OperationState {
        kind,
        conflicted_files,
        head,
        onto,
    })
}

fn sequencer_command(kind: OperationKind) -> AppResult<&'static str> {
    match kind {
        OperationKind::Merge => Ok("merge"),
        OperationKind::Rebase => Ok("rebase"),
        OperationKind::CherryPick => Ok("cherry-pick"),
        OperationKind::Revert => Ok("revert"),
        OperationKind::None => Err(AppError::Other("no operation in progress".into())),
    }
}

/// Continues the operation in progress; may stop again on new conflicts.
pub fn continue_operation(path: &str) -> AppResult<OpResult> {
    let cmd = sequencer_command(operation_kind(path)?)?;
    match run_git_env(path, &[cmd, "--continue"], None, &NO_EDITOR) {
        Ok(_) => {
            journal::settle(path);
            Ok(OpResult::OK)
        }
        Err(e) => {
            let state = get_operation_state(path)?;
            if state.kind != OperationKind::None && !state.conflicted_files.is_empty() {
                Ok(OpResult::CONFLICTS)
            } else {
                Err(friendly(e))
            }
        }
    }
}

pub fn abort_operation(path: &str) -> AppResult<()> {
    let cmd = sequencer_command(operation_kind(path)?)?;
    git(path, &[cmd, "--abort"])?;
    journal::discard_pending(path);
    Ok(())
}

/// Skips the current step (rebase, cherry-pick sequence or revert sequence).
pub fn skip_operation(path: &str) -> AppResult<OpResult> {
    let kind = operation_kind(path)?;
    if kind == OperationKind::Merge {
        return Err(AppError::Other("a merge cannot be skipped".into()));
    }
    let cmd = sequencer_command(kind)?;
    match run_git_env(path, &[cmd, "--skip"], None, &NO_EDITOR) {
        Ok(_) => {
            journal::settle(path);
            Ok(OpResult::OK)
        }
        Err(e) => {
            let state = get_operation_state(path)?;
            if state.kind != OperationKind::None && !state.conflicted_files.is_empty() {
                Ok(OpResult::CONFLICTS)
            } else {
                Err(friendly(e))
            }
        }
    }
}

// --------------------------------------------------------------- conflicts

/// Stages the files, marking their conflicts as resolved (also when they were deleted).
pub fn mark_resolved(path: &str, paths: &[String]) -> AppResult<()> {
    run_git_paths(path, &["add", "-A"], paths).map(|_| ())
}

/// Takes one side of a conflicted file and stages it. When that side deleted the file, the
/// file is removed.
pub fn resolve_with(path: &str, file: &str, side: Side) -> AppResult<()> {
    let repo = Repository::open(path)?;
    let conflict = repo
        .index()?
        .conflicts()?
        .filter_map(Result::ok)
        .find(|c| {
            c.our
                .as_ref()
                .or(c.their.as_ref())
                .or(c.ancestor.as_ref())
                .is_some_and(|e| lossy(&e.path) == file)
        })
        .ok_or_else(|| AppError::Other(format!("'{file}' has no conflict")))?;
    let present = match side {
        Side::Ours => conflict.our.is_some(),
        Side::Theirs => conflict.their.is_some(),
    };
    drop(repo);
    let paths = [file.to_string()];
    if present {
        let flag = match side {
            Side::Ours => "--ours",
            Side::Theirs => "--theirs",
        };
        run_git_paths(path, &["checkout", flag], &paths)?;
        run_git_paths(path, &["add"], &paths)?;
    } else {
        run_git_paths(path, &["rm", "-f", "--quiet"], &paths)?;
    }
    Ok(())
}

/// Above this size a conflict version is not loaded into the UI.
const MAX_VERSION_BYTES: usize = 2 * 1024 * 1024;

pub fn get_conflict_versions(path: &str, file: &str) -> AppResult<ConflictVersions> {
    let repo = Repository::open(path)?;
    let index = repo.index()?;
    let conflict = index
        .conflicts()?
        .filter_map(Result::ok)
        .find(|c| {
            c.our
                .as_ref()
                .or(c.their.as_ref())
                .or(c.ancestor.as_ref())
                .is_some_and(|e| lossy(&e.path) == file)
        })
        .ok_or_else(|| AppError::Other(format!("'{file}' has no conflict")))?;
    let mut binary = false;
    let mut read = |entry: Option<git2::IndexEntry>| -> AppResult<Option<String>> {
        let Some(entry) = entry else {
            return Ok(None);
        };
        let blob = repo.find_blob(entry.id)?;
        if blob.is_binary() || blob.size() > MAX_VERSION_BYTES {
            binary = true;
            return Ok(Some(String::new()));
        }
        Ok(Some(lossy(blob.content())))
    };
    let base = read(conflict.ancestor)?;
    let ours = read(conflict.our)?;
    let theirs = read(conflict.their)?;
    let merged = match std::fs::read(Path::new(path).join(file)) {
        Ok(bytes) if !binary && bytes.len() <= MAX_VERSION_BYTES => lossy(&bytes),
        _ => String::new(),
    };
    Ok(ConflictVersions {
        base,
        ours,
        theirs,
        merged,
        is_binary: binary,
    })
}

/// Writes the hand-resolved content of a conflicted file into the working tree (not staged).
/// Only files that currently have a conflict can be written.
pub fn save_conflict_resolution(path: &str, file: &str, content: &str) -> AppResult<()> {
    let repo = Repository::open(path)?;
    if !conflicted_paths(&repo)?.contains(file) {
        return Err(AppError::Other(format!("'{file}' has no conflict")));
    }
    drop(repo);
    std::fs::write(Path::new(path).join(file), content)?;
    Ok(())
}

// -------------------------------------------------------------- validation

/// `name` is what the user typed; `arg` is what is handed to `git check-ref-format`.
fn check_ref(path: &str, args: &[&str], name: &str, arg: &str, exists: bool) -> NameCheck {
    if name.trim().is_empty() {
        return NameCheck {
            valid: false,
            exists: false,
            error: Some("empty".into()),
        };
    }
    if name.starts_with('-') || name.starts_with("@{") || name == "HEAD" || name != name.trim() {
        return NameCheck {
            valid: false,
            exists: false,
            error: Some(format!("'{name}' is not a valid name")),
        };
    }
    let mut all = args.to_vec();
    all.push(arg);
    match run_git(path, &all, None) {
        Ok(_) => NameCheck {
            valid: true,
            exists,
            error: None,
        },
        Err(e) => NameCheck {
            valid: false,
            exists: false,
            error: Some(e.to_string()),
        },
    }
}

/// Checks a branch name with `git check-ref-format --branch` and whether it is taken.
pub fn validate_branch_name(path: &str, name: &str) -> AppResult<NameCheck> {
    let repo = Repository::open(path)?;
    let exists = repo.find_branch(name, BranchType::Local).is_ok();
    Ok(check_ref(
        path,
        &["check-ref-format", "--branch"],
        name,
        name,
        exists,
    ))
}

/// Checks a tag name and whether it is taken.
pub fn validate_tag_name(path: &str, name: &str) -> AppResult<NameCheck> {
    let repo = Repository::open(path)?;
    let exists = repo.find_reference(&format!("refs/tags/{name}")).is_ok();
    let full = format!("refs/tags/{name}");
    Ok(check_ref(path, &["check-ref-format"], name, &full, exists))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;

    fn g(fx: &Fixture, args: &[&str]) -> String {
        run_git(fx.path_str(), args, None).unwrap()
    }

    /// Commits through the CLI so libgit2's cached index never goes stale.
    fn commit(fx: &Fixture, file: &str, content: &str, msg: &str) -> String {
        std::fs::write(fx.dir.path().join(file), content).unwrap();
        g(fx, &["add", file]);
        g(fx, &["commit", "-m", msg]);
        g(fx, &["rev-parse", "HEAD"]).trim().to_string()
    }

    fn head_branch(fx: &Fixture) -> String {
        g(fx, &["branch", "--show-current"]).trim().to_string()
    }

    fn branches(fx: &Fixture) -> Vec<String> {
        g(fx, &["branch", "--format=%(refname:short)"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn file(fx: &Fixture, name: &str) -> String {
        std::fs::read_to_string(fx.dir.path().join(name)).unwrap()
    }

    /// `main` and `feature` both change `a.txt` differently.
    fn conflicting() -> Fixture {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "base\n", "base");
        g(&fx, &["switch", "-c", "feature"]);
        commit(&fx, "a.txt", "feature\n", "feature change");
        g(&fx, &["switch", "main"]);
        commit(&fx, "a.txt", "main\n", "main change");
        fx
    }

    #[test]
    fn checks_out_local_branch_and_detached_commit() {
        let fx = Fixture::new();
        let first = commit(&fx, "a.txt", "1\n", "one");
        create_branch(fx.path_str(), "dev", "HEAD", false).unwrap();
        checkout_branch(fx.path_str(), "dev").unwrap();
        assert_eq!(head_branch(&fx), "dev");
        checkout_commit(fx.path_str(), &first).unwrap();
        assert_eq!(head_branch(&fx), "");
        assert_eq!(g(&fx, &["rev-parse", "HEAD"]).trim(), first);
    }

    #[test]
    fn checkout_remote_branch_creates_tracking_branch_once() {
        let fx = Fixture::new();
        let first = commit(&fx, "a.txt", "1\n", "one");
        g(&fx, &["update-ref", "refs/remotes/origin/feature", &first]);
        g(
            &fx,
            &["remote", "add", "origin", "https://example.invalid/x.git"],
        );
        checkout_remote_branch(fx.path_str(), "origin/feature").unwrap();
        assert_eq!(head_branch(&fx), "feature");
        assert_eq!(
            g(&fx, &["rev-parse", "--abbrev-ref", "feature@{upstream}"]).trim(),
            "origin/feature"
        );
        checkout_branch(fx.path_str(), "main").unwrap();
        // The local branch exists now: it is reused, not recreated.
        checkout_remote_branch(fx.path_str(), "origin/feature").unwrap();
        assert_eq!(head_branch(&fx), "feature");
    }

    #[test]
    fn checkout_remote_branch_reuses_a_differently_named_tracking_branch() {
        let fx = Fixture::new();
        let first = commit(&fx, "a.txt", "1\n", "one");
        g(&fx, &["update-ref", "refs/remotes/origin/feature", &first]);
        g(
            &fx,
            &["remote", "add", "origin", "https://example.invalid/x.git"],
        );
        g(&fx, &["branch", "mine", &first]);
        set_upstream(fx.path_str(), "mine", "origin/feature").unwrap();
        checkout_remote_branch(fx.path_str(), "origin/feature").unwrap();
        assert_eq!(head_branch(&fx), "mine");
        assert!(!branches(&fx).contains(&"feature".to_string()));
    }

    #[test]
    fn checkout_blocked_by_local_changes_is_a_dirty_worktree_error() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        g(&fx, &["switch", "-c", "dev"]);
        commit(&fx, "a.txt", "2\n", "two");
        g(&fx, &["switch", "main"]);
        std::fs::write(fx.dir.path().join("a.txt"), "dirty\n").unwrap();
        let err = checkout_branch(fx.path_str(), "dev").unwrap_err();
        assert!(matches!(err, AppError::DirtyWorktree(_)), "{err:?}");
        assert_eq!(err.kind(), "dirtyWorktree");
    }

    #[test]
    fn creates_renames_and_deletes_branches() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        create_branch(fx.path_str(), "dev", "HEAD", true).unwrap();
        assert_eq!(head_branch(&fx), "dev");
        checkout_branch(fx.path_str(), "main").unwrap();
        rename_branch(fx.path_str(), "dev", "develop").unwrap();
        assert!(branches(&fx).contains(&"develop".to_string()));
        delete_branch(fx.path_str(), "develop", false).unwrap();
        assert!(!branches(&fx).contains(&"develop".to_string()));
    }

    #[test]
    fn refuses_deleting_the_current_branch() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        assert!(delete_branch(fx.path_str(), "main", true).is_err());
    }

    #[test]
    fn deleting_unmerged_branch_needs_force() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        g(&fx, &["switch", "-c", "wip"]);
        commit(&fx, "b.txt", "x\n", "wip work");
        g(&fx, &["switch", "main"]);
        let err = delete_branch(fx.path_str(), "wip", false).unwrap_err();
        assert!(matches!(err, AppError::NotFullyMerged(_)), "{err:?}");
        assert_eq!(err.kind(), "notFullyMerged");
        delete_branch(fx.path_str(), "wip", true).unwrap();
        assert!(!branches(&fx).contains(&"wip".to_string()));
    }

    #[test]
    fn sets_upstream() {
        let fx = Fixture::new();
        let first = commit(&fx, "a.txt", "1\n", "one");
        g(&fx, &["update-ref", "refs/remotes/origin/main", &first]);
        g(
            &fx,
            &["remote", "add", "origin", "https://example.invalid/x.git"],
        );
        set_upstream(fx.path_str(), "main", "origin/main").unwrap();
        assert_eq!(
            g(&fx, &["rev-parse", "--abbrev-ref", "main@{upstream}"]).trim(),
            "origin/main"
        );
    }

    #[test]
    fn creates_lightweight_and_annotated_tags() {
        let fx = Fixture::new();
        let first = commit(&fx, "a.txt", "1\n", "one");
        create_tag(fx.path_str(), "v1", &first, None).unwrap();
        create_tag(fx.path_str(), "v2", &first, Some("release two")).unwrap();
        assert_eq!(g(&fx, &["cat-file", "-t", "v1"]).trim(), "commit");
        assert_eq!(g(&fx, &["cat-file", "-t", "v2"]).trim(), "tag");
        delete_tag(fx.path_str(), "v1").unwrap();
        delete_tag(fx.path_str(), "v2").unwrap();
        assert!(g(&fx, &["tag"]).trim().is_empty());
    }

    #[test]
    fn checks_out_a_tag_detached() {
        let fx = Fixture::new();
        let first = commit(&fx, "a.txt", "1\n", "one");
        create_tag(fx.path_str(), "v1", &first, Some("one")).unwrap();
        commit(&fx, "a.txt", "2\n", "two");
        checkout_commit(fx.path_str(), "refs/tags/v1").unwrap();
        assert_eq!(head_branch(&fx), "");
        assert_eq!(g(&fx, &["rev-parse", "HEAD"]).trim(), first);
    }

    #[test]
    fn cherry_picks_a_commit() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        g(&fx, &["switch", "-c", "dev"]);
        let picked = commit(&fx, "b.txt", "b\n", "add b");
        g(&fx, &["switch", "main"]);
        let result = cherry_pick(fx.path_str(), &picked).unwrap();
        assert_eq!(result.status, OpStatus::Ok);
        assert_eq!(file(&fx, "b.txt"), "b\n");
        assert_eq!(g(&fx, &["log", "-1", "--format=%s"]).trim(), "add b");
    }

    #[test]
    fn cherry_pick_with_conflict_reports_conflicts() {
        let fx = conflicting();
        let picked = g(&fx, &["rev-parse", "feature"]).trim().to_string();
        let result = cherry_pick(fx.path_str(), &picked).unwrap();
        assert_eq!(result.status, OpStatus::Conflicts);
        let state = get_operation_state(fx.path_str()).unwrap();
        assert_eq!(state.kind, OperationKind::CherryPick);
        assert_eq!(state.conflicted_files, vec!["a.txt"]);
        abort_operation(fx.path_str()).unwrap();
        assert_eq!(
            get_operation_state(fx.path_str()).unwrap().kind,
            OperationKind::None
        );
    }

    #[test]
    fn reverts_a_commit_and_a_merge_commit() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        let second = commit(&fx, "a.txt", "2\n", "two");
        assert_eq!(revert(fx.path_str(), &second).unwrap().status, OpStatus::Ok);
        assert_eq!(file(&fx, "a.txt"), "1\n");

        g(&fx, &["switch", "-c", "dev"]);
        commit(&fx, "b.txt", "b\n", "add b");
        g(&fx, &["switch", "main"]);
        commit(&fx, "c.txt", "c\n", "add c");
        g(&fx, &["merge", "--no-ff", "--no-edit", "dev"]);
        let merge_sha = g(&fx, &["rev-parse", "HEAD"]).trim().to_string();
        assert_eq!(
            revert(fx.path_str(), &merge_sha).unwrap().status,
            OpStatus::Ok
        );
        // Mainline 1 is main: the dev side (b.txt) is undone, c.txt stays.
        assert!(!fx.dir.path().join("b.txt").exists());
        assert!(fx.dir.path().join("c.txt").exists());
    }

    #[test]
    fn reset_modes() {
        let fx = Fixture::new();
        let first = commit(&fx, "a.txt", "1\n", "one");
        commit(&fx, "a.txt", "2\n", "two");

        reset(fx.path_str(), &first, ResetMode::Soft).unwrap();
        assert_eq!(g(&fx, &["rev-parse", "HEAD"]).trim(), first);
        assert!(g(&fx, &["diff", "--cached", "--name-only"]).contains("a.txt"));

        reset(fx.path_str(), &first, ResetMode::Mixed).unwrap();
        assert!(
            g(&fx, &["diff", "--cached", "--name-only"])
                .trim()
                .is_empty()
        );
        assert_eq!(file(&fx, "a.txt"), "2\n");

        reset(fx.path_str(), &first, ResetMode::Hard).unwrap();
        assert_eq!(file(&fx, "a.txt"), "1\n");
    }

    #[test]
    fn merge_fast_forward_and_no_ff() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        g(&fx, &["switch", "-c", "dev"]);
        let tip = commit(&fx, "b.txt", "b\n", "add b");
        g(&fx, &["switch", "main"]);
        assert_eq!(
            merge(fx.path_str(), "dev", FastForward::Ff).unwrap().status,
            OpStatus::Ok
        );
        assert_eq!(g(&fx, &["rev-parse", "HEAD"]).trim(), tip);

        g(&fx, &["reset", "--hard", "HEAD~1"]);
        merge(fx.path_str(), "dev", FastForward::NoFf).unwrap();
        assert_eq!(
            g(&fx, &["rev-list", "--parents", "-1", "HEAD"])
                .split(' ')
                .count(),
            3
        );
    }

    #[test]
    fn merge_ff_only_fails_when_diverged() {
        let fx = conflicting();
        let err = merge(fx.path_str(), "feature", FastForward::FfOnly).unwrap_err();
        assert!(matches!(err, AppError::Git(_)), "{err:?}");
        assert_eq!(
            get_operation_state(fx.path_str()).unwrap().kind,
            OperationKind::None
        );
    }

    #[test]
    fn merge_with_dirty_conflicting_worktree_is_friendly_error() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        g(&fx, &["switch", "-c", "dev"]);
        commit(&fx, "a.txt", "2\n", "two");
        g(&fx, &["switch", "main"]);
        std::fs::write(fx.dir.path().join("a.txt"), "dirty\n").unwrap();
        let err = merge(fx.path_str(), "dev", FastForward::Ff).unwrap_err();
        assert!(matches!(err, AppError::DirtyWorktree(_)), "{err:?}");
    }

    #[test]
    fn save_conflict_resolution_writes_only_conflicted_files() {
        let fx = conflicting();
        commit(&fx, "other.txt", "x\n", "other");
        merge(fx.path_str(), "feature", FastForward::Ff).unwrap();

        save_conflict_resolution(fx.path_str(), "a.txt", "main\nfeature\n").unwrap();
        assert_eq!(file(&fx, "a.txt"), "main\nfeature\n");
        // Saving does not stage: the conflict stays until it is marked resolved.
        let state = get_operation_state(fx.path_str()).unwrap();
        assert_eq!(state.conflicted_files, vec!["a.txt"]);
        mark_resolved(fx.path_str(), &["a.txt".to_string()]).unwrap();
        assert!(
            get_operation_state(fx.path_str())
                .unwrap()
                .conflicted_files
                .is_empty()
        );

        assert!(save_conflict_resolution(fx.path_str(), "other.txt", "hacked\n").is_err());
        assert_eq!(file(&fx, "other.txt"), "x\n");
    }

    #[test]
    fn merge_conflict_resolve_ours_and_continue() {
        let fx = conflicting();
        let result = merge(fx.path_str(), "feature", FastForward::Ff).unwrap();
        assert_eq!(result.status, OpStatus::Conflicts);

        let state = get_operation_state(fx.path_str()).unwrap();
        assert_eq!(state.kind, OperationKind::Merge);
        assert_eq!(state.conflicted_files, vec!["a.txt"]);
        assert_eq!(state.head.as_deref(), Some("main"));
        assert_eq!(state.onto.as_deref(), Some("feature"));

        let versions = get_conflict_versions(fx.path_str(), "a.txt").unwrap();
        assert_eq!(versions.base.as_deref(), Some("base\n"));
        assert_eq!(versions.ours.as_deref(), Some("main\n"));
        assert_eq!(versions.theirs.as_deref(), Some("feature\n"));
        assert!(versions.merged.contains("<<<<<<<"));
        assert!(!versions.is_binary);

        // Continuing before resolving keeps reporting the conflicts.
        assert_eq!(
            continue_operation(fx.path_str()).unwrap().status,
            OpStatus::Conflicts
        );

        resolve_with(fx.path_str(), "a.txt", Side::Ours).unwrap();
        assert_eq!(file(&fx, "a.txt"), "main\n");
        let state = get_operation_state(fx.path_str()).unwrap();
        assert!(state.conflicted_files.is_empty());
        assert_eq!(state.kind, OperationKind::Merge);

        assert_eq!(
            continue_operation(fx.path_str()).unwrap().status,
            OpStatus::Ok
        );
        assert_eq!(
            get_operation_state(fx.path_str()).unwrap().kind,
            OperationKind::None
        );
        assert_eq!(
            g(&fx, &["rev-list", "--parents", "-1", "HEAD"])
                .split(' ')
                .count(),
            3
        );
    }

    #[test]
    fn merge_conflict_resolve_theirs_and_mark_resolved() {
        let fx = conflicting();
        merge(fx.path_str(), "feature", FastForward::Ff).unwrap();
        resolve_with(fx.path_str(), "a.txt", Side::Theirs).unwrap();
        assert_eq!(file(&fx, "a.txt"), "feature\n");

        abort_operation(fx.path_str()).unwrap();
        merge(fx.path_str(), "feature", FastForward::Ff).unwrap();
        std::fs::write(fx.dir.path().join("a.txt"), "hand merged\n").unwrap();
        mark_resolved(fx.path_str(), &["a.txt".to_string()]).unwrap();
        assert!(
            get_operation_state(fx.path_str())
                .unwrap()
                .conflicted_files
                .is_empty()
        );
        continue_operation(fx.path_str()).unwrap();
        assert_eq!(file(&fx, "a.txt"), "hand merged\n");
    }

    #[test]
    fn merge_abort_restores_the_branch() {
        let fx = conflicting();
        let before = g(&fx, &["rev-parse", "HEAD"]);
        merge(fx.path_str(), "feature", FastForward::Ff).unwrap();
        abort_operation(fx.path_str()).unwrap();
        assert_eq!(g(&fx, &["rev-parse", "HEAD"]), before);
        assert_eq!(file(&fx, "a.txt"), "main\n");
        assert!(abort_operation(fx.path_str()).is_err());
    }

    #[test]
    fn rebase_clean() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        g(&fx, &["switch", "-c", "dev"]);
        commit(&fx, "b.txt", "b\n", "add b");
        g(&fx, &["switch", "main"]);
        commit(&fx, "c.txt", "c\n", "add c");
        g(&fx, &["switch", "dev"]);
        let result = rebase(fx.path_str(), "main").unwrap();
        assert_eq!(result.status, OpStatus::Ok);
        assert!(fx.dir.path().join("c.txt").exists());
        assert_eq!(
            g(&fx, &["log", "--format=%s", "-2"]).lines().next(),
            Some("add b")
        );
    }

    #[test]
    fn rebase_conflict_skip_finishes() {
        let fx = conflicting();
        g(&fx, &["switch", "feature"]);
        let result = rebase(fx.path_str(), "main").unwrap();
        assert_eq!(result.status, OpStatus::Conflicts);
        let state = get_operation_state(fx.path_str()).unwrap();
        assert_eq!(state.kind, OperationKind::Rebase);
        assert_eq!(state.conflicted_files, vec!["a.txt"]);
        assert_eq!(state.head.as_deref(), Some("feature"));
        assert_eq!(state.onto.as_deref(), Some("main"));

        assert_eq!(skip_operation(fx.path_str()).unwrap().status, OpStatus::Ok);
        assert_eq!(
            get_operation_state(fx.path_str()).unwrap().kind,
            OperationKind::None
        );
        assert_eq!(head_branch(&fx), "feature");
        assert_eq!(file(&fx, "a.txt"), "main\n");
    }

    #[test]
    fn rebase_conflict_resolve_and_continue() {
        let fx = conflicting();
        g(&fx, &["switch", "feature"]);
        rebase(fx.path_str(), "main").unwrap();
        resolve_with(fx.path_str(), "a.txt", Side::Theirs).unwrap();
        let result = continue_operation(fx.path_str()).unwrap();
        assert_eq!(result.status, OpStatus::Ok);
        assert_eq!(file(&fx, "a.txt"), "feature\n");
        assert_eq!(
            get_operation_state(fx.path_str()).unwrap().kind,
            OperationKind::None
        );
    }

    #[test]
    fn rebase_conflict_abort() {
        let fx = conflicting();
        g(&fx, &["switch", "feature"]);
        let before = g(&fx, &["rev-parse", "HEAD"]);
        rebase(fx.path_str(), "main").unwrap();
        abort_operation(fx.path_str()).unwrap();
        assert_eq!(g(&fx, &["rev-parse", "HEAD"]), before);
        assert_eq!(head_branch(&fx), "feature");
    }

    #[test]
    fn merge_cannot_be_skipped_and_idle_state_is_none() {
        let fx = conflicting();
        let idle = get_operation_state(fx.path_str()).unwrap();
        assert_eq!(idle.kind, OperationKind::None);
        assert!(idle.conflicted_files.is_empty());
        assert!(skip_operation(fx.path_str()).is_err());
        merge(fx.path_str(), "feature", FastForward::Ff).unwrap();
        assert!(skip_operation(fx.path_str()).is_err());
    }

    #[test]
    fn resolves_a_file_deleted_on_their_side() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "base\n", "base");
        g(&fx, &["switch", "-c", "feature"]);
        g(&fx, &["rm", "a.txt"]);
        g(&fx, &["commit", "-m", "delete a"]);
        g(&fx, &["switch", "main"]);
        commit(&fx, "a.txt", "changed\n", "change a");
        assert_eq!(
            merge(fx.path_str(), "feature", FastForward::Ff)
                .unwrap()
                .status,
            OpStatus::Conflicts
        );
        resolve_with(fx.path_str(), "a.txt", Side::Theirs).unwrap();
        assert!(!fx.dir.path().join("a.txt").exists());
        assert!(
            get_operation_state(fx.path_str())
                .unwrap()
                .conflicted_files
                .is_empty()
        );
    }

    #[test]
    fn validates_branch_and_tag_names() {
        let fx = Fixture::new();
        commit(&fx, "a.txt", "1\n", "one");
        create_tag(fx.path_str(), "v1", "HEAD", None).unwrap();
        let p = fx.path_str();
        assert!(validate_branch_name(p, "feature/x").unwrap().valid);
        assert!(!validate_branch_name(p, "").unwrap().valid);
        assert!(!validate_branch_name(p, "bad name").unwrap().valid);
        assert!(!validate_branch_name(p, "a..b").unwrap().valid);
        assert!(!validate_branch_name(p, "-x").unwrap().valid);
        assert!(!validate_branch_name(p, "HEAD").unwrap().valid);
        let main = validate_branch_name(p, "main").unwrap();
        assert!(main.valid && main.exists);
        assert!(!validate_branch_name(p, "fresh").unwrap().exists);
        assert!(validate_tag_name(p, "v2").unwrap().valid);
        assert!(validate_tag_name(p, "v1").unwrap().exists);
        assert!(!validate_tag_name(p, "v 3").unwrap().valid);
        assert!(!validate_tag_name(p, "").unwrap().valid);
    }

    #[test]
    fn extracts_merged_name_from_message() {
        assert_eq!(
            merged_name_from_message("Merge branch 'feature' into main\n\n# x"),
            Some("feature".to_string())
        );
        assert_eq!(merged_name_from_message("Merge something"), None);
    }
}
