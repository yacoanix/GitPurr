//! History of a single file (following renames) and `git blame`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use git2::{
    BlameOptions, Commit, DiffFindOptions, DiffOptions, ObjectType, Oid, Patch, Repository, Sort,
    Tree, TreeWalkMode, TreeWalkResult,
};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::cli::run_git;
use crate::git::diff::{FileStatus, find_commit, path_of};
use crate::git::encoding::{self, TextEncoding};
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
    /// Lines added to the file by this commit (0 for binary files).
    pub additions: u32,
    /// Lines removed from the file by this commit (0 for binary files).
    pub deletions: u32,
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

/// Lines added and removed between two versions of a file (either side may be absent).
fn line_counts(repo: &Repository, old: Option<Oid>, new: Option<Oid>) -> (u32, u32) {
    let blob = |id: Option<Oid>| id.and_then(|id| repo.find_blob(id).ok());
    let (old, new) = (blob(old), blob(new));
    let bytes = |b: &Option<git2::Blob<'_>>| b.as_ref().map(|b| b.content().to_vec());
    let (old, new) = (
        bytes(&old).unwrap_or_default(),
        bytes(&new).unwrap_or_default(),
    );
    let mut opts = DiffOptions::new();
    opts.context_lines(0);
    let Ok(patch) = Patch::from_buffers(&old, None, &new, None, Some(&mut opts)) else {
        return (0, 0);
    };
    if patch.delta().flags().is_binary() {
        return (0, 0);
    }
    patch
        .line_stats()
        .map_or((0, 0), |(_, add, del)| (add as u32, del as u32))
}

/// Walk orders kept between page requests: (repository path, start commit, order).
type OrderEntry = (String, Oid, Arc<Vec<Oid>>);

/// Most recent walks kept; each holds one id per commit (about 1.7 MB for 86k commits).
const ORDER_CACHE_SIZE: usize = 2;

static ORDER_CACHE: Mutex<Vec<OrderEntry>> = Mutex::new(Vec::new());

/// Commits reachable from `start`, children before parents, newest first.
///
/// A topological sort has to walk the whole history before yielding its first commit
/// (about a second for 80k commits), and every page of a file's history repeats it. The order
/// of the ancestors of one commit never changes, so recent walks are cached.
fn walk_order(repo: &Repository, path: &str, start: Oid) -> AppResult<Arc<Vec<Oid>>> {
    if let Ok(cache) = ORDER_CACHE.lock()
        && let Some((_, _, order)) = cache.iter().find(|(p, s, _)| p == path && *s == start)
    {
        return Ok(Arc::clone(order));
    }
    let mut walk = repo.revwalk()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
    walk.push(start)?;
    let order: Arc<Vec<Oid>> = Arc::new(walk.collect::<Result<_, _>>()?);
    if let Ok(mut cache) = ORDER_CACHE.lock() {
        cache.retain(|(p, s, _)| !(p == path && *s == start));
        cache.push((path.to_string(), start, Arc::clone(&order)));
        if cache.len() > ORDER_CACHE_SIZE {
            cache.remove(0);
        }
    }
    Ok(order)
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
    let order = walk_order(&repo, path, start_commit.id())?;

    let limit = limit.max(1);
    let mut tracked = tracked_path.unwrap_or(file_path).to_string();
    let mut entries = Vec::new();
    let mut seen = 0usize;
    let mut has_more = false;
    let mut ids = order.iter().skip(scanned);
    let mut examined = 0usize;

    loop {
        if entries.len() >= limit || examined >= MAX_SCAN {
            has_more = ids.next().is_some();
            break;
        }
        let Some(oid) = ids.next() else { break };
        let commit = repo.find_commit(*oid)?;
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

        // The version the change is measured against: the first parent's file, or the file
        // under its old name for a rename.
        let before = match (&status, &old_path) {
            (FileStatus::Renamed, Some(old)) => commit
                .parent(0)
                .ok()
                .and_then(|p| p.tree().ok())
                .and_then(|t| blob_id(&t, old)),
            _ => parent_blobs.iter().copied().flatten().next(),
        };
        let (additions, deletions) = line_counts(&repo, before, here);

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
            additions,
            deletions,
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

/// Paths of the files tracked at HEAD (empty for an unborn branch), in tree order.
///
/// Only paths are returned so the list stays cheap for repositories with tens of thousands
/// of files; the frontend filters and ranks them.
pub fn list_files(path: &str) -> AppResult<Vec<String>> {
    let repo = Repository::open(path)?;
    let Ok(head) = repo.head() else {
        return Ok(Vec::new());
    };
    let tree = head.peel_to_tree()?;
    let mut files = Vec::new();
    tree.walk(TreeWalkMode::PreOrder, |root, entry| {
        if entry.kind() == Some(ObjectType::Blob) {
            files.push(format!("{root}{}", lossy(entry.name_bytes())));
        }
        TreeWalkResult::Ok
    })?;
    Ok(files)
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
#[cfg(test)]
pub fn blame_file(path: &str, file_path: &str, sha: Option<&str>) -> AppResult<BlameResult> {
    blame_file_with(path, file_path, sha, None)
}

/// [`blame_file`] decoding the file with the given text encoding setting.
pub fn blame_file_with(
    path: &str,
    file_path: &str,
    sha: Option<&str>,
    setting: Option<&TextEncoding>,
) -> AppResult<BlameResult> {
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
    let enc = encoding::resolve(&repo, file_path, setting, blob.content());
    let text = if encoding::is_wide(enc) {
        // git calls UTF-16 binary; the text is decoded from the whole blob.
        encoding::decode_wide(blob.content(), enc).map(|w| w.text)
    } else if blob.is_binary() {
        None
    } else {
        Some(encoding::decode(blob.content(), enc))
    };
    let Some(text) = text else {
        return Ok(empty(true, false));
    };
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

    // libgit2's blame walks the history file by file and takes minutes on repositories with
    // long histories; `git blame` uses the commit graph and is orders of magnitude faster.
    let hunks = match cli_blame_hunks(path, &sha, file_path) {
        Ok(hunks) if !hunks.is_empty() || lines.is_empty() => hunks,
        _ => libgit2_blame_hunks(&repo, commit.id(), file_path)?,
    };

    Ok(BlameResult {
        sha,
        path: file_path.to_string(),
        lines,
        hunks,
        is_binary: false,
        too_large: false,
    })
}

/// Hunks from `git blame --porcelain`, in file order.
fn cli_blame_hunks(path: &str, sha: &str, file_path: &str) -> AppResult<Vec<BlameHunk>> {
    let out = run_git(path, &["blame", "--porcelain", sha, "--", file_path], None)?;
    Ok(parse_porcelain_blame(&out))
}

/// Parses `git blame --porcelain` output. Every line starts with a `<sha> <orig> <final>`
/// header (plus the group size on the first line of a group); commit metadata follows the
/// first header of each commit.
fn parse_porcelain_blame(out: &str) -> Vec<BlameHunk> {
    struct Meta {
        summary: String,
        author_name: String,
        author_time: i64,
        boundary: bool,
    }
    let mut metas: HashMap<&str, Meta> = HashMap::new();
    // (sha, first line, line count) per hunk, resolved against `metas` at the end.
    let mut groups: Vec<(&str, u32, u32)> = Vec::new();
    let mut current: Option<&str> = None;
    for line in out.lines() {
        if line.starts_with('\t') {
            continue;
        }
        let mut fields = line.split(' ');
        let first = fields.next().unwrap_or("");
        if first.len() == 40 && first.bytes().all(|b| b.is_ascii_hexdigit()) {
            let _orig = fields.next();
            let final_line: u32 = fields.next().and_then(|f| f.parse().ok()).unwrap_or(0);
            let count: Option<u32> = fields.next().and_then(|f| f.parse().ok());
            current = Some(first);
            metas.entry(first).or_insert(Meta {
                summary: String::new(),
                author_name: String::new(),
                author_time: 0,
                boundary: false,
            });
            if let Some(count) = count {
                groups.push((first, final_line, count));
            }
            continue;
        }
        let Some(meta) = current.and_then(|c| metas.get_mut(c)) else {
            continue;
        };
        if let Some(v) = line.strip_prefix("author ") {
            meta.author_name = v.to_string();
        } else if let Some(v) = line.strip_prefix("author-time ") {
            meta.author_time = v.parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("summary ") {
            meta.summary = v.to_string();
        } else if line == "boundary" {
            meta.boundary = true;
        }
    }
    groups
        .into_iter()
        .map(|(sha, start_line, line_count)| {
            let meta = &metas[sha];
            BlameHunk {
                sha: sha.to_string(),
                short_sha: sha[..7].to_string(),
                summary: meta.summary.clone(),
                author_name: meta.author_name.clone(),
                author_time: meta.author_time,
                start_line,
                line_count,
                boundary: meta.boundary,
            }
        })
        .collect()
}

/// Fallback when the git CLI is unavailable or fails.
fn libgit2_blame_hunks(
    repo: &Repository,
    newest: Oid,
    file_path: &str,
) -> AppResult<Vec<BlameHunk>> {
    let mut opts = BlameOptions::new();
    opts.newest_commit(newest);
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
    Ok(hunks)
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
    fn history_counts_changed_lines() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n2\n3\n", "add a");
        fx.commit("a.txt", "1\n2\n3\n4\n5\n", "append two");
        fx.commit("a.txt", "1\n5\n", "drop three");
        let page = file_history(fx.path_str(), "a.txt", None, 0, None, 50).unwrap();
        let counts: Vec<(u32, u32)> = page
            .entries
            .iter()
            .map(|e| (e.additions, e.deletions))
            .collect();
        assert_eq!(counts, vec![(0, 3), (2, 0), (3, 0)]);
    }

    #[test]
    fn lists_files_tracked_at_head() {
        let fx = Fixture::new();
        assert!(list_files(fx.path_str()).unwrap().is_empty());
        std::fs::create_dir_all(fx.dir.path().join("src/deep")).unwrap();
        fx.commit("README.md", "r\n", "readme");
        fx.commit("src/main.rs", "fn main() {}\n", "main");
        fx.commit("src/deep/mod.rs", "\n", "deep");
        std::fs::write(fx.dir.path().join("untracked.txt"), "u\n").unwrap();
        let files = list_files(fx.path_str()).unwrap();
        assert_eq!(files, vec!["README.md", "src/deep/mod.rs", "src/main.rs"]);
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
    fn walk_order_is_cached_and_bounded() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1\n", "one");
        let c2 = fx.commit("a.txt", "2\n", "two");
        let c3 = fx.commit("a.txt", "3\n", "three");
        let p = fx.path_str();
        let first = walk_order(&fx.repo, p, c3).unwrap();
        assert_eq!(*first, vec![c3, c2, c1]);
        assert!(Arc::ptr_eq(&first, &walk_order(&fx.repo, p, c3).unwrap()));
        assert_eq!(*walk_order(&fx.repo, p, c2).unwrap(), vec![c2, c1]);
        walk_order(&fx.repo, p, c1).unwrap();
        assert!(ORDER_CACHE.lock().unwrap().len() <= ORDER_CACHE_SIZE);
    }

    #[test]
    fn parses_porcelain_blame_groups_and_metadata() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let out = format!(
            "{a} 1 1 2\nauthor Ann\nauthor-mail <ann@x>\nauthor-time 100\nsummary first one\n\
             boundary\nfilename f.txt\n\tone\n{a} 2 2\n\ttwo\n\
             {b} 3 3 1\nauthor Bob\nauthor-time 200\nsummary second\nfilename f.txt\n\tthree\n\
             {a} 3 4 1\n\tfour\n"
        );
        let hunks = parse_porcelain_blame(&out);
        assert_eq!(hunks.len(), 3);
        assert_eq!((hunks[0].start_line, hunks[0].line_count), (1, 2));
        assert_eq!(hunks[0].sha, a);
        assert_eq!(hunks[0].short_sha, "aaaaaaa");
        assert_eq!(hunks[0].author_name, "Ann");
        assert_eq!(hunks[0].author_time, 100);
        assert_eq!(hunks[0].summary, "first one");
        assert!(hunks[0].boundary);
        assert_eq!(hunks[1].author_name, "Bob");
        assert!(!hunks[1].boundary);
        // A later group of a known commit reuses the metadata given on its first appearance.
        assert_eq!((hunks[2].start_line, hunks[2].line_count), (4, 1));
        assert_eq!(hunks[2].summary, "first one");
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
