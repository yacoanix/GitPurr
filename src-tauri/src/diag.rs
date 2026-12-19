//! Diagnostics: a small rotating log file, secret redaction, panic capture and the text block
//! users copy into bug reports. Nothing leaves the machine; the log only lives in the app log
//! folder.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Size at which the current log file rotates.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Number of log files kept (the current one plus the rotated ones).
const MAX_FILES: usize = 5;
/// Longest single entry written to the log; the rest is cut.
const MAX_ENTRY_CHARS: usize = 8_000;
const BASE_NAME: &str = "gitpurr";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

// ---------------------------------------------------------------------------
// Redaction
// ---------------------------------------------------------------------------

/// Keys whose value is a secret when written as `key=value`, `key: value` or `"key":"value"`.
const SECRET_KEYS: [&str; 14] = [
    "access_token",
    "refresh_token",
    "id_token",
    "private_token",
    "token",
    "client_secret",
    "secret",
    "password",
    "passwd",
    "apikey",
    "api_key",
    "code",
    "code_verifier",
    "device_code",
];

/// Prefixes of well-known token formats (GitHub, GitLab, Slack).
const TOKEN_PREFIXES: [&str; 9] = [
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
];

const MASK: &str = "***";

fn is_value_end(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, b'&' | b'"' | b'\'' | b',' | b';' | b'#' | b'}' | b')')
}

/// `https://user:pass@host/x` becomes `https://***@host/x`.
fn redact_url_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("://") {
        let (head, tail) = rest.split_at(pos + 3);
        out.push_str(head);
        let end = tail
            .bytes()
            .position(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'?' | b'#' | b'"' | b'\''))
            .unwrap_or(tail.len());
        let authority = &tail[..end];
        match authority.rfind('@') {
            Some(at) => {
                out.push_str(MASK);
                out.push_str(&tail[at..end]);
            }
            None => out.push_str(authority),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// Masks the value of every `secret_key=value` style pair.
fn redact_key_values(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut i = 0;
    while i < bytes.len() {
        let boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        let key = boundary
            .then(|| {
                SECRET_KEYS
                    .iter()
                    .find(|k| lower.as_bytes()[i..].starts_with(k.as_bytes()))
            })
            .flatten();
        let Some(key) = key else {
            i += 1;
            continue;
        };
        let mut j = i + key.len();
        if j < bytes.len() && matches!(bytes[j], b'"' | b'\'') {
            j += 1;
        }
        while j < bytes.len() && bytes[j] == b' ' {
            j += 1;
        }
        let sep = bytes.get(j).copied();
        // "code" is also an everyday word ("exit code: 128"): only `code=` is a secret.
        let is_sep = match sep {
            Some(b'=') => true,
            Some(b':') => *key != "code",
            _ => false,
        };
        if !is_sep {
            i += key.len();
            continue;
        }
        j += 1;
        while j < bytes.len() && bytes[j] == b' ' {
            j += 1;
        }
        if j < bytes.len() && matches!(bytes[j], b'"' | b'\'') {
            j += 1;
        }
        let start = j;
        while j < bytes.len() && !is_value_end(bytes[j]) {
            j += 1;
        }
        if j > start {
            out.push_str(&text[cursor..start]);
            out.push_str(MASK);
            cursor = j;
        }
        i = j.max(i + key.len());
    }
    out.push_str(&text[cursor..]);
    out
}

/// Masks the credential after `Bearer ` / `Basic ` and tokens with a well-known prefix.
fn redact_tokens(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.';
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut i = 0;
    while i < bytes.len() {
        let boundary = i == 0 || !is_word(bytes[i - 1]);
        if !boundary {
            i += 1;
            continue;
        }
        let scheme = ["bearer ", "basic "]
            .iter()
            .find(|s| lower.as_bytes()[i..].starts_with(s.as_bytes()));
        if let Some(s) = scheme {
            let start = i + s.len();
            let end = start
                + bytes[start..]
                    .iter()
                    .position(|b| b.is_ascii_whitespace())
                    .unwrap_or(bytes.len() - start);
            if end > start {
                out.push_str(&text[cursor..start]);
                out.push_str(MASK);
                cursor = end;
                i = end;
                continue;
            }
        }
        if TOKEN_PREFIXES
            .iter()
            .any(|p| bytes[i..].starts_with(p.as_bytes()))
        {
            let end = i + bytes[i..].iter().take_while(|b| is_word(**b)).count();
            if end - i >= 12 {
                out.push_str(&text[cursor..i]);
                out.push_str(MASK);
                cursor = end;
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Removes anything that looks like a secret: credentials inside URLs, token-like query
/// parameters or fields, bearer credentials and well-known token formats.
pub fn redact(text: &str) -> String {
    redact_tokens(&redact_key_values(&redact_url_credentials(text)))
}

// ---------------------------------------------------------------------------
// Log file
// ---------------------------------------------------------------------------

struct FileLog {
    dir: PathBuf,
    file: Option<File>,
    size: u64,
}

static LOG: OnceLock<Mutex<FileLog>> = OnceLock::new();

fn file_name(index: usize) -> String {
    if index == 0 {
        format!("{BASE_NAME}.log")
    } else {
        format!("{BASE_NAME}.{index}.log")
    }
}

impl FileLog {
    fn open_current(dir: &Path) -> (Option<File>, u64) {
        let path = dir.join(file_name(0));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok();
        let size = file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .map_or(0, |m| m.len());
        (file, size)
    }

    fn rotate(&mut self) {
        self.file = None;
        let _ = fs::remove_file(self.dir.join(file_name(MAX_FILES - 1)));
        for index in (0..MAX_FILES - 1).rev() {
            let from = self.dir.join(file_name(index));
            if from.exists() {
                let _ = fs::rename(from, self.dir.join(file_name(index + 1)));
            }
        }
        let (file, size) = Self::open_current(&self.dir);
        self.file = file;
        self.size = size;
    }

    fn write(&mut self, entry: &str) {
        if self.size + entry.len() as u64 > MAX_FILE_BYTES {
            self.rotate();
        }
        if let Some(file) = self.file.as_mut()
            && file.write_all(entry.as_bytes()).is_ok()
        {
            self.size += entry.len() as u64;
        }
    }
}

/// Starts logging into `dir` (created when missing). Safe to call once; later calls do nothing.
pub fn init(dir: PathBuf) {
    let _ = fs::create_dir_all(&dir);
    let (file, size) = FileLog::open_current(&dir);
    let _ = LOG.set(Mutex::new(FileLog { dir, file, size }));
}

/// The folder holding the log files, once logging has started.
pub fn log_dir() -> Option<PathBuf> {
    LOG.get()
        .map(|l| l.lock().unwrap_or_else(|e| e.into_inner()).dir.clone())
}

/// Formats one log entry: UTC timestamp, level, redacted and bounded message.
fn format_entry(unix_secs: u64, level: Level, message: &str) -> String {
    let mut text = redact(message);
    if let Some((cut, _)) = text.char_indices().nth(MAX_ENTRY_CHARS) {
        text.truncate(cut);
        text.push_str("... [truncated]");
    }
    format!("{} {:<5} {}\n", format_utc(unix_secs), level.label(), text)
}

pub fn log(level: Level, message: &str) {
    let Some(log) = LOG.get() else { return };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let entry = format_entry(now, level, message);
    log.lock().unwrap_or_else(|e| e.into_inner()).write(&entry);
}

/// Written only when the `GITPURR_DEBUG` environment variable is set.
pub fn debug(message: &str) {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if *ENABLED.get_or_init(|| std::env::var_os("GITPURR_DEBUG").is_some()) {
        log(Level::Debug, message);
    }
}

/// Operations slower than this are logged at info level even without `GITPURR_DEBUG`.
const SLOW_MS: u128 = 750;

/// Runs `f` and logs how long it took (`label` names the operation, `target` the repository).
/// Debug level normally; info level when it was slow, so field reports show the culprit.
pub fn timed<T>(label: &str, target: &str, f: impl FnOnce() -> T) -> T {
    let start = std::time::Instant::now();
    let out = f();
    let ms = start.elapsed().as_millis();
    let line = format!("timing {label} {ms} ms ({target})");
    if ms >= SLOW_MS {
        info(&line);
    } else {
        debug(&line);
    }
    out
}

pub fn info(message: &str) {
    log(Level::Info, message);
}

pub fn warn(message: &str) {
    log(Level::Warn, message);
}

pub fn error(message: &str) {
    log(Level::Error, message);
}

/// `2026-12-11T10:00:00Z` from Unix seconds (civil-from-days, proleptic Gregorian).
fn format_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

/// The last `count` lines of the log, oldest first, reading older files when needed.
pub fn tail_lines(count: usize) -> Vec<String> {
    let Some(dir) = log_dir() else {
        return Vec::new();
    };
    tail_lines_in(&dir, count)
}

fn tail_lines_in(dir: &Path, count: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for index in 0..MAX_FILES {
        if lines.len() >= count {
            break;
        }
        let Ok(bytes) = fs::read(dir.join(file_name(index))) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut older: Vec<String> = text.lines().map(str::to_string).collect();
        older.append(&mut lines);
        lines = older;
    }
    let skip = lines.len().saturating_sub(count);
    lines.split_off(skip)
}

// ---------------------------------------------------------------------------
// Panics
// ---------------------------------------------------------------------------

/// Logs panics (message, location, backtrace) before the previous hook runs.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let message = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".to_string());
        let location = info
            .location()
            .map_or_else(|| "unknown location".to_string(), |l| l.to_string());
        let thread = std::thread::current();
        let backtrace = std::backtrace::Backtrace::force_capture();
        error(&format!(
            "panic in thread '{}' at {location}: {message}\n{backtrace}",
            thread.name().unwrap_or("<unnamed>")
        ));
        previous(info);
    }));
}

// ---------------------------------------------------------------------------
// Frontend errors
// ---------------------------------------------------------------------------

/// Keeps a runaway frontend from flooding the log: each distinct message is written a few
/// times, and the total per minute is capped.
#[derive(Debug, Default)]
pub struct FrontendLimiter {
    seen: std::collections::HashMap<String, u32>,
    window_start: u64,
    in_window: u32,
}

const MAX_PER_MESSAGE: u32 = 3;
const MAX_PER_MINUTE: u32 = 30;

impl FrontendLimiter {
    /// Whether an error with this message may be written at `now` (Unix seconds).
    pub fn allow(&mut self, message: &str, now: u64) -> bool {
        if now.saturating_sub(self.window_start) >= 60 {
            self.window_start = now;
            self.in_window = 0;
        }
        if self.in_window >= MAX_PER_MINUTE {
            return false;
        }
        if self.seen.len() > 200 {
            self.seen.clear();
        }
        let count = self.seen.entry(message.to_string()).or_insert(0);
        if *count >= MAX_PER_MESSAGE {
            return false;
        }
        *count += 1;
        self.in_window += 1;
        true
    }
}

pub static FRONTEND_LIMITER: Mutex<Option<FrontendLimiter>> = Mutex::new(None);

/// Writes an error reported by the frontend, subject to the limiter.
pub fn frontend_error(source: &str, message: &str) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let allowed = FRONTEND_LIMITER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(FrontendLimiter::default)
        .allow(message, now);
    if allowed {
        error(&format!("frontend {source}: {message}"));
    }
}

// ---------------------------------------------------------------------------
// Environment and report
// ---------------------------------------------------------------------------

/// Facts about the machine and the install, gathered by the caller.
#[derive(Debug, Clone, Default)]
pub struct Environment {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub git_version: Option<String>,
    pub git_path: Option<String>,
    pub install_dir: Option<String>,
    pub install_mode: Option<String>,
}

impl Environment {
    /// The lines shared by the startup log entry and the report.
    fn lines(&self) -> Vec<String> {
        let or_na = |v: &Option<String>| v.clone().unwrap_or_else(|| "not found".to_string());
        vec![
            format!("GitPurr: {}", self.app_version),
            format!("OS: {}", self.os),
            format!("Arch: {}", self.arch),
            format!("Git: {}", or_na(&self.git_version)),
            format!("Git path: {}", or_na(&self.git_path)),
            format!("Install dir: {}", or_na(&self.install_dir)),
            format!("Install mode: {}", or_na(&self.install_mode)),
        ]
    }

    pub fn startup_line(&self) -> String {
        format!("startup | {}", self.lines().join(" | "))
    }
}

/// User-facing state the frontend knows about.
#[derive(Debug, Clone)]
pub struct UiState {
    pub locale: String,
    pub theme: String,
    pub open_tabs: usize,
}

/// The text block users paste into bug reports. Repository paths are left out on purpose.
pub fn build_report(env: &Environment, ui: &UiState, log_lines: &[String]) -> String {
    let mut out = String::from("GitPurr diagnostics\n===================\n");
    for line in env.lines() {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str(&format!("Locale: {}\n", ui.locale));
    out.push_str(&format!("Theme: {}\n", ui.theme));
    out.push_str(&format!("Open tabs: {}\n", ui.open_tabs));
    out.push_str(&format!(
        "\nLast {} log lines\n----------\n",
        log_lines.len()
    ));
    if log_lines.is_empty() {
        out.push_str("(empty)\n");
    }
    for line in log_lines {
        out.push_str(&redact(line));
        out.push('\n');
    }
    out
}

/// Pretty name of the Linux distribution from the text of `/etc/os-release`.
#[cfg_attr(windows, allow(dead_code))]
pub fn parse_os_release(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim().trim_matches('"').to_string())
        .filter(|v| !v.is_empty())
}

/// Operating system name and version, e.g. `Microsoft Windows [Version 10.0.26300.1]`.
pub fn os_version() -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("cmd")
            .args(["/C", "ver"])
            .creation_flags(0x0800_0000)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty());
        out.unwrap_or_else(|| "Windows".to_string())
    }
    #[cfg(not(windows))]
    {
        fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|t| parse_os_release(&t))
            .unwrap_or_else(|| std::env::consts::OS.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_credentials_are_masked() {
        assert_eq!(
            redact("fetch https://ada:s3cret@github.com/acme/app.git failed"),
            "fetch https://***@github.com/acme/app.git failed"
        );
        assert_eq!(
            redact("remote https://x-access-token:abc123@host.dev/r"),
            "remote https://***@host.dev/r"
        );
        // No credentials: untouched, and an `@` in the path is not userinfo.
        assert_eq!(
            redact("https://github.com/a/b@c.git"),
            "https://github.com/a/b@c.git"
        );
        assert_eq!(redact("ssh://git@host/x"), "ssh://***@host/x");
    }

    #[test]
    fn token_parameters_are_masked() {
        assert_eq!(
            redact("GET https://api.dev/x?access_token=abc123&page=2"),
            "GET https://api.dev/x?access_token=***&page=2"
        );
        assert_eq!(
            redact("callback?code=ZZ99&state=ok"),
            "callback?code=***&state=ok"
        );
        assert_eq!(
            redact(r#"{"refresh_token":"r-1","scope":"repo"}"#),
            r#"{"refresh_token":"***","scope":"repo"}"#
        );
        assert_eq!(redact("password: hunter2 next"), "password: *** next");
        assert_eq!(redact("client_secret=abc"), "client_secret=***");
    }

    #[test]
    fn bearer_and_known_token_formats_are_masked() {
        assert_eq!(
            redact("Authorization: Bearer abc.def.ghi"),
            "Authorization: Bearer ***"
        );
        assert_eq!(
            redact("using ghp_abcdefghijklmnopqrstuvwxyz0123456789 now"),
            "using *** now"
        );
        assert_eq!(redact("token glpat-abcdefghijklmnopqrst"), "token ***");
    }

    #[test]
    fn normal_text_is_untouched() {
        for text in [
            "git error: exit code: 128",
            "opened 3 tabs, locale es, theme dark",
            "Unable to create 'D:/repo/.git/index.lock': File exists.",
            "tokenizer finished; the encoding is utf-8 ñ ✓",
            "see https://github.com/yacoanix/GitPurr/issues?page=2",
            "ghp_ alone and Bearer",
        ] {
            assert_eq!(redact(text), text);
        }
    }

    #[test]
    fn redaction_keeps_multibyte_text_intact() {
        assert_eq!(redact("ñandú token=abc ñ"), "ñandú token=*** ñ");
    }

    #[test]
    fn entries_have_timestamp_level_and_are_bounded() {
        assert_eq!(
            format_entry(0, Level::Warn, "hello"),
            "1970-01-01T00:00:00Z WARN  hello\n"
        );
        assert_eq!(format_utc(1_798_000_000), "2026-12-23T04:26:40Z");
        let long = "a".repeat(MAX_ENTRY_CHARS + 50);
        let entry = format_entry(0, Level::Info, &long);
        assert!(entry.ends_with("... [truncated]\n"));
        assert!(entry.len() < MAX_ENTRY_CHARS + 100);
    }

    #[test]
    fn log_rotates_and_keeps_a_fixed_number_of_files() {
        let dir = tempfile::tempdir().unwrap();
        let (file, size) = FileLog::open_current(dir.path());
        let mut log = FileLog {
            dir: dir.path().to_path_buf(),
            file,
            size,
        };
        let line = format!("{}\n", "x".repeat(100_000));
        for _ in 0..80 {
            log.write(&line);
        }
        let count = fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(count, MAX_FILES);
        for index in 0..MAX_FILES {
            let len = fs::metadata(dir.path().join(file_name(index)))
                .unwrap()
                .len();
            assert!(len <= MAX_FILE_BYTES);
        }
    }

    #[test]
    fn tail_reads_across_rotated_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(file_name(1)), "a\nb\n").unwrap();
        fs::write(dir.path().join(file_name(0)), "c\nd\n").unwrap();
        assert_eq!(tail_lines_in(dir.path(), 3), ["b", "c", "d"]);
        assert_eq!(tail_lines_in(dir.path(), 100), ["a", "b", "c", "d"]);
        assert_eq!(tail_lines_in(dir.path(), 1), ["d"]);
    }

    #[test]
    fn limiter_caps_repeats_and_rate() {
        let mut limiter = FrontendLimiter::default();
        for _ in 0..MAX_PER_MESSAGE {
            assert!(limiter.allow("boom", 100));
        }
        assert!(!limiter.allow("boom", 100));
        // Distinct messages are capped per minute, then allowed again in the next window.
        let mut allowed = 0;
        for i in 0..100 {
            if limiter.allow(&format!("m{i}"), 110) {
                allowed += 1;
            }
        }
        assert_eq!(allowed, MAX_PER_MINUTE - MAX_PER_MESSAGE);
        assert!(limiter.allow("fresh", 200));
    }

    #[test]
    fn report_has_environment_ui_state_and_redacted_log() {
        let env = Environment {
            app_version: "0.18.0".into(),
            os: "Linux".into(),
            arch: "x86_64".into(),
            git_version: Some("2.47.1".into()),
            git_path: Some("/usr/bin/git".into()),
            install_dir: Some("/opt/gitpurr".into()),
            install_mode: None,
        };
        let ui = UiState {
            locale: "es".into(),
            theme: "dark".into(),
            open_tabs: 3,
        };
        let lines = vec![
            "2026-01-01T00:00:00Z WARN  push https://u:p@host/r failed".to_string(),
            "second".to_string(),
        ];
        let report = build_report(&env, &ui, &lines);
        assert!(report.contains("GitPurr: 0.18.0\n"));
        assert!(report.contains("Git: 2.47.1\n"));
        assert!(report.contains("Install mode: not found\n"));
        assert!(report.contains("Locale: es\n"));
        assert!(report.contains("Open tabs: 3\n"));
        assert!(report.contains("Last 2 log lines"));
        assert!(report.contains("push https://***@host/r failed"));
        assert!(!report.contains("u:p"));
        assert!(report.trim_end().ends_with("second"));
        assert!(build_report(&env, &ui, &[]).contains("(empty)"));
    }

    #[test]
    fn startup_line_lists_the_environment() {
        let env = Environment {
            app_version: "1.0.0".into(),
            os: "Windows".into(),
            arch: "x86_64".into(),
            ..Environment::default()
        };
        let line = env.startup_line();
        assert!(line.starts_with("startup | GitPurr: 1.0.0 | OS: Windows"));
        assert!(line.contains("Git: not found"));
    }

    #[test]
    fn os_release_name_is_parsed() {
        let text = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nID=ubuntu\n";
        assert_eq!(
            parse_os_release(text).as_deref(),
            Some("Ubuntu 24.04.1 LTS")
        );
        assert_eq!(parse_os_release("ID=x\n"), None);
    }
}
