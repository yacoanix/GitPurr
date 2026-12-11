//! Staging, unstaging and discarding changes. Everything that writes goes through the git CLI.

use std::path::{Component, Path, PathBuf};

use encoding_rs::UTF_8;
use git2::{Delta, DiffOptions, Patch, Repository};
use serde::Deserialize;

use crate::error::{AppError, AppResult};
use crate::git::cli::{run_git, run_git_paths};
use crate::git::diff::{
    DEFAULT_CONTEXT, Decoding, MAX_DIFF_LINES, WideSides, find_delta, resolve_decoding,
};
use crate::git::encoding::{self, TextEncoding};
use crate::git::graph::lossy;
use crate::git::patch::{self, Direction, FileKind, LineOrigin, RawFile, RawHunk, RawLine};
use crate::git::status::{staged_diff, unstaged_diff};

/// What to do with the selected hunk or lines.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PatchAction {
    Stage,
    Unstage,
    Discard,
}

/// Rejects empty, absolute and parent-escaping relative paths.
fn validate_rel_path(path: &str) -> AppResult<()> {
    let p = Path::new(path);
    let bad = path.is_empty()
        || p.is_absolute()
        || p.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
        || p.components()
            .next()
            .is_some_and(|c| c.as_os_str() == ".git");
    if bad {
        Err(AppError::Other(format!("invalid path: {path}")))
    } else {
        Ok(())
    }
}

fn validate_all(paths: &[String]) -> AppResult<()> {
    paths.iter().try_for_each(|p| validate_rel_path(p))
}

fn is_unborn(repo_path: &str) -> AppResult<bool> {
    let repo = Repository::open(repo_path)?;
    Ok(matches!(repo.head(), Err(e) if e.code() == git2::ErrorCode::UnbornBranch))
}

pub fn stage_files(path: &str, paths: &[String]) -> AppResult<()> {
    validate_all(paths)?;
    if paths.is_empty() {
        return Ok(());
    }
    run_git_paths(path, &["add"], paths).map(drop)
}

pub fn unstage_files(path: &str, paths: &[String]) -> AppResult<()> {
    validate_all(paths)?;
    if paths.is_empty() {
        return Ok(());
    }
    if is_unborn(path)? {
        run_git_paths(
            path,
            &["rm", "--cached", "-r", "-q", "--ignore-unmatch"],
            paths,
        )
        .map(drop)
    } else {
        run_git_paths(path, &["restore", "--staged"], paths).map(drop)
    }
}

pub fn stage_all(path: &str) -> AppResult<()> {
    run_git(path, &["add", "-A"], None).map(drop)
}

pub fn unstage_all(path: &str) -> AppResult<()> {
    unstage_files(path, &[".".to_string()])
}

/// Whether the index tracks `rel` as a file or as a directory with tracked files.
fn is_tracked(index: &git2::Index, workdir: &Path, rel: &str) -> bool {
    if index.get_path(Path::new(rel), 0).is_some() {
        return true;
    }
    if workdir.join(rel).is_dir() {
        let prefix = format!("{}/", rel.trim_end_matches('/'));
        return index.iter().any(|e| lossy(&e.path).starts_with(&prefix));
    }
    false
}

/// Deletes an untracked file or directory, refusing anything outside the working tree.
fn delete_untracked(workdir: &Path, rel: &str) -> AppResult<()> {
    let root = workdir.canonicalize()?;
    let target: PathBuf = workdir.join(rel);
    let meta = match std::fs::symlink_metadata(&target) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    // Resolve the parent so symlinked directories cannot lead outside the repository.
    let parent = target
        .parent()
        .ok_or_else(|| AppError::Other(format!("invalid path: {rel}")))?
        .canonicalize()?;
    if !parent.starts_with(&root) {
        return Err(AppError::Other(format!(
            "path outside the repository: {rel}"
        )));
    }
    if meta.is_dir() && !meta.file_type().is_symlink() {
        std::fs::remove_dir_all(&target)?;
    } else {
        std::fs::remove_file(&target)?;
    }
    Ok(())
}

/// Reverts tracked files to the index and deletes untracked ones.
pub fn discard_files(path: &str, paths: &[String]) -> AppResult<()> {
    validate_all(paths)?;
    if paths.is_empty() {
        return Ok(());
    }
    let repo = Repository::open(path)?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| AppError::Git("repository has no working directory".into()))?
        .to_path_buf();
    let index = repo.index()?;
    let (tracked, untracked): (Vec<&String>, Vec<&String>) =
        paths.iter().partition(|p| is_tracked(&index, &workdir, p));
    if !tracked.is_empty() {
        let list: Vec<String> = tracked.into_iter().cloned().collect();
        run_git_paths(path, &["restore", "--worktree"], &list)?;
    }
    for rel in untracked {
        delete_untracked(&workdir, rel)?;
    }
    Ok(())
}

fn raw_origin(origin: char) -> Option<LineOrigin> {
    match origin {
        ' ' => Some(LineOrigin::Context),
        '+' => Some(LineOrigin::Add),
        '-' => Some(LineOrigin::Del),
        '=' | '>' | '<' => Some(LineOrigin::NoEol),
        _ => None,
    }
}

/// Decoded text of a UTF-16 file: the patch is built on it, applied to it and the result is
/// written back in the file's own encoding.
struct WideFile {
    sides: WideSides,
}

/// Reads the current diff of `file_path` as a raw file plus the displayed hunk headers.
fn raw_file(
    repo: &Repository,
    file_path: &str,
    staged: bool,
    setting: Option<&TextEncoding>,
) -> AppResult<(RawFile, Vec<String>, Option<WideFile>)> {
    let diff = if staged {
        staged_diff(repo, DEFAULT_CONTEXT)?
    } else {
        unstaged_diff(repo, DEFAULT_CONTEXT, Some(file_path))?
    };
    let idx = find_delta(&diff, file_path)
        .ok_or_else(|| AppError::Other(format!("no changes for: {file_path}")))?;
    let Some(diff_patch) = Patch::from_diff(&diff, idx)? else {
        return Err(AppError::Other(format!("no diff for: {file_path}")));
    };
    let delta = diff_patch.delta();
    let decoding = resolve_decoding(repo, &delta, setting);
    let mut opts = DiffOptions::new();
    opts.context_lines(DEFAULT_CONTEXT);
    let (text_patch, wide, enc) = match &decoding {
        Decoding::Wide(w) => (
            Some(Patch::from_buffers(
                w.old.text.as_bytes(),
                None,
                w.new.text.as_bytes(),
                None,
                Some(&mut opts),
            )?),
            Some(WideFile { sides: w.clone() }),
            UTF_8,
        ),
        Decoding::Plain(enc) => (None, None, *enc),
    };
    let p = text_patch.as_ref().unwrap_or(&diff_patch);
    if delta.flags().is_binary() && wide.is_none() {
        return Err(AppError::Other(
            "binary files cannot be partially staged".into(),
        ));
    }
    let (kind, mode_file) = match delta.status() {
        Delta::Added | Delta::Untracked => (FileKind::Added, delta.new_file()),
        Delta::Deleted => (FileKind::Deleted, delta.old_file()),
        // A staged rename is edited at its new path; the old path stays deleted in the index.
        Delta::Modified | Delta::Renamed | Delta::Copied => (FileKind::Modified, delta.new_file()),
        _ => {
            return Err(AppError::Other(
                "only added, modified, renamed and deleted files can be partially staged".into(),
            ));
        }
    };
    let mode = format!("{:o}", i32::from(mode_file.mode()));

    let mut hunks = Vec::with_capacity(p.num_hunks());
    let mut headers = Vec::with_capacity(p.num_hunks());
    let mut total = 0usize;
    for h in 0..p.num_hunks() {
        let (hunk, count) = p.hunk(h)?;
        let mut lines = Vec::with_capacity(count);
        for l in 0..count {
            let line = p.line_in_hunk(h, l)?;
            let Some(origin) = raw_origin(line.origin()) else {
                continue;
            };
            lines.push(RawLine {
                origin,
                content: line.content().to_vec(),
            });
        }
        total += lines.len();
        if total > MAX_DIFF_LINES {
            return Err(AppError::Other(
                "the diff is too large to select lines".into(),
            ));
        }
        headers.push(encoding::decode(hunk.header(), enc).trim_end().to_string());
        hunks.push(RawHunk {
            old_start: hunk.old_start(),
            old_lines: hunk.old_lines(),
            new_start: hunk.new_start(),
            new_lines: hunk.new_lines(),
            lines,
        });
    }
    let path = lossy(
        if kind == FileKind::Deleted {
            delta.old_file().path_bytes()
        } else {
            delta.new_file().path_bytes()
        }
        .unwrap_or_default(),
    );
    Ok((
        RawFile {
            path,
            kind,
            mode,
            hunks,
        },
        headers,
        wide,
    ))
}

/// The `@@ -a,b +c,d @@` part of a hunk header (the text after it is only a hint).
fn hunk_key(header: &str) -> &str {
    header
        .match_indices("@@")
        .nth(1)
        .map_or(header, |(i, _)| &header[..i + 2])
}

/// Stages, unstages or discards one hunk, or only the selected lines of it.
///
/// `staged` tells which side of the working diff the hunk comes from (`unstage` needs the
/// staged side, `stage` and `discard` the unstaged one). `expected_header` guards against a
/// stale diff: the call fails when the hunk at `hunk_index` no longer has that header.
#[cfg(test)]
pub fn apply_patch_selection(
    path: &str,
    file_path: &str,
    staged: bool,
    hunk_index: usize,
    expected_header: Option<&str>,
    line_indices: Option<&[u32]>,
    action: PatchAction,
) -> AppResult<()> {
    apply_patch_selection_with(
        path,
        file_path,
        staged,
        hunk_index,
        expected_header,
        line_indices,
        None,
        action,
    )
}

/// [`apply_patch_selection`] for a file shown with the given text encoding setting.
///
/// Patches are built from the raw bytes of the diff, so files of an ASCII-compatible
/// encoding are never re-encoded. UTF-16 files cannot go through `git apply`: their edit is
/// computed on the decoded text and written back (index blob or working file) re-encoded.
#[allow(clippy::too_many_arguments)]
pub fn apply_patch_selection_with(
    path: &str,
    file_path: &str,
    staged: bool,
    hunk_index: usize,
    expected_header: Option<&str>,
    line_indices: Option<&[u32]>,
    setting: Option<&TextEncoding>,
    action: PatchAction,
) -> AppResult<()> {
    validate_rel_path(file_path)?;
    let (want_staged, direction, args): (bool, Direction, &[&str]) = match action {
        PatchAction::Stage => (false, Direction::Forward, &["apply", "--cached"]),
        PatchAction::Unstage => (
            true,
            Direction::Reverse,
            &["apply", "--cached", "--reverse"],
        ),
        PatchAction::Discard => (false, Direction::Reverse, &["apply", "--reverse"]),
    };
    if staged != want_staged {
        return Err(AppError::Other(format!(
            "cannot {action:?} a hunk of the {} side",
            if staged { "staged" } else { "unstaged" }
        )));
    }
    let repo = Repository::open(path)?;
    let (file, headers, wide) = raw_file(&repo, file_path, staged, setting)?;
    drop(repo);
    if let Some(expected) = expected_header
        && headers.get(hunk_index).map(|h| hunk_key(h)) != Some(hunk_key(expected))
    {
        return Err(AppError::Other(
            "the file changed since the diff was loaded; refresh and try again".into(),
        ));
    }
    let patch = patch::build_patch(&file, hunk_index, line_indices, direction)?;
    if let Some(wide) = wide {
        return apply_wide(path, &file, &wide.sides, &patch, direction, action);
    }
    let mut full: Vec<&str> = args.to_vec();
    full.extend(["--whitespace=nowarn", "-"]);
    run_git(path, &full, Some(&patch)).map(drop)
}

/// Applies `patch` to the decoded text of a UTF-16 file and writes the re-encoded result.
fn apply_wide(
    path: &str,
    file: &RawFile,
    sides: &WideSides,
    patch: &[u8],
    direction: Direction,
    action: PatchAction,
) -> AppResult<()> {
    let reverse = direction == Direction::Reverse;
    let (base, other) = if reverse {
        (&sides.new, &sides.old)
    } else {
        (&sides.old, &sides.new)
    };
    let result = patch::apply_to_text(&base.text, patch, reverse)?;
    // An empty side carries no byte order mark: take the one of the other side.
    let bom = if base.text.is_empty() {
        other.bom
    } else {
        base.bom
    };
    let bytes = if result.is_empty() {
        Vec::new()
    } else {
        encoding::encode(&result, sides.enc, bom)
    };
    match action {
        PatchAction::Discard => {
            let target = Path::new(path).join(&file.path);
            if result.is_empty() && file.kind == FileKind::Added {
                std::fs::remove_file(target)?;
            } else {
                std::fs::write(target, bytes)?;
            }
            Ok(())
        }
        PatchAction::Stage | PatchAction::Unstage => {
            let removes = result.is_empty()
                && match action {
                    PatchAction::Stage => file.kind == FileKind::Deleted,
                    _ => file.kind == FileKind::Added,
                };
            if removes {
                return run_git(
                    path,
                    &["update-index", "--force-remove", "--", &file.path],
                    None,
                )
                .map(drop);
            }
            let oid = run_git(
                path,
                &["hash-object", "-w", "--no-filters", "--stdin"],
                Some(&bytes),
            )?;
            let entry = format!("{},{},{}", file.mode, oid.trim(), file.path);
            run_git(
                path,
                &["update-index", "--add", "--cacheinfo", &entry],
                None,
            )
            .map(drop)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::diff::FileStatus;
    use crate::git::status::{get_status, get_working_diff};
    use crate::git::test_utils::Fixture;

    fn write(fx: &Fixture, file: &str, content: &str) {
        let p = fx.dir.path().join(file);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(p, content).unwrap();
    }

    fn read(fx: &Fixture, file: &str) -> String {
        std::fs::read_to_string(fx.dir.path().join(file)).unwrap()
    }

    fn git_out(fx: &Fixture, args: &[&str]) -> String {
        run_git(fx.path_str(), args, None).unwrap()
    }

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn numbered(n: usize) -> String {
        (1..=n).map(|i| format!("l{i}\n")).collect()
    }

    #[test]
    fn stage_and_unstage_files() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        write(&fx, "a.txt", "2\n");
        write(&fx, "new.txt", "n\n");
        stage_files(fx.path_str(), &paths(&["a.txt", "new.txt"])).unwrap();
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.staged.len(), 2);
        assert!(s.unstaged.is_empty());
        unstage_files(fx.path_str(), &paths(&["a.txt", "new.txt"])).unwrap();
        let s = get_status(fx.path_str()).unwrap();
        assert!(s.staged.is_empty());
        assert_eq!(s.unstaged.len(), 2);
    }

    #[test]
    fn stages_deletions() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        std::fs::remove_file(fx.dir.path().join("a.txt")).unwrap();
        stage_files(fx.path_str(), &paths(&["a.txt"])).unwrap();
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.staged[0].status, FileStatus::Deleted);
    }

    #[test]
    fn stage_all_and_unstage_all() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        write(&fx, "a.txt", "2\n");
        write(&fx, "d/new.txt", "n\n");
        stage_all(fx.path_str()).unwrap();
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.staged.len(), 2);
        unstage_all(fx.path_str()).unwrap();
        let s = get_status(fx.path_str()).unwrap();
        assert!(s.staged.is_empty());
        assert_eq!(s.unstaged.len(), 2);
    }

    #[test]
    fn rapid_stage_all_unstage_all_with_concurrent_refreshes_stays_fast() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::Instant;
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        write(&fx, "a.txt", "2\n");
        let stop = AtomicBool::new(false);
        let path = fx.path_str().to_string();
        let mut worst = std::time::Duration::ZERO;
        let started = Instant::now();
        std::thread::scope(|scope| {
            // Status refreshes triggered by watcher events keep reading while we write.
            scope.spawn(|| {
                while !stop.load(Ordering::SeqCst) {
                    get_status(&path).unwrap();
                }
            });
            for i in 0..30 {
                let t = Instant::now();
                if i % 2 == 0 {
                    stage_all(&path).unwrap();
                } else {
                    unstage_all(&path).unwrap();
                }
                worst = worst.max(t.elapsed());
            }
            stop.store(true, Ordering::SeqCst);
        });
        eprintln!("30 ops in {:?}, worst {:?}", started.elapsed(), worst);
        // 30 is even: the last op was an unstage.
        let s = get_status(&path).unwrap();
        assert!(s.staged.is_empty());
        assert_eq!(s.unstaged.len(), 1);
        assert!(worst < std::time::Duration::from_secs(3), "worst {worst:?}");
    }

    #[test]
    fn unstage_with_unborn_head() {
        let fx = Fixture::new();
        write(&fx, "a.txt", "x\n");
        write(&fx, "b.txt", "y\n");
        stage_files(fx.path_str(), &paths(&["a.txt", "b.txt"])).unwrap();
        unstage_files(fx.path_str(), &paths(&["a.txt"])).unwrap();
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.staged.len(), 1);
        assert_eq!(s.staged[0].path, "b.txt");
        unstage_all(fx.path_str()).unwrap();
        assert!(get_status(fx.path_str()).unwrap().staged.is_empty());
        // The files are still on disk.
        assert_eq!(read(&fx, "a.txt"), "x\n");
    }

    #[test]
    fn discards_tracked_and_untracked() {
        let fx = Fixture::new();
        fx.commit("a.txt", "orig\n", "first");
        write(&fx, "a.txt", "changed\n");
        write(&fx, "junk.txt", "j\n");
        write(&fx, "dir/inner/x.txt", "x\n");
        discard_files(fx.path_str(), &paths(&["a.txt", "junk.txt", "dir"])).unwrap();
        assert_eq!(read(&fx, "a.txt"), "orig\n");
        assert!(!fx.dir.path().join("junk.txt").exists());
        assert!(!fx.dir.path().join("dir").exists());
        assert!(get_status(fx.path_str()).unwrap().unstaged.is_empty());
    }

    #[test]
    fn discard_restores_deleted_file_and_keeps_staged_content() {
        let fx = Fixture::new();
        fx.commit("a.txt", "orig\n", "first");
        write(&fx, "a.txt", "staged\n");
        stage_files(fx.path_str(), &paths(&["a.txt"])).unwrap();
        write(&fx, "a.txt", "worktree\n");
        discard_files(fx.path_str(), &paths(&["a.txt"])).unwrap();
        assert_eq!(read(&fx, "a.txt"), "staged\n");
    }

    #[test]
    fn rejects_paths_escaping_the_repo() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("victim.txt");
        std::fs::write(&victim, "keep").unwrap();
        for bad in ["../victim.txt", "a/../../victim.txt", "", ".git/config"] {
            assert!(
                discard_files(fx.path_str(), &paths(&[bad])).is_err(),
                "{bad}"
            );
            assert!(stage_files(fx.path_str(), &paths(&[bad])).is_err(), "{bad}");
            assert!(
                unstage_files(fx.path_str(), &paths(&[bad])).is_err(),
                "{bad}"
            );
        }
        let abs = victim.to_string_lossy().into_owned();
        assert!(discard_files(fx.path_str(), &[abs]).is_err());
        assert!(victim.exists());
    }

    fn two_hunk_file(fx: &Fixture) {
        fx.commit("a.txt", &numbered(30), "first");
        let changed = numbered(30)
            .replace("l3\n", "THREE\n")
            .replace("l28\n", "TWENTYEIGHT\n");
        write(fx, "a.txt", &changed);
    }

    #[test]
    fn stage_one_hunk_then_unstage_it() {
        let fx = Fixture::new();
        two_hunk_file(&fx);
        let d = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        assert_eq!(d.hunks.len(), 2);
        let header = d.hunks[1].header.clone();
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            1,
            Some(&header),
            None,
            PatchAction::Stage,
        )
        .unwrap();
        let staged = git_out(&fx, &["diff", "--cached"]);
        assert!(staged.contains("+TWENTYEIGHT") && !staged.contains("+THREE"));
        let unstaged = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        assert_eq!(unstaged.hunks.len(), 1);

        let sd = get_working_diff(fx.path_str(), "a.txt", true, None).unwrap();
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            true,
            0,
            Some(&sd.hunks[0].header),
            None,
            PatchAction::Unstage,
        )
        .unwrap();
        assert!(git_out(&fx, &["diff", "--cached"]).is_empty());
        assert_eq!(
            get_working_diff(fx.path_str(), "a.txt", false, None)
                .unwrap()
                .hunks
                .len(),
            2
        );
    }

    #[test]
    fn concurrent_line_staging_never_hits_the_index_lock() {
        let fx = Fixture::new();
        for i in 0..6 {
            fx.commit(&format!("f{i}.txt"), &numbered(10), "add");
        }
        for i in 0..6 {
            let changed = numbered(10).replace("l5\n", "X5\nY5\n");
            write(&fx, &format!("f{i}.txt"), &changed);
        }
        let path = fx.path_str().to_string();
        let handles: Vec<_> = (0..6)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    // Stage the added line only (indices: 3 ctx, -l5, +X5, +Y5 ...).
                    apply_patch_selection(
                        &path,
                        &format!("f{i}.txt"),
                        false,
                        0,
                        None,
                        Some(&[4]),
                        PatchAction::Stage,
                    )
                })
            })
            .collect();
        for h in handles {
            let r = h.join().unwrap();
            assert!(r.is_ok(), "{r:?}");
        }
        let cached = git_out(&fx, &["diff", "--cached", "--name-only"]);
        assert_eq!(cached.lines().count(), 6);
    }

    #[test]
    fn discard_one_hunk() {
        let fx = Fixture::new();
        two_hunk_file(&fx);
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            None,
            PatchAction::Discard,
        )
        .unwrap();
        let content = read(&fx, "a.txt");
        assert!(content.contains("l3\n") && content.contains("TWENTYEIGHT"));
    }

    #[test]
    fn stale_header_is_rejected() {
        let fx = Fixture::new();
        two_hunk_file(&fx);
        let err = apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            Some("@@ -1,1 +1,1 @@"),
            None,
            PatchAction::Stage,
        );
        assert!(err.is_err());
        assert!(git_out(&fx, &["diff", "--cached"]).is_empty());
    }

    #[test]
    fn wrong_side_is_rejected() {
        let fx = Fixture::new();
        two_hunk_file(&fx);
        assert!(
            apply_patch_selection(
                fx.path_str(),
                "a.txt",
                true,
                0,
                None,
                None,
                PatchAction::Stage
            )
            .is_err()
        );
    }

    #[test]
    fn stage_only_selected_lines() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a\nb\nc\nd\n", "first");
        // Replace b with B1,B2 and delete c.
        write(&fx, "a.txt", "a\nB1\nB2\nd\n");
        let d = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        let lines = &d.hunks[0].lines;
        // a, -b, -c, +B1, +B2, d
        assert_eq!(lines.len(), 6);
        // Stage -b and +B1 only (git orders kept context before additions).
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[1, 3]),
            PatchAction::Stage,
        )
        .unwrap();
        let cached = git_out(&fx, &["show", ":a.txt"]);
        assert_eq!(cached, "a\nc\nB1\nd\n");
        // The remaining change is still unstaged.
        let rest = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        let kinds: Vec<_> = rest.hunks[0]
            .lines
            .iter()
            .map(|l| (l.kind, l.content.as_str()))
            .collect();
        use crate::git::diff::LineKind::{Add, Del};
        assert!(kinds.contains(&(Del, "c")) && kinds.contains(&(Add, "B2")));

        // Unstage only +B1.
        let sd = get_working_diff(fx.path_str(), "a.txt", true, None).unwrap();
        let idx = sd.hunks[0]
            .lines
            .iter()
            .position(|l| l.kind == Add && l.content == "B1")
            .unwrap() as u32;
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            true,
            0,
            None,
            Some(&[idx]),
            PatchAction::Unstage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "a\nc\nd\n");
    }

    #[test]
    fn discard_only_selected_lines() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a\nb\nc\n", "first");
        write(&fx, "a.txt", "a\nX\nY\nc\n");
        let d = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        // a, -b, +X, +Y, c ; discard +Y and -b.
        assert_eq!(d.hunks[0].lines.len(), 5);
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[1, 3]),
            PatchAction::Discard,
        )
        .unwrap();
        assert_eq!(read(&fx, "a.txt"), "a\nb\nX\nc\n");
    }

    #[test]
    fn stage_lines_of_new_untracked_file() {
        let fx = Fixture::new();
        fx.commit("a.txt", "x\n", "first");
        write(&fx, "n.txt", "one\ntwo\nthree\n");
        apply_patch_selection(
            fx.path_str(),
            "n.txt",
            false,
            0,
            None,
            Some(&[0, 2]),
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":n.txt"]), "one\nthree\n");
        let s = get_status(fx.path_str()).unwrap();
        assert_eq!(s.staged[0].path, "n.txt");
        assert_eq!(s.unstaged[0].path, "n.txt");
        // Whole-hunk stage of the remaining part completes the file.
        apply_patch_selection(
            fx.path_str(),
            "n.txt",
            false,
            0,
            None,
            None,
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":n.txt"]), "one\ntwo\nthree\n");
    }

    #[test]
    fn stage_and_unstage_deleted_file_hunk() {
        let fx = Fixture::new();
        fx.commit("a.txt", "one\ntwo\n", "first");
        std::fs::remove_file(fx.dir.path().join("a.txt")).unwrap();
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            None,
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(
            get_status(fx.path_str()).unwrap().staged[0].status,
            FileStatus::Deleted
        );
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            true,
            0,
            None,
            None,
            PatchAction::Unstage,
        )
        .unwrap();
        assert!(get_status(fx.path_str()).unwrap().staged.is_empty());
    }

    #[test]
    fn discard_hunk_of_untracked_file_deletes_it() {
        let fx = Fixture::new();
        fx.commit("a.txt", "x\n", "first");
        write(&fx, "n.txt", "one\n");
        apply_patch_selection(
            fx.path_str(),
            "n.txt",
            false,
            0,
            None,
            None,
            PatchAction::Discard,
        )
        .unwrap();
        assert!(!fx.dir.path().join("n.txt").exists());
    }

    #[test]
    fn handles_missing_newline_at_eof() {
        let fx = Fixture::new();
        fx.commit("a.txt", "one\ntwo", "first");
        write(&fx, "a.txt", "one\ntwo\nthree");
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            None,
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "one\ntwo\nthree");
        assert!(get_status(fx.path_str()).unwrap().unstaged.is_empty());
    }

    #[test]
    fn preserves_crlf() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a\r\nb\r\nc\r\n", "first");
        write(&fx, "a.txt", "a\r\nB\r\nc\r\n");
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            None,
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "a\r\nB\r\nc\r\n");
    }

    #[test]
    fn partial_selection_of_file_with_spaces_in_name() {
        let fx = Fixture::new();
        fx.commit("my file.txt", "a\nb\nc\n", "first");
        write(&fx, "my file.txt", "a\nB\nC\n");
        apply_patch_selection(
            fx.path_str(),
            "my file.txt",
            false,
            0,
            None,
            Some(&[1, 3]),
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":my file.txt"]), "a\nc\nB\n");
    }

    #[test]
    fn stages_a_change_at_the_very_start_and_end_of_a_file() {
        let fx = Fixture::new();
        fx.commit("a.txt", &numbered(20), "first");
        let changed = numbered(20)
            .replacen("l1\n", "FIRST\n", 1)
            .replace("l20\n", "LAST\n");
        write(&fx, "a.txt", &changed);
        let d = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        assert_eq!(d.hunks.len(), 2);
        // Only the replacement of the last line (-l20, +LAST).
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            1,
            None,
            Some(&[3, 4]),
            PatchAction::Stage,
        )
        .unwrap();
        let cached = git_out(&fx, &["show", ":a.txt"]);
        assert_eq!(cached, numbered(19) + "LAST\n");
        // Now the first line: only the addition, keeping the old line.
        let d = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        let add = d.hunks[0]
            .lines
            .iter()
            .position(|l| l.content == "FIRST")
            .unwrap() as u32;
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[add]),
            PatchAction::Stage,
        )
        .unwrap();
        let cached = git_out(&fx, &["show", ":a.txt"]);
        assert!(cached.starts_with("l1\nFIRST\nl2\n"), "{cached}");
    }

    #[test]
    fn stages_only_a_deletion() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n2\n3\n4\n", "first");
        write(&fx, "a.txt", "1\n4\n");
        let d = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        let del3 = d.hunks[0]
            .lines
            .iter()
            .position(|l| l.content == "3")
            .unwrap() as u32;
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[del3]),
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "1\n2\n4\n");
    }

    #[test]
    fn stages_only_some_deleted_lines_of_a_deleted_file() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n2\n3\n", "first");
        std::fs::remove_file(fx.dir.path().join("a.txt")).unwrap();
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[1]),
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "1\n3\n");
    }

    #[test]
    fn partial_selection_keeps_crlf_line_endings() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a\r\nb\r\nc\r\nd\r\n", "first");
        write(&fx, "a.txt", "a\r\nB\r\nC\r\nd\r\n");
        // a, -b, -c, +B, +C, d : stage only -b and +B.
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[1, 3]),
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "a\r\nc\r\nB\r\nd\r\n");
        // Unstage that same pair again.
        let sd = get_working_diff(fx.path_str(), "a.txt", true, None).unwrap();
        let idx: Vec<u32> = sd.hunks[0]
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind != crate::git::diff::LineKind::Context)
            .map(|(i, _)| i as u32)
            .collect();
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            true,
            0,
            None,
            Some(&idx),
            PatchAction::Unstage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "a\r\nb\r\nc\r\nd\r\n");
    }

    #[test]
    fn partial_selection_near_a_missing_final_newline() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a\nb\nc", "first");
        write(&fx, "a.txt", "A\nb\nc");
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[0]),
            PatchAction::Stage,
        )
        .unwrap();
        // Only the deletion is staged; the added line is still pending.
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "b\nc");
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            None,
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "A\nb\nc");
    }

    #[test]
    fn unstages_lines_of_a_staged_new_file() {
        let fx = Fixture::new();
        fx.commit("a.txt", "x\n", "first");
        write(&fx, "n.txt", "one\ntwo\nthree\n");
        stage_files(fx.path_str(), &paths(&["n.txt"])).unwrap();
        apply_patch_selection(
            fx.path_str(),
            "n.txt",
            true,
            0,
            None,
            Some(&[1]),
            PatchAction::Unstage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":n.txt"]), "one\nthree\n");
    }

    #[test]
    fn unstages_lines_of_a_staged_rename() {
        let fx = Fixture::new();
        fx.commit("old.txt", &numbered(12), "first");
        git_out(&fx, &["mv", "old.txt", "new.txt"]);
        write(&fx, "new.txt", &numbered(12).replace("l6\n", "SIX\n"));
        stage_files(fx.path_str(), &paths(&["new.txt"])).unwrap();
        let sd = get_working_diff(fx.path_str(), "new.txt", true, None).unwrap();
        assert_eq!(sd.status, FileStatus::Renamed);
        let idx: Vec<u32> = sd.hunks[0]
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind != crate::git::diff::LineKind::Context)
            .map(|(i, _)| i as u32)
            .collect();
        apply_patch_selection(
            fx.path_str(),
            "new.txt",
            true,
            0,
            None,
            Some(&idx),
            PatchAction::Unstage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":new.txt"]), numbered(12));
    }

    #[test]
    fn partial_selection_with_autocrlf_checkout() {
        let fx = Fixture::new();
        fx.commit("a.txt", "a\nb\nc\n", "first");
        git_out(&fx, &["config", "core.autocrlf", "true"]);
        // A Windows checkout: CRLF in the working tree, LF in the index.
        write(&fx, "a.txt", "a\r\nB\r\nc\r\nD\r\n");
        let d = get_working_diff(fx.path_str(), "a.txt", false, None).unwrap();
        let b = d.hunks[0]
            .lines
            .iter()
            .position(|l| l.content.trim_end() == "B")
            .unwrap() as u32;
        let del = b - 1;
        apply_patch_selection(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[del, b]),
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git_out(&fx, &["show", ":a.txt"]), "a\nB\nc\n");
    }

    // --- text encodings: the bytes of the file must survive partial staging ---

    fn write_bytes(fx: &Fixture, file: &str, bytes: &[u8]) {
        std::fs::write(fx.dir.path().join(file), bytes).unwrap();
    }

    fn commit_bytes(fx: &Fixture, file: &str, bytes: &[u8]) {
        write_bytes(fx, file, bytes);
        git_out(fx, &["add", file]);
        git_out(fx, &["commit", "-q", "-m", "first"]);
    }

    /// Raw bytes of the blob the index holds for `file`.
    fn index_bytes(fx: &Fixture, file: &str) -> Vec<u8> {
        let mut index = fx.repo.index().unwrap();
        index.read(true).unwrap();
        let entry = index.get_path(Path::new(file), 0).unwrap();
        fx.repo.find_blob(entry.id).unwrap().content().to_vec()
    }

    fn utf16le(text: &str, bom: bool) -> Vec<u8> {
        encoding::encode(text, encoding_rs::UTF_16LE, bom)
    }

    fn setting(mode: &str) -> TextEncoding {
        TextEncoding {
            mode: mode.into(),
            ..Default::default()
        }
    }

    fn index_of(lines: &[crate::git::diff::DiffLine], text: &str) -> u32 {
        lines.iter().position(|l| l.content == text).unwrap() as u32
    }

    const LATIN1_OLD: &[u8] = b"caf\xe9 uno\nmedio\nl\xednea dos\nfin\n";
    const LATIN1_NEW: &[u8] = b"caf\xe9 UNO\nmedio\nl\xednea DOS\nfin\n";

    fn diff_with(
        fx: &Fixture,
        staged: bool,
        enc: Option<&TextEncoding>,
    ) -> crate::git::diff::FileDiff {
        crate::git::status::get_working_diff_with(
            fx.path_str(),
            "a.txt",
            staged,
            crate::git::diff::DiffSettings::new(None, None).with_encoding(enc.cloned()),
        )
        .unwrap()
    }

    #[test]
    fn windows_1252_diff_is_decoded_and_line_staging_keeps_the_bytes() {
        let fx = Fixture::new();
        commit_bytes(&fx, "a.txt", LATIN1_OLD);
        write_bytes(&fx, "a.txt", LATIN1_NEW);
        let enc = setting("windows-1252");
        let d = diff_with(&fx, false, Some(&enc));
        let lines = &d.hunks[0].lines;
        let (old1, new1) = (index_of(lines, "café uno"), index_of(lines, "café UNO"));
        assert_eq!(
            lines[index_of(lines, "línea dos") as usize].content,
            "línea dos"
        );

        apply_patch_selection_with(
            fx.path_str(),
            "a.txt",
            false,
            0,
            Some(&d.hunks[0].header),
            Some(&[old1, new1]),
            Some(&enc),
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(
            index_bytes(&fx, "a.txt"),
            b"caf\xe9 UNO\nmedio\nl\xednea dos\nfin\n".to_vec()
        );
        // The working file is untouched.
        assert_eq!(
            std::fs::read(fx.dir.path().join("a.txt")).unwrap(),
            LATIN1_NEW
        );

        // Unstage that line again.
        let staged = diff_with(&fx, true, Some(&enc));
        let add = index_of(&staged.hunks[0].lines, "café UNO");
        let del = index_of(&staged.hunks[0].lines, "café uno");
        apply_patch_selection_with(
            fx.path_str(),
            "a.txt",
            true,
            0,
            None,
            Some(&[del, add]),
            Some(&enc),
            PatchAction::Unstage,
        )
        .unwrap();
        assert_eq!(index_bytes(&fx, "a.txt"), LATIN1_OLD.to_vec());

        // Discard a single line of the working file.
        let d = diff_with(&fx, false, Some(&enc));
        let add = index_of(&d.hunks[0].lines, "línea DOS");
        let del = index_of(&d.hunks[0].lines, "línea dos");
        apply_patch_selection_with(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[del, add]),
            Some(&enc),
            PatchAction::Discard,
        )
        .unwrap();
        assert_eq!(
            std::fs::read(fx.dir.path().join("a.txt")).unwrap(),
            b"caf\xe9 UNO\nmedio\nl\xednea dos\nfin\n".to_vec()
        );
    }

    #[test]
    fn utf16le_line_staging_writes_utf16le_back() {
        let fx = Fixture::new();
        let old = utf16le("uno\r\nmedio\r\ndos ñ\r\ntres\r\n", true);
        commit_bytes(&fx, "a.txt", &old);
        write_bytes(
            &fx,
            "a.txt",
            &utf16le("UNO\r\nmedio\r\nDOS ñ\r\ntres\r\n", true),
        );

        // Automatic detection finds the byte order mark.
        let d = diff_with(&fx, false, None);
        assert!(!d.is_binary);
        let lines = &d.hunks[0].lines;
        let (del1, add1) = (index_of(lines, "uno"), index_of(lines, "UNO"));
        assert!(lines.iter().any(|l| l.content == "DOS ñ"));

        apply_patch_selection_with(
            fx.path_str(),
            "a.txt",
            false,
            0,
            Some(&d.hunks[0].header),
            Some(&[del1, add1]),
            None,
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(
            index_bytes(&fx, "a.txt"),
            utf16le("UNO\r\nmedio\r\ndos ñ\r\ntres\r\n", true)
        );

        // The rest is still unstaged and can be unstaged / discarded by line.
        let staged = diff_with(&fx, true, None);
        let (del, add) = (
            index_of(&staged.hunks[0].lines, "uno"),
            index_of(&staged.hunks[0].lines, "UNO"),
        );
        apply_patch_selection_with(
            fx.path_str(),
            "a.txt",
            true,
            0,
            None,
            Some(&[del, add]),
            None,
            PatchAction::Unstage,
        )
        .unwrap();
        assert_eq!(index_bytes(&fx, "a.txt"), old);

        let d = diff_with(&fx, false, None);
        let (del, add) = (
            index_of(&d.hunks[0].lines, "dos ñ"),
            index_of(&d.hunks[0].lines, "DOS ñ"),
        );
        apply_patch_selection_with(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[del, add]),
            None,
            PatchAction::Discard,
        )
        .unwrap();
        assert_eq!(
            std::fs::read(fx.dir.path().join("a.txt")).unwrap(),
            utf16le("UNO\r\nmedio\r\ndos ñ\r\ntres\r\n", true)
        );
    }

    #[test]
    fn utf16le_new_file_and_whole_hunk_staging() {
        let fx = Fixture::new();
        fx.commit("x.txt", "x\n", "first");
        let bytes = utf16le("uno\ndos\n", false);
        write_bytes(&fx, "a.txt", &bytes);
        let enc = setting("utf-16le");
        let d = diff_with(&fx, false, Some(&enc));
        assert_eq!(d.hunks[0].lines.len(), 2);
        apply_patch_selection_with(
            fx.path_str(),
            "a.txt",
            false,
            0,
            None,
            Some(&[1]),
            Some(&enc),
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(index_bytes(&fx, "a.txt"), utf16le("dos\n", false));
        apply_patch_selection_with(
            fx.path_str(),
            "a.txt",
            true,
            0,
            None,
            None,
            Some(&enc),
            PatchAction::Unstage,
        )
        .unwrap();
        let mut index = fx.repo.index().unwrap();
        index.read(true).unwrap();
        assert!(index.get_path(Path::new("a.txt"), 0).is_none());
    }

    #[test]
    fn hunk_key_ignores_the_function_hint() {
        assert_eq!(
            hunk_key("@@ -1,3 +1,4 @@ fn caf\u{fffd}()"),
            "@@ -1,3 +1,4 @@"
        );
        assert_eq!(hunk_key("@@ -1,3 +1,4 @@"), "@@ -1,3 +1,4 @@");
    }
}
