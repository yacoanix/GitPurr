//! Commands of the remote repository browser: local clones and the default clone folder.

use std::path::{Path, PathBuf};

use tauri::AppHandle;

use super::blocking;
use super::repo::recent_file;
use crate::error::{AppError, AppResult};
use crate::integrations::localrepos::{self, LocalClone};
use crate::recent;

/// Folder repositories are cloned into by default: `~/Projects`.
fn default_folder() -> AppResult<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| AppError::Other("the home folder is unknown".into()))?;
    Ok(home.join("Projects"))
}

#[tauri::command]
pub fn default_clone_folder() -> AppResult<String> {
    Ok(default_folder()?.to_string_lossy().into_owned())
}

/// Creates `path` (and its parents) when missing and returns it: clones need an existing parent.
#[tauri::command]
pub async fn ensure_directory(path: String) -> AppResult<String> {
    blocking(move || {
        let dir = Path::new(path.trim());
        if path.trim().is_empty() {
            return Err(AppError::Other("the folder is empty".into()));
        }
        std::fs::create_dir_all(dir)?;
        Ok(dir.to_string_lossy().into_owned())
    })
    .await
}

/// Local repositories (recents and those inside `folder`) with the hosting repositories their
/// remotes point to.
#[tauri::command]
pub async fn list_local_clones(
    app: AppHandle,
    folder: Option<String>,
) -> AppResult<Vec<LocalClone>> {
    blocking(move || {
        let known: Vec<String> = recent_file(&app)
            .map(|file| recent::load(&file).into_iter().map(|r| r.path).collect())
            .unwrap_or_default();
        let folder = folder.filter(|f| !f.trim().is_empty()).map(PathBuf::from);
        Ok(localrepos::scan(&known, folder.as_deref()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_directory_creates_nested_folders() {
        let tmp = tempfile::TempDir::new().unwrap();
        let target = tmp.path().join("a").join("b");
        let made =
            tauri::async_runtime::block_on(ensure_directory(target.to_string_lossy().into_owned()))
                .unwrap();
        assert!(Path::new(&made).is_dir());
        assert!(tauri::async_runtime::block_on(ensure_directory("  ".into())).is_err());
    }
}
