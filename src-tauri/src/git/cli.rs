//! Runs the system git CLI. All writes go through here so hooks, signing,
//! credential helpers and user configuration are respected.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::error::{AppError, AppResult};

static GIT: OnceLock<Option<PathBuf>> = OnceLock::new();

fn find_in_path() -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    let names: &[&str] = if cfg!(windows) {
        &["git.exe", "git.cmd"]
    } else {
        &["git"]
    };
    std::env::split_paths(&paths)
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|candidate| candidate.is_file())
}

/// Path of the git executable, resolved once from `PATH`.
pub fn git_executable() -> AppResult<&'static Path> {
    GIT.get_or_init(find_in_path)
        .as_deref()
        .ok_or_else(|| AppError::Git("git executable not found in PATH; install git".into()))
}

fn command(repo: &str) -> AppResult<Command> {
    let mut cmd = Command::new(git_executable()?);
    cmd.arg("-C").arg(repo);
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    // Paths coming from the UI are literal file names, never globs.
    cmd.env("GIT_LITERAL_PATHSPECS", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    Ok(cmd)
}

/// Joins stderr and stdout into the message shown to the user (hooks print to either).
fn failure_message(stdout: &str, stderr: &str) -> String {
    let err = stderr.trim();
    let out = stdout.trim();
    match (err.is_empty(), out.is_empty()) {
        (true, true) => "git exited with an error".to_string(),
        (false, true) => err.to_string(),
        (true, false) => out.to_string(),
        (false, false) => format!("{err}\n{out}"),
    }
}

/// Runs `git -C <repo> <args>`; `input` is written to stdin. A non-zero exit
/// becomes `AppError::Git` carrying the trimmed stderr.
pub fn run_git(repo: &str, args: &[&str], input: Option<&[u8]>) -> AppResult<String> {
    run_git_env(repo, args, input, &[])
}

/// Like [`run_git`] with extra environment variables (e.g. `GIT_EDITOR=true`).
pub fn run_git_env(
    repo: &str,
    args: &[&str],
    input: Option<&[u8]>,
    env: &[(&str, &str)],
) -> AppResult<String> {
    let mut cmd = command(repo)?;
    cmd.envs(env.iter().copied());
    cmd.args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    // Write on a thread so a chatty child cannot deadlock against a full pipe.
    let writer = match (input, child.stdin.take()) {
        (Some(data), Some(mut stdin)) => {
            let data = data.to_vec();
            Some(std::thread::spawn(move || {
                let _ = stdin.write_all(&data);
            }))
        }
        _ => None,
    };
    let output = child.wait_with_output()?;
    if let Some(w) = writer {
        let _ = w.join();
    }
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if output.status.success() {
        Ok(stdout)
    } else {
        Err(AppError::Git(failure_message(&stdout, &stderr)))
    }
}

/// Runs git with the given paths appended after `--`.
pub fn run_git_paths(repo: &str, args: &[&str], paths: &[String]) -> AppResult<String> {
    let mut all: Vec<&str> = args.to_vec();
    all.push("--");
    all.extend(paths.iter().map(String::as_str));
    run_git(repo, &all, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;

    #[test]
    fn finds_git_and_reports_version() {
        let fx = Fixture::new();
        let out = run_git(fx.path_str(), &["--version"], None).unwrap();
        assert!(out.starts_with("git version"));
    }

    #[test]
    fn non_zero_exit_carries_stderr() {
        let fx = Fixture::new();
        let err = run_git(fx.path_str(), &["rev-parse", "--verify", "nope"], None).unwrap_err();
        assert!(matches!(err, AppError::Git(m) if !m.is_empty()));
    }

    #[test]
    fn passes_extra_environment() {
        let fx = Fixture::new();
        let out = run_git_env(
            fx.path_str(),
            &["var", "GIT_EDITOR"],
            None,
            &[("GIT_EDITOR", "true")],
        )
        .unwrap();
        assert_eq!(out.trim(), "true");
    }

    #[test]
    fn passes_stdin() {
        let fx = Fixture::new();
        let out = run_git(fx.path_str(), &["hash-object", "--stdin"], Some(b"hello\n")).unwrap();
        assert_eq!(out.trim(), "ce013625030ba8dba906f756967f9e9ca394464a");
    }

    #[test]
    fn failure_message_prefers_stderr_and_appends_stdout() {
        assert_eq!(failure_message("", " e \n"), "e");
        assert_eq!(failure_message("o", ""), "o");
        assert_eq!(failure_message("o", "e"), "e\no");
        assert_eq!(failure_message("", ""), "git exited with an error");
    }
}
