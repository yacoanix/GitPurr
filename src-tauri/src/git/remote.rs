//! Network operations (fetch, pull, push) and remote management. All through the system git CLI
//! so credential helpers, SSH agents and hooks keep working.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use git2::Repository;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::git::cli::{run_git, run_git_cancellable};
use crate::git::ops::{NO_EDITOR, OpResult, OperationKind, friendly, operation_kind};
use crate::integrations::git_auth::{self, Credentials, GitAuth};

/// Network commands are killed after this long.
pub const NETWORK_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// Appended to `GIT_SSH_COMMAND` so an unreachable SSH host fails after this many seconds
/// instead of waiting for the network timeout. `BatchMode` is deliberately not set: it would
/// disable passphrase prompts through `SSH_ASKPASS` (the agent keeps working either way).
const SSH_CONNECT_COMMAND: &str = "ssh -o ConnectTimeout=20";

/// `GIT_SSH_COMMAND` entry bounding the SSH connect time, unless the user already chose an SSH
/// program (`GIT_SSH_COMMAND`, `GIT_SSH` or `core.sshCommand`). `path` is the repository, if any.
pub fn ssh_env(path: Option<&str>) -> Option<(&'static str, &'static str)> {
    if std::env::var_os("GIT_SSH_COMMAND").is_some() || std::env::var_os("GIT_SSH").is_some() {
        return None;
    }
    let cfg = match path.and_then(|p| Repository::open(p).ok()) {
        Some(repo) => repo.config().ok(),
        None => git2::Config::open_default().ok(),
    };
    if cfg.is_some_and(|c| c.get_entry("core.sshCommand").is_ok()) {
        return None;
    }
    Some(("GIT_SSH_COMMAND", SSH_CONNECT_COMMAND))
}

/// Minimum time between two progress events of the same phase.
pub const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

// ---------------------------------------------------------------- progress

/// A parsed git progress line such as `Receiving objects:  45% (45/100)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// Stable lowercase key: `counting`, `compressing`, `receiving`, ...
    pub phase: &'static str,
    pub percent: u8,
}

const PHASES: [(&str, &str); 9] = [
    ("enumerating", "enumerating"),
    ("counting", "counting"),
    ("compressing", "compressing"),
    ("receiving", "receiving"),
    ("writing", "writing"),
    ("resolving", "resolving"),
    ("checking", "checking"),
    ("updating", "updating"),
    ("filtering", "checking"),
];

/// Parses a stderr line of `fetch`/`pull`/`push --progress`. `None` for any other line.
pub fn parse_progress(line: &str) -> Option<Progress> {
    let line = line.trim();
    let line = line.strip_prefix("remote:").unwrap_or(line).trim_start();
    let (label, rest) = line.split_once(':')?;
    let label = label.trim().to_lowercase();
    let phase = PHASES
        .iter()
        .find(|(prefix, _)| label.starts_with(prefix))
        .map(|(_, key)| *key)?;
    let rest = rest.trim_start();
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || !rest[digits..].starts_with('%') {
        return None;
    }
    let percent = rest[..digits].parse::<u32>().ok()?.min(100) as u8;
    Some(Progress { phase, percent })
}

/// Rate limiter for progress events: always lets phase changes and 100% through.
#[derive(Debug)]
pub struct Throttle {
    interval: Duration,
    last: Option<(Instant, &'static str)>,
}

impl Throttle {
    pub fn new(interval: Duration) -> Self {
        Throttle {
            interval,
            last: None,
        }
    }

    pub fn allow(&mut self, now: Instant, progress: &Progress) -> bool {
        let pass = match self.last {
            None => true,
            Some((at, phase)) => {
                phase != progress.phase
                    || progress.percent >= 100
                    || now.saturating_duration_since(at) >= self.interval
            }
        };
        if pass {
            self.last = Some((now, progress.phase));
        }
        pass
    }
}

/// Receives (throttled by the caller) progress of a network command.
pub type ProgressSink<'a> = &'a mut dyn FnMut(Progress);

thread_local! {
    /// Cancel flag of the network command running on this thread, if the caller registered one.
    static CANCEL: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// The cancel flag of the network command running on this thread, if any.
pub fn current_cancel() -> Option<Arc<AtomicBool>> {
    CANCEL.with(|c| c.borrow().clone())
}

/// Runs `f` so that every network command it starts is killed (with `AppError::Cancelled`)
/// once `flag` is set. Commands run on one thread, so the flag is scoped to it.
pub fn with_cancel<T>(flag: Option<Arc<AtomicBool>>, f: impl FnOnce() -> T) -> T {
    struct Reset(Option<Arc<AtomicBool>>);
    impl Drop for Reset {
        fn drop(&mut self) {
            CANCEL.with(|c| *c.borrow_mut() = self.0.take());
        }
    }
    let _reset = Reset(CANCEL.with(|c| c.replace(flag)));
    f()
}

fn stream(
    path: &str,
    args: &[&str],
    env: &[(&str, &str)],
    progress: ProgressSink,
) -> AppResult<String> {
    // A connected account for the HTTPS remote supplies the credentials of this command only.
    stream_with(path, args, env, git_auth::for_repo(path, args)?, progress)
}

fn stream_with(
    path: &str,
    args: &[&str],
    env: &[(&str, &str)],
    credentials: Credentials,
    progress: ProgressSink,
) -> AppResult<String> {
    let mut full_args: Vec<&str> = Vec::new();
    let mut full_env: Vec<(&str, &str)> = env.to_vec();
    full_env.extend(ssh_env(Some(path)));
    if let Some(a) = &credentials.auth {
        full_args.extend(GitAuth::config_args());
        full_env.extend(a.env());
    }
    full_args.extend_from_slice(args);
    let cancel = CANCEL.with(|c| c.borrow().clone());
    let result = run_git_cancellable(
        path,
        &full_args,
        &full_env,
        Some(NETWORK_TIMEOUT),
        cancel.as_deref(),
        &mut |line| match parse_progress(line) {
            Some(p) => {
                progress(p);
                true
            }
            None => false,
        },
    );
    credentials.conclude(result)
}

// ------------------------------------------------------------ error kinds

const HTTP_AUTH_MARKERS: [&str; 8] = [
    "authentication failed",
    "could not read username",
    "could not read password",
    "terminal prompts disabled",
    "invalid username or password",
    "the requested url returned error: 401",
    "the requested url returned error: 403",
    "support for password authentication was removed",
];

const SSH_AUTH_MARKERS: [&str; 2] = [
    "permission denied (publickey",
    "host key verification failed",
];

const UNREACHABLE_MARKERS: [&str; 7] = [
    "could not resolve host",
    "failed to connect to",
    "connection timed out",
    "connection refused",
    "network is unreachable",
    "ssh: connect to host",
    "could not resolve hostname",
];

/// Maps stderr of a failed network command to the dedicated error kinds.
pub(crate) fn classify(err: AppError) -> AppError {
    let AppError::Git(msg) = err else {
        return err;
    };
    let lower = msg.to_lowercase();
    if UNREACHABLE_MARKERS.iter().any(|m| lower.contains(m)) {
        AppError::HostUnreachable(msg)
    } else if HTTP_AUTH_MARKERS
        .iter()
        .chain(&SSH_AUTH_MARKERS)
        .any(|m| lower.contains(m))
    {
        AppError::Auth(msg)
    } else if lower.contains("[rejected]")
        && (lower.contains("non-fast-forward")
            || lower.contains("fetch first")
            || lower.contains("stale info"))
        || lower.contains("updates were rejected")
    {
        AppError::PushRejected(msg)
    } else {
        friendly(AppError::Git(msg))
    }
}

/// Whether stderr says an HTTP(S) remote refused or never got credentials.
pub(crate) fn is_http_auth_failure(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    !UNREACHABLE_MARKERS.iter().any(|m| lower.contains(m))
        && HTTP_AUTH_MARKERS.iter().any(|m| lower.contains(m))
}

// ------------------------------------------------------------------- fetch

/// Fetches `remote`, or every remote when `None`.
pub fn fetch(
    path: &str,
    remote: Option<&str>,
    prune: bool,
    progress: ProgressSink,
) -> AppResult<()> {
    let mut args = vec!["fetch", "--progress"];
    if prune {
        args.push("--prune");
    }
    match remote {
        Some(name) => args.push(name),
        None => args.push("--all"),
    }
    stream(path, &args, &[], progress)
        .map(|_| ())
        .map_err(classify)
}

/// Fetches `src_ref` from `source` (a remote name or an HTTPS URL). With a `dest` ref the fetch
/// is forced into it (`+src:dest`); without one the result is only left in `FETCH_HEAD`.
pub fn fetch_ref(
    path: &str,
    source: &str,
    src_ref: &str,
    dest: Option<&str>,
    progress: ProgressSink,
) -> AppResult<()> {
    let spec = match dest {
        Some(d) => format!("+{src_ref}:{d}"),
        None => src_ref.to_string(),
    };
    let args = [
        "fetch",
        "--progress",
        "--no-tags",
        "--",
        source,
        spec.as_str(),
    ];
    let credentials = if source.contains("://") {
        git_auth::for_url(source).map_err(classify)?
    } else {
        git_auth::for_repo(path, &args).map_err(classify)?
    };
    stream_with(path, &args, &[], credentials, progress)
        .map(|_| ())
        .map_err(classify)
}

// -------------------------------------------------------------------- pull

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PullMode {
    FfOnly,
    Merge,
    Rebase,
}

/// The user (or repository) already told git how to reconcile divergent branches.
fn pull_configured(path: &str) -> bool {
    let Ok(repo) = Repository::open(path) else {
        return false;
    };
    let Ok(config) = repo.config() else {
        return false;
    };
    if config.get_entry("pull.rebase").is_ok() || config.get_entry("pull.ff").is_ok() {
        return true;
    }
    let branch = repo
        .head()
        .ok()
        .filter(|h| h.is_branch())
        .and_then(|h| h.shorthand().ok().map(str::to_string));
    branch.is_some_and(|b| config.get_entry(&format!("branch.{b}.rebase")).is_ok())
}

/// `git pull --autostash` works for merge/ff pulls only from git 2.27 (rebase pulls accept it
/// much earlier). An unknown version is trusted; an unspecified mode may resolve to a merge.
fn autostash_allowed(
    wanted: bool,
    mode: Option<PullMode>,
    version: Option<(u32, u32, u32)>,
) -> bool {
    wanted && (mode == Some(PullMode::Rebase) || version.is_none_or(|v| v >= (2, 27, 0)))
}

/// Pulls the current branch. Without an explicit `mode` the git configuration decides; when
/// nothing is configured a fast-forward is attempted and a divergence is reported as
/// `PullNeedsStrategy`.
pub fn pull(
    path: &str,
    mode: Option<PullMode>,
    autostash: bool,
    progress: ProgressSink,
) -> AppResult<OpResult> {
    let configured = mode.is_none() && pull_configured(path);
    let autostash = autostash_allowed(autostash, mode, crate::git::locate::current_version());
    crate::git::journal::tracked(path, crate::git::journal::JournalKind::Pull, || {
        pull_with(path, mode, configured, autostash, progress)
    })
}

fn has_conflicts(path: &str) -> bool {
    Repository::open(path)
        .ok()
        .and_then(|repo| crate::git::status::conflicted_paths(&repo).ok())
        .is_some_and(|paths| !paths.is_empty())
}

fn pull_with(
    path: &str,
    mode: Option<PullMode>,
    configured: bool,
    autostash: bool,
    progress: ProgressSink,
) -> AppResult<OpResult> {
    let mut args = vec!["pull", "--progress"];
    if autostash {
        args.push("--autostash");
    }
    let needs_strategy = match mode {
        Some(PullMode::FfOnly) => {
            args.push("--ff-only");
            false
        }
        Some(PullMode::Merge) => {
            args.extend(["--no-rebase", "--no-edit"]);
            false
        }
        Some(PullMode::Rebase) => {
            args.push("--rebase");
            false
        }
        None if configured => {
            args.push("--no-edit");
            false
        }
        None => {
            args.push("--ff-only");
            true
        }
    };
    let was_idle = operation_kind(path)? == OperationKind::None;
    match stream(path, &args, &NO_EDITOR, progress) {
        Ok(_) => Ok(if autostash && has_conflicts(path) {
            // Re-applying the autostash conflicted: git still exits 0, with no merge in progress.
            OpResult::CONFLICTS
        } else {
            OpResult::OK
        }),
        Err(e @ AppError::Cancelled(_)) => Err(e),
        Err(e) => {
            if was_idle && operation_kind(path)? != OperationKind::None {
                return Ok(OpResult::CONFLICTS);
            }
            if autostash && has_conflicts(path) {
                return Ok(OpResult::CONFLICTS);
            }
            match classify(e) {
                AppError::Git(msg)
                    if needs_strategy
                        && (msg.to_lowercase().contains("not possible to fast-forward")
                            || msg.to_lowercase().contains("divergent branches")) =>
                {
                    Err(AppError::PullNeedsStrategy(msg))
                }
                other => Err(other),
            }
        }
    }
}

// -------------------------------------------------------------------- push

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ForceMode {
    None,
    WithLease,
}

/// `branch.<name>.remote` and the remote ref it follows (`refs/heads/x`).
fn tracking(repo: &Repository, branch: &str) -> Option<(String, String)> {
    let config = repo.config().ok()?;
    let remote = config.get_string(&format!("branch.{branch}.remote")).ok()?;
    let merge = config.get_string(&format!("branch.{branch}.merge")).ok()?;
    (remote != ".").then_some((remote, merge))
}

fn default_remote(repo: &Repository, branch: &str) -> AppResult<String> {
    if let Ok(config) = repo.config()
        && let Ok(remote) = config.get_string(&format!("branch.{branch}.pushRemote"))
    {
        return Ok(remote);
    }
    let remotes = repo.remotes()?;
    let names: Vec<&str> = remotes.iter().flatten().flatten().collect();
    if names.contains(&"origin") {
        Ok("origin".into())
    } else if let [only] = names.as_slice() {
        Ok((*only).to_string())
    } else {
        Err(AppError::Other("this repository has no remote".into()))
    }
}

/// Pushes `branch` (default: the current one). Without an upstream and without
/// `set_upstream` the call fails with `NoUpstream`.
pub fn push(
    path: &str,
    branch: Option<&str>,
    remote: Option<&str>,
    set_upstream: bool,
    force: ForceMode,
    progress: ProgressSink,
) -> AppResult<()> {
    let repo = Repository::open(path)?;
    let branch = match branch {
        Some(b) => b.to_string(),
        None => {
            let head = repo.head()?;
            if !head.is_branch() {
                return Err(AppError::Other("cannot push a detached HEAD".into()));
            }
            head.shorthand().unwrap_or_default().to_string()
        }
    };
    let track = tracking(&repo, &branch);
    if track.is_none() && !set_upstream {
        return Err(AppError::NoUpstream(format!(
            "branch '{branch}' has no upstream"
        )));
    }
    let remote_name = match remote {
        Some(r) => r.to_string(),
        None => match &track {
            Some((r, _)) => r.clone(),
            None => default_remote(&repo, &branch)?,
        },
    };
    let refspec = match &track {
        Some((r, merge)) if *r == remote_name && !set_upstream => format!("{branch}:{merge}"),
        _ => branch.clone(),
    };
    drop(repo);

    let mut args = vec!["push", "--progress"];
    if set_upstream {
        args.push("--set-upstream");
    }
    if force == ForceMode::WithLease {
        args.push("--force-with-lease");
    }
    args.extend([remote_name.as_str(), refspec.as_str()]);
    stream(path, &args, &[], progress)
        .map(|_| ())
        .map_err(classify)
}

// -------------------------------------------------------------------- tags

/// `remote`, or `origin` / the only remote when none is given.
fn tag_remote(repo: &Repository, remote: Option<&str>) -> AppResult<String> {
    match remote {
        Some(r) => Ok(r.to_string()),
        None => default_remote(repo, ""),
    }
}

/// Pushes the tag `name` to `remote`.
pub fn push_tag(
    path: &str,
    name: &str,
    remote: Option<&str>,
    progress: ProgressSink,
) -> AppResult<()> {
    let repo = Repository::open(path)?;
    let remote = tag_remote(&repo, remote)?;
    drop(repo);
    let refspec = format!("refs/tags/{name}");
    stream(
        path,
        &["push", "--progress", remote.as_str(), refspec.as_str()],
        &[],
        progress,
    )
    .map(|_| ())
    .map_err(classify)
}

/// Pushes every local tag to `remote`.
pub fn push_all_tags(path: &str, remote: Option<&str>, progress: ProgressSink) -> AppResult<()> {
    let repo = Repository::open(path)?;
    let remote = tag_remote(&repo, remote)?;
    drop(repo);
    stream(
        path,
        &["push", "--progress", remote.as_str(), "--tags"],
        &[],
        progress,
    )
    .map(|_| ())
    .map_err(classify)
}

/// Deletes the tag `name` on `remote` (the local tag stays).
pub fn delete_remote_tag(
    path: &str,
    name: &str,
    remote: Option<&str>,
    progress: ProgressSink,
) -> AppResult<()> {
    let repo = Repository::open(path)?;
    let remote = tag_remote(&repo, remote)?;
    drop(repo);
    let refspec = format!("refs/tags/{name}");
    stream(
        path,
        &["push", remote.as_str(), "--delete", refspec.as_str()],
        &[],
        progress,
    )
    .map(|_| ())
    .map_err(classify)
}

// ----------------------------------------------------------------- remotes

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInfo {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

pub fn list_remotes(path: &str) -> AppResult<Vec<RemoteInfo>> {
    let repo = Repository::open(path)?;
    let names = repo.remotes()?;
    let mut out = Vec::new();
    for name in names.iter().flatten().flatten() {
        let remote = repo.find_remote(name)?;
        let fetch_url = remote.url().unwrap_or_default().to_string();
        let push_url = remote
            .pushurl()
            .ok()
            .flatten()
            .map_or_else(|| fetch_url.clone(), str::to_string);
        out.push(RemoteInfo {
            name: name.to_string(),
            fetch_url,
            push_url,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn check_remote_name(name: &str) -> AppResult<()> {
    let bad = name.trim().is_empty()
        || name != name.trim()
        || name.starts_with('-')
        || name.contains(|c: char| c.is_whitespace() || "~^:?*[\\".contains(c))
        || name.contains("..");
    if bad {
        Err(AppError::Other(format!(
            "'{name}' is not a valid remote name"
        )))
    } else {
        Ok(())
    }
}

fn check_url(url: &str) -> AppResult<()> {
    if url.trim().is_empty() || url.starts_with('-') {
        Err(AppError::Other("the remote URL is not valid".into()))
    } else {
        Ok(())
    }
}

pub fn add_remote(path: &str, name: &str, url: &str) -> AppResult<()> {
    check_remote_name(name)?;
    check_url(url)?;
    run_git(path, &["remote", "add", "--", name, url.trim()], None).map(|_| ())
}

pub fn remove_remote(path: &str, name: &str) -> AppResult<()> {
    run_git(path, &["remote", "remove", "--", name], None).map(|_| ())
}

pub fn rename_remote(path: &str, old: &str, new: &str) -> AppResult<()> {
    check_remote_name(new)?;
    run_git(path, &["remote", "rename", "--", old, new], None).map(|_| ())
}

pub fn set_remote_url(path: &str, name: &str, url: &str) -> AppResult<()> {
    check_url(url)?;
    run_git(path, &["remote", "set-url", "--", name, url.trim()], None).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::refs::list_refs;
    use crate::git::test_utils::{Fixture, bare_remote};
    use tempfile::TempDir;

    fn nop() -> impl FnMut(Progress) {
        |_| {}
    }

    fn g(fx: &Fixture, args: &[&str]) -> String {
        run_git(fx.path_str(), args, None).unwrap()
    }

    /// A work repository pushed to a bare origin, plus a second clone of it.
    fn setup() -> (Fixture, TempDir, Fixture) {
        let origin = bare_remote();
        let work = Fixture::new();
        work.add_origin(&origin);
        work.commit("a.txt", "1\n", "one");
        push(
            work.path_str(),
            None,
            None,
            true,
            ForceMode::None,
            &mut nop(),
        )
        .unwrap();
        let other = Fixture::clone_of(&origin);
        (work, origin, other)
    }

    fn commit_and_push(fx: &Fixture, file: &str, content: &str, msg: &str) {
        fx.commit(file, content, msg);
        push(
            fx.path_str(),
            None,
            None,
            false,
            ForceMode::None,
            &mut nop(),
        )
        .unwrap();
    }

    fn head_summary(fx: &Fixture) -> String {
        g(fx, &["log", "-1", "--format=%s"]).trim().to_string()
    }

    fn local(fx: &Fixture) -> crate::git::refs::LocalBranch {
        list_refs(fx.path_str())
            .unwrap()
            .local
            .into_iter()
            .find(|b| b.name == "main")
            .unwrap()
    }

    #[test]
    fn parses_progress_lines() {
        let p = |l| parse_progress(l);
        assert_eq!(
            p("Receiving objects:  45% (45/100), 1.2 MiB | 1 MiB/s"),
            Some(Progress {
                phase: "receiving",
                percent: 45
            })
        );
        assert_eq!(
            p("remote: Counting objects: 100% (5/5), done."),
            Some(Progress {
                phase: "counting",
                percent: 100
            })
        );
        assert_eq!(
            p("Resolving deltas:   7% (1/14)"),
            Some(Progress {
                phase: "resolving",
                percent: 7
            })
        );
        assert_eq!(
            p("Writing objects: 100% (3/3), 250 bytes | 250.00 KiB/s, done.")
                .unwrap()
                .phase,
            "writing"
        );
        assert_eq!(
            p("remote: Compressing objects:  50% (1/2)")
                .unwrap()
                .percent,
            50
        );
        assert_eq!(p("Enumerating objects: 5, done."), None);
        assert_eq!(p("From https://example.com/repo"), None);
        assert_eq!(p("fatal: bad: 50% of nothing"), None);
        assert_eq!(p(""), None);
    }

    #[test]
    fn throttle_limits_rate_but_keeps_phase_changes_and_completion() {
        let mut t = Throttle::new(Duration::from_millis(100));
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let prog = |phase, percent| Progress { phase, percent };
        assert!(t.allow(at(0), &prog("receiving", 1)));
        assert!(!t.allow(at(10), &prog("receiving", 2)));
        assert!(!t.allow(at(99), &prog("receiving", 3)));
        assert!(t.allow(at(100), &prog("receiving", 4)));
        assert!(t.allow(at(101), &prog("resolving", 1)));
        assert!(t.allow(at(102), &prog("resolving", 100)));
    }

    #[test]
    fn classifies_network_failures() {
        let git = |m: &str| classify(AppError::Git(m.into()));
        assert_eq!(git("fatal: Authentication failed for 'x'").kind(), "auth");
        assert_eq!(git("git@h: Permission denied (publickey).").kind(), "auth");
        assert_eq!(
            git(" ! [rejected]        main -> main (non-fast-forward)").kind(),
            "pushRejected"
        );
        assert_eq!(
            git(" ! [rejected] main -> main (fetch first)").kind(),
            "pushRejected"
        );
        assert_eq!(git("fatal: something else").kind(), "git");
        for m in [
            "fatal: could not read Password for 'https://u@bitbucket.org': terminal prompts disabled",
            "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
        ] {
            assert_eq!(git(m).kind(), "auth", "{m}");
            assert!(is_http_auth_failure(m), "{m}");
        }
        // SSH refusals never involve a stored HTTPS secret.
        assert!(!is_http_auth_failure(
            "git@h: Permission denied (publickey)."
        ));
        for m in [
            "fatal: unable to access 'https://x/': Could not resolve host: x",
            "fatal: unable to access 'https://x/': Failed to connect to x port 443",
            "ssh: connect to host bitbucket.org port 22: Connection timed out",
            "ssh: Could not resolve hostname bitbucket.org: Name or service not known",
        ] {
            assert_eq!(git(m).kind(), "hostUnreachable", "{m}");
        }
    }

    #[test]
    fn ssh_env_defers_to_a_configured_ssh_command() {
        let fx = Fixture::new();
        let path = fx.path_str();
        // Environment-dependent cases are skipped when the runner already sets an ssh program.
        if std::env::var_os("GIT_SSH_COMMAND").is_none() && std::env::var_os("GIT_SSH").is_none() {
            let before = ssh_env(Some(path)).map(|(k, _)| k);
            g(&fx, &["config", "core.sshCommand", "ssh -i key"]);
            let after = ssh_env(Some(path));
            assert!(after.is_none());
            // Without the override (and no global one) the connect timeout is added.
            if before.is_some() {
                assert_eq!(before, Some("GIT_SSH_COMMAND"));
            }
        }
    }

    #[test]
    fn push_without_upstream_is_reported_then_set_upstream_works() {
        let origin = bare_remote();
        let fx = Fixture::new();
        fx.add_origin(&origin);
        fx.commit("a.txt", "1\n", "one");
        let err = push(
            fx.path_str(),
            None,
            None,
            false,
            ForceMode::None,
            &mut nop(),
        )
        .unwrap_err();
        assert!(matches!(err, AppError::NoUpstream(_)), "{err:?}");
        assert_eq!(err.kind(), "noUpstream");
        push(fx.path_str(), None, None, true, ForceMode::None, &mut nop()).unwrap();
        let main = local(&fx);
        assert_eq!(main.upstream.as_deref(), Some("origin/main"));
        assert_eq!((main.ahead, main.behind), (0, 0));
        let remote_head = run_git(
            origin.path().to_str().unwrap(),
            &["rev-parse", "main"],
            None,
        );
        assert_eq!(remote_head.unwrap().trim(), main.sha);
    }

    #[test]
    fn push_sends_new_commits() {
        let (work, origin, _other) = setup();
        work.commit("b.txt", "2\n", "two");
        assert_eq!(local(&work).ahead, 1);
        push(
            work.path_str(),
            None,
            None,
            false,
            ForceMode::None,
            &mut nop(),
        )
        .unwrap();
        assert_eq!(local(&work).ahead, 0);
        let log = run_git(
            origin.path().to_str().unwrap(),
            &["log", "-1", "--format=%s", "main"],
            None,
        )
        .unwrap();
        assert_eq!(log.trim(), "two");
    }

    #[test]
    fn rejected_push_then_force_with_lease() {
        let (work, _origin, other) = setup();
        commit_and_push(&other, "o.txt", "x\n", "from other");
        work.commit("w.txt", "y\n", "from work");
        let err = push(
            work.path_str(),
            None,
            None,
            false,
            ForceMode::None,
            &mut nop(),
        )
        .unwrap_err();
        assert!(matches!(err, AppError::PushRejected(_)), "{err:?}");
        // The lease is stale (we never fetched the other commit): still refused.
        let err = push(
            work.path_str(),
            None,
            None,
            false,
            ForceMode::WithLease,
            &mut nop(),
        )
        .unwrap_err();
        assert!(matches!(err, AppError::PushRejected(_)), "{err:?}");
        // After a fetch the lease matches and the force goes through.
        fetch(work.path_str(), None, false, &mut nop()).unwrap();
        push(
            work.path_str(),
            None,
            None,
            false,
            ForceMode::WithLease,
            &mut nop(),
        )
        .unwrap();
        assert_eq!(local(&work).ahead, 0);
    }

    #[test]
    fn fetch_brings_remote_commits_and_prunes() {
        let (work, _origin, other) = setup();
        commit_and_push(&other, "o.txt", "x\n", "remote news");
        assert_eq!(local(&work).behind, 0);
        fetch(work.path_str(), None, false, &mut nop()).unwrap();
        assert_eq!(local(&work).behind, 1);

        g(&other, &["push", "origin", "main:refs/heads/topic"]);
        fetch(work.path_str(), Some("origin"), false, &mut nop()).unwrap();
        let has_topic = |fx: &Fixture| {
            list_refs(fx.path_str())
                .unwrap()
                .remotes
                .iter()
                .any(|r| r.full_name == "origin/topic")
        };
        assert!(has_topic(&work));
        g(&other, &["push", "origin", "--delete", "topic"]);
        fetch(work.path_str(), None, false, &mut nop()).unwrap();
        assert!(has_topic(&work));
        fetch(work.path_str(), None, true, &mut nop()).unwrap();
        assert!(!has_topic(&work));
    }

    fn remote_tags(origin: &TempDir) -> Vec<String> {
        run_git(origin.path().to_str().unwrap(), &["tag"], None)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn pushes_and_deletes_tags_on_the_remote() {
        let (work, origin, _other) = setup();
        let p = work.path_str();
        g(&work, &["tag", "v1"]);
        g(&work, &["tag", "-a", "v2", "-m", "two"]);
        g(&work, &["tag", "v3"]);
        assert!(remote_tags(&origin).is_empty());

        push_tag(p, "v1", None, &mut nop()).unwrap();
        assert_eq!(remote_tags(&origin), ["v1"]);

        push_all_tags(p, Some("origin"), &mut nop()).unwrap();
        assert_eq!(remote_tags(&origin), ["v1", "v2", "v3"]);

        delete_remote_tag(p, "v2", None, &mut nop()).unwrap();
        assert_eq!(remote_tags(&origin), ["v1", "v3"]);
        // The local tag is untouched.
        assert!(g(&work, &["tag"]).contains("v2"));
    }

    #[test]
    fn deletes_a_remote_branch() {
        let (work, origin, _other) = setup();
        let p = work.path_str();
        g(&work, &["push", "origin", "main:refs/heads/topic"]);
        crate::git::ops::delete_remote_branch(p, "origin", "topic").unwrap();
        let branches = run_git(origin.path().to_str().unwrap(), &["branch"], None).unwrap();
        assert!(!branches.contains("topic"), "{branches}");
    }

    #[test]
    fn a_raised_cancel_flag_stops_network_commands() {
        let (work, _origin, _other) = setup();
        let flag = Arc::new(AtomicBool::new(true));
        let err = with_cancel(Some(flag), || {
            fetch(work.path_str(), None, false, &mut nop())
        })
        .unwrap_err();
        assert!(matches!(err, AppError::Cancelled(_)), "{err:?}");
        // The scope is over: later commands are not affected.
        fetch(work.path_str(), None, false, &mut nop()).unwrap();
    }

    #[test]
    fn fetch_of_unknown_remote_fails() {
        let fx = Fixture::new();
        assert!(fetch(fx.path_str(), Some("nope"), false, &mut nop()).is_err());
    }

    #[test]
    fn pull_fast_forwards() {
        let (work, _origin, other) = setup();
        commit_and_push(&other, "o.txt", "x\n", "remote news");
        let out = pull_with(
            work.path_str(),
            Some(PullMode::FfOnly),
            false,
            false,
            &mut nop(),
        )
        .unwrap();
        assert_eq!(out, OpResult::OK);
        assert_eq!(head_summary(&work), "remote news");
        // Nothing new: still fine.
        pull_with(work.path_str(), None, false, false, &mut nop()).unwrap();
    }

    #[test]
    fn diverged_pull_without_configuration_needs_a_strategy() {
        let (work, _origin, other) = setup();
        commit_and_push(&other, "o.txt", "x\n", "remote news");
        work.commit("w.txt", "y\n", "local news");
        let err = pull_with(work.path_str(), None, false, false, &mut nop()).unwrap_err();
        assert!(matches!(err, AppError::PullNeedsStrategy(_)), "{err:?}");
        assert_eq!(err.kind(), "pullNeedsStrategy");
        // An explicit ff-only is a plain failure, the user already chose.
        let err = pull_with(
            work.path_str(),
            Some(PullMode::FfOnly),
            false,
            false,
            &mut nop(),
        )
        .unwrap_err();
        assert_eq!(err.kind(), "git");
    }

    #[test]
    fn pull_merge_creates_a_merge_commit() {
        let (work, _origin, other) = setup();
        commit_and_push(&other, "o.txt", "x\n", "remote news");
        work.commit("w.txt", "y\n", "local news");
        let out = pull_with(
            work.path_str(),
            Some(PullMode::Merge),
            false,
            false,
            &mut nop(),
        )
        .unwrap();
        assert_eq!(out, OpResult::OK);
        let parents = g(&work, &["log", "-1", "--format=%p"]);
        assert_eq!(parents.split_whitespace().count(), 2);
    }

    #[test]
    fn pull_rebase_replays_local_commits() {
        let (work, _origin, other) = setup();
        commit_and_push(&other, "o.txt", "x\n", "remote news");
        work.commit("w.txt", "y\n", "local news");
        let out = pull_with(
            work.path_str(),
            Some(PullMode::Rebase),
            false,
            false,
            &mut nop(),
        )
        .unwrap();
        assert_eq!(out, OpResult::OK);
        assert_eq!(head_summary(&work), "local news");
        assert_eq!(
            g(&work, &["log", "-1", "--format=%p"])
                .split_whitespace()
                .count(),
            1
        );
        let main = local(&work);
        assert_eq!((main.ahead, main.behind), (1, 0));
    }

    #[test]
    fn pull_with_conflicts_reports_them() {
        let (work, _origin, other) = setup();
        commit_and_push(&other, "a.txt", "remote\n", "remote edit");
        work.commit("a.txt", "local\n", "local edit");
        let out = pull_with(
            work.path_str(),
            Some(PullMode::Merge),
            false,
            false,
            &mut nop(),
        )
        .unwrap();
        assert_eq!(out, OpResult::CONFLICTS);
        assert_eq!(
            operation_kind(work.path_str()).unwrap(),
            OperationKind::Merge
        );
    }

    #[test]
    fn pull_rebase_with_conflicts_reports_them() {
        let (work, _origin, other) = setup();
        commit_and_push(&other, "a.txt", "remote\n", "remote edit");
        work.commit("a.txt", "local\n", "local edit");
        let out = pull_with(
            work.path_str(),
            Some(PullMode::Rebase),
            false,
            false,
            &mut nop(),
        )
        .unwrap();
        assert_eq!(out, OpResult::CONFLICTS);
        assert_eq!(
            operation_kind(work.path_str()).unwrap(),
            OperationKind::Rebase
        );
    }

    #[test]
    fn autostash_is_skipped_on_old_git_unless_rebasing() {
        let old = Some((2, 25, 1));
        let new = Some((2, 27, 0));
        assert!(!autostash_allowed(true, Some(PullMode::Merge), old));
        assert!(!autostash_allowed(true, Some(PullMode::FfOnly), old));
        assert!(!autostash_allowed(true, None, old));
        assert!(autostash_allowed(true, Some(PullMode::Rebase), old));
        assert!(autostash_allowed(true, Some(PullMode::Merge), new));
        assert!(autostash_allowed(true, None, None));
        assert!(!autostash_allowed(false, Some(PullMode::Rebase), new));
    }

    #[test]
    fn pull_without_autostash_refuses_a_dirty_worktree() {
        let (work, _origin, other) = setup();
        commit_and_push(&other, "a.txt", "remote\n", "remote edit");
        std::fs::write(
            std::path::Path::new(work.path_str()).join("a.txt"),
            "dirty\n",
        )
        .unwrap();
        let err = pull_with(
            work.path_str(),
            Some(PullMode::Merge),
            false,
            false,
            &mut nop(),
        )
        .unwrap_err();
        assert!(!matches!(err, AppError::Cancelled(_)));
    }

    #[test]
    fn autostash_pull_keeps_non_conflicting_changes() {
        for mode in [PullMode::FfOnly, PullMode::Merge, PullMode::Rebase] {
            let (work, _origin, other) = setup();
            commit_and_push(&other, "b.txt", "remote\n", "remote edit");
            std::fs::write(
                std::path::Path::new(work.path_str()).join("a.txt"),
                "dirty\n",
            )
            .unwrap();
            let out = pull_with(work.path_str(), Some(mode), false, true, &mut nop()).unwrap();
            assert_eq!(out, OpResult::OK, "{mode:?}");
            assert_eq!(head_summary(&work), "remote edit");
            assert_eq!(
                std::fs::read_to_string(std::path::Path::new(work.path_str()).join("a.txt"))
                    .unwrap(),
                "dirty\n"
            );
            assert!(g(&work, &["stash", "list"]).trim().is_empty());
        }
    }

    #[test]
    fn autostash_pull_reports_conflicts_from_reapplying_the_stash() {
        for mode in [PullMode::FfOnly, PullMode::Merge, PullMode::Rebase] {
            let (work, _origin, other) = setup();
            commit_and_push(&other, "a.txt", "remote\n", "remote edit");
            std::fs::write(
                std::path::Path::new(work.path_str()).join("a.txt"),
                "dirty\n",
            )
            .unwrap();
            let out = pull_with(work.path_str(), Some(mode), false, true, &mut nop()).unwrap();
            assert_eq!(out, OpResult::CONFLICTS, "{mode:?}");
            assert_eq!(
                operation_kind(work.path_str()).unwrap(),
                OperationKind::None
            );
            let content =
                std::fs::read_to_string(std::path::Path::new(work.path_str()).join("a.txt"))
                    .unwrap();
            assert!(content.contains("<<<<<<<"), "{mode:?}: {content}");
            assert!(!g(&work, &["stash", "list"]).trim().is_empty(), "{mode:?}");
        }
    }

    #[test]
    fn manages_remotes() {
        let fx = Fixture::new();
        assert!(list_remotes(fx.path_str()).unwrap().is_empty());
        add_remote(fx.path_str(), "origin", "https://example.invalid/a.git").unwrap();
        add_remote(fx.path_str(), "up", "https://example.invalid/b.git").unwrap();
        let list = list_remotes(fx.path_str()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "origin");
        assert_eq!(list[0].fetch_url, "https://example.invalid/a.git");
        assert_eq!(list[0].push_url, "https://example.invalid/a.git");

        set_remote_url(fx.path_str(), "up", "https://example.invalid/c.git").unwrap();
        rename_remote(fx.path_str(), "up", "upstream").unwrap();
        let list = list_remotes(fx.path_str()).unwrap();
        assert_eq!(list[1].name, "upstream");
        assert_eq!(list[1].fetch_url, "https://example.invalid/c.git");

        remove_remote(fx.path_str(), "origin").unwrap();
        assert_eq!(list_remotes(fx.path_str()).unwrap().len(), 1);
    }

    #[test]
    fn rejects_invalid_remote_input() {
        let fx = Fixture::new();
        assert!(add_remote(fx.path_str(), "", "https://x").is_err());
        assert!(add_remote(fx.path_str(), "bad name", "https://x").is_err());
        assert!(add_remote(fx.path_str(), "-x", "https://x").is_err());
        assert!(add_remote(fx.path_str(), "ok", "  ").is_err());
        add_remote(fx.path_str(), "ok", "https://x").unwrap();
        assert!(add_remote(fx.path_str(), "ok", "https://y").is_err());
        assert!(remove_remote(fx.path_str(), "missing").is_err());
        assert!(rename_remote(fx.path_str(), "ok", "bad name").is_err());
    }
}
