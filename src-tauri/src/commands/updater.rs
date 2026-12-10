//! Updates of installs the current user cannot write to (Windows, installed by an admin).
//!
//! The updater plugin starts the NSIS installer with `ShellExecuteW("open", ...)`, so the
//! installer runs without elevation and cannot replace files in an admin-owned folder. For
//! that case we download the package ourselves and start the installer with the `runas` verb.

use std::path::Path;

use serde::Serialize;
use tauri::ipc::Channel;

use crate::error::{AppError, AppResult};

/// Download progress reported while an elevated update is fetched.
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
pub fn update_needs_elevation() -> bool {
    #[cfg(windows)]
    {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| !dir_is_writable(dir)))
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Downloads the pending update and runs its installer elevated (UAC prompt), then exits.
#[tauri::command]
pub async fn install_update_elevated(
    app: tauri::AppHandle,
    on_progress: Channel<DownloadProgress>,
) -> AppResult<()> {
    #[cfg(windows)]
    {
        windows::install_elevated(app, on_progress).await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, on_progress);
        Err(AppError::Other(
            "Elevated updates are only supported on Windows".to_string(),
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

    /// Same arguments the updater plugin uses in `passive` mode: passive UI, update mode,
    /// restart the app when done.
    const INSTALLER_ARGS: &str = "/P /UPDATE /R /ARGS";

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub async fn install_elevated(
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

        let file = wide(installer.as_os_str());
        let params = wide(std::ffi::OsStr::new(INSTALLER_ARGS));
        // SAFETY: all pointers are NUL-terminated UTF-16 buffers that outlive the call.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                wide(std::ffi::OsStr::new("runas")).as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                SW_SHOW,
            )
        };
        if result as isize <= 32 {
            return Err(AppError::Other(
                "The administrator permission request was cancelled or failed".to_string(),
            ));
        }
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
        assert!(!update_needs_elevation());
    }
}
