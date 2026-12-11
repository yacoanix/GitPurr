//! Commit details and per-file diffs (first parent against the commit).

use encoding_rs::{Encoding, UTF_8};
use git2::{Delta, Diff, DiffFindOptions, DiffOptions, Patch, Repository};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::encoding::{self, TextEncoding, Wide};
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
    /// Set when the entry is a submodule: the commit range replaces a line diff.
    pub submodule: Option<SubmoduleChange>,
}

/// Commit range of a changed submodule pointer. `None` ids mean "absent" (added / removed).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubmoduleChange {
    pub old_sha: Option<String>,
    pub new_sha: Option<String>,
}

/// The submodule commit range of `delta`, when it concerns a submodule (gitlink).
pub fn submodule_change(delta: &git2::DiffDelta<'_>) -> Option<SubmoduleChange> {
    let is_link = |f: git2::DiffFile<'_>| f.mode() == git2::FileMode::Commit;
    if !is_link(delta.old_file()) && !is_link(delta.new_file()) {
        return None;
    }
    let id = |f: git2::DiffFile<'_>| (!f.id().is_zero()).then(|| f.id().to_string());
    Some(SubmoduleChange {
        old_sha: id(delta.old_file()),
        new_sha: id(delta.new_file()),
    })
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
    /// Set for a submodule entry: there are no hunks, only a commit range.
    pub submodule: Option<SubmoduleChange>,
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

/// Options of a rendered diff.
#[derive(Debug, Clone)]
pub struct DiffSettings {
    pub context: u32,
    /// Ignore all whitespace when comparing lines.
    pub ignore_whitespace: bool,
    /// How file bytes become text (`None`: automatic).
    pub encoding: Option<TextEncoding>,
}

impl DiffSettings {
    pub fn new(context: Option<u32>, ignore_whitespace: Option<bool>) -> Self {
        DiffSettings {
            context: context.unwrap_or(DEFAULT_CONTEXT),
            ignore_whitespace: ignore_whitespace.unwrap_or(false),
            encoding: None,
        }
    }

    /// The same settings decoding file contents with `encoding`.
    pub fn with_encoding(mut self, encoding: Option<TextEncoding>) -> Self {
        self.encoding = encoding;
        self
    }

    /// Applies the settings to libgit2 diff options.
    pub fn apply(&self, opts: &mut DiffOptions) {
        opts.context_lines(self.context)
            .ignore_whitespace(self.ignore_whitespace);
    }
}

/// Diff between two trees (`old` may be absent), with renames detected.
pub(crate) fn trees_diff<'r>(
    repo: &'r Repository,
    old_tree: Option<&git2::Tree<'r>>,
    new_tree: &git2::Tree<'r>,
    settings: DiffSettings,
) -> AppResult<Diff<'r>> {
    let mut opts = DiffOptions::new();
    settings.apply(&mut opts);
    let mut diff = repo.diff_tree_to_tree(old_tree, Some(new_tree), Some(&mut opts))?;
    let mut find = DiffFindOptions::new();
    find.renames(true);
    diff.find_similar(Some(&mut find))?;
    Ok(diff)
}

/// Diff of `commit` against its first parent (or the empty tree), with renames detected.
fn commit_diff<'r>(
    repo: &'r Repository,
    commit: &git2::Commit<'r>,
    settings: DiffSettings,
) -> AppResult<Diff<'r>> {
    let new_tree = commit.tree()?;
    let old_tree = match commit.parent(0) {
        Ok(parent) => Some(parent.tree()?),
        Err(_) => None,
    };
    trees_diff(repo, old_tree.as_ref(), &new_tree, settings)
}

pub fn find_commit<'r>(repo: &'r Repository, sha: &str) -> AppResult<git2::Commit<'r>> {
    let object = repo.revparse_single(sha.trim())?;
    object
        .peel_to_commit()
        .map_err(|_| AppError::Git(format!("not a commit: {sha}")))
}

/// Line counts and binary flag of one delta, computed straight from its two blobs.
///
/// `Patch::from_diff` looks up gitattributes and diff drivers for every file, which costs
/// milliseconds per file (seconds for commits touching hundreds of files). Diffing the raw
/// blobs gives the same counts. Returns `None` when a side is not a stored blob (a working
/// tree file, a missing object), so the caller can fall back to `Patch::from_diff`.
pub(crate) fn blob_line_stats(
    repo: &Repository,
    delta: &git2::DiffDelta<'_>,
) -> Option<(u32, u32, bool)> {
    let side = |file: git2::DiffFile<'_>| -> Option<Option<git2::Blob<'_>>> {
        if !file.exists() {
            return Some(None);
        }
        if file.id().is_zero() {
            return None;
        }
        repo.find_blob(file.id()).ok().map(Some)
    };
    let old = side(delta.old_file())?;
    let new = side(delta.new_file())?;
    let old_bytes = old.as_ref().map_or(&[][..], |b| b.content());
    let new_bytes = new.as_ref().map_or(&[][..], |b| b.content());
    let mut opts = DiffOptions::new();
    opts.context_lines(0);
    let patch = Patch::from_buffers(old_bytes, None, new_bytes, None, Some(&mut opts)).ok()?;
    let (_, additions, deletions) = patch.line_stats().ok()?;
    let binary = delta.flags().is_binary() || patch.delta().flags().is_binary();
    Some((additions as u32, deletions as u32, binary))
}

/// Changed files and totals of a diff.
pub(crate) fn changes_of(
    repo: &Repository,
    diff: &Diff<'_>,
) -> AppResult<(Vec<FileChange>, DiffStats)> {
    let mut files = Vec::with_capacity(diff.deltas().len());
    let mut stats = DiffStats {
        files_changed: 0,
        additions: 0,
        deletions: 0,
    };
    for idx in 0..diff.deltas().len() {
        let Some(first) = diff.get_delta(idx) else {
            continue;
        };
        let submodule = submodule_change(&first);
        let fast = if submodule.is_some() {
            None
        } else {
            blob_line_stats(repo, &first)
        };
        let (additions, deletions, is_binary) = match fast {
            Some(counts) => counts,
            None => match Patch::from_diff(diff, idx)? {
                Some(p) => {
                    let (_, a, d) = p.line_stats()?;
                    (a as u32, d as u32, p.delta().flags().is_binary())
                }
                None => (0, 0, first.flags().is_binary()),
            },
        };
        let delta = first;
        let status = status_of(delta.status());
        let (additions, deletions) = if submodule.is_some() {
            (0, 0)
        } else {
            (additions, deletions)
        };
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
            is_binary,
            submodule,
        });
    }
    stats.files_changed = files.len() as u32;
    Ok((files, stats))
}

/// Metadata, changed files and totals of a commit.
pub fn commit_detail(path: &str, sha: &str) -> AppResult<CommitDetail> {
    let repo = Repository::open(path)?;
    let commit = find_commit(&repo, sha)?;
    let diff = commit_diff(&repo, &commit, DiffSettings::new(Some(0), None))?;
    let (files, stats) = changes_of(&repo, &diff)?;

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
    settings: DiffSettings,
) -> AppResult<FileDiff> {
    let repo = Repository::open(path)?;
    let commit = find_commit(&repo, sha)?;
    let diff = commit_diff(&repo, &commit, settings.clone())?;
    file_diff_of(&repo, &diff, file_path, &settings)
}

fn file_diff_of(
    repo: &Repository,
    diff: &Diff<'_>,
    file_path: &str,
    settings: &DiffSettings,
) -> AppResult<FileDiff> {
    let idx = find_delta(diff, file_path)
        .ok_or_else(|| AppError::Other(format!("file not in commit: {file_path}")))?;
    file_diff_at(repo, diff, idx, settings)
}

/// Short description of a commit, for headers.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommitBrief {
    pub sha: String,
    pub short_sha: String,
    pub summary: String,
    pub author_name: String,
    pub author_time: i64,
}

fn brief_of(commit: &git2::Commit<'_>) -> CommitBrief {
    let id = commit.id().to_string();
    CommitBrief {
        short_sha: id.chars().take(7).collect(),
        sha: id,
        summary: lossy(commit.summary_bytes().unwrap_or_default()),
        author_name: lossy(commit.author().name_bytes()),
        author_time: commit.author().when().seconds(),
    }
}

/// Files changed between two commits (`from` is the base, `to` the target).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareDetail {
    pub from: CommitBrief,
    pub to: CommitBrief,
    pub files: Vec<FileChange>,
    pub stats: DiffStats,
}

fn compare_diff<'r>(
    repo: &'r Repository,
    from: &git2::Commit<'r>,
    to: &git2::Commit<'r>,
    settings: DiffSettings,
) -> AppResult<Diff<'r>> {
    trees_diff(repo, Some(&from.tree()?), &to.tree()?, settings)
}

/// Changed files and totals between two commits.
pub fn compare_detail(path: &str, from: &str, to: &str) -> AppResult<CompareDetail> {
    let repo = Repository::open(path)?;
    let from = find_commit(&repo, from)?;
    let to = find_commit(&repo, to)?;
    let diff = compare_diff(&repo, &from, &to, DiffSettings::new(Some(0), None))?;
    let (files, stats) = changes_of(&repo, &diff)?;
    Ok(CompareDetail {
        from: brief_of(&from),
        to: brief_of(&to),
        files,
        stats,
    })
}

/// Line diff of one file between two commits.
pub fn compare_file_diff(
    path: &str,
    from: &str,
    to: &str,
    file_path: &str,
    settings: DiffSettings,
) -> AppResult<FileDiff> {
    let repo = Repository::open(path)?;
    let from = find_commit(&repo, from)?;
    let to = find_commit(&repo, to)?;
    let diff = compare_diff(&repo, &from, &to, settings.clone())?;
    file_diff_of(&repo, &diff, file_path, &settings)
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

/// Files larger than this are never decoded as UTF-16 text.
const WIDE_LIMIT: u64 = 16 * 1024 * 1024;

/// The bytes of one side of a delta: the blob when it is stored, else the working file.
fn side_bytes(repo: &Repository, file: &git2::DiffFile<'_>, is_new: bool) -> Option<Vec<u8>> {
    if file.size() > WIDE_LIMIT {
        return None;
    }
    if !file.id().is_zero()
        && let Ok(blob) = repo.find_blob(file.id())
    {
        return Some(blob.content().to_vec());
    }
    if is_new && let (Some(root), Some(rel)) = (repo.workdir(), file.path()) {
        return std::fs::read(root.join(rel)).ok();
    }
    Some(Vec::new())
}

/// Both sides of a file decoded from UTF-16 (the diff is computed on the text).
#[derive(Debug, Clone)]
pub struct WideSides {
    pub enc: &'static Encoding,
    pub old: Wide,
    pub new: Wide,
}

/// How the contents of one delta become text.
#[derive(Debug, Clone)]
pub enum Decoding {
    /// Bytes are split into lines first, then each line is decoded.
    Plain(&'static Encoding),
    Wide(WideSides),
}

/// Picks the encoding of the file of `delta` (see [`encoding`] for the resolution order).
pub fn resolve_decoding(
    repo: &Repository,
    delta: &git2::DiffDelta<'_>,
    setting: Option<&TextEncoding>,
) -> Decoding {
    let path = delta_path(delta);
    let attr = if setting.is_some_and(|s| s.forced) {
        None
    } else {
        encoding::attribute_value(repo, &path)
    };
    // An explicit single-byte or multi-byte encoding needs no look at the contents.
    if let encoding::Choice::Fixed(enc) = encoding::choose(attr.as_deref(), setting, &[])
        && !encoding::is_wide(enc)
    {
        return Decoding::Plain(enc);
    }
    let old = side_bytes(repo, &delta.old_file(), false);
    let new = side_bytes(repo, &delta.new_file(), true);
    let sample = match (&new, &old) {
        (Some(n), _) if !n.is_empty() => n.as_slice(),
        (_, Some(o)) => o.as_slice(),
        _ => &[],
    };
    let enc = encoding::resolve_with(attr.as_deref(), setting, sample);
    if encoding::is_wide(enc) {
        // A BOM is authoritative for the byte order unless the user picked one.
        let enc = if setting.is_some_and(|s| s.forced) {
            enc
        } else {
            encoding::sniff_bom(sample)
                .filter(|e| encoding::is_wide(e))
                .unwrap_or(enc)
        };
        if let (Some(old), Some(new)) = (&old, &new)
            && let (Some(old), Some(new)) = (decode_side(old, enc), decode_side(new, enc))
        {
            return Decoding::Wide(WideSides { enc, old, new });
        }
        return Decoding::Plain(UTF_8);
    }
    Decoding::Plain(enc)
}

fn decode_side(bytes: &[u8], enc: &'static Encoding) -> Option<Wide> {
    if bytes.is_empty() {
        return Some(Wide {
            text: String::new(),
            bom: false,
        });
    }
    encoding::decode_wide(bytes, enc)
}

fn delta_path(delta: &git2::DiffDelta<'_>) -> String {
    path_of(delta.new_file())
        .or_else(|| path_of(delta.old_file()))
        .unwrap_or_default()
}

/// Line diff of delta `idx`, decoding file contents as `settings.encoding` says.
pub fn file_diff_at(
    repo: &Repository,
    diff: &Diff<'_>,
    idx: usize,
    settings: &DiffSettings,
) -> AppResult<FileDiff> {
    let Some(patch) = Patch::from_diff(diff, idx)? else {
        return Err(AppError::Other("no diff for the file".into()));
    };
    let delta = patch.delta();
    if submodule_change(&delta).is_some() {
        return build_file_diff(&patch);
    }
    match resolve_decoding(repo, &delta, settings.encoding.as_ref()) {
        Decoding::Plain(enc) => build_file_diff_with(&patch, enc),
        Decoding::Wide(wide) => {
            let mut opts = DiffOptions::new();
            settings.apply(&mut opts);
            let text_patch = Patch::from_buffers(
                wide.old.text.as_bytes(),
                None,
                wide.new.text.as_bytes(),
                None,
                Some(&mut opts),
            )?;
            let mut out = build_file_diff_with(&text_patch, UTF_8)?;
            // The buffers know nothing of the file: keep what the real delta says.
            let meta = build_file_diff_with(&patch, UTF_8)?;
            out.path = meta.path;
            out.old_path = meta.old_path;
            out.status = meta.status;
            Ok(out)
        }
    }
}

/// Converts one libgit2 patch into the serializable `FileDiff` (capped at `MAX_DIFF_LINES`).
/// Text is decoded as UTF-8.
pub fn build_file_diff(patch: &Patch<'_>) -> AppResult<FileDiff> {
    build_file_diff_with(patch, UTF_8)
}

/// [`build_file_diff`] decoding every line with `enc` (not valid for UTF-16: see [`Decoding`]).
pub fn build_file_diff_with(patch: &Patch<'_>, enc: &'static Encoding) -> AppResult<FileDiff> {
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

    let submodule = submodule_change(&delta);
    let mut hunks = Vec::new();
    let mut truncated = false;
    let mut total_lines = 0usize;
    if !is_binary && submodule.is_none() {
        'outer: for h in 0..patch.num_hunks() {
            let (hunk, line_count) = patch.hunk(h)?;
            let mut lines = Vec::with_capacity(line_count);
            for l in 0..line_count {
                if total_lines >= MAX_DIFF_LINES {
                    truncated = true;
                    if !lines.is_empty() {
                        hunks.push(build_hunk(&hunk, lines, enc));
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
                    let text = encoding::decode(line.content(), enc);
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
            hunks.push(build_hunk(&hunk, lines, enc));
        }
    }

    Ok(FileDiff {
        path: shown_path,
        old_path: if renamed { old_path } else { None },
        status,
        is_binary,
        hunks,
        truncated,
        submodule,
    })
}

fn build_hunk(hunk: &git2::DiffHunk<'_>, lines: Vec<DiffLine>, enc: &'static Encoding) -> Hunk {
    Hunk {
        header: encoding::decode(hunk.header(), enc).trim_end().to_string(),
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

        let fd = file_diff(
            fx.path_str(),
            &c.to_string(),
            "new.txt",
            DiffSettings::new(None, None),
        )
        .unwrap();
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
        let fd = file_diff(
            fx.path_str(),
            &c.to_string(),
            "img.bin",
            DiffSettings::new(None, None),
        )
        .unwrap();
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
        let fd = file_diff(
            fx.path_str(),
            &c.to_string(),
            "a.txt",
            DiffSettings::new(None, None),
        )
        .unwrap();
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
            let fd = file_diff(fx.path_str(), &sha, "a.txt", DiffSettings::new(ctx, None)).unwrap();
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
        let fd = file_diff(
            fx.path_str(),
            &c.to_string(),
            "a.txt",
            DiffSettings::new(None, None),
        )
        .unwrap();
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
        let fd = file_diff(
            fx.path_str(),
            &c.to_string(),
            "big.txt",
            DiffSettings::new(None, None),
        )
        .unwrap();
        assert!(fd.truncated);
        let n: usize = fd.hunks.iter().map(|h| h.lines.len()).sum();
        assert_eq!(n, MAX_DIFF_LINES);
    }

    #[test]
    fn unknown_file_is_an_error() {
        let fx = Fixture::new();
        let c = fx.commit("a.txt", "x\n", "first");
        assert!(
            file_diff(
                fx.path_str(),
                &c.to_string(),
                "nope.txt",
                DiffSettings::new(None, None)
            )
            .is_err()
        );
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

    #[test]
    fn ignore_whitespace_hides_whitespace_only_changes() {
        let fx = Fixture::new();
        fx.commit("a.txt", "fn a() {\n    x();\n}\n", "first");
        let c = fx.commit("a.txt", "fn a() {\n\tx();  \n}\n", "reindent");
        let sha = c.to_string();
        let plain = file_diff(fx.path_str(), &sha, "a.txt", DiffSettings::new(None, None)).unwrap();
        assert!(!plain.hunks.is_empty());
        let ignored = file_diff(
            fx.path_str(),
            &sha,
            "a.txt",
            DiffSettings::new(None, Some(true)),
        )
        .unwrap();
        assert!(ignored.hunks.is_empty());

        // Real changes still show up next to whitespace noise.
        let c = fx.commit("a.txt", "fn a() {\n  x();\n  y();\n}\n", "add y");
        let ignored = file_diff(
            fx.path_str(),
            &c.to_string(),
            "a.txt",
            DiffSettings::new(None, Some(true)),
        )
        .unwrap();
        let adds: Vec<_> = ignored.hunks[0]
            .lines
            .iter()
            .filter(|l| l.kind == LineKind::Add)
            .collect();
        assert_eq!(adds.len(), 1);
        assert_eq!(adds[0].content.trim(), "y();");
    }

    #[test]
    fn compare_two_commits() {
        let fx = Fixture::new();
        let base = fx.commit("a.txt", "1\n2\n3\n", "first");
        fx.commit("b.txt", "x\n", "second");
        let top = fx.commit("a.txt", "1\nTWO\n3\n", "third");
        let d = compare_detail(fx.path_str(), &base.to_string(), &top.to_string()).unwrap();
        assert_eq!(d.from.sha, base.to_string());
        assert_eq!(d.to.summary, "third");
        assert_eq!(d.from.short_sha.len(), 7);
        assert_eq!(d.files.len(), 2);
        assert_eq!(d.stats.files_changed, 2);
        let a = d.files.iter().find(|f| f.path == "a.txt").unwrap();
        assert_eq!((a.additions, a.deletions), (1, 1));
        let b = d.files.iter().find(|f| f.path == "b.txt").unwrap();
        assert_eq!(b.status, FileStatus::Added);

        let fd = compare_file_diff(
            fx.path_str(),
            &base.to_string(),
            &top.to_string(),
            "a.txt",
            DiffSettings::new(None, None),
        )
        .unwrap();
        assert_eq!(fd.hunks.len(), 1);

        // Reversed direction swaps additions and deletions of the new file.
        let rev = compare_detail(fx.path_str(), &top.to_string(), &base.to_string()).unwrap();
        let b = rev.files.iter().find(|f| f.path == "b.txt").unwrap();
        assert_eq!(b.status, FileStatus::Deleted);
        assert!(compare_detail(fx.path_str(), "deadbeef", &top.to_string()).is_err());
    }

    fn setting(mode: &str) -> TextEncoding {
        TextEncoding {
            mode: mode.into(),
            ..Default::default()
        }
    }

    fn added_lines(d: &FileDiff) -> Vec<&str> {
        d.hunks
            .iter()
            .flat_map(|h| &h.lines)
            .filter(|l| l.kind == LineKind::Add)
            .map(|l| l.content.as_str())
            .collect()
    }

    fn diff_of(fx: &Fixture, sha: git2::Oid, enc: Option<TextEncoding>) -> FileDiff {
        file_diff(
            fx.path_str(),
            &sha.to_string(),
            "a.txt",
            DiffSettings::new(None, None).with_encoding(enc),
        )
        .unwrap()
    }

    #[test]
    fn commit_diff_decodes_legacy_encodings() {
        let fx = Fixture::new();
        let c = fx.commit_bytes("a.txt", b"caf\xe9\n", "latin");
        // One accent is too little evidence for the detector: Windows-1252.
        assert_eq!(added_lines(&diff_of(&fx, c, None)), ["café"]);
        assert_eq!(
            added_lines(&diff_of(&fx, c, Some(setting("windows-1252")))),
            ["café"]
        );
        assert_eq!(
            added_lines(&diff_of(&fx, c, Some(setting("utf-8")))),
            ["caf\u{fffd}"]
        );
        assert_eq!(
            added_lines(&diff_of(&fx, c, Some(setting("windows-1251")))),
            ["cafй"]
        );
        // `auto` that cannot tell uses the explicit fallback.
        let auto = TextEncoding {
            mode: "auto".into(),
            fallback: Some("windows-1251".into()),
            forced: false,
        };
        assert_eq!(added_lines(&diff_of(&fx, c, Some(auto))), ["cafй"]);
    }

    #[test]
    fn both_sides_of_a_diff_use_the_same_encoding() {
        let fx = Fixture::new();
        fx.commit_bytes("a.txt", b"\xe9a\nsame\n", "one");
        let c = fx.commit_bytes("a.txt", b"\xe9b\nsame\n", "two");
        let d = diff_of(&fx, c, Some(setting("windows-1252")));
        let lines: Vec<_> = d.hunks[0]
            .lines
            .iter()
            .map(|l| l.content.as_str())
            .collect();
        assert_eq!(lines, ["éa", "éb", "same"]);
    }

    #[test]
    fn gitattributes_beats_the_settings_and_a_forced_choice_beats_it() {
        let fx = Fixture::new();
        fx.commit(
            ".gitattributes",
            "*.txt working-tree-encoding=windows-1251\n",
            "attrs",
        );
        let c = fx.commit_bytes("a.txt", b"\xe9\n", "latin");
        assert_eq!(
            added_lines(&diff_of(&fx, c, Some(setting("windows-1252")))),
            ["й"]
        );
        let forced = TextEncoding {
            mode: "windows-1252".into(),
            forced: true,
            ..Default::default()
        };
        assert_eq!(added_lines(&diff_of(&fx, c, Some(forced))), ["é"]);
    }

    #[test]
    fn utf16_files_are_diffed_as_text() {
        let fx = Fixture::new();
        let utf16 = |t: &str| encoding::encode(t, encoding_rs::UTF_16LE, true);
        fx.commit_bytes("a.txt", &utf16("uno\r\ndos ñ\r\n"), "one");
        let c = fx.commit_bytes("a.txt", &utf16("uno\r\ntres ñ\r\n"), "two");
        for enc in [None, Some(setting("utf-16le"))] {
            let d = diff_of(&fx, c, enc);
            assert!(!d.is_binary);
            assert_eq!(d.status, FileStatus::Modified);
            assert_eq!(d.path, "a.txt");
            assert_eq!(added_lines(&d), ["tres ñ"]);
        }
        // Without a BOM and without a setting the file stays binary.
        let c = fx.commit_bytes(
            "b.txt",
            &encoding::encode("hola\n", encoding_rs::UTF_16LE, false),
            "bare",
        );
        let d = file_diff(
            fx.path_str(),
            &c.to_string(),
            "b.txt",
            DiffSettings::new(None, None),
        )
        .unwrap();
        assert!(d.is_binary);
    }

    #[test]
    fn real_binary_data_is_never_shown_as_wide_text() {
        let fx = Fixture::new();
        let c = fx.commit_bytes("a.txt", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x10", "bin");
        let d = diff_of(&fx, c, Some(setting("utf-16le")));
        assert!(d.is_binary && d.hunks.is_empty());
    }
}
