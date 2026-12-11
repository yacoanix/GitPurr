//! Diagnostics for bug reports: the report text, the log folder and frontend error forwarding.

use super::blocking;
use crate::diag::{self, Environment, UiState};
use crate::error::{AppError, AppResult};
use crate::git::cli::{git_executable, run_git};
use crate::install;

/// Gathers the machine and install facts (spawns `git --version`, so call off the UI thread).
pub fn collect_environment() -> Environment {
    let git_path = git_executable().ok();
    let git_version = git_path.as_ref().and_then(|_| {
        run_git(".", &["--version"], None).ok().map(|out| {
            let line = out.trim();
            line.strip_prefix("git version ")
                .unwrap_or(line)
                .trim()
                .to_string()
        })
    });
    let install_dir = install::current_dir();
    let install_mode = install_dir.as_deref().map(install_mode_label);
    Environment {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: diag::os_version(),
        arch: std::env::consts::ARCH.to_string(),
        git_version,
        git_path: git_path.map(|p| p.to_string_lossy().into_owned()),
        install_dir: install_dir.map(|d| d.to_string_lossy().into_owned()),
        install_mode,
    }
}

#[cfg(windows)]
fn install_mode_label(dir: &std::path::Path) -> String {
    let local = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    let mode = install::detect_mode(dir, &install::read_entries(), local.as_deref());
    match mode {
        install::InstallMode::CurrentUser => "per-user".to_string(),
        install::InstallMode::AllUsers => "per-machine".to_string(),
    }
}

#[cfg(not(windows))]
fn install_mode_label(_dir: &std::path::Path) -> String {
    "n/a".to_string()
}

/// Writes the startup entry of the log: version, OS, git and install details.
pub fn log_startup() {
    std::thread::spawn(|| diag::info(&collect_environment().startup_line()));
}

/// Number of log lines included in the report.
const REPORT_LOG_LINES: usize = 100;

#[tauri::command]
pub async fn diagnostics_report(
    locale: String,
    theme: String,
    open_tabs: usize,
) -> AppResult<String> {
    blocking(move || {
        let ui = UiState {
            locale,
            theme,
            open_tabs,
        };
        let lines = diag::tail_lines(REPORT_LOG_LINES);
        Ok(diag::build_report(&collect_environment(), &ui, &lines))
    })
    .await
}

#[tauri::command]
pub fn open_log_folder(app: tauri::AppHandle) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let dir =
        diag::log_dir().ok_or_else(|| AppError::Other("the log folder is not ready".into()))?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::Other(e.to_string()))
}

/// Records an uncaught error of the web view (`window.onerror`, unhandled rejections).
#[tauri::command]
pub fn log_frontend_error(source: String, message: String) {
    diag::frontend_error(&source, &message);
}
