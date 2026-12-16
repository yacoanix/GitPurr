//! `git clone` through the system git CLI: URL validation, progress and cancellation. Credentials
//! always come from the user's git credential helper or ssh agent; nothing is stored here.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::Deserialize;

use crate::error::{AppError, AppResult};
use crate::git::cli::run_git_cancellable;
use crate::git::remote::{ProgressSink, classify, parse_progress};
use crate::integrations::git_auth::{self, GitAuth};

/// What the user asked to clone.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CloneOptions {
    pub url: String,
    /// Existing folder the repository folder is created in.
    pub parent: String,
    /// Name of the folder to create inside `parent`.
    pub name: String,
    pub branch: Option<String>,
    /// Shallow clone depth.
    pub depth: Option<u32>,
    pub recurse_submodules: bool,
}

/// True when `url` is a form git can clone from: http(s), ssh, git, file, scp-like
/// (`user@host:path`) or a local path. Anything starting with `-` is refused (option injection).
pub fn valid_url(url: &str) -> bool {
    let url = url.trim();
    if url.is_empty() || url.starts_with('-') || url.contains(['\n', '\r', '\0']) {
        return false;
    }
    if let Some((scheme, rest)) = url.split_once("://") {
        let scheme = scheme.to_ascii_lowercase();
        return match scheme.as_str() {
            "http" | "https" | "ssh" | "git" | "ssh+git" | "git+ssh" => {
                let host = rest.split(['/', '?']).next().unwrap_or("");
                !host.is_empty() && !host.starts_with('@')
            }
            "file" => !rest.is_empty(),
            _ => false,
        };
    }
    // `ext::` and other transport helpers.
    !url.contains("::") || looks_like_windows_path(url)
}

fn looks_like_windows_path(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

/// A folder name that is a single normal path component.
pub fn valid_folder_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'])
        && !name.ends_with('.')
        && !name.starts_with('-')
}

/// Destination of a clone; `created` tells whether GitPurr made the folder (and may delete it).
struct Destination {
    path: PathBuf,
    created: bool,
}

fn prepare_destination(opts: &CloneOptions) -> AppResult<Destination> {
    if !valid_url(&opts.url) {
        return Err(AppError::Other(format!(
            "invalid repository URL: {}",
            opts.url
        )));
    }
    if !valid_folder_name(&opts.name) {
        return Err(AppError::Other(format!(
            "invalid folder name: {}",
            opts.name
        )));
    }
    if let Some(branch) = &opts.branch
        && (branch.trim().is_empty() || branch.starts_with('-'))
    {
        return Err(AppError::Other(format!("invalid branch name: {branch}")));
    }
    let parent = Path::new(&opts.parent);
    if !parent.is_dir() {
        return Err(AppError::Other(format!("not a directory: {}", opts.parent)));
    }
    let path = parent.join(opts.name.trim());
    if path.exists() {
        let empty = path.is_dir() && std::fs::read_dir(&path)?.next().is_none();
        if !empty {
            return Err(AppError::Other(format!(
                "destination already exists and is not empty: {}",
                path.display()
            )));
        }
        return Ok(Destination {
            path,
            created: false,
        });
    }
    Ok(Destination {
        path,
        created: true,
    })
}

/// Removes what a cancelled or failed clone left behind. A folder GitPurr created is deleted;
/// a pre-existing (empty) folder is kept and only emptied.
fn clean_up(dest: &Destination) {
    // The killed git (or its helpers) may still hold files for a moment on Windows.
    for _ in 0..20 {
        let result = if dest.created {
            std::fs::remove_dir_all(&dest.path)
        } else {
            empty_dir(&dest.path)
        };
        if result.is_ok() || !dest.path.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn empty_dir(dir: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            // Pack files are read-only on some platforms.
            if let Ok(meta) = std::fs::metadata(&path) {
                let mut perms = meta.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                perms.set_readonly(false);
                let _ = std::fs::set_permissions(&path, perms);
            }
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Clones `opts.url` into `opts.parent/opts.name` and returns the new working directory.
/// Setting `cancel` kills git and removes the partial clone.
pub fn clone_repository(
    opts: &CloneOptions,
    cancel: &AtomicBool,
    progress: ProgressSink,
) -> AppResult<String> {
    let dest = prepare_destination(opts)?;
    let depth = opts.depth.map(|d| d.to_string());
    let mut args: Vec<&str> = vec!["clone", "--progress"];
    if let Some(d) = &depth {
        args.extend(["--depth", d]);
    }
    if let Some(branch) = &opts.branch {
        args.extend(["--branch", branch.trim()]);
    }
    if opts.recurse_submodules {
        args.push("--recurse-submodules");
    }
    let name = opts.name.trim();
    args.extend(["--", opts.url.trim(), name]);

    // A connected account for the host supplies the credentials of this command only.
    let auth = git_auth::for_url(opts.url.trim())?;
    let mut full_args: Vec<&str> = Vec::new();
    let mut env: Vec<(&str, &str)> = Vec::new();
    env.extend(crate::git::remote::ssh_env(None));
    if let Some(a) = &auth {
        full_args.extend(GitAuth::config_args());
        env.extend(a.env());
    }
    full_args.extend_from_slice(&args);

    let result = run_git_cancellable(
        &opts.parent,
        &full_args,
        &env,
        None,
        Some(cancel),
        &mut |line| {
            match parse_progress(line) {
                Some(p) => {
                    progress(p);
                    true
                }
                // "Cloning into '...'" is noise in an error message.
                None => line.trim_start().starts_with("Cloning into"),
            }
        },
    );
    let result = match &auth {
        Some(a) => result.map_err(|e| a.redact(e)),
        None => result,
    };
    match result {
        Ok(_) => Ok(dest.path.to_string_lossy().replace('\\', "/")),
        Err(e) => {
            clean_up(&dest);
            Err(match e {
                AppError::Git(_) => classify(e),
                other => other,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::cli::run_git;
    use crate::git::remote::Progress;
    use crate::git::test_utils::Fixture;
    use std::sync::atomic::Ordering;

    fn file_url(path: &Path) -> String {
        let p = path.to_string_lossy().replace('\\', "/");
        if p.starts_with('/') {
            format!("file://{p}")
        } else {
            format!("file:///{p}")
        }
    }

    /// A source repository with `main` (3 commits) and a `dev` branch.
    fn source() -> Fixture {
        let fx = Fixture::new();
        fx.commit("a.txt", "1", "one");
        fx.commit("a.txt", "2", "two");
        let head = fx.commit("a.txt", "3", "three");
        fx.branch("dev", head);
        fx
    }

    fn options(url: &str, parent: &Path, name: &str) -> CloneOptions {
        CloneOptions {
            url: url.to_string(),
            parent: parent.to_string_lossy().into_owned(),
            name: name.to_string(),
            branch: None,
            depth: None,
            recurse_submodules: false,
        }
    }

    fn noop(_: Progress) {}

    #[test]
    fn validates_urls() {
        for ok in [
            "https://github.com/a/b.git",
            "http://host/x",
            "ssh://git@host/a/b.git",
            "git@github.com:a/b.git",
            "file:///tmp/repo",
            "/srv/git/repo.git",
            "../relative/repo",
            "C:\\work\\repo",
            "C:/work/repo",
        ] {
            assert!(valid_url(ok), "{ok}");
        }
        for bad in [
            "",
            "  ",
            "--upload-pack=evil",
            "ext::sh -c touch /tmp/x",
            "ftp://host/x",
            "https://",
            "javascript://x",
            "https://host/a\nb",
        ] {
            assert!(!valid_url(bad), "{bad}");
        }
    }

    #[test]
    fn validates_folder_names() {
        assert!(valid_folder_name("my-repo"));
        assert!(valid_folder_name("repo.v2"));
        for bad in ["", " ", ".", "..", "a/b", "a\\b", "-x", "a:b", "x."] {
            assert!(!valid_folder_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn clones_a_local_repository() {
        let src = source();
        let parent = tempfile::tempdir().unwrap();
        let opts = options(src.path_str(), parent.path(), "copy");
        let path = clone_repository(&opts, &AtomicBool::new(false), &mut noop).unwrap();
        assert!(path.ends_with("copy"));
        let log = run_git(&path, &["log", "--format=%s"], None).unwrap();
        assert_eq!(log.lines().count(), 3);
    }

    #[test]
    fn clones_a_specific_branch() {
        let src = source();
        src.commit("b.txt", "x", "on main");
        let parent = tempfile::tempdir().unwrap();
        let mut opts = options(src.path_str(), parent.path(), "copy");
        opts.branch = Some("dev".into());
        let path = clone_repository(&opts, &AtomicBool::new(false), &mut noop).unwrap();
        let head = run_git(&path, &["rev-parse", "--abbrev-ref", "HEAD"], None).unwrap();
        assert_eq!(head.trim(), "dev");
        let log = run_git(&path, &["log", "--format=%s"], None).unwrap();
        assert_eq!(log.lines().count(), 3);
    }

    #[test]
    fn clones_shallow() {
        let src = source();
        let parent = tempfile::tempdir().unwrap();
        let mut opts = options(&file_url(src.dir.path()), parent.path(), "copy");
        opts.depth = Some(1);
        let path = clone_repository(&opts, &AtomicBool::new(false), &mut noop).unwrap();
        let count = run_git(&path, &["rev-list", "--count", "HEAD"], None).unwrap();
        assert_eq!(count.trim(), "1");
    }

    #[test]
    fn unknown_branch_fails_and_removes_the_folder() {
        let src = source();
        let parent = tempfile::tempdir().unwrap();
        let mut opts = options(src.path_str(), parent.path(), "copy");
        opts.branch = Some("nope".into());
        let err = clone_repository(&opts, &AtomicBool::new(false), &mut noop).unwrap_err();
        assert!(matches!(err, AppError::Git(_)), "{err:?}");
        assert!(!parent.path().join("copy").exists());
    }

    #[test]
    fn cancel_kills_git_and_removes_the_created_folder() {
        let src = source();
        let parent = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(true);
        let opts = options(src.path_str(), parent.path(), "copy");
        let err = clone_repository(&opts, &cancel, &mut noop).unwrap_err();
        assert!(matches!(err, AppError::Cancelled(_)), "{err:?}");
        assert!(!parent.path().join("copy").exists());
        assert!(cancel.load(Ordering::SeqCst));
    }

    #[test]
    fn cancel_keeps_a_preexisting_empty_folder() {
        let src = source();
        let parent = tempfile::tempdir().unwrap();
        std::fs::create_dir(parent.path().join("copy")).unwrap();
        let opts = options(src.path_str(), parent.path(), "copy");
        let err = clone_repository(&opts, &AtomicBool::new(true), &mut noop).unwrap_err();
        assert!(matches!(err, AppError::Cancelled(_)));
        let dir = parent.path().join("copy");
        assert!(dir.is_dir());
        assert!(std::fs::read_dir(dir).unwrap().next().is_none());
    }

    #[test]
    fn refuses_a_non_empty_destination_without_touching_it() {
        let src = source();
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("copy");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("mine.txt"), "keep").unwrap();
        let opts = options(src.path_str(), parent.path(), "copy");
        assert!(clone_repository(&opts, &AtomicBool::new(false), &mut noop).is_err());
        assert!(dir.join("mine.txt").is_file());
    }

    #[test]
    fn rejects_bad_input_before_running_git() {
        let parent = tempfile::tempdir().unwrap();
        let bad_url = options("--evil", parent.path(), "x");
        assert!(prepare_destination(&bad_url).is_err());
        let bad_name = options("https://h/r.git", parent.path(), "../x");
        assert!(prepare_destination(&bad_name).is_err());
        let missing_parent = options("https://h/r.git", &parent.path().join("nope"), "x");
        assert!(prepare_destination(&missing_parent).is_err());
    }

    #[test]
    fn missing_source_is_a_git_error() {
        let parent = tempfile::tempdir().unwrap();
        let missing = parent.path().join("does-not-exist");
        let opts = options(missing.to_str().unwrap(), parent.path(), "copy");
        let err = clone_repository(&opts, &AtomicBool::new(false), &mut noop).unwrap_err();
        assert!(matches!(err, AppError::Git(_)), "{err:?}");
        assert!(!parent.path().join("copy").exists());
    }
}
