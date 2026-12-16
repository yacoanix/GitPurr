//! Runs an external AI tool: stdin in, stdout out, with a time limit and cancellation.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::error::{AppError, AppResult};
use crate::git::cli::kill_tree;

/// What a finished tool printed.
#[derive(Debug, Clone)]
pub struct ToolOutput {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
}

/// One tool invocation.
pub struct RunSpec<'a> {
    pub program: &'a Path,
    pub args: &'a [String],
    pub env: &'a [(String, String)],
    pub cwd: &'a Path,
    /// Written to the child's stdin, which is then closed. `None` gives it a closed stdin.
    pub stdin: Option<&'a [u8]>,
    pub timeout: Duration,
    pub cancel: &'a AtomicBool,
}

/// An empty, private working directory for a tool, removed on drop. The tools are never run in
/// the repository, so even one that misbehaves cannot touch the user's files.
pub struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    pub fn new() -> AppResult<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("gitpurr-ai-{}-{nanos}-{n}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(ScratchDir { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The program's real location: symlinks resolved and, on Windows, without the verbatim prefix.
/// Single-file executables (Bun, Deno) locate their embedded payload through their own path, so
/// launching them through a link or alias can make them run as the bare runtime.
pub fn real_path(program: &Path) -> PathBuf {
    match std::fs::canonicalize(program) {
        Ok(p) => strip_verbatim(p),
        Err(_) => program.to_path_buf(),
    }
}

fn strip_verbatim(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy().into_owned();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match s.strip_prefix(r"\\?\") {
        // Only plain drive paths; other verbatim forms must keep the prefix.
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

fn reader(mut stream: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        let _ = tx.send(bytes);
    });
    rx
}

/// Runs the tool to completion. Kills its whole process tree on timeout or cancellation.
pub fn run(spec: &RunSpec) -> AppResult<ToolOutput> {
    let program = real_path(spec.program);
    let mut cmd = Command::new(&program);
    cmd.args(spec.args)
        // A Bun-compiled tool started with this set behaves as the plain Bun runtime.
        .env_remove("BUN_BE_BUN")
        .envs(spec.env.iter().map(|(k, v)| (k, v)))
        .current_dir(spec.cwd)
        .stdin(if spec.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            AppError::AiUnavailable(format!("{} was not found", spec.program.display()))
        }
        std::io::ErrorKind::InvalidInput => AppError::Other(format!(
            "{} is a batch script and cannot receive this prompt: {e}",
            spec.program.display()
        )),
        _ => AppError::Io(e),
    })?;
    // Write on a thread: a tool that answers before reading everything must not deadlock us.
    if let (Some(data), Some(mut stdin)) = (spec.stdin, child.stdin.take()) {
        let data = data.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&data);
        });
    }
    let out_rx = child.stdout.take().map(reader);
    let err_rx = child.stderr.take().map(reader);

    let deadline = Instant::now() + spec.timeout;
    let status = loop {
        if spec.cancel.load(Ordering::SeqCst) {
            kill_tree(&mut child);
            return Err(AppError::Cancelled("cancelled".into()));
        }
        match child.try_wait()? {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                kill_tree(&mut child);
                return Err(AppError::Timeout(format!(
                    "the tool did not answer within {} seconds",
                    spec.timeout.as_secs()
                )));
            }
            None => std::thread::sleep(Duration::from_millis(25)),
        }
    };
    // Grandchildren may keep the pipes open: do not wait for them forever.
    let take = |rx: Option<mpsc::Receiver<Vec<u8>>>| {
        rx.and_then(|r| r.recv_timeout(Duration::from_secs(2)).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    Ok(ToolOutput {
        stdout: take(out_rx),
        stderr: take(err_rx),
        success: status.success(),
    })
}

/// Splits a command line into program and arguments. Supports single and double quotes (and
/// `\"` inside double quotes); other backslashes are kept, so Windows paths work unquoted.
pub fn split_command_line(line: &str) -> Result<Vec<String>, String> {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' && chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    cur.push(c);
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                    in_token = true;
                } else if c.is_whitespace() {
                    if in_token {
                        parts.push(std::mem::take(&mut cur));
                        in_token = false;
                    }
                } else {
                    cur.push(c);
                    in_token = true;
                }
            }
        }
    }
    if quote.is_some() {
        return Err("unclosed quote".into());
    }
    if in_token {
        parts.push(cur);
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefix_is_stripped_only_for_drive_paths() {
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\C:\Users\x\claude.exe")),
            PathBuf::from(r"C:\Users\x\claude.exe")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\UNC\srv\share\a.exe")),
            PathBuf::from(r"\\srv\share\a.exe")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from("/usr/bin/claude")),
            PathBuf::from("/usr/bin/claude")
        );
    }

    #[test]
    fn real_path_falls_back_when_missing() {
        let missing = Path::new("definitely-not-a-real-tool");
        assert_eq!(real_path(missing), missing);
    }

    fn no_cancel() -> AtomicBool {
        AtomicBool::new(false)
    }

    /// A command that prints its stdin back.
    fn echo_command() -> (PathBuf, Vec<String>) {
        if cfg!(windows) {
            (PathBuf::from("findstr"), vec!["^".to_string()])
        } else {
            (PathBuf::from("cat"), vec![])
        }
    }

    /// A command that outlives every test timeout.
    fn sleeper() -> (PathBuf, Vec<String>) {
        if cfg!(windows) {
            (
                PathBuf::from("ping"),
                ["-n", "30", "127.0.0.1"].map(String::from).to_vec(),
            )
        } else {
            (PathBuf::from("sleep"), vec!["30".to_string()])
        }
    }

    #[test]
    fn splits_command_lines() {
        assert_eq!(
            split_command_line("ollama run 'my model' \"a b\"").unwrap(),
            ["ollama", "run", "my model", "a b"]
        );
        assert_eq!(
            split_command_line(r#"C:\tools\x.exe --flag "say \"hi\"" ''"#).unwrap(),
            [r"C:\tools\x.exe", "--flag", r#"say "hi""#, ""]
        );
        assert_eq!(split_command_line("   ").unwrap(), Vec::<String>::new());
        assert!(split_command_line("echo \"open").is_err());
    }

    #[test]
    fn pipes_stdin_to_stdout() {
        let dir = ScratchDir::new().unwrap();
        let (program, args) = echo_command();
        let cancel = no_cancel();
        let out = run(&RunSpec {
            program: &program,
            args: &args,
            env: &[],
            cwd: dir.path(),
            stdin: Some(b"hello prompt\n"),
            timeout: Duration::from_secs(20),
            cancel: &cancel,
        })
        .unwrap();
        assert!(out.success);
        assert_eq!(out.stdout.trim(), "hello prompt");
    }

    #[test]
    fn large_stdin_does_not_deadlock() {
        let dir = ScratchDir::new().unwrap();
        let (program, args) = echo_command();
        let cancel = no_cancel();
        let input = "0123456789abcdef\n".repeat(20_000);
        let out = run(&RunSpec {
            program: &program,
            args: &args,
            env: &[],
            cwd: dir.path(),
            stdin: Some(input.as_bytes()),
            timeout: Duration::from_secs(30),
            cancel: &cancel,
        })
        .unwrap();
        assert_eq!(out.stdout.lines().count(), 20_000);
    }

    #[test]
    fn times_out_and_kills_the_tool() {
        let dir = ScratchDir::new().unwrap();
        let (program, args) = sleeper();
        let cancel = no_cancel();
        let started = Instant::now();
        let err = run(&RunSpec {
            program: &program,
            args: &args,
            env: &[],
            cwd: dir.path(),
            stdin: None,
            timeout: Duration::from_millis(300),
            cancel: &cancel,
        })
        .unwrap_err();
        assert!(matches!(err, AppError::Timeout(_)), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn cancels_a_running_tool() {
        let dir = ScratchDir::new().unwrap();
        let (program, args) = sleeper();
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let err = run(&RunSpec {
            program: &program,
            args: &args,
            env: &[],
            cwd: dir.path(),
            stdin: None,
            timeout: Duration::from_secs(60),
            cancel: &cancel,
        })
        .unwrap_err();
        assert!(matches!(err, AppError::Cancelled(_)), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_missing_program_is_reported_as_unavailable() {
        let dir = ScratchDir::new().unwrap();
        let cancel = no_cancel();
        let err = run(&RunSpec {
            program: Path::new("gitpurr-no-such-tool-xyz"),
            args: &[],
            env: &[],
            cwd: dir.path(),
            stdin: None,
            timeout: Duration::from_secs(5),
            cancel: &cancel,
        })
        .unwrap_err();
        assert!(matches!(err, AppError::AiUnavailable(_)), "{err:?}");
    }

    #[test]
    fn scratch_dir_is_removed_on_drop() {
        let path = {
            let dir = ScratchDir::new().unwrap();
            assert!(dir.path().is_dir());
            dir.path().to_path_buf()
        };
        assert!(!path.exists());
    }
}
