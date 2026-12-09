//! Checking out the head of a pull request as a local branch.

use git2::Repository;

use crate::error::AppResult;
use crate::git::cli::run_git;
use crate::git::ops::checkout_branch;
use crate::git::remote::{ProgressSink, fetch_ref};
use crate::integrations::pullrequest::CheckoutPlan;

/// Fetches the head of the pull request into `plan.local_branch` (created or force-updated) and
/// switches to it. When that branch is already checked out it is fast-forwarded instead, since
/// git refuses to overwrite the current branch with a fetch.
pub fn checkout(path: &str, plan: &CheckoutPlan, progress: ProgressSink) -> AppResult<()> {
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
        }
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
