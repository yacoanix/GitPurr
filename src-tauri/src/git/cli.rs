//! Runs the system git CLI. All writes go through here so hooks, signing,
//! credential helpers and user configuration are respected.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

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

/// Splits a stream into lines on `\n` and `\r` (git redraws progress with `\r`).
/// Stops early when `f` returns `false`.
fn read_lines(mut reader: impl Read, mut f: impl FnMut(String) -> bool) {
    let mut buf = [0u8; 4096];
    let mut line: Vec<u8> = Vec::new();
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for &byte in &buf[..n] {
            if byte == b'\n' || byte == b'\r' {
                if !line.is_empty() {
                    let text = String::from_utf8_lossy(&line).into_owned();
                    line.clear();
                    if !f(text) {
                        return;
                    }
                }
            } else {
                line.push(byte);
            }
        }
    }
    if !line.is_empty() {
        f(String::from_utf8_lossy(&line).into_owned());
    }
}

/// Kills the process and, on Windows, the helpers it spawned (`git-remote-https`, ...), so
/// nothing keeps the files it was writing open.
fn kill_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs a long, possibly networked git command. Every stderr line is handed to `on_line`,
/// which returns `true` when it consumed the line (progress) so it is left out of the
/// error message. After `timeout` the process is killed and `AppError::Timeout` returned.
/// stdin is closed: the command can never wait for input.
pub fn run_git_streaming(
    repo: &str,
    args: &[&str],
    env: &[(&str, &str)],
    timeout: Option<Duration>,
    on_line: &mut dyn FnMut(&str) -> bool,
) -> AppResult<String> {
    run_git_cancellable(repo, args, env, timeout, None, on_line)
}

/// Like [`run_git_streaming`], and kills the process with `AppError::Cancelled` as soon as the
/// `cancel` flag is set.
pub fn run_git_cancellable(
    repo: &str,
    args: &[&str],
    env: &[(&str, &str)],
    timeout: Option<Duration>,
    cancel: Option<&AtomicBool>,
    on_line: &mut dyn FnMut(&str) -> bool,
) -> AppResult<String> {
    let mut cmd = command(repo)?;
    cmd.envs(env.iter().copied());
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut out) = stdout {
            let _ = out.read_to_end(&mut bytes);
        }
        bytes
    });
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(err) = stderr {
        std::thread::spawn(move || read_lines(err, |line| tx.send(line).is_ok()));
    } else {
        drop(tx);
    }

    let deadline = timeout.map(|d| Instant::now() + d);
    let expired = || deadline.is_some_and(|d| Instant::now() >= d);
    let mut kept: Vec<String> = Vec::new();
    let mut timed_out = false;
    let mut cancelled = false;
    loop {
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            cancelled = true;
            break;
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => {
                if !on_line(&line) {
                    kept.push(line);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if expired() {
            timed_out = true;
            break;
        }
    }
    let mut status = None;
    while !timed_out && !cancelled {
        match child.try_wait()? {
            Some(s) => {
                status = Some(s);
                break;
            }
            None if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) => cancelled = true,
            None if expired() => timed_out = true,
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    if cancelled {
        kill_tree(&mut child);
        return Err(AppError::Cancelled("cancelled".into()));
    }
    if timed_out {
        let _ = child.kill();
        let _ = child.wait();
        // Grandchildren may still hold the pipes: do not wait for the reader threads.
        return Err(AppError::Timeout(format!(
            "git {} timed out after {}s",
            args.first().copied().unwrap_or(""),
            timeout.map_or(0, |d| d.as_secs())
        )));
    }
    let stdout = String::from_utf8_lossy(&out_thread.join().unwrap_or_default()).into_owned();
    if status.is_some_and(|s| s.success()) {
        Ok(stdout)
    } else {
        Err(AppError::Git(failure_message(&stdout, &kept.join("\n"))))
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
    fn streaming_runs_and_splits_lines_on_cr_and_lf() {
        let fx = Fixture::new();
        let out = run_git_streaming(
            fx.path_str(),
            &["--version"],
            &[],
            Some(Duration::from_secs(30)),
            &mut |_| true,
        )
        .unwrap();
        assert!(out.starts_with("git version"));
        let mut lines = Vec::new();
        read_lines(&b"a\rb\r\nc\n\nd"[..], |l| {
            lines.push(l);
            true
        });
        assert_eq!(lines, ["a", "b", "c", "d"]);
    }

    #[test]
    fn streaming_failure_keeps_unconsumed_stderr() {
        let fx = Fixture::new();
        let err = run_git_streaming(
            fx.path_str(),
            &["rev-parse", "--verify", "nope"],
            &[],
            None,
            &mut |_| false,
        )
        .unwrap_err();
        assert!(matches!(err, AppError::Git(m) if !m.is_empty()));
    }

    #[test]
    fn streaming_kills_a_command_that_exceeds_the_timeout() {
        let fx = Fixture::new();
        let started = Instant::now();
        let err = run_git_streaming(
            fx.path_str(),
            &["-c", "alias.nap=!sleep 20", "nap"],
            &[],
            Some(Duration::from_millis(400)),
            &mut |_| false,
        )
        .unwrap_err();
        assert!(matches!(err, AppError::Timeout(_)), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn failure_message_prefers_stderr_and_appends_stdout() {
        assert_eq!(failure_message("", " e \n"), "e");
        assert_eq!(failure_message("o", ""), "o");
        assert_eq!(failure_message("o", "e"), "e\no");
        assert_eq!(failure_message("", ""), "git exited with an error");
    }
}
