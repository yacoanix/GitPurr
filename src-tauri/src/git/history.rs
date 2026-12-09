//! History of a single file (following renames) and `git blame`.

use std::collections::HashMap;
use std::path::Path;

use git2::{BlameOptions, Commit, DiffFindOptions, DiffOptions, Oid, Repository, Sort, Tree};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::diff::{FileStatus, find_commit, path_of};
use crate::git::graph::lossy;

/// Commits examined per request before returning a partial page.
pub const MAX_SCAN: usize = 50_000;
/// Default number of entries per page.
pub const DEFAULT_PAGE: usize = 50;
/// Files with more lines are not blamed.
pub const MAX_BLAME_LINES: usize = 50_000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub sha: String,
    pub short_sha: String,
    pub summary: String,
    pub author_name: String,
    pub author_time: i64,
    /// Path of the file in this commit (the old path for deletions).
    pub path: String,
    /// Previous path when the commit renamed the file.
    pub old_path: Option<String>,
    pub status: FileStatus,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub entries: Vec<HistoryEntry>,
    /// More commits remain after this page.
    pub has_more: bool,
    /// Number of commits walked so far; pass it back to get the next page.
    pub scanned: u32,
    /// Path being tracked after the last scanned commit; pass it back with `scanned`.
    pub next_path: String,
}

fn blob_id(tree: &Tree<'_>, path: &str) -> Option<Oid> {
    tree.get_path(Path::new(path)).ok().map(|e| e.id())
}

/// The path a rename-commit took the file from, if `commit` renamed `path` from elsewhere.
fn renamed_from(repo: &Repository, commit: &Commit<'_>, path: &str) -> AppResult<Option<String>> {
    let Ok(parent) = commit.parent(0) else {
        return Ok(None);
    };
    let mut opts = DiffOptions::new();
    opts.context_lines(0);
    let mut diff = repo.diff_tree_to_tree(
        Some(&parent.tree()?),
        Some(&commit.tree()?),
        Some(&mut opts),
    )?;
    let mut find = DiffFindOptions::new();
    find.renames(true);
    diff.find_similar(Some(&mut find))?;
    for delta in diff.deltas() {
        if delta.status() == git2::Delta::Renamed
            && path_of(delta.new_file()).as_deref() == Some(path)
        {
            return Ok(path_of(delta.old_file()));
        }
    }
    Ok(None)
}

/// Commits (newest first) that changed `file_path`, following renames.
///
/// The walk starts at `start` (HEAD when `None`). Pagination is stateless: the caller
/// hands back `scanned` and `tracked_path` of the previous page, so skipped commits cost
/// only a revwalk step. Merge commits are listed only when the file differs from every parent.
pub fn file_history(
    path: &str,
    file_path: &str,
    start: Option<&str>,
    scanned: usize,
    tracked_path: Option<&str>,
    limit: usize,
) -> AppResult<HistoryPage> {
    let repo = Repository::open(path)?;
    let start_commit = match start {
        Some(sha) => find_commit(&repo, sha)?,
        None => repo
            .head()
            .map_err(|_| AppError::Other("the repository has no commits".into()))?
            .peel_to_commit()?,
    };
    let mut walk = repo.revwalk()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
    walk.push(start_commit.id())?;

    let limit = limit.max(1);
    let mut tracked = tracked_path.unwrap_or(file_path).to_string();
    let mut entries = Vec::new();
    let mut seen = 0usize;
    let mut has_more = false;
    let mut ids = walk.skip(scanned);
    let mut examined = 0usize;

    loop {
        if entries.len() >= limit || examined >= MAX_SCAN {
            has_more = ids.next().is_some();
            break;
        }
        let Some(oid) = ids.next() else { break };
        let commit = repo.find_commit(oid?)?;
        examined += 1;
        seen += 1;

        let tree = commit.tree()?;
        let here = blob_id(&tree, &tracked);
        let parent_blobs: Vec<Option<Oid>> = commit
            .parents()
            .map(|p| p.tree().map(|t| blob_id(&t, &tracked)))
            .collect::<Result<_, _>>()?;

        // History simplification: skip commits identical to one of their parents.
        if parent_blobs.contains(&here) {
            continue;
        }
        if here.is_none() && parent_blobs.iter().all(Option::is_none) {
            continue;
        }

        let (status, old_path) = if here.is_none() {
            (FileStatus::Deleted, None)
        } else if parent_blobs.first().is_none_or(Option::is_none) {
            // The file appears here: look for the path it was renamed from.
            match renamed_from(&repo, &commit, &tracked)? {
                Some(old) => (FileStatus::Renamed, Some(old)),
                None => (FileStatus::Added, None),
            }
        } else {
            (FileStatus::Modified, None)
        };

        let id = commit.id().to_string();
        entries.push(HistoryEntry {
            short_sha: id.chars().take(7).collect(),
            sha: id,
            summary: lossy(commit.summary_bytes().unwrap_or_default()),
            author_name: lossy(commit.author().name_bytes()),
            author_time: commit.author().when().seconds(),
            path: tracked.clone(),
            old_path: old_path.clone(),
            status,
        });
        if let Some(old) = old_path {
            tracked = old;
        }
    }

    Ok(HistoryPage {
        entries,
        has_more,
        scanned: (scanned + seen) as u32,
        next_path: tracked,
    })
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlameHunk {
    pub sha: String,
    pub short_sha: String,
    pub summary: String,
    pub author_name: String,
    pub author_time: i64,
    /// First line of the hunk (1-based) in the blamed file.
    pub start_line: u32,
    pub line_count: u32,
    /// The commit is a root of the history (blame could not go further back).
    pub boundary: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlameResult {
    /// Commit the file was read from.
    pub sha: String,
    pub path: String,
    pub lines: Vec<String>,
    /// Hunks in file order, covering every line.
    pub hunks: Vec<BlameHunk>,
    pub is_binary: bool,
    /// The file is too large: `lines` and `hunks` are empty.
    pub too_large: bool,
}

/// Blames `file_path` as of `sha` (HEAD when `None`).
pub fn blame_file(path: &str, file_path: &str, sha: Option<&str>) -> AppResult<BlameResult> {
    let repo = Repository::open(path)?;
    let commit = match sha {
        Some(sha) => find_commit(&repo, sha)?,
        None => repo
            .head()
            .map_err(|_| AppError::Other("the repository has no commits".into()))?
            .peel_to_commit()?,
    };
    let sha = commit.id().to_string();
    let entry = commit
        .tree()?
        .get_path(Path::new(file_path))
        .map_err(|_| AppError::Other(format!("file not in commit: {file_path}")))?;
    let blob = repo
        .find_blob(entry.id())
        .map_err(|_| AppError::Other(format!("not a file: {file_path}")))?;
    let empty = |is_binary, too_large| BlameResult {
        sha: sha.clone(),
        path: file_path.to_string(),
        lines: Vec::new(),
        hunks: Vec::new(),
        is_binary,
        too_large,
    };
    if blob.is_binary() {
        return Ok(empty(true, false));
    }
    let text = lossy(blob.content());
    let lines: Vec<String> = text
        .split_inclusive('\n')
        .map(|l| {
            let l = l.strip_suffix('\n').unwrap_or(l);
            l.strip_suffix('\r').unwrap_or(l).to_string()
        })
        .collect();
    if lines.len() > MAX_BLAME_LINES {
        return Ok(empty(false, true));
    }

    let mut opts = BlameOptions::new();
    opts.newest_commit(commit.id());
    let blame = repo.blame_file(Path::new(file_path), Some(&mut opts))?;

    let mut cache: HashMap<Oid, (String, String, i64)> = HashMap::new();
    let mut hunks = Vec::with_capacity(blame.len());
    for h in blame.iter() {
        let id = h.final_commit_id();
        let (summary, author_name, author_time) = match cache.get(&id) {
            Some(v) => v.clone(),
            None => {
                let v = match repo.find_commit(id) {
                    Ok(c) => (
                        lossy(c.summary_bytes().unwrap_or_default()),
                        lossy(c.author().name_bytes()),
                        c.author().when().seconds(),
                    ),
                    Err(_) => (String::new(), String::new(), 0),
                };
                cache.insert(id, v.clone());
                v
            }
        };
        let id = id.to_string();
        hunks.push(BlameHunk {
            short_sha: id.chars().take(7).collect(),
            sha: id,
            summary,
            author_name,
            author_time,
            start_line: h.final_start_line() as u32,
            line_count: h.lines_in_hunk() as u32,
            boundary: h.is_boundary(),
        });
    }

    Ok(BlameResult {
        sha,
        path: file_path.to_string(),
        lines,
        hunks,
        is_binary: false,
        too_large: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;

    fn shas(page: &HistoryPage) -> Vec<String> {
        page.entries.iter().map(|e| e.sha.clone()).collect()
    }

    fn rename(fx: &Fixture, from: &str, to: &str, content: &str, msg: &str) -> Oid {
        std::fs::remove_file(fx.dir.path().join(from)).unwrap();
        let mut index = fx.repo.index().unwrap();
        index.remove_path(Path::new(from)).unwrap();
        index.write().unwrap();
        fx.commit(to, content, msg)
    }

    #[test]
    fn history_lists_only_commits_touching_the_file() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1\n", "add a");
        fx.commit("b.txt", "x\n", "add b");
        let c3 = fx.commit("a.txt", "1\n2\n", "edit a");
        fx.commit("b.txt", "y\n", "edit b");
        let page = file_history(fx.path_str(), "a.txt", None, 0, None, 50).unwrap();
        assert_eq!(shas(&page), vec![c3.to_string(), c1.to_string()]);
        assert_eq!(page.entries[0].status, FileStatus::Modified);
        assert_eq!(page.entries[1].status, FileStatus::Added);
        assert!(!page.has_more);
        assert_eq!(page.entries[0].summary, "edit a");
    }

    #[test]
    fn history_follows_renames() {
        let fx = Fixture::new();
        let content: String = (0..20).map(|i| format!("line {i}\n")).collect();
        let c1 = fx.commit("old.txt", &content, "add old");
        let c2 = fx.commit("old.txt", &format!("{content}more\n"), "edit old");
        let c3 = rename(
            &fx,
            "old.txt",
            "new.txt",
            &format!("{content}more\n"),
            "rename",
        );
        let c4 = fx.commit("new.txt", &format!("{content}more\nlast\n"), "edit new");
        let page = file_history(fx.path_str(), "new.txt", None, 0, None, 50).unwrap();
        assert_eq!(
            shas(&page),
            [c4, c3, c2, c1].map(|c| c.to_string()).to_vec()
        );
        let renamed = &page.entries[1];
        assert_eq!(renamed.status, FileStatus::Renamed);
        assert_eq!(renamed.old_path.as_deref(), Some("old.txt"));
        assert_eq!(renamed.path, "new.txt");
        // Entries before the rename carry the old path (used to open their diff).
        assert_eq!(page.entries[2].path, "old.txt");
        assert_eq!(page.entries[3].path, "old.txt");
    }

    #[test]
    fn history_paginates_statelessly() {
        let fx = Fixture::new();
        let mut all = Vec::new();
        for i in 0..7 {
            all.push(fx.commit("a.txt", &format!("{i}\n"), &format!("c{i}")));
            fx.commit("other.txt", &format!("{i}\n"), &format!("o{i}"));
        }
        all.reverse();
        let first = file_history(fx.path_str(), "a.txt", None, 0, None, 3).unwrap();
        assert_eq!(first.entries.len(), 3);
        assert!(first.has_more);
        let second = file_history(
            fx.path_str(),
            "a.txt",
            None,
            first.scanned as usize,
            Some(&first.next_path),
            3,
        )
        .unwrap();
        let third = file_history(
            fx.path_str(),
            "a.txt",
            None,
            second.scanned as usize,
            Some(&second.next_path),
            3,
        )
        .unwrap();
        assert!(second.has_more);
        assert!(!third.has_more);
        let got: Vec<String> = [first, second, third].iter().flat_map(shas).collect();
        assert_eq!(got, all.iter().map(|c| c.to_string()).collect::<Vec<_>>());
    }

    #[test]
    fn history_reports_deletion_and_start_commit() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1\n", "add a");
        let c2 = fx.commit("a.txt", "2\n", "edit a");
        std::fs::remove_file(fx.dir.path().join("a.txt")).unwrap();
        let mut index = fx.repo.index().unwrap();
        index.remove_path(Path::new("a.txt")).unwrap();
        index.write().unwrap();
        let tree = fx.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = Fixture::sig();
        let parent = fx.repo.head().unwrap().peel_to_commit().unwrap();
        let c3 = fx
            .repo
            .commit(Some("HEAD"), &sig, &sig, "drop a", &tree, &[&parent])
            .unwrap();
        let page = file_history(fx.path_str(), "a.txt", None, 0, None, 50).unwrap();
        assert_eq!(page.entries[0].status, FileStatus::Deleted);
        assert_eq!(page.entries.len(), 3);
        let from_c2 =
            file_history(fx.path_str(), "a.txt", Some(&c2.to_string()), 0, None, 50).unwrap();
        assert_eq!(shas(&from_c2), vec![c2.to_string(), c1.to_string()]);
        assert!(!shas(&from_c2).contains(&c3.to_string()));
    }

    #[test]
    fn history_skips_merge_identical_to_a_parent() {
        let fx = Fixture::new();
        fx.commit("a.txt", "base\n", "base");
        crate::git::cli::run_git(fx.path_str(), &["checkout", "-q", "-b", "side"], None).unwrap();
        fx.commit("b.txt", "side\n", "side b");
        crate::git::cli::run_git(fx.path_str(), &["checkout", "-q", "main"], None).unwrap();
        let main_edit = fx.commit("a.txt", "main\n", "main a");
        crate::git::cli::run_git(
            fx.path_str(),
            &["merge", "--no-ff", "-m", "merge side", "side"],
            None,
        )
        .unwrap();
        let page = file_history(fx.path_str(), "a.txt", None, 0, None, 50).unwrap();
        assert_eq!(page.entries.len(), 2);
        assert_eq!(page.entries[0].sha, main_edit.to_string());
    }

    #[test]
    fn blame_attributes_lines_to_commits() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "one\ntwo\nthree\n", "first");
        let c2 = fx.commit("a.txt", "one\nTWO\nthree\nfour\n", "second");
        let b = blame_file(fx.path_str(), "a.txt", None).unwrap();
        assert_eq!(b.sha, c2.to_string());
        assert_eq!(b.lines, vec!["one", "TWO", "three", "four"]);
        let covered: u32 = b.hunks.iter().map(|h| h.line_count).sum();
        assert_eq!(covered, 4);
        let owner = |line: u32| {
            b.hunks
                .iter()
                .find(|h| line >= h.start_line && line < h.start_line + h.line_count)
                .unwrap()
                .sha
                .clone()
        };
        assert_eq!(owner(1), c1.to_string());
        assert_eq!(owner(2), c2.to_string());
        assert_eq!(owner(3), c1.to_string());
        assert_eq!(owner(4), c2.to_string());
        let h = &b.hunks[0];
        assert_eq!(h.author_name, "Tester");
        assert_eq!(h.summary, "first");
        assert_eq!(h.short_sha.len(), 7);
        assert!(h.boundary);

        // As of the first commit everything belongs to it.
        let old = blame_file(fx.path_str(), "a.txt", Some(&c1.to_string())).unwrap();
        assert_eq!(old.lines.len(), 3);
        assert_eq!(old.hunks.len(), 1);
        assert_eq!(old.hunks[0].sha, c1.to_string());
    }

    #[test]
    fn blame_handles_errors_binary_and_huge_files() {
        let fx = Fixture::new();
        let c = fx.commit("a.txt", "x\n", "first");
        assert!(blame_file(fx.path_str(), "missing.txt", None).is_err());
        assert!(blame_file(fx.path_str(), "a.txt", Some("deadbeef")).is_err());

        std::fs::write(fx.dir.path().join("bin.dat"), [0u8, 1, 2, 0, 255]).unwrap();
        let mut index = fx.repo.index().unwrap();
        index.add_path(Path::new("bin.dat")).unwrap();
        index.write().unwrap();
        let tree = fx.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = Fixture::sig();
        let parent = fx.repo.find_commit(c).unwrap();
        fx.repo
            .commit(Some("HEAD"), &sig, &sig, "bin", &tree, &[&parent])
            .unwrap();
        let b = blame_file(fx.path_str(), "bin.dat", None).unwrap();
        assert!(b.is_binary);
        assert!(b.hunks.is_empty());

        let big = "x\n".repeat(MAX_BLAME_LINES + 1);
        fx.commit("big.txt", &big, "big");
        let b = blame_file(fx.path_str(), "big.txt", None).unwrap();
        assert!(b.too_large);
        assert!(b.lines.is_empty());
    }

    #[test]
    fn blame_follows_renames() {
        let fx = Fixture::new();
        let content: String = (0..20).map(|i| format!("line {i}\n")).collect();
        let c1 = fx.commit("old.txt", &content, "add old");
        rename(&fx, "old.txt", "new.txt", &content, "rename");
        let b = blame_file(fx.path_str(), "new.txt", None).unwrap();
        assert_eq!(b.lines.len(), 20);
        assert!(b.hunks.iter().all(|h| h.sha == c1.to_string()));
    }
}
