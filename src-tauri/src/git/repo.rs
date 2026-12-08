//! Opening repositories and reading basic HEAD information.

use std::path::Path;

use git2::Repository;
use serde::Serialize;

use crate::error::{AppError, AppResult};

/// Summary of an opened repository.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoInfo {
    /// Working directory root, with forward slashes and no trailing slash.
    pub path: String,
    /// Folder name of the working directory.
    pub name: String,
    /// Current branch name, `None` when HEAD is detached.
    pub head: Option<String>,
    /// Commit id HEAD points at, `None` for an unborn branch.
    pub head_sha: Option<String>,
    pub is_detached: bool,
}

/// Normalizes a path to forward slashes without a trailing slash.
pub fn normalize_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let trimmed = s.trim_end_matches('/');
    if trimmed.is_empty() {
        s
    } else {
        trimmed.to_string()
    }
}

/// Opens the repository containing `path` (searching upwards) and returns its summary.
pub fn open_repo(path: &str) -> AppResult<RepoInfo> {
    let repo = Repository::discover(path).map_err(|e| {
        if e.code() == git2::ErrorCode::NotFound {
            AppError::Git(format!("not a git repository: {path}"))
        } else {
            AppError::from(e)
        }
    })?;
    if repo.is_bare() {
        return Err(AppError::Git(format!(
            "bare repositories are not supported: {path}"
        )));
    }
    let workdir = repo
        .workdir()
        .ok_or_else(|| AppError::Git(format!("repository has no working directory: {path}")))?;
    let normalized = normalize_path(workdir);
    let name = Path::new(&normalized)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| normalized.clone());

    let (head, head_sha, is_detached) = match repo.head() {
        Ok(reference) => {
            let sha = reference.target().map(|oid| oid.to_string());
            if reference.is_branch() {
                (reference.shorthand().ok().map(str::to_string), sha, false)
            } else {
                (None, sha, true)
            }
        }
        // Unborn branch: HEAD is a symbolic ref to a branch without commits.
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => {
            let head = repo
                .find_reference("HEAD")
                .ok()
                .and_then(|r| r.symbolic_target().ok().flatten().map(str::to_string))
                .map(|t| t.trim_start_matches("refs/heads/").to_string());
            (head, None, false)
        }
        Err(e) => return Err(e.into()),
    };

    Ok(RepoInfo {
        path: normalized,
        name,
        head,
        head_sha,
        is_detached,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;

    /// Compares paths by identity: temp dirs may be reported with 8.3 short
    /// names on Windows (e.g. `RUNNER~1`) while libgit2 returns long names.
    fn assert_same_dir(actual: &str, expected: &std::path::Path) {
        assert_eq!(
            std::fs::canonicalize(actual).unwrap(),
            std::fs::canonicalize(expected).unwrap()
        );
    }

    #[test]
    fn opens_a_normal_repo() {
        let fx = Fixture::new();
        let oid = fx.commit("a.txt", "one", "first");
        let info = open_repo(fx.path_str()).unwrap();
        assert_same_dir(&info.path, fx.dir.path());
        assert!(!info.path.contains('\\'));
        assert_eq!(
            info.name,
            fx.dir.path().file_name().unwrap().to_string_lossy()
        );
        assert_eq!(info.head.as_deref(), Some("main"));
        assert_eq!(info.head_sha, Some(oid.to_string()));
        assert!(!info.is_detached);
    }

    #[test]
    fn discovers_from_a_subdirectory() {
        let fx = Fixture::new();
        fx.commit("a.txt", "one", "first");
        let sub = fx.dir.path().join("deep/er");
        std::fs::create_dir_all(&sub).unwrap();
        let info = open_repo(&sub.to_string_lossy()).unwrap();
        assert_same_dir(&info.path, fx.dir.path());
    }

    #[test]
    fn reports_detached_head() {
        let fx = Fixture::new();
        let oid = fx.commit("a.txt", "one", "first");
        fx.repo.set_head_detached(oid).unwrap();
        let info = open_repo(fx.path_str()).unwrap();
        assert!(info.is_detached);
        assert_eq!(info.head, None);
        assert_eq!(info.head_sha, Some(oid.to_string()));
    }

    #[test]
    fn handles_unborn_branch() {
        let fx = Fixture::new();
        let info = open_repo(fx.path_str()).unwrap();
        assert_eq!(info.head.as_deref(), Some("main"));
        assert_eq!(info.head_sha, None);
        assert!(!info.is_detached);
    }

    #[test]
    fn rejects_bare_repos() {
        let dir = tempfile::tempdir().unwrap();
        Repository::init_bare(dir.path()).unwrap();
        let err = open_repo(&dir.path().to_string_lossy()).unwrap_err();
        assert!(err.to_string().contains("bare"));
    }

    #[test]
    fn rejects_non_repositories() {
        let dir = tempfile::tempdir().unwrap();
        let err = open_repo(&dir.path().to_string_lossy()).unwrap_err();
        assert!(matches!(err, AppError::Git(_)));
        assert!(err.to_string().contains("not a git repository"));
    }
}
