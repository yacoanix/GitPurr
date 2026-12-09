//! Commit details and per-file diffs (first parent against the commit).

use git2::{Delta, Diff, DiffFindOptions, DiffOptions, Patch, Repository};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::graph::lossy;

/// Maximum number of diff lines returned for one file.
pub const MAX_DIFF_LINES: usize = 20_000;
/// Default number of context lines around changes.
pub const DEFAULT_CONTEXT: u32 = 3;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    Typechange,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub additions: u32,
    pub deletions: u32,
    pub is_binary: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffStats {
    pub files_changed: u32,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetail {
    pub sha: String,
    pub summary: String,
    /// Message without the summary, trimmed.
    pub body: String,
    pub author_name: String,
    pub author_email: String,
    pub author_time: i64,
    pub committer_name: String,
    pub committer_email: String,
    pub committer_time: i64,
    pub parents: Vec<String>,
    pub files: Vec<FileChange>,
    pub stats: DiffStats,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LineKind {
    Context,
    Add,
    Del,
    Meta,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub header: String,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub is_binary: bool,
    pub hunks: Vec<Hunk>,
    pub truncated: bool,
}

pub fn status_of(delta: Delta) -> FileStatus {
    match delta {
        Delta::Added | Delta::Untracked => FileStatus::Added,
        Delta::Deleted => FileStatus::Deleted,
        Delta::Renamed => FileStatus::Renamed,
        Delta::Copied => FileStatus::Copied,
        Delta::Typechange => FileStatus::Typechange,
        _ => FileStatus::Modified,
    }
}

pub fn path_of(file: git2::DiffFile<'_>) -> Option<String> {
    file.path_bytes().map(lossy)
}

/// Diff of `commit` against its first parent (or the empty tree), with renames detected.
fn commit_diff<'r>(
    repo: &'r Repository,
    commit: &git2::Commit<'r>,
    context: u32,
) -> AppResult<Diff<'r>> {
    let new_tree = commit.tree()?;
    let old_tree = match commit.parent(0) {
        Ok(parent) => Some(parent.tree()?),
        Err(_) => None,
    };
    let mut opts = DiffOptions::new();
    opts.context_lines(context);
    let mut diff = repo.diff_tree_to_tree(old_tree.as_ref(), Some(&new_tree), Some(&mut opts))?;
    let mut find = DiffFindOptions::new();
    find.renames(true);
    diff.find_similar(Some(&mut find))?;
    Ok(diff)
}

fn find_commit<'r>(repo: &'r Repository, sha: &str) -> AppResult<git2::Commit<'r>> {
    let object = repo.revparse_single(sha.trim())?;
    object
        .peel_to_commit()
        .map_err(|_| AppError::Git(format!("not a commit: {sha}")))
}

/// Metadata, changed files and totals of a commit.
pub fn commit_detail(path: &str, sha: &str) -> AppResult<CommitDetail> {
    let repo = Repository::open(path)?;
    let commit = find_commit(&repo, sha)?;
    let diff = commit_diff(&repo, &commit, 0)?;

    let mut files = Vec::with_capacity(diff.deltas().len());
    let mut stats = DiffStats {
        files_changed: 0,
        additions: 0,
        deletions: 0,
    };
    for idx in 0..diff.deltas().len() {
        let patch = Patch::from_diff(&diff, idx)?;
        let (delta, additions, deletions) = match &patch {
            Some(p) => {
                let (_, a, d) = p.line_stats()?;
                (p.delta(), a as u32, d as u32)
            }
            None => match diff.get_delta(idx) {
                Some(d) => (d, 0, 0),
                None => continue,
            },
        };
        let status = status_of(delta.status());
        let new_path = path_of(delta.new_file());
        let old_path = path_of(delta.old_file());
        let (path, old_path) = match (status, new_path, old_path) {
            (FileStatus::Deleted, new, old) => (old.or(new).unwrap_or_default(), None),
            (FileStatus::Renamed | FileStatus::Copied, new, old) => (new.unwrap_or_default(), old),
            (_, new, old) => (new.or(old).unwrap_or_default(), None),
        };
        stats.additions += additions;
        stats.deletions += deletions;
        files.push(FileChange {
            path,
            old_path,
            status,
            additions,
            deletions,
            is_binary: delta.flags().is_binary(),
        });
    }
    stats.files_changed = files.len() as u32;

    let author = commit.author();
    let committer = commit.committer();
    Ok(CommitDetail {
        sha: commit.id().to_string(),
        summary: lossy(commit.summary_bytes().unwrap_or_default()),
        body: lossy(commit.body_bytes().unwrap_or_default())
            .trim()
            .to_string(),
        author_name: lossy(author.name_bytes()),
        author_email: lossy(author.email_bytes()),
        author_time: author.when().seconds(),
        committer_name: lossy(committer.name_bytes()),
        committer_email: lossy(committer.email_bytes()),
        committer_time: committer.when().seconds(),
        parents: commit.parent_ids().map(|p| p.to_string()).collect(),
        files,
        stats,
    })
}

/// Line-level diff of one file of a commit. `file_path` is the path in the commit
/// (the new path for renames, the old one for deletions).
pub fn file_diff(
    path: &str,
    sha: &str,
    file_path: &str,
    context: Option<u32>,
) -> AppResult<FileDiff> {
    let repo = Repository::open(path)?;
    let commit = find_commit(&repo, sha)?;
    let diff = commit_diff(&repo, &commit, context.unwrap_or(DEFAULT_CONTEXT))?;

    let idx = find_delta(&diff, file_path)
        .ok_or_else(|| AppError::Other(format!("file not in commit: {file_path}")))?;

    let Some(patch) = Patch::from_diff(&diff, idx)? else {
        return Err(AppError::Other(format!("no diff for: {file_path}")));
    };
    build_file_diff(&patch)
}

/// Index of the delta whose new or old path is `file_path`.
pub fn find_delta(diff: &Diff<'_>, file_path: &str) -> Option<usize> {
    (0..diff.deltas().len()).find(|&i| {
        diff.get_delta(i).is_some_and(|d| {
            path_of(d.new_file()).as_deref() == Some(file_path)
                || path_of(d.old_file()).as_deref() == Some(file_path)
        })
    })
}

/// Converts one libgit2 patch into the serializable `FileDiff` (capped at `MAX_DIFF_LINES`).
pub fn build_file_diff(patch: &Patch<'_>) -> AppResult<FileDiff> {
    let delta = patch.delta();
    let status = status_of(delta.status());
    let is_binary = delta.flags().is_binary();
    let new_path = path_of(delta.new_file());
    let old_path = path_of(delta.old_file());
    let renamed = matches!(status, FileStatus::Renamed | FileStatus::Copied);
    let shown_path = if status == FileStatus::Deleted {
        old_path.clone().or(new_path.clone())
    } else {
        new_path.clone().or(old_path.clone())
    }
    .unwrap_or_default();

    let mut hunks = Vec::new();
    let mut truncated = false;
    let mut total_lines = 0usize;
    if !is_binary {
        'outer: for h in 0..patch.num_hunks() {
            let (hunk, line_count) = patch.hunk(h)?;
            let mut lines = Vec::with_capacity(line_count);
            for l in 0..line_count {
                if total_lines >= MAX_DIFF_LINES {
                    truncated = true;
                    if !lines.is_empty() {
                        hunks.push(build_hunk(&hunk, lines));
                    }
                    break 'outer;
                }
                let line = patch.line_in_hunk(h, l)?;
                let kind = match line.origin() {
                    ' ' => LineKind::Context,
                    '+' => LineKind::Add,
                    '-' => LineKind::Del,
                    '=' | '>' | '<' => LineKind::Meta,
                    _ => continue,
                };
                let content = if kind == LineKind::Meta {
                    "\\ No newline at end of file".to_string()
                } else {
                    let text = lossy(line.content());
                    let text = text.strip_suffix('\n').unwrap_or(&text);
                    text.strip_suffix('\r').unwrap_or(text).to_string()
                };
                lines.push(DiffLine {
                    kind,
                    old_no: line.old_lineno(),
                    new_no: line.new_lineno(),
                    content,
                });
                total_lines += 1;
            }
            hunks.push(build_hunk(&hunk, lines));
        }
    }

    Ok(FileDiff {
        path: shown_path,
        old_path: if renamed { old_path } else { None },
        status,
        is_binary,
        hunks,
        truncated,
    })
}

fn build_hunk(hunk: &git2::DiffHunk<'_>, lines: Vec<DiffLine>) -> Hunk {
    Hunk {
        header: lossy(hunk.header()).trim_end().to_string(),
        old_start: hunk.old_start(),
        old_lines: hunk.old_lines(),
        new_start: hunk.new_start(),
        new_lines: hunk.new_lines(),
        lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;

    fn change<'a>(d: &'a CommitDetail, path: &str) -> &'a FileChange {
        d.files.iter().find(|f| f.path == path).unwrap()
    }

    fn remove_file(fx: &Fixture, file: &str, message: &str) -> git2::Oid {
        std::fs::remove_file(fx.dir.path().join(file)).unwrap();
        let mut index = fx.repo.index().unwrap();
        index.remove_path(std::path::Path::new(file)).unwrap();
        index.write().unwrap();
        let tree = fx.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = Fixture::sig();
        let parent = fx.repo.head().unwrap().peel_to_commit().unwrap();
        fx.repo
            .commit(Some("HEAD"), &sig, &sig, message, &tree, &[&parent])
            .unwrap()
    }

    #[test]
    fn root_commit_diffs_against_empty_tree() {
        let fx = Fixture::new();
        let c = fx.commit("a.txt", "one\ntwo\n", "first\n\nbody line\nmore");
        let d = commit_detail(fx.path_str(), &c.to_string()).unwrap();
        assert_eq!(d.summary, "first");
        assert_eq!(d.body, "body line\nmore");
        assert!(d.parents.is_empty());
        assert_eq!(d.files.len(), 1);
        let f = &d.files[0];
        assert_eq!(f.status, FileStatus::Added);
        assert_eq!((f.additions, f.deletions), (2, 0));
        assert_eq!(d.stats.files_changed, 1);
        assert_eq!(d.author_name, "Tester");
        assert_eq!(d.committer_email, "tester@example.com");
    }

    #[test]
    fn detects_add_modify_delete() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n2\n3\n", "first");
        fx.commit("b.txt", "x\n", "second");
        let c = fx.commit("a.txt", "1\nTWO\n3\n4\n", "third");
        let d = commit_detail(fx.path_str(), &c.to_string()).unwrap();
        assert_eq!(d.parents.len(), 1);
        let f = change(&d, "a.txt");
        assert_eq!(f.status, FileStatus::Modified);
        assert_eq!((f.additions, f.deletions), (2, 1));
        assert_eq!(d.stats.additions, 2);
        assert_eq!(d.stats.deletions, 1);

        let del = remove_file(&fx, "b.txt", "drop b");
        let d = commit_detail(fx.path_str(), &del.to_string()).unwrap();
        let f = change(&d, "b.txt");
        assert_eq!(f.status, FileStatus::Deleted);
        assert_eq!((f.additions, f.deletions), (0, 1));
        assert_eq!(f.old_path, None);
    }

    #[test]
    fn detects_rename() {
        let fx = Fixture::new();
        let content: String = (0..20).map(|i| format!("line {i}\n")).collect();
        fx.commit("old.txt", &content, "first");
        std::fs::remove_file(fx.dir.path().join("old.txt")).unwrap();
        let mut index = fx.repo.index().unwrap();
        index.remove_path(std::path::Path::new("old.txt")).unwrap();
        index.write().unwrap();
        let c = fx.commit("new.txt", &format!("{content}extra\n"), "rename");
        let d = commit_detail(fx.path_str(), &c.to_string()).unwrap();
        assert_eq!(d.files.len(), 1);
        let f = &d.files[0];
        assert_eq!(f.status, FileStatus::Renamed);
        assert_eq!(f.path, "new.txt");
        assert_eq!(f.old_path.as_deref(), Some("old.txt"));
        assert_eq!((f.additions, f.deletions), (1, 0));

        let fd = file_diff(fx.path_str(), &c.to_string(), "new.txt", None).unwrap();
        assert_eq!(fd.status, FileStatus::Renamed);
        assert_eq!(fd.old_path.as_deref(), Some("old.txt"));
    }

    #[test]
    fn flags_binary_files() {
        let fx = Fixture::new();
        fx.commit("a.txt", "x\n", "first");
        std::fs::write(fx.dir.path().join("img.bin"), [0u8, 159, 146, 150, 0, 1, 2]).unwrap();
        let mut index = fx.repo.index().unwrap();
        index.add_path(std::path::Path::new("img.bin")).unwrap();
        index.write().unwrap();
        let tree = fx.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = Fixture::sig();
        let parent = fx.repo.head().unwrap().peel_to_commit().unwrap();
        let c = fx
            .repo
            .commit(Some("HEAD"), &sig, &sig, "bin", &tree, &[&parent])
            .unwrap();
        let d = commit_detail(fx.path_str(), &c.to_string()).unwrap();
        let f = change(&d, "img.bin");
        assert!(f.is_binary);
        assert_eq!((f.additions, f.deletions), (0, 0));
        let fd = file_diff(fx.path_str(), &c.to_string(), "img.bin", None).unwrap();
        assert!(fd.is_binary);
        assert!(fd.hunks.is_empty());
    }

    #[test]
    fn hunk_line_numbers() {
        let fx = Fixture::new();
        let base: String = (1..=10).map(|i| format!("l{i}\n")).collect();
        fx.commit("a.txt", &base, "first");
        let changed = base.replace("l5\n", "five\nextra\n");
        let c = fx.commit("a.txt", &changed, "second");
        let fd = file_diff(fx.path_str(), &c.to_string(), "a.txt", None).unwrap();
        assert_eq!(fd.hunks.len(), 1);
        let h = &fd.hunks[0];
        assert_eq!((h.old_start, h.old_lines), (2, 7));
        assert_eq!((h.new_start, h.new_lines), (2, 8));
        assert!(h.header.starts_with("@@ -2,7 +2,8 @@"));
        let del = h.lines.iter().find(|l| l.kind == LineKind::Del).unwrap();
        assert_eq!(del.content, "l5");
        assert_eq!((del.old_no, del.new_no), (Some(5), None));
        let adds: Vec<_> = h.lines.iter().filter(|l| l.kind == LineKind::Add).collect();
        assert_eq!(adds.len(), 2);
        assert_eq!((adds[0].old_no, adds[0].new_no), (None, Some(5)));
        assert_eq!(adds[1].new_no, Some(6));
        assert_eq!(h.lines[0].kind, LineKind::Context);
        assert_eq!((h.lines[0].old_no, h.lines[0].new_no), (Some(2), Some(2)));
        assert!(!fd.truncated);
    }

    #[test]
    fn context_lines_option() {
        let fx = Fixture::new();
        let base: String = (1..=20).map(|i| format!("l{i}\n")).collect();
        fx.commit("a.txt", &base, "first");
        let c = fx.commit("a.txt", &base.replace("l10\n", "ten\n"), "second");
        let sha = c.to_string();
        let count = |ctx| {
            let fd = file_diff(fx.path_str(), &sha, "a.txt", ctx).unwrap();
            fd.hunks[0].lines.len()
        };
        assert_eq!(count(None), 8);
        assert_eq!(count(Some(0)), 2);
        assert_eq!(count(Some(1)), 4);
    }

    #[test]
    fn no_newline_marker_is_meta() {
        let fx = Fixture::new();
        fx.commit("a.txt", "one\n", "first");
        let c = fx.commit("a.txt", "one\ntwo", "second");
        let fd = file_diff(fx.path_str(), &c.to_string(), "a.txt", None).unwrap();
        let meta: Vec<_> = fd.hunks[0]
            .lines
            .iter()
            .filter(|l| l.kind == LineKind::Meta)
            .collect();
        assert_eq!(meta.len(), 1);
        assert_eq!(meta[0].content, "\\ No newline at end of file");
    }

    #[test]
    fn truncates_huge_diffs() {
        let fx = Fixture::new();
        let big: String = (0..MAX_DIFF_LINES + 500)
            .map(|i| format!("{i}\n"))
            .collect();
        let c = fx.commit("big.txt", &big, "big");
        let fd = file_diff(fx.path_str(), &c.to_string(), "big.txt", None).unwrap();
        assert!(fd.truncated);
        let n: usize = fd.hunks.iter().map(|h| h.lines.len()).sum();
        assert_eq!(n, MAX_DIFF_LINES);
    }

    #[test]
    fn unknown_file_is_an_error() {
        let fx = Fixture::new();
        let c = fx.commit("a.txt", "x\n", "first");
        assert!(file_diff(fx.path_str(), &c.to_string(), "nope.txt", None).is_err());
        assert!(commit_detail(fx.path_str(), "deadbeef").is_err());
    }

    #[test]
    fn stash_diffs_against_first_parent() {
        let mut fx = Fixture::new();
        fx.commit("a.txt", "x\n", "first");
        let stash = fx.stash("a.txt", "wip");
        let d = commit_detail(fx.path_str(), &stash.to_string()).unwrap();
        assert_eq!(d.files.len(), 1);
        assert_eq!(d.files[0].path, "a.txt");
        assert_eq!(d.files[0].status, FileStatus::Modified);
    }
}
