//! Stash operations through the system git CLI (`stash@{n}` indexes come from `list_refs`).

use git2::{Patch, Repository};

use crate::error::{AppError, AppResult};
use crate::git::cli::run_git_env;
use crate::git::diff::{
    DiffSettings, FileChange, FileDiff, build_file_diff, changes_of, find_commit, find_delta,
    trees_diff,
};
use crate::git::ops::{NO_EDITOR, OpResult, friendly};
use crate::git::status::conflicted_paths;

/// git stash uses pathspecs like `:/` internally, which break under literal pathspecs.
const ENV: [(&str, &str); 3] = [NO_EDITOR[0], NO_EDITOR[1], ("GIT_LITERAL_PATHSPECS", "0")];

fn git(path: &str, args: &[&str]) -> AppResult<()> {
    run_git_env(path, args, None, &ENV)
        .map(|_| ())
        .map_err(friendly)
}

fn stash_count(path: &str) -> AppResult<usize> {
    let mut repo = Repository::open(path)?;
    let mut count = 0;
    repo.stash_foreach(|_, _, _| {
        count += 1;
        true
    })?;
    Ok(count)
}

fn stash_ref(path: &str, index: usize) -> AppResult<String> {
    if index >= stash_count(path)? {
        return Err(AppError::Other(format!("stash@{{{index}}} does not exist")));
    }
    Ok(format!("stash@{{{index}}}"))
}

/// Stashes the working changes. Fails with `NothingToStash` when there is nothing to save.
pub fn stash_save(
    path: &str,
    message: Option<&str>,
    include_untracked: bool,
    keep_index: bool,
    staged_only: bool,
) -> AppResult<()> {
    if staged_only && (include_untracked || keep_index) {
        return Err(AppError::Other(
            "stashing only the staged changes cannot be combined with other stash options".into(),
        ));
    }
    let before = stash_count(path)?;
    let mut args = vec!["stash", "push"];
    if staged_only {
        args.push("--staged");
    }
    if include_untracked {
        args.push("--include-untracked");
    }
    if keep_index {
        args.push("--keep-index");
    }
    let message = message.map(str::trim).filter(|m| !m.is_empty());
    if let Some(m) = message {
        args.extend(["--message", m]);
    }
    git(path, &args).map_err(|e| match e {
        AppError::Git(m) if m.contains("No staged changes") => AppError::NothingToStash(m),
        other => other,
    })?;
    if stash_count(path)? == before {
        return Err(AppError::NothingToStash("no local changes to save".into()));
    }
    Ok(())
}

/// Runs `git stash apply|pop`; leftover conflicted files are reported as `Conflicts`.
fn restore(path: &str, verb: &str, index: usize) -> AppResult<OpResult> {
    let target = stash_ref(path, index)?;
    match run_git_env(path, &["stash", verb, &target], None, &ENV) {
        Ok(_) => Ok(OpResult::OK),
        Err(e) => {
            let repo = Repository::open(path)?;
            if conflicted_paths(&repo)?.is_empty() {
                Err(friendly(e))
            } else {
                Ok(OpResult::CONFLICTS)
            }
        }
    }
}

/// Applies a stash and keeps it.
pub fn stash_apply(path: &str, index: usize) -> AppResult<OpResult> {
    restore(path, "apply", index)
}

/// Applies a stash and drops it unless it conflicts.
pub fn stash_pop(path: &str, index: usize) -> AppResult<OpResult> {
    restore(path, "pop", index)
}

pub fn stash_drop(path: &str, index: usize) -> AppResult<()> {
    let target = stash_ref(path, index)?;
    git(path, &["stash", "drop", &target])
}

/// Creates `branch_name` at the commit the stash was made on, applies the stash there and drops it.
pub fn stash_branch(path: &str, index: usize, branch_name: &str) -> AppResult<()> {
    let target = stash_ref(path, index)?;
    git(path, &["stash", "branch", branch_name, &target])
}

/// Untracked files saved by `git stash --include-untracked`: they live in the stash's third
/// parent, a commit whose tree holds only those files.
fn untracked_tree<'r>(repo: &'r Repository, sha: &str) -> AppResult<Option<git2::Tree<'r>>> {
    let commit = find_commit(repo, sha)?;
    match commit.parent(2) {
        Ok(parent) => Ok(Some(parent.tree()?)),
        Err(_) => Ok(None),
    }
}

/// Untracked files stored in the stash commit `sha` (empty when it has none). The tracked
/// changes are the commit's regular diff.
pub fn stash_untracked_files(path: &str, sha: &str) -> AppResult<Vec<FileChange>> {
    let repo = Repository::open(path)?;
    let Some(tree) = untracked_tree(&repo, sha)? else {
        return Ok(Vec::new());
    };
    let diff = trees_diff(&repo, None, &tree, DiffSettings::new(Some(0), None))?;
    Ok(changes_of(&repo, &diff)?.0)
}

/// Line diff of one untracked file of the stash commit `sha`.
pub fn stash_untracked_diff(
    path: &str,
    sha: &str,
    file_path: &str,
    settings: DiffSettings,
) -> AppResult<FileDiff> {
    let repo = Repository::open(path)?;
    let tree = untracked_tree(&repo, sha)?
        .ok_or_else(|| AppError::Other("the stash has no untracked files".into()))?;
    let diff = trees_diff(&repo, None, &tree, settings)?;
    let idx = find_delta(&diff, file_path)
        .ok_or_else(|| AppError::Other(format!("file not in the stash: {file_path}")))?;
    let Some(patch) = Patch::from_diff(&diff, idx)? else {
        return Err(AppError::Other(format!("no diff for: {file_path}")));
    };
    build_file_diff(&patch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::cli::run_git;
    use crate::git::refs::list_refs;
    use crate::git::test_utils::Fixture;

    fn repo_with_commit() -> Fixture {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "one");
        fx
    }

    fn write(fx: &Fixture, file: &str, content: &str) {
        std::fs::write(fx.dir.path().join(file), content).unwrap();
    }

    fn read(fx: &Fixture, file: &str) -> String {
        std::fs::read_to_string(fx.dir.path().join(file)).unwrap()
    }

    fn stashes(fx: &Fixture) -> Vec<String> {
        list_refs(fx.path_str())
            .unwrap()
            .stashes
            .into_iter()
            .map(|s| s.message)
            .collect()
    }

    #[test]
    fn saves_with_message_and_cleans_the_worktree() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "dirty\n");
        stash_save(fx.path_str(), Some("wip a"), false, false, false).unwrap();
        assert_eq!(read(&fx, "a.txt"), "1\n");
        let list = stashes(&fx);
        assert_eq!(list.len(), 1);
        assert!(list[0].contains("wip a"), "{list:?}");
    }

    #[test]
    fn nothing_to_stash_is_a_dedicated_error() {
        let fx = repo_with_commit();
        let err = stash_save(fx.path_str(), None, false, false, false).unwrap_err();
        assert_eq!(err.kind(), "nothingToStash");
        // Untracked files are ignored without --include-untracked.
        write(&fx, "new.txt", "x\n");
        let err = stash_save(fx.path_str(), None, false, false, false).unwrap_err();
        assert_eq!(err.kind(), "nothingToStash");
    }

    #[test]
    fn includes_untracked_files_on_request() {
        let fx = repo_with_commit();
        write(&fx, "new.txt", "x\n");
        stash_save(fx.path_str(), None, true, false, false).unwrap();
        assert!(!fx.dir.path().join("new.txt").exists());
        stash_pop(fx.path_str(), 0).unwrap();
        assert_eq!(read(&fx, "new.txt"), "x\n");
    }

    #[test]
    fn keep_index_leaves_staged_changes_in_place() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "staged\n");
        run_git(fx.path_str(), &["add", "a.txt"], None).unwrap();
        stash_save(fx.path_str(), None, false, true, false).unwrap();
        assert_eq!(read(&fx, "a.txt"), "staged\n");
        assert_eq!(stashes(&fx).len(), 1);
    }

    #[test]
    fn apply_keeps_the_stash_and_pop_removes_it() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "dirty\n");
        stash_save(fx.path_str(), None, false, false, false).unwrap();
        assert_eq!(stash_apply(fx.path_str(), 0).unwrap(), OpResult::OK);
        assert_eq!(read(&fx, "a.txt"), "dirty\n");
        assert_eq!(stashes(&fx).len(), 1);
        run_git(fx.path_str(), &["checkout", "--", "a.txt"], None).unwrap();
        assert_eq!(stash_pop(fx.path_str(), 0).unwrap(), OpResult::OK);
        assert_eq!(read(&fx, "a.txt"), "dirty\n");
        assert!(stashes(&fx).is_empty());
    }

    #[test]
    fn pop_picks_the_requested_index() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "first\n");
        stash_save(fx.path_str(), Some("first"), false, false, false).unwrap();
        write(&fx, "a.txt", "second\n");
        stash_save(fx.path_str(), Some("second"), false, false, false).unwrap();
        stash_pop(fx.path_str(), 1).unwrap();
        assert_eq!(read(&fx, "a.txt"), "first\n");
        let left = stashes(&fx);
        assert_eq!(left.len(), 1);
        assert!(left[0].contains("second"));
    }

    #[test]
    fn pop_with_conflicts_keeps_the_stash() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "stashed\n");
        stash_save(fx.path_str(), None, false, false, false).unwrap();
        fx.commit("a.txt", "committed\n", "two");
        let out = stash_pop(fx.path_str(), 0).unwrap();
        assert_eq!(out, OpResult::CONFLICTS);
        assert_eq!(stashes(&fx).len(), 1);
    }

    #[test]
    fn apply_over_dirty_files_is_a_dirty_worktree_error() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "stashed\n");
        stash_save(fx.path_str(), None, false, false, false).unwrap();
        write(&fx, "a.txt", "local edit\n");
        let err = stash_apply(fx.path_str(), 0).unwrap_err();
        assert_eq!(err.kind(), "dirtyWorktree", "{err:?}");
    }

    #[test]
    fn drops_a_stash() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "dirty\n");
        stash_save(fx.path_str(), None, false, false, false).unwrap();
        stash_drop(fx.path_str(), 0).unwrap();
        assert!(stashes(&fx).is_empty());
        assert!(stash_drop(fx.path_str(), 0).is_err());
        assert!(stash_pop(fx.path_str(), 3).is_err());
    }

    #[test]
    fn creates_a_branch_from_a_stash() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "dirty\n");
        stash_save(fx.path_str(), None, false, false, false).unwrap();
        fx.commit("b.txt", "2\n", "two");
        stash_branch(fx.path_str(), 0, "from-stash").unwrap();
        let head = run_git(fx.path_str(), &["branch", "--show-current"], None).unwrap();
        assert_eq!(head.trim(), "from-stash");
        assert_eq!(read(&fx, "a.txt"), "dirty\n");
        assert!(stashes(&fx).is_empty());
    }

    #[test]
    fn staged_only_leaves_unstaged_changes_in_the_worktree() {
        let fx = repo_with_commit();
        fx.commit("b.txt", "b\n", "two");
        write(&fx, "a.txt", "staged\n");
        run_git(fx.path_str(), &["add", "a.txt"], None).unwrap();
        write(&fx, "b.txt", "unstaged\n");
        stash_save(fx.path_str(), Some("only staged"), false, false, true).unwrap();
        assert_eq!(read(&fx, "a.txt"), "1\n");
        assert_eq!(read(&fx, "b.txt"), "unstaged\n");
        let list = stashes(&fx);
        assert_eq!(list.len(), 1);
        assert!(list[0].contains("only staged"), "{list:?}");
        // The stash holds just the staged file.
        let sha = list_refs(fx.path_str()).unwrap().stashes[0].sha.clone();
        let detail = crate::git::diff::commit_detail(fx.path_str(), &sha).unwrap();
        let files: Vec<&str> = detail.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(files, ["a.txt"]);
    }

    #[test]
    fn staged_only_cannot_be_combined_and_needs_staged_changes() {
        let fx = repo_with_commit();
        let p = fx.path_str();
        assert!(stash_save(p, None, true, false, true).is_err());
        assert!(stash_save(p, None, false, true, true).is_err());
        write(&fx, "a.txt", "unstaged\n");
        let err = stash_save(p, None, false, false, true).unwrap_err();
        assert_eq!(err.kind(), "nothingToStash", "{err:?}");
    }

    #[test]
    fn stash_detail_lists_tracked_and_untracked_parts() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "changed\n");
        write(&fx, "new.txt", "brand new\n");
        stash_save(fx.path_str(), None, true, false, false).unwrap();
        let sha = list_refs(fx.path_str()).unwrap().stashes[0].sha.clone();

        let detail = crate::git::diff::commit_detail(fx.path_str(), &sha).unwrap();
        assert_eq!(detail.files.len(), 1);
        assert_eq!(detail.files[0].path, "a.txt");

        let untracked = stash_untracked_files(fx.path_str(), &sha).unwrap();
        assert_eq!(untracked.len(), 1);
        assert_eq!(untracked[0].path, "new.txt");
        assert_eq!(untracked[0].additions, 1);

        let diff = stash_untracked_diff(
            fx.path_str(),
            &sha,
            "new.txt",
            DiffSettings::new(None, None),
        )
        .unwrap();
        assert_eq!(diff.hunks[0].lines[0].content, "brand new");
    }

    #[test]
    fn stash_without_untracked_files_has_no_untracked_part() {
        let fx = repo_with_commit();
        write(&fx, "a.txt", "changed\n");
        stash_save(fx.path_str(), None, false, false, false).unwrap();
        let sha = list_refs(fx.path_str()).unwrap().stashes[0].sha.clone();
        assert!(
            stash_untracked_files(fx.path_str(), &sha)
                .unwrap()
                .is_empty()
        );
        assert!(
            stash_untracked_diff(fx.path_str(), &sha, "a.txt", DiffSettings::new(None, None))
                .is_err()
        );
    }
}
