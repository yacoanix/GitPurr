//! Commands for submodules.

use super::blocking;
use crate::error::AppResult;
use crate::git::submodule::{self, SubmoduleInfo};

#[tauri::command]
pub async fn list_submodules(path: String) -> AppResult<Vec<SubmoduleInfo>> {
    blocking(move || submodule::list_submodules(&path)).await
}

#[tauri::command]
pub async fn init_update_submodule(path: String, submodule: String) -> AppResult<()> {
    blocking(move || submodule::init_update_submodule(&path, &submodule)).await
}

#[tauri::command]
pub async fn update_submodule(path: String, submodule: String) -> AppResult<()> {
    blocking(move || submodule::update_submodule(&path, &submodule)).await
}

/// Working directory of an initialized submodule, to open it in a new tab.
#[tauri::command]
pub async fn get_submodule_workdir(path: String, submodule: String) -> AppResult<String> {
    blocking(move || submodule::submodule_workdir(&path, &submodule)).await
}
