//! Builds unified patches for a hunk, or for a subset of its lines, so they can be
//! fed to `git apply` (stage, unstage and discard of hunks and lines).
//!
//! Pure logic: no repository access.

use crate::error::{AppError, AppResult};

/// Kind of one diff line. `NoEol` is the `\ No newline at end of file` marker of the previous line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineOrigin {
    Context,
    Add,
    Del,
    NoEol,
}

/// One line of a hunk. `content` excludes the origin character and keeps the trailing
/// newline when the line has one (it is ignored for `NoEol`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawLine {
    pub origin: LineOrigin,
    pub content: Vec<u8>,
}

#[cfg(test)]
impl RawLine {
    pub fn new(origin: LineOrigin, content: &str) -> Self {
        RawLine {
            origin,
            content: content.as_bytes().to_vec(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawHunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<RawLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Added,
    Deleted,
    Modified,
}

/// A file diff in raw form. `hunks[i].lines` is indexed exactly like the frontend's hunk lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFile {
    pub path: String,
    pub kind: FileKind,
    /// Octal file mode such as `100644`.
    pub mode: String,
    pub hunks: Vec<RawHunk>,
}

/// How the patch will be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Applied as is (stage: `git apply --cached`).
    Forward,
    /// Applied with `--reverse` (unstage or discard).
    Reverse,
}

/// Quotes a path like git does when it holds special characters.
fn quote_path(path: &str) -> String {
    let needs = path
        .bytes()
        .any(|b| b < 0x20 || b == b'"' || b == b'\\' || b == 0x7f);
    if !needs {
        return path.to_string();
    }
    let mut out = String::from("\"");
    for b in path.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            0..=0x1f | 0x7f => out.push_str(&format!("\\{b:03o}")),
            _ => out.push(b as char),
        }
    }
    out.push('"');
    out
}

/// A name for the `a/` or `b/` side; non-ASCII bytes are kept raw (git accepts them unquoted).
fn side(prefix: &str, path: &str) -> String {
    quote_path(&format!("{prefix}/{path}"))
}

/// Builds the patch for hunk `hunk_index` of `file`.
///
/// With `selection == None` the whole hunk is used. Otherwise only the selected line
/// indices (into `hunk.lines`) are changed; the rest keeps the file in the state the patch
/// is applied to:
/// - `Forward` (target is the old side): unselected `+` lines are dropped, unselected `-`
///   lines become context.
/// - `Reverse` (target is the new side): unselected `+` lines become context, unselected
///   `-` lines are dropped.
pub fn build_patch(
    file: &RawFile,
    hunk_index: usize,
    selection: Option<&[u32]>,
    direction: Direction,
) -> AppResult<Vec<u8>> {
    let hunk = file
        .hunks
        .get(hunk_index)
        .ok_or_else(|| AppError::Other(format!("hunk {hunk_index} does not exist")))?;

    let mut lines: Vec<RawLine> = Vec::with_capacity(hunk.lines.len());
    // Whether the last non-marker line survived, so its `\ No newline` marker follows it.
    let mut prev_kept = false;
    let mut changed = false;
    for (i, line) in hunk.lines.iter().enumerate() {
        let selected = selection.is_none_or(|s| s.contains(&(i as u32)));
        let origin = match line.origin {
            LineOrigin::NoEol => {
                if prev_kept {
                    lines.push(line.clone());
                }
                continue;
            }
            LineOrigin::Context => Some(LineOrigin::Context),
            LineOrigin::Add => match (selected, direction) {
                (true, _) => Some(LineOrigin::Add),
                (false, Direction::Forward) => None,
                (false, Direction::Reverse) => Some(LineOrigin::Context),
            },
            LineOrigin::Del => match (selected, direction) {
                (true, _) => Some(LineOrigin::Del),
                (false, Direction::Forward) => Some(LineOrigin::Context),
                (false, Direction::Reverse) => None,
            },
        };
        prev_kept = origin.is_some();
        if origin != Some(line.origin) {
            changed = true;
        }
        if let Some(origin) = origin {
            lines.push(RawLine {
                origin,
                content: line.content.clone(),
            });
        }
    }

    let mut ctx = 0u32;
    let mut adds = 0u32;
    let mut dels = 0u32;
    for line in &lines {
        match line.origin {
            LineOrigin::Context => ctx += 1,
            LineOrigin::Add => adds += 1,
            LineOrigin::Del => dels += 1,
            LineOrigin::NoEol => {}
        }
    }
    if adds + dels == 0 {
        return Err(AppError::Other("no changed lines selected".into()));
    }
    // A context line without newline at EOF cannot be followed by more lines.
    for (i, line) in lines.iter().enumerate() {
        if line.origin == LineOrigin::NoEol
            && i > 0
            && lines[i - 1].origin == LineOrigin::Context
            && i + 1 < lines.len()
        {
            return Err(AppError::Other(
                "cannot select lines around a missing newline at the end of the file; \
                 use the whole hunk"
                    .into(),
            ));
        }
    }

    let old_lines = ctx + dels;
    let new_lines = ctx + adds;
    let (old_start, new_start) = if !changed {
        (hunk.old_start, hunk.new_start)
    } else {
        match direction {
            Direction::Forward => {
                let os = hunk.old_start;
                (os, if old_lines == 0 { os + 1 } else { os })
            }
            Direction::Reverse => {
                let ns = hunk.new_start;
                (if new_lines == 0 { ns + 1 } else { ns }, ns)
            }
        }
    };

    let a = side("a", &file.path);
    let b = side("b", &file.path);
    let mut out: Vec<u8> = Vec::new();
    let mut push = |s: &str| out.extend_from_slice(s.as_bytes());
    push(&format!("diff --git {a} {b}\n"));
    if file.kind == FileKind::Added && old_lines == 0 {
        push(&format!(
            "new file mode {}\n--- /dev/null\n+++ {b}\n",
            file.mode
        ));
    } else if file.kind == FileKind::Deleted && new_lines == 0 {
        push(&format!(
            "deleted file mode {}\n--- {a}\n+++ /dev/null\n",
            file.mode
        ));
    } else {
        push(&format!("--- {a}\n+++ {b}\n"));
    }
    push(&format!(
        "@@ -{old_start},{old_lines} +{new_start},{new_lines} @@\n"
    ));
    for line in &lines {
        let prefix = match line.origin {
            LineOrigin::Context => b' ',
            LineOrigin::Add => b'+',
            LineOrigin::Del => b'-',
            LineOrigin::NoEol => {
                out.extend_from_slice(b"\\ No newline at end of file\n");
                continue;
            }
        };
        out.push(prefix);
        out.extend_from_slice(&line.content);
        if line.content.last() != Some(&b'\n') {
            out.push(b'\n');
        }
    }
    Ok(out)
}

/// Applies a one-hunk patch made by [`build_patch`] to `base` text. With `reverse` the
/// patch is undone: `base` is the new side and the old side comes out. Used for files that
/// `git apply` cannot patch (UTF-16).
pub fn apply_to_text(base: &str, patch: &[u8], reverse: bool) -> AppResult<String> {
    let stale = || AppError::Other("the file changed since the diff was loaded".into());
    let patch = std::str::from_utf8(patch).map_err(|_| stale())?;
    let mut lines = patch.split_inclusive('\n');
    let header = lines
        .by_ref()
        .find(|l| l.starts_with("@@ "))
        .ok_or_else(stale)?;
    let ranges = header
        .trim_start_matches("@@ ")
        .split(" @@")
        .next()
        .ok_or_else(stale)?;
    let mut nums = ranges
        .split(' ')
        .flat_map(|r| r[1..].split(','))
        .map(|n| n.parse::<usize>().ok());
    let mut next = || nums.next().flatten();
    let (old_start, old_len) = (next().ok_or_else(stale)?, next().unwrap_or(1));
    let (new_start, new_len) = (next().ok_or_else(stale)?, next().unwrap_or(1));
    let (start, len) = if reverse {
        (new_start, new_len)
    } else {
        (old_start, old_len)
    };

    // Lines of the text the patch applies to (`from`) and of the text it produces (`to`).
    let mut from: Vec<String> = Vec::new();
    let mut to: Vec<String> = Vec::new();
    #[derive(Clone, Copy, PartialEq)]
    enum Side {
        Both,
        From,
        To,
    }
    let mut last = Side::Both;
    for line in lines {
        let (mark, body) = line.split_at(1);
        let side = match (mark, reverse) {
            (" ", _) => Side::Both,
            ("-", false) | ("+", true) => Side::From,
            ("+", false) | ("-", true) => Side::To,
            ("\\", _) => {
                // No newline at the end of the line before.
                let strip = |v: &mut Vec<String>| {
                    if let Some(l) = v.last_mut() {
                        *l = l.trim_end_matches('\n').to_string();
                    }
                };
                if last != Side::To {
                    strip(&mut from);
                }
                if last != Side::From {
                    strip(&mut to);
                }
                continue;
            }
            _ => continue,
        };
        last = side;
        if side != Side::To {
            from.push(body.to_string());
        }
        if side != Side::From {
            to.push(body.to_string());
        }
    }

    let base_lines: Vec<&str> = base.split_inclusive('\n').collect();
    let first = if len == 0 { start } else { start - 1 };
    let end = first + from.len();
    if from.len() != len
        || end > base_lines.len()
        || base_lines[first..end]
            .iter()
            .zip(&from)
            .any(|(a, b)| a != b)
    {
        return Err(stale());
    }
    let mut out = String::with_capacity(base.len());
    base_lines[..first].iter().for_each(|l| out.push_str(l));
    to.iter().for_each(|l| out.push_str(l));
    base_lines[end..].iter().for_each(|l| out.push_str(l));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use LineOrigin::{Add, Context, Del, NoEol};

    fn lines(spec: &[(LineOrigin, &str)]) -> Vec<RawLine> {
        spec.iter()
            .map(|(o, c)| {
                if *o == NoEol {
                    RawLine::new(NoEol, "")
                } else {
                    RawLine::new(*o, &format!("{c}\n"))
                }
            })
            .collect()
    }

    fn file(kind: FileKind, hunk: RawHunk) -> RawFile {
        RawFile {
            path: "a.txt".into(),
            kind,
            mode: "100644".into(),
            hunks: vec![hunk],
        }
    }

    fn text(p: Vec<u8>) -> String {
        String::from_utf8(p).unwrap()
    }

    /// ctx1, -old1, -old2, +new1, +new2, +new3, ctx2 (old 5 lines, new 6 lines).
    fn sample() -> RawFile {
        file(
            FileKind::Modified,
            RawHunk {
                old_start: 10,
                old_lines: 4,
                new_start: 12,
                new_lines: 5,
                lines: lines(&[
                    (Context, "ctx1"),
                    (Del, "old1"),
                    (Del, "old2"),
                    (Add, "new1"),
                    (Add, "new2"),
                    (Add, "new3"),
                    (Context, "ctx2"),
                ]),
            },
        )
    }

    #[test]
    fn applies_a_patch_to_text_in_both_directions() {
        let old = "a\nb\nc\nd\n";
        let new = "a\nB\nc\nd\n";
        let f = file(
            FileKind::Modified,
            RawHunk {
                old_start: 1,
                old_lines: 4,
                new_start: 1,
                new_lines: 4,
                lines: lines(&[
                    (Context, "a"),
                    (Del, "b"),
                    (Add, "B"),
                    (Context, "c"),
                    (Context, "d"),
                ]),
            },
        );
        let p = build_patch(&f, 0, None, Direction::Forward).unwrap();
        assert_eq!(apply_to_text(old, &p, false).unwrap(), new);
        let p = build_patch(&f, 0, None, Direction::Reverse).unwrap();
        assert_eq!(apply_to_text(new, &p, true).unwrap(), old);
        // A text that no longer matches is rejected.
        assert!(apply_to_text("a\nx\nc\nd\n", &p, true).is_err());
    }

    #[test]
    fn applies_a_patch_that_adds_a_final_line_without_newline() {
        let f = file(
            FileKind::Modified,
            RawHunk {
                old_start: 1,
                old_lines: 1,
                new_start: 1,
                new_lines: 2,
                lines: vec![
                    RawLine::new(Context, "a\n"),
                    RawLine::new(Add, "b"),
                    RawLine::new(NoEol, ""),
                ],
            },
        );
        let p = build_patch(&f, 0, None, Direction::Forward).unwrap();
        assert_eq!(apply_to_text("a\n", &p, false).unwrap(), "a\nb");
    }

    #[test]
    fn whole_hunk_keeps_original_header() {
        let p = text(build_patch(&sample(), 0, None, Direction::Forward).unwrap());
        assert_eq!(
            p,
            "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -10,4 +12,5 @@\n \
             ctx1\n-old1\n-old2\n+new1\n+new2\n+new3\n ctx2\n"
        );
    }

    #[test]
    fn forward_selection_drops_adds_and_keeps_dels_as_context() {
        // Select -old1 (1) and +new2 (4).
        let p = text(build_patch(&sample(), 0, Some(&[1, 4]), Direction::Forward).unwrap());
        assert!(p.contains("@@ -10,4 +10,4 @@\n"), "{p}");
        let body = p.split("@@\n").nth(1).unwrap();
        assert_eq!(body, " ctx1\n-old1\n old2\n+new2\n ctx2\n");
    }

    #[test]
    fn reverse_selection_keeps_adds_as_context_and_drops_dels() {
        // Unstage only +new1 (3) and -old2 (2).
        let p = text(build_patch(&sample(), 0, Some(&[2, 3]), Direction::Reverse).unwrap());
        let body = p.split("@@\n").nth(1).unwrap();
        assert_eq!(body, " ctx1\n-old2\n+new1\n new2\n new3\n ctx2\n");
        assert!(p.contains("@@ -12,5 +12,5 @@\n"), "{p}");
    }

    #[test]
    fn selecting_nothing_is_an_error() {
        assert!(build_patch(&sample(), 0, Some(&[0, 6]), Direction::Forward).is_err());
        assert!(build_patch(&sample(), 0, Some(&[]), Direction::Reverse).is_err());
        assert!(build_patch(&sample(), 3, None, Direction::Forward).is_err());
    }

    #[test]
    fn new_file_full_and_partial() {
        let f = file(
            FileKind::Added,
            RawHunk {
                old_start: 0,
                old_lines: 0,
                new_start: 1,
                new_lines: 3,
                lines: lines(&[(Add, "one"), (Add, "two"), (Add, "three")]),
            },
        );
        let p = text(build_patch(&f, 0, None, Direction::Forward).unwrap());
        assert_eq!(
            p,
            "diff --git a/a.txt b/a.txt\nnew file mode 100644\n--- /dev/null\n+++ b/a.txt\n\
             @@ -0,0 +1,3 @@\n+one\n+two\n+three\n"
        );
        // Stage only line 2: still a new file with a single line.
        let p = text(build_patch(&f, 0, Some(&[1]), Direction::Forward).unwrap());
        assert!(p.contains("new file mode 100644"));
        assert!(p.contains("@@ -0,0 +1,1 @@\n+two\n"), "{p}");
        // Unstage only line 2 (reverse): other lines remain in the index as context.
        let p = text(build_patch(&f, 0, Some(&[1]), Direction::Reverse).unwrap());
        assert!(!p.contains("new file mode"), "{p}");
        assert!(p.contains("--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,3 @@\n one\n+two\n three\n"));
    }

    #[test]
    fn deleted_file_full_and_partial() {
        let f = file(
            FileKind::Deleted,
            RawHunk {
                old_start: 1,
                old_lines: 3,
                new_start: 0,
                new_lines: 0,
                lines: lines(&[(Del, "one"), (Del, "two"), (Del, "three")]),
            },
        );
        let p = text(build_patch(&f, 0, None, Direction::Forward).unwrap());
        assert!(p.contains("deleted file mode 100644\n--- a/a.txt\n+++ /dev/null\n"));
        assert!(p.ends_with("@@ -1,3 +0,0 @@\n-one\n-two\n-three\n"), "{p}");
        // Stage only the deletion of line 2: the file stays, with two context lines.
        let p = text(build_patch(&f, 0, Some(&[1]), Direction::Forward).unwrap());
        assert!(!p.contains("deleted file mode"), "{p}");
        assert!(p.ends_with("@@ -1,3 +1,2 @@\n one\n-two\n three\n"), "{p}");
    }

    #[test]
    fn no_newline_marker_follows_its_line() {
        let f = file(
            FileKind::Modified,
            RawHunk {
                old_start: 1,
                old_lines: 1,
                new_start: 1,
                new_lines: 2,
                lines: vec![
                    RawLine::new(Context, "one\n"),
                    RawLine::new(Add, "two"),
                    RawLine::new(NoEol, ""),
                ],
            },
        );
        let p = text(build_patch(&f, 0, None, Direction::Forward).unwrap());
        assert!(
            p.ends_with("@@ -1,1 +1,2 @@\n one\n+two\n\\ No newline at end of file\n"),
            "{p}"
        );
        // Dropping the unselected final line drops its marker too (nothing left -> error).
        assert!(build_patch(&f, 0, Some(&[]), Direction::Forward).is_err());
    }

    #[test]
    fn marker_is_dropped_with_unselected_line() {
        // -a (no EOL), +a, +b ... select only +b: -a becomes context + marker, then +b follows.
        let f = file(
            FileKind::Modified,
            RawHunk {
                old_start: 1,
                old_lines: 1,
                new_start: 1,
                new_lines: 2,
                lines: vec![
                    RawLine::new(Del, "a"),
                    RawLine::new(NoEol, ""),
                    RawLine::new(Add, "a\n"),
                    RawLine::new(Add, "b\n"),
                ],
            },
        );
        // Unsupported combination is reported instead of producing a corrupt patch.
        assert!(build_patch(&f, 0, Some(&[3]), Direction::Forward).is_err());
        // Selecting everything works.
        assert!(build_patch(&f, 0, None, Direction::Forward).is_ok());
        // Dropping +a/+b in reverse mode keeps a valid patch ending with the marker kept.
        let p = text(build_patch(&f, 0, Some(&[0]), Direction::Forward).unwrap());
        assert!(p.ends_with("-a\n\\ No newline at end of file\n"), "{p}");
    }

    #[test]
    fn crlf_content_is_preserved() {
        let f = file(
            FileKind::Modified,
            RawHunk {
                old_start: 1,
                old_lines: 1,
                new_start: 1,
                new_lines: 1,
                lines: vec![RawLine::new(Del, "a\r\n"), RawLine::new(Add, "b\r\n")],
            },
        );
        let p = build_patch(&f, 0, None, Direction::Forward).unwrap();
        assert!(p.windows(5).any(|w| w == b"-a\r\n+"));
    }

    #[test]
    fn quotes_special_paths() {
        assert_eq!(quote_path("plain name.txt"), "plain name.txt");
        assert_eq!(quote_path("we\"ird"), "\"we\\\"ird\"");
        assert_eq!(quote_path("tab\there"), "\"tab\\there\"");
    }
}
