//! Creating commits (through the git CLI) and reading commit-related configuration.

use git2::Repository;
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::cli::run_git;
use crate::git::journal::{self, JournalKind};

/// Identity git will use for the next commit, from the repository configuration.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommitIdentity {
    pub name: Option<String>,
    pub email: Option<String>,
}

/// Creates a commit from the index (or amends HEAD) and returns its sha.
/// The message goes through stdin so hooks, signing and user config apply.
pub fn commit(path: &str, message: &str, amend: bool) -> AppResult<String> {
    let message = message.trim_end();
    if message.trim().is_empty() || message.lines().next().is_none_or(|l| l.trim().is_empty()) {
        return Err(AppError::Other("the commit summary cannot be empty".into()));
    }
    let mut args = vec!["commit", "-F", "-"];
    if amend {
        args.push("--amend");
    }
    let mut text = message.to_string();
    text.push('\n');
    let kind = if amend {
        JournalKind::Amend
    } else {
        JournalKind::Commit
    };
    journal::tracked(path, kind, || {
        run_git(path, &args, Some(text.as_bytes())).map(|_| ())
    })?;
    let repo = Repository::open(path)?;
    let sha = repo.head()?.peel_to_commit()?.id().to_string();
    Ok(sha)
}

/// Full message of HEAD (to prefill an amend), `None` when there are no commits.
pub fn last_commit_message(path: &str) -> AppResult<Option<String>> {
    let repo = Repository::open(path)?;
    let commit = match repo.head() {
        Ok(head) => head.peel_to_commit()?,
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    Ok(Some(
        String::from_utf8_lossy(commit.message_bytes())
            .trim_end()
            .to_string(),
    ))
}

/// `user.name` and `user.email` as git would resolve them for this repository.
pub fn commit_identity(path: &str) -> AppResult<CommitIdentity> {
    let repo = Repository::open(path)?;
    let config = repo.config()?.snapshot()?;
    let read = |key: &str| {
        config
            .get_string(key)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    Ok(CommitIdentity {
        name: read("user.name"),
        email: read("user.email"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::staging::{stage_files, unstage_files};
    use crate::git::status::get_status;
    use crate::git::test_utils::Fixture;

    fn write(fx: &Fixture, file: &str, content: &str) {
        std::fs::write(fx.dir.path().join(file), content).unwrap();
    }

    #[test]
    fn commits_staged_changes_with_multiline_message() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        write(&fx, "a.txt", "2\n");
        write(&fx, "b.txt", "unstaged\n");
        stage_files(fx.path_str(), &["a.txt".to_string()]).unwrap();
        let sha = commit(fx.path_str(), "second\n\nbody line\n", false).unwrap();
        let c = fx
            .repo
            .find_commit(git2::Oid::from_str(&sha).unwrap())
            .unwrap();
        assert_eq!(c.message().unwrap(), "second\n\nbody line\n");
        assert_eq!(c.author().name_bytes(), b"Tester");
        assert_eq!(c.parent_count(), 1);
        let s = get_status(fx.path_str()).unwrap();
        assert!(s.staged.is_empty());
        assert_eq!(s.unstaged[0].path, "b.txt");
    }

    #[test]
    fn root_commit_on_unborn_head() {
        let fx = Fixture::new();
        write(&fx, "a.txt", "1\n");
        stage_files(fx.path_str(), &["a.txt".to_string()]).unwrap();
        assert_eq!(last_commit_message(fx.path_str()).unwrap(), None);
        let sha = commit(fx.path_str(), "initial", false).unwrap();
        assert_eq!(sha.len(), 40);
        assert_eq!(
            last_commit_message(fx.path_str()).unwrap().as_deref(),
            Some("initial")
        );
    }

    #[test]
    fn rejects_empty_summary_and_nothing_to_commit() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        assert!(commit(fx.path_str(), "   \n", false).is_err());
        assert!(commit(fx.path_str(), "\nbody only", false).is_err());
        // Nothing staged: git reports it and we surface its output.
        let err = commit(fx.path_str(), "empty", false).unwrap_err();
        assert!(matches!(err, AppError::Git(m) if !m.is_empty()));
    }

    #[test]
    fn amend_rewrites_head() {
        let fx = Fixture::new();
        let first = fx.commit("a.txt", "1\n", "first");
        write(&fx, "a.txt", "2\n");
        stage_files(fx.path_str(), &["a.txt".to_string()]).unwrap();
        let sha = commit(fx.path_str(), "first (amended)", true).unwrap();
        assert_ne!(sha, first.to_string());
        let head = fx.repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.id().to_string(), sha);
        assert_eq!(head.parent_count(), 0);
        assert_eq!(head.message().unwrap(), "first (amended)\n");
        // Message-only amend with nothing staged works too.
        let again = commit(fx.path_str(), "reworded", true).unwrap();
        assert_ne!(again, sha);
        unstage_files(fx.path_str(), &[]).unwrap();
    }

    #[test]
    fn reads_last_message_and_identity() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "subject\n\nbody");
        assert_eq!(
            last_commit_message(fx.path_str()).unwrap().as_deref(),
            Some("subject\n\nbody")
        );
        let id = commit_identity(fx.path_str()).unwrap();
        assert_eq!(id.name.as_deref(), Some("Tester"));
        assert_eq!(id.email.as_deref(), Some("tester@example.com"));
    }

    #[test]
    fn failing_hook_output_is_reported() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        let hooks = fx.dir.path().join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        let hook = hooks.join("pre-commit");
        std::fs::write(
            &hook,
            "#!/bin/sh\necho 'lint failed: bad style' >&2\nexit 1\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        write(&fx, "a.txt", "2\n");
        stage_files(fx.path_str(), &["a.txt".to_string()]).unwrap();
        let err = commit(fx.path_str(), "blocked", false).unwrap_err();
        assert!(err.to_string().contains("lint failed: bad style"), "{err}");
    }
}
