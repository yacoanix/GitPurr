use serde::Serialize;

/// Basic application metadata shown in the UI.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

fn build_info() -> AppInfo {
    AppInfo {
        name: "GitPurr".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    build_info()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_reports_name_and_package_version() {
        let info = app_info();
        assert_eq!(info.name, "GitPurr");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    }
}
