//! Submodules: listing with their state, and init / update through the system git CLI.

use std::path::Path;

use git2::{Repository, SubmoduleIgnore, SubmoduleStatus};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::cli::run_git_streaming;
use crate::git::remote::{NETWORK_TIMEOUT, classify};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SubmoduleState {
    /// Checked out at the recorded commit with a clean working tree.
    UpToDate,
    /// Its working tree has local changes.
    Modified,
    /// Not cloned / initialized yet.
    Uninitialized,
    /// Checked out at a commit other than the one the superproject records.
    OutOfSync,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubmoduleInfo {
    pub name: String,
    /// Path relative to the repository root (`/` separated).
    pub path: String,
    /// Absolute path of its working directory (forward slashes).
    pub abs_path: String,
    pub url: Option<String>,
    /// Commit the superproject records (index, falling back to HEAD).
    pub recorded_sha: Option<String>,
    /// Commit currently checked out in the submodule.
    pub checked_out_sha: Option<String>,
    pub state: SubmoduleState,
}

fn state_of(status: SubmoduleStatus) -> SubmoduleState {
    if status.contains(SubmoduleStatus::WD_UNINITIALIZED) {
        SubmoduleState::Uninitialized
    } else if status.contains(SubmoduleStatus::WD_MODIFIED) {
        SubmoduleState::OutOfSync
    } else if status.intersects(
        SubmoduleStatus::WD_INDEX_MODIFIED
            | SubmoduleStatus::WD_WD_MODIFIED
            | SubmoduleStatus::WD_UNTRACKED,
    ) {
        SubmoduleState::Modified
    } else {
        SubmoduleState::UpToDate
    }
}

/// Lists the submodules of the repository at `path`.
pub fn list_submodules(path: &str) -> AppResult<Vec<SubmoduleInfo>> {
    let repo = Repository::open(path)?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| AppError::Other("the repository has no working directory".into()))?
        .to_path_buf();
    let mut out = Vec::new();
    for sub in repo.submodules()? {
        let name = sub.name().unwrap_or_default().to_string();
        let status = repo.submodule_status(&name, SubmoduleIgnore::Unspecified)?;
        let rel = sub.path().to_string_lossy().replace('\\', "/");
        out.push(SubmoduleInfo {
            abs_path: crate::git::repo::normalize_path(&workdir.join(&rel)),
            path: rel,
            url: sub.url().ok().flatten().map(str::to_string),
            recorded_sha: sub
                .index_id()
                .or_else(|| sub.head_id())
                .map(|o| o.to_string()),
            checked_out_sha: sub.workdir_id().map(|o| o.to_string()),
            state: state_of(status),
            name,
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// Rejects anything that is not one of the repository's submodule paths.
fn known_path(path: &str, submodule: &str) -> AppResult<()> {
    if list_submodules(path)?.iter().any(|s| s.path == submodule) {
        Ok(())
    } else {
        Err(AppError::Other(format!("not a submodule: {submodule}")))
    }
}

/// `git submodule update [--init] --recursive -- <submodule>`.
fn update_with(path: &str, submodule: &str, init: bool, env: &[(&str, &str)]) -> AppResult<()> {
    known_path(path, submodule)?;
    let mut args = vec!["submodule", "update", "--recursive"];
    if init {
        args.push("--init");
    }
    args.extend(["--", submodule]);
    run_git_streaming(path, &args, env, Some(NETWORK_TIMEOUT), &mut |_| false)
        .map(|_| ())
        .map_err(classify)
}

/// Initializes (when needed) and updates `submodule` to the commit the superproject records.
pub fn init_update_submodule(path: &str, submodule: &str) -> AppResult<()> {
    update_with(path, submodule, true, &[])
}

/// Updates an already initialized `submodule` to the recorded commit.
pub fn update_submodule(path: &str, submodule: &str) -> AppResult<()> {
    update_with(path, submodule, false, &[])
}

/// Absolute working directory of `submodule`, to open it as a repository.
pub fn submodule_workdir(path: &str, submodule: &str) -> AppResult<String> {
    list_submodules(path)?
        .into_iter()
        .find(|s| s.path == submodule)
        .map(|s| s.abs_path)
        .filter(|p| Path::new(p).join(".git").exists())
        .ok_or_else(|| AppError::Other(format!("submodule not initialized: {submodule}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::cli::{run_git, run_git_env};
    use crate::git::diff::commit_detail;
    use crate::git::status::{get_status, get_working_diff};
    use crate::git::test_utils::Fixture;

    /// Recent git refuses `file://` submodule transports unless told otherwise. The
    /// identity covers commits made inside the cloned submodule, which has no local config
    /// (CI runners have no global identity either).
    const ALLOW_FILE: [(&str, &str); 7] = [
        ("GIT_CONFIG_COUNT", "3"),
        ("GIT_CONFIG_KEY_0", "protocol.file.allow"),
        ("GIT_CONFIG_VALUE_0", "always"),
        ("GIT_CONFIG_KEY_1", "user.name"),
        ("GIT_CONFIG_VALUE_1", "GitPurr Test"),
        ("GIT_CONFIG_KEY_2", "user.email"),
        ("GIT_CONFIG_VALUE_2", "test@gitpurr.invalid"),
    ];

    fn g(path: &str, args: &[&str]) -> String {
        run_git_env(path, args, None, &ALLOW_FILE).unwrap()
    }

    /// A superproject with one commit and a submodule `libs/dep` added from a local repository.
    fn with_submodule() -> (Fixture, Fixture) {
        let lib = Fixture::new();
        lib.commit("lib.txt", "lib 1\n", "lib one");
        let sup = Fixture::new();
        sup.commit("a.txt", "1\n", "one");
        let url = lib.path_str().replace('\\', "/");
        g(sup.path_str(), &["submodule", "add", &url, "libs/dep"]);
        g(sup.path_str(), &["commit", "-m", "add submodule"]);
        (sup, lib)
    }

    fn state(sup: &Fixture) -> SubmoduleState {
        list_submodules(sup.path_str()).unwrap()[0].state
    }

    #[test]
    fn lists_a_fresh_submodule_as_up_to_date() {
        let (sup, lib) = with_submodule();
        let subs = list_submodules(sup.path_str()).unwrap();
        assert_eq!(subs.len(), 1);
        let sub = &subs[0];
        assert_eq!(sub.path, "libs/dep");
        assert_eq!(sub.state, SubmoduleState::UpToDate);
        assert!(sub.abs_path.ends_with("libs/dep"), "{}", sub.abs_path);
        assert_eq!(
            sub.url.as_deref(),
            Some(lib.path_str().replace('\\', "/").as_str())
        );
        let head = run_git(lib.path_str(), &["rev-parse", "HEAD"], None).unwrap();
        assert_eq!(sub.recorded_sha.as_deref(), Some(head.trim()));
        assert_eq!(sub.checked_out_sha, sub.recorded_sha);
    }

    #[test]
    fn detects_modified_and_out_of_sync_states() {
        let (sup, _lib) = with_submodule();
        let dep = format!("{}/libs/dep", sup.path_str());
        std::fs::write(format!("{dep}/lib.txt"), "edited\n").unwrap();
        assert_eq!(state(&sup), SubmoduleState::Modified);
        g(&dep, &["commit", "-am", "lib two"]);
        assert_eq!(state(&sup), SubmoduleState::OutOfSync);
        // `update` goes back to the recorded commit.
        update_with(sup.path_str(), "libs/dep", false, &ALLOW_FILE).unwrap();
        assert_eq!(state(&sup), SubmoduleState::UpToDate);
    }

    #[test]
    fn init_update_clones_an_uninitialized_submodule() {
        let (sup, _lib) = with_submodule();
        let copy = tempfile::tempdir().unwrap();
        let target = copy.path().to_str().unwrap();
        g(target, &["clone", sup.path_str(), "."]);
        assert_eq!(
            list_submodules(target).unwrap()[0].state,
            SubmoduleState::Uninitialized
        );
        assert!(submodule_workdir(target, "libs/dep").is_err());
        update_with(target, "libs/dep", true, &ALLOW_FILE).unwrap();
        let sub = &list_submodules(target).unwrap()[0];
        assert_eq!(sub.state, SubmoduleState::UpToDate);
        assert!(copy.path().join("libs/dep/lib.txt").exists());
        assert!(
            submodule_workdir(target, "libs/dep")
                .unwrap()
                .ends_with("libs/dep")
        );
    }

    #[test]
    fn rejects_unknown_submodule_paths() {
        let (sup, _lib) = with_submodule();
        assert!(init_update_submodule(sup.path_str(), "nope").is_err());
        assert!(update_submodule(sup.path_str(), "--foo").is_err());
    }

    #[test]
    fn a_moved_submodule_shows_as_a_commit_range_not_a_line_diff() {
        let (sup, _lib) = with_submodule();
        let dep = format!("{}/libs/dep", sup.path_str());
        let old = g(&dep, &["rev-parse", "HEAD"]).trim().to_string();
        std::fs::write(format!("{dep}/lib.txt"), "lib 2\n").unwrap();
        g(&dep, &["commit", "-am", "lib two"]);
        let new = g(&dep, &["rev-parse", "HEAD"]).trim().to_string();

        // Unstaged: the pointer differs from the index.
        let status = get_status(sup.path_str()).unwrap();
        assert_eq!(status.unstaged.len(), 1);
        let change = &status.unstaged[0];
        assert_eq!(change.path, "libs/dep");
        let range = change.submodule.as_ref().expect("submodule entry");
        assert_eq!(range.old_sha.as_deref(), Some(old.as_str()));
        assert_eq!(range.new_sha.as_deref(), Some(new.as_str()));
        assert_eq!((change.additions, change.deletions), (0, 0));
        let diff = get_working_diff(sup.path_str(), "libs/dep", false, None).unwrap();
        assert!(diff.hunks.is_empty());
        assert_eq!(diff.submodule.as_ref(), Some(range));

        // Staged and committed: same range in the status and the commit detail.
        g(sup.path_str(), &["add", "libs/dep"]);
        let staged = &get_status(sup.path_str()).unwrap().staged[0];
        assert_eq!(staged.submodule.as_ref(), Some(range));
        g(sup.path_str(), &["commit", "-m", "bump dep"]);
        let sha = g(sup.path_str(), &["rev-parse", "HEAD"]);
        let detail = commit_detail(sup.path_str(), sha.trim()).unwrap();
        assert_eq!(detail.files[0].submodule.as_ref(), Some(range));
    }
}
