//! Working tree status (staged / unstaged / conflicted) and working-tree diffs.

use std::collections::BTreeSet;

use git2::{Delta, Diff, DiffFindOptions, DiffOptions, Patch, Repository};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::diff::{
    DiffSettings, FileChange, FileDiff, FileStatus, blob_line_stats, build_file_diff, find_delta,
    path_of, status_of, submodule_change,
};
use crate::git::graph::lossy;

/// Untracked files above this size are listed without counting their lines.
pub const MAX_COUNTED_UNTRACKED_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkingStatus {
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    pub conflicted: Vec<String>,
    pub untracked_count: u32,
}

fn head_tree(repo: &Repository) -> Option<git2::Tree<'_>> {
    repo.head().ok().and_then(|h| h.peel_to_tree().ok())
}

/// HEAD (or the empty tree when unborn) against the index, with renames detected.
pub fn staged_diff(repo: &Repository, context: u32) -> AppResult<Diff<'_>> {
    staged_diff_with(repo, DiffSettings::new(Some(context), None))
}

/// `staged_diff` with explicit diff settings.
pub fn staged_diff_with(repo: &Repository, settings: DiffSettings) -> AppResult<Diff<'_>> {
    let tree = head_tree(repo);
    let mut opts = DiffOptions::new();
    settings.apply(&mut opts);
    opts.include_typechange(true);
    let mut diff = repo.diff_tree_to_index(tree.as_ref(), None, Some(&mut opts))?;
    let mut find = DiffFindOptions::new();
    find.renames(true);
    diff.find_similar(Some(&mut find))?;
    Ok(diff)
}

/// Index against the working tree; untracked files appear as additions.
/// `pathspec` restricts the diff to one literal path.
pub fn unstaged_diff<'r>(
    repo: &'r Repository,
    context: u32,
    pathspec: Option<&str>,
) -> AppResult<Diff<'r>> {
    unstaged_diff_with(repo, DiffSettings::new(Some(context), None), pathspec)
}

/// `unstaged_diff` with explicit diff settings.
pub fn unstaged_diff_with<'r>(
    repo: &'r Repository,
    settings: DiffSettings,
    pathspec: Option<&str>,
) -> AppResult<Diff<'r>> {
    let mut opts = DiffOptions::new();
    settings.apply(&mut opts);
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true)
        .include_typechange(true);
    if let Some(p) = pathspec {
        opts.pathspec(p).disable_pathspec_match(true);
    }
    Ok(repo.diff_index_to_workdir(None, Some(&mut opts))?)
}

/// Line counts, additions, deletions and the binary flag, of a libgit2 patch.
type Counts = (u32, u32, bool);

/// A file whose counts still need a libgit2 patch: its position in the result list, the
/// index of its delta and the path used to check that the delta is the same in another diff.
type PendingPatch = (usize, usize, Option<String>);

/// Below this many patches the work stays on the calling thread.
const PARALLEL_PATCH_MIN: usize = 48;

/// Counts of an untracked file read straight from disk: every line is an addition. `None` when
/// the file cannot be read as a plain file (the caller then asks libgit2).
fn count_untracked(repo: &Repository, rel: &str) -> Option<Counts> {
    let full = repo.workdir()?.join(rel);
    if !std::fs::symlink_metadata(&full).ok()?.is_file() {
        return None;
    }
    let data = std::fs::read(&full).ok()?;
    if data.iter().take(8000).any(|&b| b == 0) {
        return Some((0, 0, true));
    }
    let mut lines = data.iter().filter(|&&b| b == b'\n').count();
    if data.last().is_some_and(|&b| b != b'\n') {
        lines += 1;
    }
    Some((lines as u32, 0, false))
}

fn patch_counts(diff: &Diff<'_>, idx: usize) -> AppResult<Counts> {
    Ok(match Patch::from_diff(diff, idx)? {
        Some(p) => {
            let (_, a, d) = p.line_stats()?;
            (a as u32, d as u32, p.delta().flags().is_binary())
        }
        None => (
            0,
            0,
            diff.get_delta(idx).is_some_and(|d| d.flags().is_binary()),
        ),
    })
}

/// Fills in the counts of `pending` files with libgit2 patches. Patches are slow (attribute
/// and filter lookups per file), so large batches are split across threads, each with its own
/// repository handle and its own copy of the diff built by `rebuild`.
fn resolve_patches<F>(
    repo: &Repository,
    diff: &Diff<'_>,
    rebuild: &F,
    files: &mut [FileChange],
    pending: &[PendingPatch],
) -> AppResult<()>
where
    F: for<'r> Fn(&'r Repository) -> AppResult<Diff<'r>> + Sync,
{
    let apply = |file: &mut FileChange, counts: Counts| {
        (file.additions, file.deletions, file.is_binary) = counts;
    };
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    if pending.len() < PARALLEL_PATCH_MIN || workers < 2 {
        for (pos, idx, _) in pending {
            apply(&mut files[*pos], patch_counts(diff, *idx)?);
        }
        return Ok(());
    }
    let git_dir = repo.path().to_path_buf();
    let results: Vec<Vec<(usize, Counts)>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                let git_dir = &git_dir;
                scope.spawn(move || {
                    let mut out = Vec::new();
                    let Ok(repo) = Repository::open(git_dir) else {
                        return out;
                    };
                    let Ok(diff) = rebuild(&repo) else {
                        return out;
                    };
                    for (n, (pos, idx, key)) in pending.iter().enumerate() {
                        if n % workers != worker {
                            continue;
                        }
                        // The working tree may have changed since the first diff.
                        let same = diff
                            .get_delta(*idx)
                            .is_some_and(|d| delta_key(&d).as_ref() == key.as_ref());
                        if same && let Ok(counts) = patch_counts(&diff, *idx) {
                            out.push((*pos, counts));
                        }
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    for (pos, counts) in results.into_iter().flatten() {
        apply(&mut files[pos], counts);
    }
    Ok(())
}

fn delta_key(delta: &git2::DiffDelta<'_>) -> Option<String> {
    path_of(delta.new_file()).or_else(|| path_of(delta.old_file()))
}

/// Changed files of a diff with line counts, skipping `skip` paths and non-content deltas.
/// `rebuild` recreates the same diff on another repository handle (see [`resolve_patches`]).
fn changes<F>(
    repo: &Repository,
    diff: &Diff<'_>,
    rebuild: F,
    skip: &BTreeSet<String>,
    untracked: &mut u32,
) -> AppResult<Vec<FileChange>>
where
    F: for<'r> Fn(&'r Repository) -> AppResult<Diff<'r>> + Sync,
{
    let mut files = Vec::with_capacity(diff.deltas().len());
    let mut pending: Vec<PendingPatch> = Vec::new();
    for idx in 0..diff.deltas().len() {
        let Some(delta) = diff.get_delta(idx) else {
            continue;
        };
        match delta.status() {
            Delta::Unmodified | Delta::Ignored | Delta::Conflicted | Delta::Unreadable => continue,
            Delta::Untracked => *untracked += 1,
            _ => {}
        }
        let status = status_of(delta.status());
        let new_path = path_of(delta.new_file());
        let old_path = path_of(delta.old_file());
        let (path, old_path) = match (status, new_path, old_path) {
            (FileStatus::Deleted, new, old) => (old.or(new).unwrap_or_default(), None),
            (FileStatus::Renamed | FileStatus::Copied, new, old) => (new.unwrap_or_default(), old),
            (_, new, old) => (new.or(old).unwrap_or_default(), None),
        };
        if skip.contains(&path) {
            continue;
        }
        let skip_count = delta.status() == Delta::Untracked
            && delta.new_file().size() > MAX_COUNTED_UNTRACKED_BYTES;
        let submodule = submodule_change(&delta);
        let (additions, deletions, is_binary) = if skip_count || submodule.is_some() {
            (0, 0, false)
        } else {
            let fast = if delta.status() == Delta::Untracked {
                count_untracked(repo, &path)
            } else {
                blob_line_stats(repo, &delta)
            };
            fast.unwrap_or_else(|| {
                pending.push((files.len(), idx, delta_key(&delta)));
                (0, 0, delta.flags().is_binary())
            })
        };
        files.push(FileChange {
            path,
            old_path,
            status,
            additions,
            deletions,
            is_binary,
            submodule,
        });
    }
    resolve_patches(repo, diff, &rebuild, &mut files, &pending)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

pub fn conflicted_paths(repo: &Repository) -> AppResult<BTreeSet<String>> {
    let index = repo.index()?;
    let mut set = BTreeSet::new();
    if !index.has_conflicts() {
        return Ok(set);
    }
    for conflict in index.conflicts()? {
        let conflict = conflict?;
        if let Some(entry) = conflict.our.or(conflict.their).or(conflict.ancestor) {
            set.insert(lossy(&entry.path));
        }
    }
    Ok(set)
}

/// Staged and unstaged changes, untracked files and conflicts of the working tree.
pub fn get_status(path: &str) -> AppResult<WorkingStatus> {
    let repo = Repository::open(path)?;
    let conflicted = conflicted_paths(&repo)?;
    let mut untracked = 0;
    let staged = changes(
        &repo,
        &staged_diff(&repo, 0)?,
        |r| staged_diff(r, 0),
        &conflicted,
        &mut untracked,
    )?;
    untracked = 0;
    let unstaged = changes(
        &repo,
        &unstaged_diff(&repo, 0, None)?,
        |r| unstaged_diff(r, 0, None),
        &conflicted,
        &mut untracked,
    )?;
    Ok(WorkingStatus {
        staged,
        unstaged,
        conflicted: conflicted.into_iter().collect(),
        untracked_count: untracked,
    })
}

/// Line diff of one file of the working tree: `staged` compares HEAD with the index,
/// otherwise the index with the working tree.
#[cfg(test)]
pub fn get_working_diff(
    path: &str,
    file_path: &str,
    staged: bool,
    context: Option<u32>,
) -> AppResult<FileDiff> {
    get_working_diff_with(path, file_path, staged, DiffSettings::new(context, None))
}

/// `get_working_diff` with explicit diff settings (e.g. ignoring whitespace).
pub fn get_working_diff_with(
    path: &str,
    file_path: &str,
    staged: bool,
    settings: DiffSettings,
) -> AppResult<FileDiff> {
    let repo = Repository::open(path)?;
    let diff = if staged {
        staged_diff_with(&repo, settings)?
    } else {
        unstaged_diff_with(&repo, settings, Some(file_path))?
    };
    let idx = find_delta(&diff, file_path)
        .ok_or_else(|| AppError::Other(format!("no changes for: {file_path}")))?;
    let Some(patch) = Patch::from_diff(&diff, idx)? else {
        return Err(AppError::Other(format!("no diff for: {file_path}")));
    };
    build_file_diff(&patch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::cli::run_git;
    use crate::git::test_utils::Fixture;

    fn write(fx: &Fixture, file: &str, content: &str) {
        let p = fx.dir.path().join(file);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(p, content).unwrap();
    }

    fn git(fx: &Fixture, args: &[&str]) {
        run_git(fx.path_str(), args, None).unwrap();
    }

    fn find<'a>(list: &'a [FileChange], path: &str) -> &'a FileChange {
        list.iter()
            .find(|f| f.path == path)
            .unwrap_or_else(|| panic!("{path} not in {list:?}"))
    }

    #[test]
    fn clean_repo_has_no_changes() {
        let fx = Fixture::new();
        fx.commit("a.txt", "x\n", "first");
        let s = get_status(fx.path_str()).unwrap();
        assert!(s.staged.is_empty() && s.unstaged.is_empty() && s.conflicted.is_empty());
        assert_eq!(s.untracked_count, 0);
    }

    #[test]
    fn categorizes_staged_unstaged_and_untracked() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n2\n3\n", "first");
        fx.commit("gone.txt", "bye\n", "second");
        write(&fx, "a.txt", "1\nTWO\n3\n4\n");
        write(&fx, "staged.txt", "new\nfile\n");
        write(&fx, "dir/deep/untracked.txt", "u\n");
        git(&fx, &["add", "staged.txt"]);
        std::fs::remove_file(fx.dir.path().join("gone.txt")).unwrap();

        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.staged.len(), 1);
        let st = find(&s.staged, "staged.txt");
        assert_eq!(st.status, FileStatus::Added);
        assert_eq!((st.additions, st.deletions), (2, 0));

        let a = find(&s.unstaged, "a.txt");
        assert_eq!(a.status, FileStatus::Modified);
        assert_eq!((a.additions, a.deletions), (2, 1));
        let gone = find(&s.unstaged, "gone.txt");
        assert_eq!(gone.status, FileStatus::Deleted);
        assert_eq!(gone.deletions, 1);
        let u = find(&s.unstaged, "dir/deep/untracked.txt");
        assert_eq!(u.status, FileStatus::Added);
        assert_eq!(u.additions, 1);
        assert_eq!(s.untracked_count, 1);
    }

    #[test]
    fn same_file_staged_and_unstaged() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n2\n3\n", "first");
        write(&fx, "a.txt", "ONE\n2\n3\n");
        git(&fx, &["add", "a.txt"]);
        write(&fx, "a.txt", "ONE\n2\nTHREE\n");
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(find(&s.staged, "a.txt").additions, 1);
        assert_eq!(find(&s.unstaged, "a.txt").additions, 1);
    }

    #[test]
    fn detects_staged_rename() {
        let fx = Fixture::new();
        let content: String = (0..20).map(|i| format!("line {i}\n")).collect();
        fx.commit("old.txt", &content, "first");
        git(&fx, &["mv", "old.txt", "new.txt"]);
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.staged.len(), 1);
        let r = &s.staged[0];
        assert_eq!(r.status, FileStatus::Renamed);
        assert_eq!(r.path, "new.txt");
        assert_eq!(r.old_path.as_deref(), Some("old.txt"));
        assert!(s.unstaged.is_empty());
    }

    #[test]
    fn unborn_head_lists_staged_additions() {
        let fx = Fixture::new();
        write(&fx, "a.txt", "x\n");
        git(&fx, &["add", "a.txt"]);
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(find(&s.staged, "a.txt").status, FileStatus::Added);
    }

    #[test]
    fn ignored_files_are_skipped() {
        let fx = Fixture::new();
        fx.commit(".gitignore", "*.log\n", "ignore");
        write(&fx, "debug.log", "noise\n");
        write(&fx, "real.txt", "x\n");
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.unstaged.len(), 1);
        assert_eq!(s.unstaged[0].path, "real.txt");
    }

    #[test]
    fn big_untracked_files_are_not_counted() {
        let fx = Fixture::new();
        fx.commit("a.txt", "x\n", "first");
        let big = "line\n".repeat((MAX_COUNTED_UNTRACKED_BYTES as usize / 5) + 10);
        write(&fx, "big.txt", &big);
        let s = get_status(fx.path_str()).unwrap();
        let f = find(&s.unstaged, "big.txt");
        assert_eq!((f.additions, f.deletions), (0, 0));
    }

    #[test]
    fn untracked_files_are_counted_from_disk() {
        let fx = Fixture::new();
        fx.commit("a.txt", "x\n", "first");
        write(&fx, "three.txt", "one\ntwo\nthree");
        write(&fx, "crlf.txt", "a\r\nb\r\n");
        write(&fx, "empty.txt", "");
        std::fs::write(fx.dir.path().join("bin.dat"), [1u8, 0, 2, 3]).unwrap();
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(find(&s.unstaged, "three.txt").additions, 3);
        assert_eq!(find(&s.unstaged, "crlf.txt").additions, 2);
        assert_eq!(find(&s.unstaged, "empty.txt").additions, 0);
        let bin = find(&s.unstaged, "bin.dat");
        assert!(bin.is_binary);
        assert_eq!((bin.additions, bin.deletions), (0, 0));
        assert_eq!(s.untracked_count, 4);
    }

    #[test]
    fn many_modified_files_get_exact_counts() {
        // Above the threshold the libgit2 patches are computed on several threads.
        let fx = Fixture::new();
        let n = PARALLEL_PATCH_MIN + 20;
        for i in 0..n {
            fx.commit(&format!("f{i:03}.txt"), "a\nb\nc\n", &format!("add {i}"));
        }
        for i in 0..n {
            // One line replaced and `i % 3` lines appended.
            let extra = "x\n".repeat(i % 3);
            write(&fx, &format!("f{i:03}.txt"), &format!("a\nB\nc\n{extra}"));
        }
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.unstaged.len(), n);
        for i in 0..n {
            let f = find(&s.unstaged, &format!("f{i:03}.txt"));
            assert_eq!(
                (f.additions, f.deletions),
                ((1 + i % 3) as u32, 1),
                "file {i}"
            );
        }
    }

    #[test]
    fn staged_counts_come_from_blobs() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n2\n3\n", "first");
        write(&fx, "a.txt", "1\n3\n4\n5\n");
        write(&fx, "new.txt", "n1\nn2\n");
        crate::git::cli::run_git(fx.path_str(), &["add", "-A"], None).unwrap();
        let s = get_status(fx.path_str()).unwrap();
        let a = find(&s.staged, "a.txt");
        assert_eq!((a.additions, a.deletions), (2, 1));
        assert_eq!(find(&s.staged, "new.txt").additions, 2);
    }

    #[test]
    fn reports_conflicts() {
        let fx = Fixture::new();
        fx.commit("a.txt", "base\n", "base");
        git(&fx, &["checkout", "-q", "-b", "other"]);
        fx.commit("a.txt", "other\n", "other change");
        git(&fx, &["checkout", "-q", "main"]);
        fx.commit("a.txt", "main\n", "main change");
        // The merge fails with a conflict: a non-zero exit is expected.
        assert!(run_git(fx.path_str(), &["merge", "other"], None).is_err());
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.conflicted, vec!["a.txt".to_string()]);
        assert!(s.staged.iter().all(|f| f.path != "a.txt"));
        assert!(s.unstaged.iter().all(|f| f.path != "a.txt"));
    }

    #[test]
    fn working_diff_sides() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n2\n3\n", "first");
        write(&fx, "a.txt", "ONE\n2\n3\n");
        git(&fx, &["add", "a.txt"]);
        write(&fx, "a.txt", "ONE\n2\nTHREE\n");

        let staged = get_working_diff(fx.path_str(), "a.txt", true, None).unwrap();
        let adds: Vec<_> = staged.hunks[0]
            .lines
            .iter()
            .filter(|l| l.kind == crate::git::diff::LineKind::Add)
            .map(|l| l.content.as_str())
            .collect();
        assert_eq!(adds, ["ONE"]);

        let unstaged = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        let adds: Vec<_> = unstaged.hunks[0]
            .lines
            .iter()
            .filter(|l| l.kind == crate::git::diff::LineKind::Add)
            .map(|l| l.content.as_str())
            .collect();
        assert_eq!(adds, ["THREE"]);
    }

    #[test]
    fn working_diff_of_untracked_is_all_added() {
        let fx = Fixture::new();
        fx.commit("a.txt", "x\n", "first");
        write(&fx, "n.txt", "a\nb\nc\n");
        let d = get_working_diff(fx.path_str(), "n.txt", false, None).unwrap();
        assert_eq!(d.status, FileStatus::Added);
        assert_eq!(d.hunks.len(), 1);
        assert_eq!(d.hunks[0].lines.len(), 3);
        assert!(get_working_diff(fx.path_str(), "missing.txt", false, None).is_err());
    }

    #[test]
    fn working_diff_of_staged_unborn() {
        let fx = Fixture::new();
        write(&fx, "a.txt", "x\n");
        git(&fx, &["add", "a.txt"]);
        let d = get_working_diff(fx.path_str(), "a.txt", true, None).unwrap();
        assert_eq!(d.status, FileStatus::Added);
    }

    #[test]
    fn working_diff_ignores_whitespace_on_request() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a\n  b\nc\n", "first");
        write(&fx, "a.txt", "a\n\t b  \nc\n");
        let plain = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        assert!(!plain.hunks.is_empty());
        let ignored = get_working_diff_with(
            fx.path_str(),
            "a.txt",
            false,
            DiffSettings::new(None, Some(true)),
        )
        .unwrap();
        assert!(ignored.hunks.is_empty());
    }
}
