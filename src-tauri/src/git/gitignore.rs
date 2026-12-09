//! Appends ignore patterns to the repository's `.gitignore`.

use std::path::Path;

use serde::Deserialize;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IgnoreKind {
    /// Just this file.
    File,
    /// Every file with the same extension, anywhere (`*.log`).
    Extension,
    /// The folder containing the file.
    Folder,
}

/// Escapes characters git treats specially in a pattern.
fn escape(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for (i, c) in segment.chars().enumerate() {
        let special = matches!(c, '*' | '?' | '[' | '\\') || (i == 0 && matches!(c, '#' | '!'));
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn escape_path(path: &str) -> String {
    path.split('/').map(escape).collect::<Vec<_>>().join("/")
}

/// Pattern that ignores `file` (a `/`-separated path relative to the repository root).
pub fn pattern_for(kind: IgnoreKind, file: &str) -> AppResult<String> {
    let file = file.trim_matches('/');
    if file.is_empty() || file.contains('\n') || file.contains('\r') {
        return Err(AppError::Other("invalid path to ignore".into()));
    }
    match kind {
        IgnoreKind::File => Ok(format!("/{}", escape_path(file))),
        IgnoreKind::Extension => {
            let name = file.rsplit('/').next().unwrap_or(file);
            match name.rsplit_once('.') {
                Some((stem, ext)) if !ext.is_empty() && !stem.is_empty() => {
                    Ok(format!("*.{}", escape(ext)))
                }
                _ => Err(AppError::Other(format!("'{name}' has no extension"))),
            }
        }
        IgnoreKind::Folder => match file.rsplit_once('/') {
            Some((dir, _)) => Ok(format!("/{}/", escape_path(dir))),
            None => Err(AppError::Other(format!("'{file}' is not inside a folder"))),
        },
    }
}

/// Adds `pattern` as a new line of `<repo>/.gitignore` (created when missing). Returns
/// `false` when the exact line was already there.
pub fn append_pattern(repo: &Path, pattern: &str) -> AppResult<bool> {
    let file = repo.join(".gitignore");
    let current = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    if current.lines().any(|l| l.trim_end() == pattern) {
        return Ok(false);
    }
    let eol = if current.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut next = current;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push_str(eol);
    }
    next.push_str(pattern);
    next.push_str(eol);
    std::fs::write(&file, next)?;
    Ok(true)
}

/// Ignores `file` according to `kind`; returns the pattern that was written.
pub fn add_to_gitignore(path: &str, kind: IgnoreKind, file: &str) -> AppResult<String> {
    let pattern = pattern_for(kind, file)?;
    append_pattern(Path::new(path), &pattern)?;
    Ok(pattern)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::cli::run_git_env;
    use crate::git::status::get_status;
    use crate::git::test_utils::Fixture;

    #[test]
    fn builds_patterns() {
        assert_eq!(
            pattern_for(IgnoreKind::File, "a/b.txt").unwrap(),
            "/a/b.txt"
        );
        assert_eq!(
            pattern_for(IgnoreKind::Extension, "a/b.log").unwrap(),
            "*.log"
        );
        assert_eq!(
            pattern_for(IgnoreKind::Folder, "a/b/c.txt").unwrap(),
            "/a/b/"
        );
        assert_eq!(
            pattern_for(IgnoreKind::File, "#x[1].txt").unwrap(),
            "/\\#x\\[1].txt"
        );
        assert!(pattern_for(IgnoreKind::Extension, "Makefile").is_err());
        assert!(pattern_for(IgnoreKind::Extension, ".env").is_err());
        assert!(pattern_for(IgnoreKind::Folder, "top.txt").is_err());
        assert!(pattern_for(IgnoreKind::File, "").is_err());
    }

    #[test]
    fn creates_the_file_and_appends_without_duplicates() {
        let fx = Fixture::new();
        fx.commit("keep.txt", "k\n", "init");
        let p = fx.path_str();
        assert_eq!(
            add_to_gitignore(p, IgnoreKind::Extension, "x.log").unwrap(),
            "*.log"
        );
        let file = fx.dir.path().join(".gitignore");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "*.log\n");
        add_to_gitignore(p, IgnoreKind::Extension, "y.log").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "*.log\n");
        // A file without a trailing newline gets one before the new line.
        std::fs::write(&file, "build").unwrap();
        add_to_gitignore(p, IgnoreKind::File, "a.txt").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "build\n/a.txt\n");
    }

    #[test]
    fn ignored_files_leave_the_untracked_list() {
        let fx = Fixture::new();
        fx.commit("keep.txt", "k\n", "init");
        std::fs::create_dir_all(fx.dir.path().join("out")).unwrap();
        std::fs::write(fx.dir.path().join("out/a.o"), "x").unwrap();
        std::fs::write(fx.dir.path().join("b.log"), "x").unwrap();
        let p = fx.path_str();
        let paths = |fx: &Fixture| -> Vec<String> {
            get_status(fx.path_str())
                .unwrap()
                .unstaged
                .into_iter()
                .map(|f| f.path)
                .collect()
        };
        assert_eq!(paths(&fx), ["b.log", "out/a.o"]);
        add_to_gitignore(p, IgnoreKind::Folder, "out/a.o").unwrap();
        add_to_gitignore(p, IgnoreKind::Extension, "b.log").unwrap();
        assert_eq!(paths(&fx), [".gitignore"]);
        run_git_env(
            p,
            &["check-ignore", "out/a.o"],
            None,
            &[("GIT_LITERAL_PATHSPECS", "0")],
        )
        .unwrap();
    }
}
