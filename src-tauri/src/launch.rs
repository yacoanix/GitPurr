//! Repository paths passed on the command line (`gitpurr <path>`).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Paths from the first launch, handed to the frontend once.
#[derive(Default)]
pub struct LaunchPaths(pub Mutex<Vec<String>>);

/// Turns raw process args (without the executable name) into existing absolute
/// paths. Flags (starting with `-`) and non-existent paths are skipped;
/// relative paths are resolved against `cwd`.
pub fn resolve_paths<I, S>(args: I, cwd: &Path) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut out: Vec<String> = Vec::new();
    for arg in args {
        let arg = arg.as_ref();
        if arg.is_empty() || arg.starts_with('-') {
            continue;
        }
        let candidate = Path::new(arg);
        let full: PathBuf = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            cwd.join(candidate)
        };
        if !full.exists() {
            continue;
        }
        let full = full.canonicalize().unwrap_or(full);
        let text = display_path(&full);
        if !out.contains(&text) {
            out.push(text);
        }
    }
    out
}

/// Strips the Windows verbatim prefix (`\\?\`) added by `canonicalize`.
fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => rest.to_string(),
        _ => text,
    }
}

/// Resolves the args of the current process (skipping the executable name).
pub fn from_env() -> Vec<String> {
    let cwd = std::env::current_dir().unwrap_or_default();
    resolve_paths(std::env::args().skip(1), &cwd)
}

#[tauri::command]
pub fn get_launch_paths(state: tauri::State<'_, LaunchPaths>) -> Vec<String> {
    state
        .0
        .lock()
        .map(|mut paths| std::mem::take(&mut *paths))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_flags_missing_and_empty() {
        let dir = tempfile::tempdir().unwrap();
        let out = resolve_paths(["--flag", "", "-x", "nope"], dir.path());
        assert!(out.is_empty());
    }

    #[test]
    fn resolves_relative_against_cwd_and_dedups() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("repo")).unwrap();
        let out = resolve_paths(["repo", "./repo"], dir.path());
        assert_eq!(out.len(), 1);
        assert!(out[0].ends_with("repo"));
        assert!(!out[0].starts_with(r"\\?\"));
    }

    #[test]
    fn keeps_absolute_existing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let abs = dir.path().to_string_lossy().into_owned();
        let out = resolve_paths([abs], Path::new("/irrelevant"));
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn no_args_gives_empty() {
        let out = resolve_paths(Vec::<String>::new(), Path::new("."));
        assert!(out.is_empty());
    }
}
