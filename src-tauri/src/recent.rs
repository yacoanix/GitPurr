//! Recently opened repositories, persisted as JSON in the app config directory.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::AppResult;

pub const MAX_RECENT: usize = 20;
pub const FILE_NAME: &str = "recent-repos.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecentRepo {
    pub path: String,
    pub name: String,
    /// Unix timestamp in seconds.
    pub last_opened: u64,
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Inserts `entry` at the front, dropping any previous entry with the same path, and trims the list.
pub fn add(list: &mut Vec<RecentRepo>, entry: RecentRepo) {
    list.retain(|r| r.path != entry.path);
    list.insert(0, entry);
    list.truncate(MAX_RECENT);
}

pub fn remove(list: &mut Vec<RecentRepo>, path: &str) {
    list.retain(|r| r.path != path);
}

/// Loads the list; a missing or corrupt file yields an empty list.
pub fn load(file: &Path) -> Vec<RecentRepo> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(file: &Path, list: &[RecentRepo]) -> AppResult<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(list)
        .map_err(|e| crate::error::AppError::Other(e.to_string()))?;
    std::fs::write(file, json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, t: u64) -> RecentRepo {
        RecentRepo {
            path: path.into(),
            name: path.into(),
            last_opened: t,
        }
    }

    #[test]
    fn add_puts_newest_first_and_dedupes() {
        let mut list = vec![];
        add(&mut list, entry("a", 1));
        add(&mut list, entry("b", 2));
        add(&mut list, entry("a", 3));
        let paths: Vec<_> = list.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, vec!["a", "b"]);
        assert_eq!(list[0].last_opened, 3);
    }

    #[test]
    fn add_trims_to_max() {
        let mut list = vec![];
        for i in 0..(MAX_RECENT + 5) {
            add(&mut list, entry(&format!("p{i}"), i as u64));
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0].path, format!("p{}", MAX_RECENT + 4));
    }

    #[test]
    fn remove_drops_matching_path() {
        let mut list = vec![entry("a", 1), entry("b", 2)];
        remove(&mut list, "a");
        assert_eq!(list, vec![entry("b", 2)]);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nested").join(FILE_NAME);
        assert!(load(&file).is_empty());
        let list = vec![entry("a", 1), entry("b", 2)];
        save(&file, &list).unwrap();
        assert_eq!(load(&file), list);
    }

    #[test]
    fn corrupt_file_loads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE_NAME);
        std::fs::write(&file, "not json").unwrap();
        assert!(load(&file).is_empty());
    }
}
