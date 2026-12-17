//! Desktop integration: file explorer, terminal and git environment info.

use std::path::Path;
use std::process::Command;

use serde::Serialize;

use super::blocking;
use crate::error::{AppError, AppResult};
use crate::git::cli::{git_executable, read_lines, run_git};
use crate::git::locate;

/// The git executable in use and its version.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitVersion {
    pub path: String,
    pub version: String,
    /// The path the user configured, when one is set (it may not be the one in use).
    pub custom_path: Option<String>,
    pub meets_minimum: bool,
    pub min_version: String,
}

/// A `user.name` / `user.email` pair; missing values are `None`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct Identity {
    pub name: Option<String>,
    pub email: Option<String>,
}

/// Configured identities: global, and the repository's own when a repo is given.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GitIdentity {
    pub global: Identity,
    pub local: Option<Identity>,
}

/// Extracts the version from `git version 2.45.1.windows.1`.
fn parse_version(output: &str) -> String {
    let line = output.trim();
    line.strip_prefix("git version ")
        .unwrap_or(line)
        .trim()
        .to_string()
}

fn config_value(repo: &str, scope: &str, key: &str) -> Option<String> {
    let args = ["config", scope, "--get", key];
    run_git(repo, &args, None)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub(crate) fn identity(repo: &str, scope: &str) -> Identity {
    Identity {
        name: config_value(repo, scope, "user.name"),
        email: config_value(repo, scope, "user.email"),
    }
}

#[tauri::command]
pub async fn git_version() -> AppResult<GitVersion> {
    blocking(git_version_info).await
}

fn git_version_info() -> AppResult<GitVersion> {
    let path = git_executable()?.to_string_lossy().into_owned();
    let output = run_git(".", &["--version"], None)?;
    Ok(GitVersion {
        path,
        meets_minimum: locate::meets_minimum(&output),
        version: parse_version(&output),
        custom_path: locate::custom_path().map(|p| p.to_string_lossy().into_owned()),
        min_version: locate::min_version_string(),
    })
}

/// Sets (`Some`) or clears (`None`) the custom git executable and returns what is now in use.
#[tauri::command]
pub async fn set_git_path(path: Option<String>) -> AppResult<GitVersion> {
    blocking(move || {
        locate::set_custom(path.as_deref())?;
        git_version_info()
    })
    .await
}

/// Result of the startup check of the git installation.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitCheck {
    /// A git executable was found.
    pub available: bool,
    pub version: Option<String>,
    pub path: Option<String>,
    /// False when git is older than the supported minimum.
    pub meets_minimum: bool,
    pub min_version: String,
    /// Global identity; `None` values mean commits would fail.
    pub identity: Identity,
}

impl GitCheck {
    fn missing() -> Self {
        GitCheck {
            available: false,
            version: None,
            path: None,
            meets_minimum: true,
            min_version: locate::min_version_string(),
            identity: Identity::default(),
        }
    }
}

/// Never fails: a missing git is reported as `available: false`.
fn check_git() -> GitCheck {
    if git_executable().is_err() {
        return GitCheck::missing();
    }
    let Ok(output) = run_git(".", &["--version"], None) else {
        return GitCheck::missing();
    };
    GitCheck {
        available: true,
        path: git_executable()
            .ok()
            .map(|p| p.to_string_lossy().into_owned()),
        meets_minimum: locate::meets_minimum(&output),
        min_version: locate::min_version_string(),
        version: Some(parse_version(&output)),
        identity: identity(".", "--global"),
    }
}

#[tauri::command]
pub async fn git_check() -> AppResult<GitCheck> {
    blocking(|| Ok(check_git())).await
}

/// Looks for git again (registry `PATH`, known locations, custom path) without a restart.
#[tauri::command]
pub async fn git_recheck() -> AppResult<GitCheck> {
    blocking(|| {
        locate::refresh();
        Ok(check_git())
    })
    .await
}

/// How the app can install git on this machine.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlan {
    /// `winget`, `pkexec` or `manual`.
    pub method: &'static str,
    /// The exact command to run by hand (Linux), when known.
    pub command: Option<String>,
}

fn install_plan() -> InstallPlan {
    if cfg!(windows) {
        let method = if locate::on_path("winget") {
            "winget"
        } else {
            "manual"
        };
        return InstallPlan {
            method,
            command: None,
        };
    }
    match locate::linux_install_command(locate::on_path) {
        Some(args) => {
            let mut full = vec!["sudo".to_string()];
            full.extend(args);
            InstallPlan {
                method: if locate::on_path("pkexec") {
                    "pkexec"
                } else {
                    "manual"
                },
                command: Some(full.join(" ")),
            }
        }
        None => InstallPlan {
            method: "manual",
            command: None,
        },
    }
}

#[tauri::command]
pub async fn git_install_plan() -> AppResult<InstallPlan> {
    blocking(|| Ok(install_plan())).await
}

const INSTALL_EVENT: &str = "git-install://progress";

/// Program and arguments that install git on this machine, if it can be done automatically.
fn install_invocation() -> Option<Vec<String>> {
    let strs = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if cfg!(windows) {
        if !locate::on_path("winget") {
            return None;
        }
        return Some(strs(&[
            "winget",
            "install",
            "--id",
            "Git.Git",
            "-e",
            "--source",
            "winget",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--silent",
        ]));
    }
    if !locate::on_path("pkexec") {
        return None;
    }
    let mut args = vec!["pkexec".to_string()];
    args.extend(locate::linux_install_command(locate::on_path)?);
    Some(args)
}

/// Installs git with winget (Windows) or the system package manager through pkexec (Linux),
/// streaming output lines as `git-install://progress` events, then re-resolves git.
#[tauri::command]
pub async fn git_install(app: tauri::AppHandle) -> AppResult<GitCheck> {
    use tauri::Emitter;
    blocking(move || {
        let args = install_invocation().ok_or_else(|| {
            AppError::Other("no automatic installer is available on this system".into())
        })?;
        let mut cmd = Command::new(&args[0]);
        cmd.args(&args[1..])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn()?;
        let stderr_lines = child.stderr.take().map(|err| {
            std::thread::spawn(move || {
                let mut lines = Vec::new();
                read_lines(err, |l| {
                    lines.push(l);
                    true
                });
                lines
            })
        });
        if let Some(out) = child.stdout.take() {
            read_lines(out, |line| {
                let line = line.trim();
                // winget redraws spinners and bars; skip lines without any text.
                if line.chars().any(|c| c.is_alphanumeric()) {
                    let _ = app.emit(INSTALL_EVENT, line.to_string());
                }
                true
            });
        }
        let status = child.wait()?;
        let errors = stderr_lines.and_then(|h| h.join().ok()).unwrap_or_default();
        // Success is judged by finding git: winget exits non-zero when it is already installed.
        locate::refresh();
        let check = check_git();
        if check.available {
            return Ok(check);
        }
        let detail = errors.join("\n");
        Err(AppError::Other(if detail.trim().is_empty() {
            format!("the installer exited with {status}")
        } else {
            detail
        }))
    })
    .await
}

/// Sets `user.name` and `user.email` in the given git config scope.
fn write_identity(repo: &str, scope: &str, name: &str, email: &str) -> AppResult<()> {
    let (name, email) = (name.trim(), email.trim());
    if name.is_empty() || email.is_empty() || !email.contains('@') {
        return Err(AppError::Other(
            "name and a valid email are required".into(),
        ));
    }
    run_git(repo, &["config", scope, "user.name", name], None)?;
    run_git(repo, &["config", scope, "user.email", email], None)?;
    Ok(())
}

/// Saves the identity in the user's global git configuration.
#[tauri::command]
pub async fn set_git_identity(name: String, email: String) -> AppResult<()> {
    blocking(move || write_identity(".", "--global", &name, &email)).await
}

/// Saves the identity in the given repository's local git configuration.
#[tauri::command]
pub async fn set_repo_identity(path: String, name: String, email: String) -> AppResult<()> {
    blocking(move || write_identity(&path, "--local", &name, &email)).await
}

/// Removes the repository's local identity so the global one applies again.
fn unset_local_identity(repo: &str) -> AppResult<()> {
    // Only unset keys that exist: `git config --unset` fails (exit 5) on a missing key.
    let current = identity(repo, "--local");
    if current.name.is_some() {
        run_git(repo, &["config", "--local", "--unset", "user.name"], None)?;
    }
    if current.email.is_some() {
        run_git(repo, &["config", "--local", "--unset", "user.email"], None)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn clear_repo_identity(path: String) -> AppResult<()> {
    blocking(move || unset_local_identity(&path)).await
}

#[tauri::command]
pub async fn git_identity(path: Option<String>) -> AppResult<GitIdentity> {
    blocking(move || {
        let base = path.as_deref().unwrap_or(".");
        Ok(GitIdentity {
            global: identity(base, "--global"),
            local: path.as_deref().map(|p| identity(p, "--local")),
        })
    })
    .await
}

fn require_dir(path: &str) -> AppResult<()> {
    if Path::new(path).is_dir() {
        Ok(())
    } else {
        Err(AppError::Other(format!("not a directory: {path}")))
    }
}

/// Opens the system file explorer with `path` selected (or opened when it is a folder).
#[tauri::command]
pub fn reveal_in_explorer(path: String) -> AppResult<()> {
    require_dir(&path)?;
    tauri_plugin_opener::reveal_item_in_dir(&path).map_err(|e| AppError::Other(e.to_string()))
}

/// Program and arguments to try, in order, to open a terminal in a directory.
fn terminal_candidates(path: &str) -> Vec<(&'static str, Vec<String>)> {
    let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    if cfg!(windows) {
        vec![
            ("wt", vec!["-d".to_string(), path.to_string()]),
            // The working directory is set on the process, so no path quoting is needed.
            ("cmd", args(&["/c", "start", "", "cmd", "/k"])),
        ]
    } else {
        vec![
            ("x-terminal-emulator", vec![]),
            (
                "gnome-terminal",
                vec![format!("--working-directory={path}")],
            ),
            ("konsole", vec!["--workdir".to_string(), path.to_string()]),
            (
                "xfce4-terminal",
                vec![format!("--working-directory={path}")],
            ),
            ("xterm", vec![]),
        ]
    }
}

/// Opens the platform terminal in `path`.
#[tauri::command]
pub fn open_in_terminal(path: String) -> AppResult<()> {
    require_dir(&path)?;
    for (program, args) in terminal_candidates(&path) {
        let mut cmd = Command::new(program);
        cmd.args(&args).current_dir(&path);
        if cmd.spawn().is_ok() {
            return Ok(());
        }
    }
    Err(AppError::Other("no terminal emulator found".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_git_version_output() {
        assert_eq!(
            parse_version("git version 2.45.1.windows.1\n"),
            "2.45.1.windows.1"
        );
        assert_eq!(parse_version("weird"), "weird");
    }

    #[test]
    fn reports_the_installed_git() {
        let info = tauri::async_runtime::block_on(git_version()).unwrap();
        assert!(!info.version.is_empty());
        assert!(!info.path.is_empty());
    }

    #[test]
    fn reads_the_local_identity() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().to_str().unwrap();
        run_git(repo, &["init", "-q"], None).unwrap();
        run_git(repo, &["config", "user.name", "Tester"], None).unwrap();
        let got = tauri::async_runtime::block_on(git_identity(Some(repo.to_string()))).unwrap();
        let local = got.local.unwrap();
        assert_eq!(local.name.as_deref(), Some("Tester"));
        assert_eq!(local.email, None);
    }

    #[test]
    fn check_reports_the_installed_git() {
        let check = check_git();
        assert!(check.available);
        assert!(check.version.is_some_and(|v| !v.is_empty()));
    }

    #[test]
    fn writes_and_validates_the_identity() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().to_str().unwrap();
        run_git(repo, &["init", "-q"], None).unwrap();
        assert!(write_identity(repo, "--local", "", "a@b.c").is_err());
        assert!(write_identity(repo, "--local", "Ann", "nope").is_err());
        write_identity(repo, "--local", " Ann ", "ann@example.com").unwrap();
        let local = identity(repo, "--local");
        assert_eq!(local.name.as_deref(), Some("Ann"));
        assert_eq!(local.email.as_deref(), Some("ann@example.com"));
    }

    #[test]
    fn sets_then_clears_the_local_identity() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().to_str().unwrap();
        run_git(repo, &["init", "-q"], None).unwrap();
        tauri::async_runtime::block_on(set_repo_identity(
            repo.to_string(),
            "Ann".into(),
            "ann@example.com".into(),
        ))
        .unwrap();
        assert_eq!(identity(repo, "--local").name.as_deref(), Some("Ann"));
        tauri::async_runtime::block_on(clear_repo_identity(repo.to_string())).unwrap();
        assert_eq!(identity(repo, "--local"), Identity::default());
    }

    #[test]
    fn clearing_an_unset_local_identity_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().to_str().unwrap();
        run_git(repo, &["init", "-q"], None).unwrap();
        tauri::async_runtime::block_on(clear_repo_identity(repo.to_string())).unwrap();
        // Only one of the two keys set.
        run_git(repo, &["config", "user.name", "Solo"], None).unwrap();
        tauri::async_runtime::block_on(clear_repo_identity(repo.to_string())).unwrap();
        assert_eq!(identity(repo, "--local"), Identity::default());
    }

    #[test]
    fn missing_identity_values_are_none() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().to_str().unwrap();
        run_git(repo, &["init", "-q"], None).unwrap();
        assert_eq!(identity(repo, "--local"), Identity::default());
    }

    #[test]
    fn missing_git_is_reported_not_raised() {
        let check = GitCheck::missing();
        assert!(!check.available);
        assert!(check.version.is_none());
        assert_eq!(check.identity, Identity::default());
    }

    #[test]
    fn rejects_missing_directories() {
        assert!(require_dir("definitely/not/here").is_err());
        assert!(require_dir(".").is_ok());
    }

    #[test]
    fn has_terminal_candidates() {
        assert!(!terminal_candidates("/tmp").is_empty());
    }
}
