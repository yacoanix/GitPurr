//! Runs the system git CLI. All writes go through here so hooks, signing,
//! credential helpers and user configuration are respected.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::error::{AppError, AppResult};

/// Path of the git executable; resolved lazily and refreshable (see [`super::locate`]).
pub fn git_executable() -> AppResult<PathBuf> {
    super::locate::current().ok_or_else(|| {
        AppError::Git("git executable not found; install git or set its path".into())
    })
}

/// How a git invocation interacts with the repository's locks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Access {
    /// Only reads: never takes `index.lock` (`--no-optional-locks`) and is not serialized.
    Read,
    /// Talks to a remote without touching the index (`fetch`, `push`, ...): not serialized, so a
    /// slow network call does not block staging.
    Network,
    /// May write the index, refs or config: serialized per repository.
    Write,
}

/// Subcommands that only read the repository.
const READ_COMMANDS: [&str; 16] = [
    "log",
    "rev-parse",
    "rev-list",
    "show",
    "diff",
    "blame",
    "check-ignore",
    "cat-file",
    "var",
    "for-each-ref",
    "ls-files",
    "ls-tree",
    "merge-base",
    "describe",
    "show-ref",
    "check-ref-format",
];

/// Subcommands that use the network but never write the index.
/// `commit-graph` only adds cache files under `objects/info` (atomically), so it is not serialized
/// either: a background rewrite must never hold up the UI's write operations.
const NETWORK_COMMANDS: [&str; 5] = ["fetch", "push", "ls-remote", "clone", "commit-graph"];

/// The subcommand of `args`, skipping global options such as `-c key=value`.
fn subcommand<'a>(args: &[&'a str]) -> Option<&'a str> {
    let mut it = args.iter().copied();
    while let Some(a) = it.next() {
        match a {
            "-c" | "-C" => {
                it.next();
            }
            _ if a.starts_with('-') => {}
            _ => return Some(a),
        }
    }
    None
}

fn access_of(args: &[&str]) -> Access {
    match subcommand(args) {
        // `git --version` and friends have no subcommand.
        None => Access::Read,
        Some(c) if READ_COMMANDS.contains(&c) => Access::Read,
        Some(c) if NETWORK_COMMANDS.contains(&c) => Access::Network,
        Some(_) => Access::Write,
    }
}

/// Repositories that have a write command running, plus the waiters.
struct WriteQueue {
    busy: Mutex<HashSet<String>>,
    freed: Condvar,
}

fn write_queue() -> &'static WriteQueue {
    static QUEUE: OnceLock<WriteQueue> = OnceLock::new();
    QUEUE.get_or_init(|| WriteQueue {
        busy: Mutex::new(HashSet::new()),
        freed: Condvar::new(),
    })
}

/// Key identifying a repository regardless of how its path is spelled.
fn repo_key(repo: &str) -> String {
    let path = std::fs::canonicalize(repo).unwrap_or_else(|_| PathBuf::from(repo));
    let key = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        key.to_lowercase()
    } else {
        key
    }
}

/// Holds the write queue of one repository: while alive, no other GitPurr git command that
/// writes to the same repository runs. This is what keeps two quick stage operations from
/// fighting over `index.lock`.
pub(crate) struct RepoGuard {
    key: String,
}

impl Drop for RepoGuard {
    fn drop(&mut self) {
        let q = write_queue();
        q.busy
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.key);
        q.freed.notify_all();
    }
}

/// Blocks until this thread owns the write queue of `repo`.
pub(crate) fn lock_repo(repo: &str) -> RepoGuard {
    let key = repo_key(repo);
    let q = write_queue();
    let mut busy = q.busy.lock().unwrap_or_else(|e| e.into_inner());
    while busy.contains(&key) {
        busy = q.freed.wait(busy).unwrap_or_else(|e| e.into_inner());
    }
    busy.insert(key.clone());
    RepoGuard { key }
}

/// Backoff between attempts when another process holds `index.lock` (about 1s in total).
const LOCK_RETRY_DELAYS_MS: [u64; 6] = [40, 80, 160, 240, 240, 240];

/// Whether git failed because `<git dir>/index.lock` already exists.
pub fn is_index_lock_error(message: &str) -> bool {
    message.contains("index.lock") && message.contains("File exists")
}

fn lock_error(message: String) -> AppError {
    if is_index_lock_error(&message) {
        AppError::IndexLocked(message)
    } else {
        AppError::Git(message)
    }
}

/// Removes the stale `index.lock` of `repo` after the user agreed. Takes the write queue so a
/// lock held by one of our own commands is never removed.
pub fn remove_index_lock(repo: &str) -> AppResult<()> {
    let _guard = lock_repo(repo);
    let repository = git2::Repository::open(repo)?;
    remove_lock_file(&repository.path().join("index.lock"))
}

fn remove_lock_file(lock: &Path) -> AppResult<()> {
    match std::fs::remove_file(lock) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn command(repo: &str, access: Access) -> AppResult<Command> {
    let mut cmd = Command::new(git_executable()?);
    if access == Access::Read {
        // Plain reads (e.g. a refreshed stat cache) must never take index.lock.
        cmd.arg("--no-optional-locks");
        cmd.env("GIT_OPTIONAL_LOCKS", "0");
    }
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
    let access = access_of(args);
    if access != Access::Write {
        return run_once(repo, args, input, env, access);
    }
    let _guard = lock_repo(repo);
    let mut delays = LOCK_RETRY_DELAYS_MS.iter();
    loop {
        match run_once(repo, args, input, env, access) {
            Err(AppError::IndexLocked(m)) => match delays.next() {
                // Another program (an editor, a terminal) holds the lock: wait for it briefly.
                Some(ms) => std::thread::sleep(Duration::from_millis(*ms)),
                None => return Err(AppError::IndexLocked(m)),
            },
            other => return other,
        }
    }
}

fn run_once(
    repo: &str,
    args: &[&str],
    input: Option<&[u8]>,
    env: &[(&str, &str)],
    access: Access,
) -> AppResult<String> {
    let mut cmd = command(repo, access)?;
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
        Err(lock_error(failure_message(&stdout, &stderr)))
    }
}

/// Splits a stream into lines on `\n` and `\r` (git redraws progress with `\r`).
/// Stops early when `f` returns `false`.
pub(crate) fn read_lines(mut reader: impl Read, mut f: impl FnMut(String) -> bool) {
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
pub(crate) fn kill_tree(child: &mut std::process::Child) {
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
    #[cfg(unix)]
    {
        // The child leads its own process group (see `run_git_cancellable`): signal all of it.
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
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
    let access = access_of(args);
    let _guard = (access == Access::Write).then(|| lock_repo(repo));
    let mut cmd = command(repo, access)?;
    cmd.envs(env.iter().copied());
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Own process group, so cancelling also reaches `git-remote-https` and helpers.
        cmd.process_group(0);
    }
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
        Err(lock_error(failure_message(&stdout, &kept.join("\n"))))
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
    use std::sync::Arc;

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
    fn cancelling_kills_a_running_command() {
        let fx = Fixture::new();
        let flag = Arc::new(AtomicBool::new(false));
        let setter = flag.clone();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            setter.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let err = run_git_cancellable(
            fx.path_str(),
            &["-c", "alias.nap=!sleep 20", "nap"],
            &[],
            None,
            Some(&flag),
            &mut |_| false,
        )
        .unwrap_err();
        handle.join().unwrap();
        assert!(matches!(err, AppError::Cancelled(_)), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn classifies_commands_by_access() {
        assert_eq!(access_of(&["log", "-1"]), Access::Read);
        assert_eq!(access_of(&["-c", "a=b", "diff", "--cached"]), Access::Read);
        assert_eq!(access_of(&["--version"]), Access::Read);
        assert_eq!(access_of(&["fetch", "--all"]), Access::Network);
        assert_eq!(access_of(&["apply", "--cached", "-"]), Access::Write);
        assert_eq!(access_of(&["add", "--", "a"]), Access::Write);
        assert_eq!(access_of(&["commit", "-m", "x"]), Access::Write);
    }

    #[test]
    fn detects_index_lock_errors() {
        let msg = "fatal: Unable to create 'D:/p/.git/index.lock': File exists.\n\nAnother git process seems to be running";
        assert!(is_index_lock_error(msg));
        assert!(matches!(
            lock_error(msg.to_string()),
            AppError::IndexLocked(_)
        ));
        assert!(!is_index_lock_error("fatal: not a git repository"));
        assert!(!is_index_lock_error(
            "fatal: Unable to create '/p/.git/refs/heads/x.lock': File exists."
        ));
        assert!(matches!(
            lock_error("boom".into()),
            AppError::Git(m) if m == "boom"
        ));
    }

    #[test]
    fn repo_key_ignores_separator_style() {
        let fx = Fixture::new();
        let a = repo_key(fx.path_str());
        let b = repo_key(&fx.path_str().replace('\\', "/"));
        assert_eq!(a, b);
    }

    #[test]
    fn writes_wait_for_a_short_lived_index_lock() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        std::fs::write(fx.dir.path().join("a.txt"), "2\n").unwrap();
        let lock = fx.dir.path().join(".git").join("index.lock");
        std::fs::write(&lock, "").unwrap();
        let remover = std::thread::spawn({
            let lock = lock.clone();
            move || {
                std::thread::sleep(Duration::from_millis(250));
                std::fs::remove_file(lock).unwrap();
            }
        });
        run_git(fx.path_str(), &["add", "a.txt"], None).unwrap();
        remover.join().unwrap();
    }

    #[test]
    fn a_stuck_index_lock_is_reported_and_can_be_removed() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        std::fs::write(fx.dir.path().join("a.txt"), "2\n").unwrap();
        let lock = fx.dir.path().join(".git").join("index.lock");
        std::fs::write(&lock, "").unwrap();
        let err = run_git(fx.path_str(), &["add", "a.txt"], None).unwrap_err();
        assert!(matches!(err, AppError::IndexLocked(_)), "{err:?}");
        remove_index_lock(fx.path_str()).unwrap();
        assert!(!lock.exists());
        run_git(fx.path_str(), &["add", "a.txt"], None).unwrap();
    }

    #[test]
    fn reads_do_not_take_the_index_lock() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "first");
        let lock = fx.dir.path().join(".git").join("index.lock");
        std::fs::write(&lock, "").unwrap();
        run_git(fx.path_str(), &["diff", "--stat"], None).unwrap();
        run_git(fx.path_str(), &["log", "-1"], None).unwrap();
    }

    #[test]
    fn concurrent_writes_to_one_repo_are_serialized() {
        let fx = Fixture::new();
        fx.commit("seed.txt", "s\n", "first");
        let n = 12;
        for i in 0..n {
            std::fs::write(fx.dir.path().join(format!("f{i}.txt")), format!("{i}\n")).unwrap();
        }
        let path = fx.path_str().to_string();
        let handles: Vec<_> = (0..n)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let file = format!("f{i}.txt");
                    run_git(&path, &["add", "--", &file], None)
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap().unwrap();
        }
        let staged = run_git(&path, &["diff", "--cached", "--name-only"], None).unwrap();
        assert_eq!(staged.lines().count(), n);
    }

    #[test]
    fn failure_message_prefers_stderr_and_appends_stdout() {
        assert_eq!(failure_message("", " e \n"), "e");
        assert_eq!(failure_message("o", ""), "o");
        assert_eq!(failure_message("o", "e"), "e\no");
        assert_eq!(failure_message("", ""), "git exited with an error");
    }
}
