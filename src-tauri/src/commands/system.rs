//! Desktop integration: file explorer, terminal and git environment info.

use std::path::Path;
use std::process::Command;

use serde::Serialize;

use super::blocking;
use crate::error::{AppError, AppResult};
use crate::git::cli::{git_executable, run_git};

/// The git executable in use and its version.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GitVersion {
    pub path: String,
    pub version: String,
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

fn identity(repo: &str, scope: &str) -> Identity {
    Identity {
        name: config_value(repo, scope, "user.name"),
        email: config_value(repo, scope, "user.email"),
    }
}

#[tauri::command]
pub async fn git_version() -> AppResult<GitVersion> {
    blocking(|| {
        let path = git_executable()?.to_string_lossy().into_owned();
        let output = run_git(".", &["--version"], None)?;
        Ok(GitVersion {
            path,
            version: parse_version(&output),
        })
    })
    .await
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
    fn rejects_missing_directories() {
        assert!(require_dir("definitely/not/here").is_err());
        assert!(require_dir(".").is_ok());
    }

    #[test]
    fn has_terminal_candidates() {
        assert!(!terminal_candidates("/tmp").is_empty());
    }
}
