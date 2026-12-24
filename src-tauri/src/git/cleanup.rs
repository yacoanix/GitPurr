//! Branch cleanup: finds local branches that are merged into a base branch or whose upstream
//! is gone, and deletes the chosen ones. Listing reads through `git2`; deletion uses the git
//! CLI and never touches a remote.
//!
//! Branch deletion is not recorded in the undo journal (undo only moves HEAD), so callers
//! receive the deleted tips to let the user recreate a branch.

use std::collections::{HashMap, HashSet};

use git2::{BranchType, Oid, Repository};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::git::cli::run_git;
use crate::git::graph::lossy;
use crate::git::worktree::list_worktrees;

/// Long-lived branches that are never offered for deletion.
const PROTECTED: [&str; 3] = ["main", "master", "develop"];

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CandidateStatus {
    /// The tip is reachable from the base.
    Merged,
    /// An upstream is configured but its remote-tracking ref no longer exists.
    Gone,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CleanupCandidate {
    pub name: String,
    pub sha: String,
    /// Committer time of the tip (unix seconds).
    pub last_commit_time: i64,
    pub summary: String,
    pub status: CandidateStatus,
    /// Commits of the branch that the base does not contain (0 when merged).
    pub unmerged: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CleanupList {
    /// Base the statuses are relative to.
    pub base: String,
    /// Branches that can be chosen as base (local, then remote).
    pub bases: Vec<String>,
    pub candidates: Vec<CleanupCandidate>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BranchToDelete {
    pub name: String,
    /// Tip the user saw; a branch that moved since is left alone.
    pub sha: String,
    /// Delete even when the base does not contain the tip.
    pub force: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DeleteFailure {
    /// The branch no longer exists.
    Missing,
    /// The tip changed after it was listed.
    Moved,
    /// Checked out here or in another worktree.
    CheckedOut,
    /// The current branch, the base or a long-lived branch.
    Protected,
    /// Not forced and the base does not contain the tip.
    NotMerged,
    Git {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    pub name: String,
    pub sha: String,
    /// `None` when the branch was deleted.
    pub failure: Option<DeleteFailure>,
}

fn branch_tip(repo: &Repository, name: &str, kind: BranchType) -> Option<Oid> {
    let branch = repo.find_branch(name, kind).ok()?;
    branch.get().peel_to_commit().ok().map(|c| c.id())
}

fn current_branch(repo: &Repository) -> Option<String> {
    let head = repo.find_reference("HEAD").ok()?;
    head.symbolic_target()
        .ok()
        .flatten()
        .and_then(|t| t.strip_prefix("refs/heads/"))
        .map(str::to_string)
}

/// The branch `origin/HEAD` points to, else main, master, develop, else the current branch.
fn default_base(repo: &Repository) -> String {
    let origin_head = repo
        .find_reference("refs/remotes/origin/HEAD")
        .ok()
        .and_then(|r| {
            r.symbolic_target()
                .ok()
                .flatten()
                .and_then(|t| t.strip_prefix("refs/remotes/origin/"))
                .map(str::to_string)
        });
    if let Some(name) = origin_head {
        if branch_tip(repo, &name, BranchType::Local).is_some() {
            return name;
        }
        let remote = format!("origin/{name}");
        if branch_tip(repo, &remote, BranchType::Remote).is_some() {
            return remote;
        }
    }
    for name in PROTECTED {
        if branch_tip(repo, name, BranchType::Local).is_some() {
            return name.to_string();
        }
    }
    current_branch(repo).unwrap_or_else(|| "HEAD".to_string())
}

/// The base resolved to commits, plus the local branch that is the base itself.
struct Base {
    name: String,
    /// Local branch name the base stands for (never offered for deletion).
    local: String,
    /// Tips of the base and of its local / remote counterpart.
    tips: Vec<Oid>,
}

fn resolve_base(repo: &Repository, requested: Option<&str>) -> AppResult<Base> {
    let name = match requested.filter(|b| !b.is_empty()) {
        Some(b) => b.to_string(),
        None => default_base(repo),
    };
    let mut tips = Vec::new();
    let local;
    if let Ok(branch) = repo.find_branch(&name, BranchType::Local) {
        local = name.clone();
        tips.push(branch.get().peel_to_commit()?.id());
        let upstream = branch
            .upstream()
            .ok()
            .and_then(|u| u.get().peel_to_commit().ok().map(|c| c.id()));
        let counterpart =
            upstream.or_else(|| branch_tip(repo, &format!("origin/{name}"), BranchType::Remote));
        tips.extend(counterpart);
    } else if let Some(oid) = branch_tip(repo, &name, BranchType::Remote) {
        local = name
            .split_once('/')
            .map_or(name.as_str(), |(_, n)| n)
            .to_string();
        tips.push(oid);
        tips.extend(branch_tip(repo, &local, BranchType::Local));
    } else if name == "HEAD" {
        local = String::new();
        tips.push(repo.head()?.peel_to_commit()?.id());
    } else {
        return Err(AppError::Other(format!("base branch '{name}' not found")));
    }
    Ok(Base { name, local, tips })
}

/// Every commit reachable from `tips`, in one walk shared by all the branches.
fn reachable(repo: &Repository, tips: &[Oid]) -> AppResult<HashSet<Oid>> {
    let mut walk = repo.revwalk()?;
    for tip in tips {
        walk.push(*tip)?;
    }
    Ok(walk.collect::<Result<_, _>>()?)
}

/// Commits reachable from `tip` but not part of `base`.
fn count_outside(repo: &Repository, tip: Oid, base: &HashSet<Oid>) -> AppResult<u32> {
    let mut seen = HashSet::new();
    let mut stack = vec![tip];
    while let Some(oid) = stack.pop() {
        if base.contains(&oid) || !seen.insert(oid) {
            continue;
        }
        // A shallow clone stops at commits it does not have.
        if let Ok(commit) = repo.find_commit(oid) {
            stack.extend(commit.parent_ids());
        }
    }
    Ok(seen.len().try_into().unwrap_or(u32::MAX))
}

/// An upstream is configured for `name` but its remote-tracking ref does not exist.
fn upstream_gone(repo: &Repository, name: &str) -> bool {
    let Ok(tracking) = repo.branch_upstream_name(&format!("refs/heads/{name}")) else {
        return false;
    };
    let Ok(tracking) = tracking.as_str() else {
        return false;
    };
    matches!(repo.find_reference(tracking), Err(e) if e.code() == git2::ErrorCode::NotFound)
}

/// Branches checked out in the repository or any of its worktrees.
fn checked_out(path: &str) -> AppResult<HashSet<String>> {
    Ok(list_worktrees(path)?
        .into_iter()
        .filter_map(|w| w.branch)
        .collect())
}

/// Local branches that are merged into `base` or whose upstream is gone.
pub fn list_cleanup_candidates(path: &str, base: Option<&str>) -> AppResult<CleanupList> {
    let repo = Repository::open(path)?;

    let mut tips: HashMap<String, Oid> = HashMap::new();
    for entry in repo.branches(Some(BranchType::Local))? {
        let (branch, _) = entry?;
        if let (Some(name), Ok(commit)) = (branch.name()?, branch.get().peel_to_commit()) {
            tips.insert(name.to_string(), commit.id());
        }
    }
    let mut bases: Vec<String> = tips.keys().cloned().collect();
    bases.sort();
    let mut remotes = Vec::new();
    for entry in repo.branches(Some(BranchType::Remote))? {
        let (branch, _) = entry?;
        // Skips the symbolic `<remote>/HEAD`.
        if branch.get().target().is_some()
            && let Some(name) = branch.name()?
        {
            remotes.push(name.to_string());
        }
    }
    remotes.sort();
    bases.extend(remotes);

    // A repository with no commits has nothing to compare against.
    if tips.is_empty() && repo.head().is_err() {
        return Ok(CleanupList {
            base: String::new(),
            bases,
            candidates: Vec::new(),
        });
    }

    let base = resolve_base(&repo, base)?;
    let merged = reachable(&repo, &base.tips)?;
    let mut excluded = checked_out(path)?;
    excluded.extend(current_branch(&repo));
    excluded.insert(base.local.clone());
    excluded.extend(PROTECTED.map(str::to_string));

    let mut candidates = Vec::new();
    for (name, tip) in tips {
        if excluded.contains(&name) {
            continue;
        }
        let status = if merged.contains(&tip) {
            CandidateStatus::Merged
        } else if upstream_gone(&repo, &name) {
            CandidateStatus::Gone
        } else {
            continue;
        };
        let unmerged = match status {
            CandidateStatus::Merged => 0,
            CandidateStatus::Gone => count_outside(&repo, tip, &merged)?,
        };
        let commit = repo.find_commit(tip)?;
        candidates.push(CleanupCandidate {
            name,
            sha: tip.to_string(),
            last_commit_time: commit.time().seconds(),
            summary: commit.summary_bytes().map(lossy).unwrap_or_default(),
            status,
            unmerged,
        });
    }
    // Oldest first: the most likely leftovers on top.
    candidates.sort_by(|a, b| {
        a.last_commit_time
            .cmp(&b.last_commit_time)
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(CleanupList {
        base: base.name,
        bases,
        candidates,
    })
}

fn delete_one(
    path: &str,
    item: &BranchToDelete,
    base: &Base,
    merged: &HashSet<Oid>,
    checked: &HashSet<String>,
) -> Result<(), DeleteFailure> {
    let failed = |e: git2::Error| DeleteFailure::Git {
        message: e.message().to_string(),
    };
    // Re-read the repository for every branch: it may change while the batch runs.
    let repo = Repository::open(path).map_err(failed)?;
    let Some(tip) = branch_tip(&repo, &item.name, BranchType::Local) else {
        return Err(DeleteFailure::Missing);
    };
    if checked.contains(&item.name) || current_branch(&repo).as_deref() == Some(&item.name) {
        return Err(DeleteFailure::CheckedOut);
    }
    if item.name == base.local || PROTECTED.contains(&item.name.as_str()) {
        return Err(DeleteFailure::Protected);
    }
    if tip.to_string() != item.sha {
        return Err(DeleteFailure::Moved);
    }
    if !item.force && !merged.contains(&tip) {
        return Err(DeleteFailure::NotMerged);
    }
    drop(repo);
    // `-D` because `-d` compares against HEAD, not against the chosen base; the merge check
    // above is what protects unforced deletions. Git itself refuses checked-out branches.
    run_git(path, &["branch", "-D", "--", &item.name], None)
        .map(|_| ())
        .map_err(|e| DeleteFailure::Git {
            message: e.to_string(),
        })
}

/// Deletes local branches one by one; a failure does not stop the others.
pub fn delete_branches(
    path: &str,
    base: Option<&str>,
    branches: &[BranchToDelete],
) -> AppResult<Vec<DeleteResult>> {
    let repo = Repository::open(path)?;
    let base = resolve_base(&repo, base)?;
    let merged = reachable(&repo, &base.tips)?;
    let checked = checked_out(path)?;
    drop(repo);
    Ok(branches
        .iter()
        .map(|item| DeleteResult {
            name: item.name.clone(),
            sha: item.sha.clone(),
            failure: delete_one(path, item, &base, &merged, &checked).err(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;

    fn list(fx: &Fixture) -> CleanupList {
        list_cleanup_candidates(fx.path_str(), None).unwrap()
    }

    fn names(list: &CleanupList) -> Vec<&str> {
        let mut names: Vec<&str> = list.candidates.iter().map(|c| c.name.as_str()).collect();
        names.sort();
        names
    }

    fn git(fx: &Fixture, args: &[&str]) {
        run_git(fx.path_str(), args, None).unwrap();
    }

    /// `name` with one commit of its own, leaving `main` checked out.
    fn topic(fx: &Fixture, name: &str) -> Oid {
        git(fx, &["switch", "-c", name]);
        let oid = fx.commit(&format!("{}.txt", name.replace('/', "-")), name, name);
        git(fx, &["switch", "main"]);
        oid
    }

    /// Configures `origin/<name>` as upstream of `name` without creating the tracking ref.
    fn gone_upstream(fx: &Fixture, name: &str) {
        let mut config = fx.repo.config().unwrap();
        config
            .set_str(
                "remote.origin.url",
                "file:///nonexistent-gitpurr-test-remote",
            )
            .unwrap();
        config
            .set_str("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*")
            .unwrap();
        config
            .set_str(&format!("branch.{name}.remote"), "origin")
            .unwrap();
        config
            .set_str(
                &format!("branch.{name}.merge"),
                &format!("refs/heads/{name}"),
            )
            .unwrap();
    }

    fn exists(fx: &Fixture, name: &str) -> bool {
        Repository::open(fx.dir.path())
            .unwrap()
            .find_branch(name, BranchType::Local)
            .is_ok()
    }

    fn item(name: &str, sha: Oid, force: bool) -> BranchToDelete {
        BranchToDelete {
            name: name.into(),
            sha: sha.to_string(),
            force,
        }
    }

    #[test]
    fn lists_merged_branches_only() {
        let fx = Fixture::new();
        let first = fx.commit("a.txt", "a", "first");
        fx.branch("old", first);
        fx.branch("develop", first);
        topic(&fx, "wip");

        let out = list(&fx);
        assert_eq!(out.base, "main");
        assert_eq!(names(&out), ["old"]);
        assert_eq!(out.candidates[0].status, CandidateStatus::Merged);
        assert_eq!(out.candidates[0].unmerged, 0);
        assert_eq!(out.candidates[0].summary, "first");
    }

    #[test]
    fn detects_gone_upstream_and_counts_unmerged_commits() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a", "first");
        git(&fx, &["switch", "-c", "feature/x"]);
        fx.commit("x.txt", "1", "x1");
        fx.commit("x.txt", "2", "x2");
        git(&fx, &["switch", "main"]);
        gone_upstream(&fx, "feature/x");

        let out = list(&fx);
        assert_eq!(names(&out), ["feature/x"]);
        assert_eq!(out.candidates[0].status, CandidateStatus::Gone);
        assert_eq!(out.candidates[0].unmerged, 2);
    }

    #[test]
    fn existing_upstream_is_not_gone() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a", "first");
        let tip = topic(&fx, "wip");
        gone_upstream(&fx, "wip");
        fx.remote_ref("origin", "wip", tip);
        assert!(list(&fx).candidates.is_empty());
    }

    #[test]
    fn squash_merged_branch_is_gone_not_merged() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a", "first");
        let tip = topic(&fx, "squashed");
        git(&fx, &["merge", "--squash", "squashed"]);
        git(&fx, &["commit", "-m", "squashed (#1)"]);
        gone_upstream(&fx, "squashed");

        let out = list(&fx);
        assert_eq!(out.candidates[0].status, CandidateStatus::Gone);
        assert_eq!(out.candidates[0].unmerged, 1);

        let res = delete_branches(fx.path_str(), None, &[item("squashed", tip, false)]).unwrap();
        assert_eq!(res[0].failure, Some(DeleteFailure::NotMerged));
        assert!(exists(&fx, "squashed"));
        let res = delete_branches(fx.path_str(), None, &[item("squashed", tip, true)]).unwrap();
        assert_eq!(res[0].failure, None);
        assert!(!exists(&fx, "squashed"));
    }

    #[test]
    fn merged_into_the_remote_counterpart_counts_and_deletes() {
        let fx = Fixture::new();
        let first = fx.commit("a.txt", "a", "first");
        let tip = topic(&fx, "landed");
        fx.remote_ref("origin", "main", tip);
        assert_eq!(fx.repo.head().unwrap().target(), Some(first));

        assert_eq!(names(&list(&fx)), ["landed"]);
        let res = delete_branches(fx.path_str(), None, &[item("landed", tip, false)]).unwrap();
        assert_eq!(res[0].failure, None);
    }

    #[test]
    fn default_base_follows_origin_head_and_can_be_changed() {
        let fx = Fixture::new();
        let first = fx.commit("a.txt", "a", "first");
        let tip = topic(&fx, "trunk");
        fx.branch("done", tip);
        fx.remote_ref("origin", "trunk", tip);
        fx.repo
            .reference_symbolic(
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/trunk",
                true,
                "test",
            )
            .unwrap();

        let out = list(&fx);
        assert_eq!(out.base, "trunk");
        assert_eq!(names(&out), ["done"]);
        assert!(!out.bases.contains(&"origin/HEAD".to_string()));

        fx.branch("old", first);
        let out = list_cleanup_candidates(fx.path_str(), Some("main")).unwrap();
        assert_eq!(names(&out), ["old"]);
        assert!(list_cleanup_candidates(fx.path_str(), Some("nope")).is_err());
    }

    #[test]
    fn skips_and_refuses_branches_checked_out_in_a_worktree() {
        let fx = Fixture::new();
        let first = fx.commit("a.txt", "a", "first");
        fx.branch("busy", first);
        let dir = tempfile::tempdir().unwrap();
        let wt = dir.path().join("wt");
        git(&fx, &["worktree", "add", wt.to_str().unwrap(), "busy"]);

        assert!(list(&fx).candidates.is_empty());
        let res = delete_branches(fx.path_str(), None, &[item("busy", first, true)]).unwrap();
        assert_eq!(res[0].failure, Some(DeleteFailure::CheckedOut));
        assert!(exists(&fx, "busy"));
    }

    #[test]
    fn refuses_a_branch_whose_tip_moved() {
        let fx = Fixture::new();
        let first = fx.commit("a.txt", "a", "first");
        fx.branch("old", first);
        let second = fx.commit("a.txt", "b", "second");
        git(&fx, &["branch", "-f", "old", &second.to_string()]);

        let res = delete_branches(fx.path_str(), None, &[item("old", first, true)]).unwrap();
        assert_eq!(res[0].failure, Some(DeleteFailure::Moved));
        assert!(exists(&fx, "old"));
    }

    #[test]
    fn one_failure_does_not_stop_the_others() {
        let fx = Fixture::new();
        let first = fx.commit("a.txt", "a", "first");
        fx.branch("one", first);
        fx.branch("two", first);
        fx.branch("develop", first);

        let res = delete_branches(
            fx.path_str(),
            None,
            &[
                item("one", first, false),
                item("ghost", first, false),
                item("develop", first, true),
                item("main", first, true),
                item("two", first, false),
            ],
        )
        .unwrap();
        let failures: Vec<_> = res.iter().map(|r| r.failure.clone()).collect();
        assert_eq!(
            failures,
            [
                None,
                Some(DeleteFailure::Missing),
                Some(DeleteFailure::Protected),
                Some(DeleteFailure::CheckedOut),
                None,
            ]
        );
        assert!(!exists(&fx, "one") && !exists(&fx, "two") && exists(&fx, "develop"));
    }

    #[test]
    fn empty_repository_has_no_candidates() {
        let fx = Fixture::new();
        assert!(list(&fx).candidates.is_empty());
    }
}
