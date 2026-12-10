//! Commands for opening repositories and reading their refs.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use crate::error::{AppError, AppResult};
use crate::git::refs::{self, RefsInfo};
use crate::git::repo::{self, RepoInfo};
use crate::recent::{self, RecentRepo};

pub(super) fn recent_file(app: &AppHandle) -> AppResult<PathBuf> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(dir.join(recent::FILE_NAME))
}

#[tauri::command]
pub fn open_repository(app: AppHandle, path: String) -> AppResult<RepoInfo> {
    let info = repo::open_repo(&path)?;
    // Recording recents must never make opening fail.
    if let Ok(file) = recent_file(&app) {
        let mut list = recent::load(&file);
        recent::add(
            &mut list,
            RecentRepo {
                path: info.path.clone(),
                name: info.name.clone(),
                last_opened: recent::now_secs(),
            },
        );
        let _ = recent::save(&file, &list);
    }
    Ok(info)
}

#[tauri::command]
pub fn get_recent_repos(app: AppHandle) -> AppResult<Vec<RecentRepo>> {
    let file = recent_file(&app)?;
    let mut list = recent::load(&file);
    let before = list.len();
    list.retain(|r| Path::new(&r.path).is_dir());
    if list.len() != before {
        let _ = recent::save(&file, &list);
    }
    Ok(list)
}

#[tauri::command]
pub fn remove_recent_repo(app: AppHandle, path: String) -> AppResult<()> {
    let file = recent_file(&app)?;
    let mut list = recent::load(&file);
    recent::remove(&mut list, &path);
    recent::save(&file, &list)
}

#[tauri::command]
pub fn list_refs(path: String) -> AppResult<RefsInfo> {
    refs::list_refs(&path)
}
