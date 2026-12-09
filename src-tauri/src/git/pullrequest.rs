//! Checking out the head of a pull request as a local branch.

use git2::Repository;

use crate::error::AppResult;
use crate::git::cli::run_git;
use crate::git::ops::{checkout_branch, git};
use crate::git::remote::{ProgressSink, fetch_ref};
use crate::integrations::pullrequest::{CheckoutPlan, TrackedBranch};

/// Checks out a pull request and returns the local branch it ended up on. A same-repository
/// pull request uses a local branch named like its source branch that tracks the remote one
/// (created, or reused when it already tracks it). When that name belongs to an unrelated
/// branch, and for forks, the head goes into `plan.local_branch` (`pr-N`) without upstream.
pub fn checkout(path: &str, plan: &CheckoutPlan, progress: ProgressSink) -> AppResult<String> {
    if let Some(track) = &plan.track
        && checkout_tracked(path, track, progress)?
    {
        return Ok(track.branch.clone());
    }
    checkout_pr_branch(path, plan, progress)?;
    Ok(plan.local_branch.clone())
}

/// `false` when the local branch of that name is unrelated to the remote one (nothing done).
fn checkout_tracked(path: &str, track: &TrackedBranch, progress: ProgressSink) -> AppResult<bool> {
    let remote_ref = format!("{}/{}", track.remote, track.branch);
    let (exists, tracks_it, current) = {
        let repo = Repository::open(path)?;
        let found = repo.find_branch(&track.branch, git2::BranchType::Local);
        match found {
            Ok(b) => {
                let upstream = b
                    .upstream()
                    .ok()
                    .and_then(|u| u.name().ok().flatten().map(str::to_string));
                (
                    true,
                    upstream.as_deref() == Some(remote_ref.as_str()),
                    b.is_head(),
                )
            }
            Err(_) => (false, false, false),
        }
    };
    if exists && !tracks_it {
        return Ok(false);
    }
    fetch_ref(
        path,
        &track.remote,
        &format!("refs/heads/{}", track.branch),
        Some(&format!("refs/remotes/{remote_ref}")),
        progress,
    )?;
    if !exists {
        git(path, &["switch", "--track", &remote_ref])?;
    } else if current {
        git(path, &["merge", "--ff-only", &remote_ref])?;
    } else {
        checkout_branch(path, &track.branch)?;
        // Local commits or a divergence must not make the checkout fail: leave them as they are.
        let _ = git(path, &["merge", "--ff-only", &remote_ref]);
    }
    Ok(true)
}

/// Fetches the head of the pull request into `plan.local_branch` (created or force-updated) and
/// switches to it. When that branch is already checked out it is fast-forwarded instead, since
/// git refuses to overwrite the current branch with a fetch.
fn checkout_pr_branch(path: &str, plan: &CheckoutPlan, progress: ProgressSink) -> AppResult<()> {
    let on_it = Repository::open(path)?
        .head()
        .ok()
        .filter(|h| h.is_branch())
        .and_then(|h| h.shorthand().ok().map(str::to_string))
        .is_some_and(|b| b == plan.local_branch);
    if on_it {
        fetch_ref(path, &plan.source, &plan.src_ref, None, progress)?;
        run_git(path, &["merge", "--ff-only", "FETCH_HEAD"], None)?;
        return Ok(());
    }
    let dest = format!("refs/heads/{}", plan.local_branch);
    fetch_ref(path, &plan.source, &plan.src_ref, Some(&dest), progress)?;
    checkout_branch(path, &plan.local_branch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::remote::Progress;
    use crate::git::test_utils::{Fixture, bare_remote};

    fn nop() -> impl FnMut(Progress) {
        |_| {}
    }

    fn plan() -> CheckoutPlan {
        CheckoutPlan {
            source: "origin".into(),
            src_ref: "refs/pull/7/head".into(),
            local_branch: "pr-7".into(),
            track: None,
        }
    }

    fn tracked_plan() -> CheckoutPlan {
        CheckoutPlan {
            track: Some(TrackedBranch {
                remote: "origin".into(),
                branch: "feat".into(),
            }),
            ..plan()
        }
    }

    /// Like `setup`, with the PR head also pushed as the branch `feat` of origin.
    fn setup_tracked() -> (Fixture, tempfile::TempDir, git2::Oid) {
        let (work, origin, head) = setup();
        run_git(
            work.path_str(),
            &["push", "origin", &format!("{head}:refs/heads/feat")],
            None,
        )
        .unwrap();
        (work, origin, head)
    }

    fn upstream_of(work: &Fixture, branch: &str) -> Option<String> {
        let b = work
            .repo
            .find_branch(branch, git2::BranchType::Local)
            .unwrap();
        b.upstream()
            .ok()
            .and_then(|u| u.name().ok().flatten().map(str::to_string))
    }

    #[test]
    fn same_repo_pull_requests_get_a_tracking_branch_named_like_the_source() {
        let (work, _origin, head) = setup_tracked();
        let name = checkout(work.path_str(), &tracked_plan(), &mut nop()).unwrap();
        assert_eq!(name, "feat");
        let repo = Repository::open(work.path_str()).unwrap();
        assert_eq!(repo.head().unwrap().shorthand().ok(), Some("feat"));
        assert_eq!(repo.head().unwrap().target(), Some(head));
        assert_eq!(upstream_of(&work, "feat").as_deref(), Some("origin/feat"));
        assert!(repo.find_branch("pr-7", git2::BranchType::Local).is_err());
    }

    #[test]
    fn reuses_a_local_branch_that_already_tracks_the_source() {
        let (work, _origin, head) = setup_tracked();
        checkout(work.path_str(), &tracked_plan(), &mut nop()).unwrap();
        run_git(work.path_str(), &["switch", "-q", "main"], None).unwrap();
        run_git(work.path_str(), &["branch", "-f", "feat", "main"], None).unwrap();
        let name = checkout(work.path_str(), &tracked_plan(), &mut nop()).unwrap();
        assert_eq!(name, "feat");
        let repo = Repository::open(work.path_str()).unwrap();
        // Fast-forwarded to the remote head.
        assert_eq!(repo.head().unwrap().target(), Some(head));
    }

    #[test]
    fn falls_back_to_pr_branch_when_the_name_is_unrelated() {
        let (work, _origin, head) = setup_tracked();
        let base = work.repo.head().unwrap().target().unwrap();
        work.branch("feat", base);
        let name = checkout(work.path_str(), &tracked_plan(), &mut nop()).unwrap();
        assert_eq!(name, "pr-7");
        let repo = Repository::open(work.path_str()).unwrap();
        assert_eq!(repo.head().unwrap().shorthand().ok(), Some("pr-7"));
        assert_eq!(repo.head().unwrap().target(), Some(head));
        assert_eq!(upstream_of(&work, "pr-7"), None);
        // The unrelated branch is untouched.
        assert_eq!(
            repo.find_branch("feat", git2::BranchType::Local)
                .unwrap()
                .get()
                .target(),
            Some(base)
        );
    }

    #[test]
    fn forks_stay_on_the_pr_branch_without_upstream() {
        let (work, _origin, _head) = setup_tracked();
        let name = checkout(work.path_str(), &plan(), &mut nop()).unwrap();
        assert_eq!(name, "pr-7");
        assert_eq!(upstream_of(&work, "pr-7"), None);
    }

    /// A clone whose origin has a PR head ref `refs/pull/7/head` one commit ahead of `main`.
    fn setup() -> (Fixture, tempfile::TempDir, git2::Oid) {
        let origin = bare_remote();
        let work = Fixture::new();
        work.add_origin(&origin);
        work.commit("a.txt", "1\n", "one");
        run_git(work.path_str(), &["push", "origin", "main"], None).unwrap();
        let head = work.commit("b.txt", "pr\n", "pr work");
        run_git(
            work.path_str(),
            &["push", "origin", &format!("{head}:refs/pull/7/head")],
            None,
        )
        .unwrap();
        run_git(work.path_str(), &["reset", "--hard", "HEAD~1"], None).unwrap();
        (work, origin, head)
    }

    #[test]
    fn creates_the_local_branch_and_switches_to_it() {
        let (work, _origin, head) = setup();
        checkout(work.path_str(), &plan(), &mut nop()).unwrap();
        let repo = Repository::open(work.path_str()).unwrap();
        assert_eq!(repo.head().unwrap().shorthand().ok(), Some("pr-7"));
        assert_eq!(repo.head().unwrap().target(), Some(head));
    }

    #[test]
    fn force_updates_an_existing_local_branch() {
        let (work, _origin, head) = setup();
        let base = work.repo.head().unwrap().target().unwrap();
        work.branch("pr-7", base);
        checkout(work.path_str(), &plan(), &mut nop()).unwrap();
        let repo = Repository::open(work.path_str()).unwrap();
        assert_eq!(repo.head().unwrap().shorthand().ok(), Some("pr-7"));
        assert_eq!(repo.head().unwrap().target(), Some(head));
    }

    #[test]
    fn fast_forwards_the_branch_that_is_checked_out() {
        let (work, _origin, head) = setup();
        checkout(work.path_str(), &plan(), &mut nop()).unwrap();
        // The PR moves on upstream; the branch is the current one.
        let next = work.commit("c.txt", "more\n", "more pr work");
        run_git(
            work.path_str(),
            &["push", "origin", &format!("{next}:refs/pull/7/head")],
            None,
        )
        .unwrap();
        run_git(
            work.path_str(),
            &["reset", "--hard", &head.to_string()],
            None,
        )
        .unwrap();
        checkout(work.path_str(), &plan(), &mut nop()).unwrap();
        let repo = Repository::open(work.path_str()).unwrap();
        assert_eq!(repo.head().unwrap().target(), Some(next));
    }

    #[test]
    fn reports_a_missing_pull_request_ref() {
        let (work, _origin, _) = setup();
        let mut missing = plan();
        missing.src_ref = "refs/pull/99/head".into();
        assert!(checkout(work.path_str(), &missing, &mut nop()).is_err());
    }
}
