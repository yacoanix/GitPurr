//! Windows updates and duplicate-install handling.
//!
//! The updater plugin starts the NSIS installer without telling it where the running copy
//! lives, so it can install somewhere else (a second copy). On Windows we therefore download
//! the package ourselves and start the installer with the install folder and mode of the
//! running copy (see `crate::install`), elevated with `runas` when the folder is not writable.

use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;

use serde::Serialize;
use tauri::ipc::Channel;

use crate::error::{AppError, AppResult};
use crate::install::{self, InstallMode};

/// Download progress reported while an update is fetched.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

/// True when files can be created inside `dir` (probed with a short-lived temp file).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".gitpurr-write-test-{}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Whether installing an update needs administrator rights: Windows only, when the folder
/// holding the running executable is not writable by the current user.
#[tauri::command]
pub async fn update_needs_elevation() -> bool {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(|| {
            install::current_dir()
                .map(|dir| !dir_is_writable(&dir))
                .unwrap_or(false)
        })
        .await
        .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Whether the backend installs updates itself (Windows) instead of the updater plugin.
#[tauri::command]
pub fn update_uses_backend() -> bool {
    cfg!(windows)
}

/// Another GitPurr install found next to the running one.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherInstall {
    pub path: String,
    pub version: Option<String>,
    pub mode: InstallMode,
}

/// Other GitPurr installs registered on this machine (Windows only; empty elsewhere).
#[tauri::command]
pub async fn find_other_installs() -> Vec<OtherInstall> {
    tauri::async_runtime::spawn_blocking(|| {
        let Some(dir) = install::current_dir() else {
            return Vec::new();
        };
        let entries = install::read_entries();
        install::other_installs(&dir, &entries)
            .into_iter()
            .map(|e| OtherInstall {
                path: e.location.display().to_string(),
                version: e.version.clone(),
                mode: e.mode,
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

/// Runs the uninstaller of the other install at `path` silently (UAC prompt for per-machine).
#[tauri::command]
pub fn uninstall_other_install(path: String) -> AppResult<()> {
    #[cfg(windows)]
    {
        windows::uninstall_other(&path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err(AppError::Other(
            "Uninstalling is only supported on Windows".to_string(),
        ))
    }
}

/// Downloads the pending update and runs its installer over the running install, elevated
/// (UAC prompt) when its folder is not writable, then exits.
#[tauri::command]
pub async fn install_update(
    app: tauri::AppHandle,
    on_progress: Channel<DownloadProgress>,
) -> AppResult<()> {
    #[cfg(windows)]
    {
        windows::install_update(app, on_progress).await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, on_progress);
        Err(AppError::Other(
            "Updates are installed by the updater plugin on this platform".to_string(),
        ))
    }
}

#[cfg(windows)]
mod windows {
    use std::os::windows::ffi::OsStrExt;

    use tauri_plugin_updater::UpdaterExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;

    use super::*;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// `ShellExecuteW` with `verb`; `runas` shows the UAC prompt.
    fn shell_execute(verb: &str, file: &std::ffi::OsStr, params: &str) -> AppResult<()> {
        let file = wide(file);
        let params = wide(std::ffi::OsStr::new(params));
        let verb = wide(std::ffi::OsStr::new(verb));
        // SAFETY: all pointers are NUL-terminated UTF-16 buffers that outlive the call.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                SW_SHOW,
            )
        };
        if result as isize <= 32 {
            return Err(AppError::Other(
                "The program could not be started (the administrator permission request may have been cancelled)"
                    .to_string(),
            ));
        }
        Ok(())
    }

    pub fn uninstall_other(path: &str) -> AppResult<()> {
        let dir = install::current_dir().unwrap_or_default();
        let entries = install::read_entries();
        let target = Path::new(path);
        let entry = install::other_installs(&dir, &entries)
            .into_iter()
            .find(|e| install::same_dir(&e.location, target))
            .ok_or_else(|| AppError::Other("That install no longer exists".to_string()))?;
        let uninstaller = entry
            .uninstall_string
            .as_deref()
            .map(|u| PathBuf::from(install::strip_quotes(u)))
            .ok_or_else(|| AppError::Other("The install has no uninstaller".to_string()))?;
        let verb = match entry.mode {
            InstallMode::AllUsers => "runas",
            InstallMode::CurrentUser => "open",
        };
        shell_execute(verb, uninstaller.as_os_str(), "/S")
    }

    pub async fn install_update(
        app: tauri::AppHandle,
        on_progress: Channel<DownloadProgress>,
    ) -> AppResult<()> {
        let other = |e: tauri_plugin_updater::Error| AppError::Other(e.to_string());
        let update = app
            .updater()
            .map_err(other)?
            .check()
            .await
            .map_err(other)?
            .ok_or_else(|| AppError::Other("No update available".to_string()))?;

        let mut downloaded: u64 = 0;
        // `download` verifies the minisign signature before returning the bytes.
        let bytes = update
            .download(
                |chunk, total| {
                    downloaded += chunk as u64;
                    let _ = on_progress.send(DownloadProgress { downloaded, total });
                },
                || {},
            )
            .await
            .map_err(other)?;

        // The v2 NSIS updater artifact is the setup executable itself.
        if !bytes.starts_with(b"MZ") {
            return Err(AppError::Other(
                "Unexpected update package format".to_string(),
            ));
        }
        let dir = std::env::temp_dir().join(format!("gitpurr-update-{}", update.version));
        std::fs::create_dir_all(&dir)?;
        let installer = dir.join("GitPurr-setup.exe");
        std::fs::write(&installer, &bytes)?;

        // Update the running copy in place, registered the way it already is.
        let app_dir = install::current_dir()
            .ok_or_else(|| AppError::Other("Cannot locate the running install".to_string()))?;
        let mode = install::detect_mode(
            &app_dir,
            &install::read_entries(),
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .as_deref(),
        );
        let elevated = !dir_is_writable(&app_dir);
        let params = install::installer_args(&app_dir, mode, elevated).join(" ");
        shell_execute(
            if elevated { "runas" } else { "open" },
            installer.as_os_str(),
            &params,
        )?;
        // The installer replaces our files: leave so they are not locked.
        app.exit(0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writable_dir_is_detected_and_probe_is_cleaned_up() {
        let dir = tempfile::tempdir().unwrap();
        assert!(dir_is_writable(dir.path()));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn missing_dir_is_not_writable() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!dir_is_writable(&dir.path().join("missing")));
    }

    #[cfg(not(windows))]
    #[test]
    fn updates_are_never_elevated_off_windows() {
        assert!(!tauri::async_runtime::block_on(update_needs_elevation()));
        assert!(tauri::async_runtime::block_on(find_other_installs()).is_empty());
    }
}
