//! Finds the local repositories whose remotes point to hosting repositories, so the repository
//! browser can offer "Open" instead of "Clone".

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::hosting::location_key;

/// Folders looked at inside the default clone folder.
const MAX_SCANNED: usize = 300;

/// A local repository and the hosting repositories its remotes point to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalClone {
    pub path: String,
    /// [`location_key`] of each remote URL.
    pub keys: Vec<String>,
}

/// Keys of the remotes of the repository at `path`; empty when it is not a repository.
fn remote_keys(path: &Path) -> Vec<String> {
    let Ok(repo) = git2::Repository::open(path) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    if let Ok(names) = repo.remotes() {
        for name in names.iter().flatten().flatten() {
            let url = repo
                .find_remote(name)
                .ok()
                .and_then(|r| r.url().ok().map(str::to_string));
            if let Some(key) = url.as_deref().and_then(location_key)
                && !keys.contains(&key)
            {
                keys.push(key);
            }
        }
    }
    keys
}

/// Repositories directly inside `folder`.
fn children(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(".git").exists())
        .collect();
    found.sort();
    found.truncate(MAX_SCANNED);
    found
}

/// Local clones among `known` repositories (recents) and the repositories directly inside
/// `folder` (the default clone folder). Repositories without a recognisable remote are skipped.
pub fn scan(known: &[String], folder: Option<&Path>) -> Vec<LocalClone> {
    let mut paths: Vec<PathBuf> = known.iter().map(PathBuf::from).collect();
    if let Some(folder) = folder {
        paths.extend(children(folder));
    }
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for path in paths {
        let shown = path.to_string_lossy().replace('\\', "/");
        let norm = shown.trim_end_matches('/').to_lowercase();
        if seen.contains(&norm) {
            continue;
        }
        seen.push(norm);
        let keys = remote_keys(&path);
        if !keys.is_empty() {
            out.push(LocalClone {
                path: path.to_string_lossy().into_owned(),
                keys,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn repo_with(dir: &Path, name: &str, urls: &[(&str, &str)]) -> String {
        let path = dir.join(name);
        let repo = git2::Repository::init(&path).unwrap();
        for (remote, url) in urls {
            repo.remote(remote, url).unwrap();
        }
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn finds_recents_and_children_of_the_clone_folder() {
        let tmp = TempDir::new().unwrap();
        let recent = repo_with(
            tmp.path(),
            "elsewhere",
            &[("origin", "git@github.com:octo/hello.git")],
        );
        let projects = tmp.path().join("projects");
        std::fs::create_dir(&projects).unwrap();
        repo_with(
            &projects,
            "tool",
            &[
                ("origin", "https://gitlab.com/grp/tool.git"),
                ("up", "https://gitlab.com/up/tool"),
            ],
        );
        repo_with(&projects, "no-remote", &[]);
        repo_with(&projects, "local-remote", &[("origin", "/srv/git/x.git")]);
        std::fs::create_dir(projects.join("plain-folder")).unwrap();

        let found = scan(std::slice::from_ref(&recent), Some(&projects));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].path, recent);
        assert_eq!(found[0].keys, vec!["github.com/octo/hello"]);
        assert!(found[1].path.ends_with("tool"));
        assert_eq!(
            found[1].keys,
            vec!["gitlab.com/grp/tool", "gitlab.com/up/tool"]
        );
    }

    #[test]
    fn a_repository_listed_twice_is_reported_once() {
        let tmp = TempDir::new().unwrap();
        let path = repo_with(tmp.path(), "r", &[("origin", "https://github.com/a/b")]);
        let found = scan(&[path.clone(), path], Some(tmp.path()));
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn missing_paths_and_folders_are_ignored() {
        let tmp = TempDir::new().unwrap();
        let gone = tmp.path().join("gone").to_string_lossy().into_owned();
        assert!(scan(&[gone], Some(&tmp.path().join("nope"))).is_empty());
    }
}
