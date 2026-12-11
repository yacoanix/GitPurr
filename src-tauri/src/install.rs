//! Where the running copy of GitPurr is installed and how (Windows NSIS installs).
//!
//! The NSIS installer is built with `installMode: "both"`: unless told otherwise it asks (or
//! defaults) for a per-user or per-machine install in a default folder. An update must land
//! over the running copy instead, so this module works out the folder and the mode of the
//! running install and builds the installer arguments from them. The decision logic is pure
//! (and testable anywhere); only reading the Uninstall registry keys is Windows-specific.

#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

use serde::Serialize;

/// How an install is registered: under HKCU (per user) or HKLM (per machine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallMode {
    CurrentUser,
    AllUsers,
}

impl InstallMode {
    /// The MultiUser flag of the NSIS template (`MULTIUSER_INSTALLMODE_COMMANDLINE`).
    pub fn flag(self) -> &'static str {
        match self {
            InstallMode::CurrentUser => "/CURRENTUSER",
            InstallMode::AllUsers => "/ALLUSERS",
        }
    }
}

/// One GitPurr entry of the Windows Uninstall registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallEntry {
    pub mode: InstallMode,
    /// Install folder (`InstallLocation`, surrounding quotes removed).
    pub location: PathBuf,
    pub version: Option<String>,
    /// Raw `UninstallString` (usually the quoted path of `uninstall.exe`).
    pub uninstall_string: Option<String>,
}

/// Arguments of the NSIS setup that update the install in `dir` in place.
///
/// - `/P /UPDATE /R`: passive UI, update mode, restart the app when done (what the updater
///   plugin's `passive` mode uses).
/// - `/CURRENTUSER` or `/ALLUSERS`: keeps the install registered where it already was. Without
///   it the `both` template picks the mode itself and can create a second install. A per-user
///   install in a folder the user cannot write to is still updated with `/CURRENTUSER` (and
///   `elevated`), so the HKCU entry and the folder stay the ones the shortcuts use.
/// - `/ELEVATED`: the setup was started with `runas`; stops the installer hook from asking
///   for elevation again if the folder is still not writable.
/// - `/ARGS`: arguments for the app on restart (none). Everything before it is read by the
///   installer, so the mode flags go before it.
/// - `/D=<dir>`: NSIS rules: must be the last argument, never quoted, even with spaces. NSIS
///   removes it from the command line, so it does not reach the app through `/ARGS`.
pub fn installer_args(dir: &Path, mode: InstallMode, elevated: bool) -> Vec<String> {
    let mut args = vec!["/P", "/UPDATE", mode.flag()];
    if elevated {
        args.push("/ELEVATED");
    }
    args.extend(["/R", "/ARGS"]);
    let mut args: Vec<String> = args.into_iter().map(String::from).collect();
    args.push(format!(
        "/D={}",
        dir.display().to_string().trim_end_matches(['\\', '/'])
    ));
    args
}

/// Removes the quotes the NSIS template writes around registry paths.
pub fn strip_quotes(s: &str) -> &str {
    s.trim().trim_matches('"')
}

/// Normal form of a folder for comparisons: backslashes, no trailing separator, lowercase
/// (Windows paths are case-insensitive).
fn normalized(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Whether two folders are the same one.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    normalized(a) == normalized(b)
}

/// Mode of the install in `dir`: the registry entry whose location matches (HKCU first), else
/// per-user when the folder is under `%LOCALAPPDATA%`, else per-machine.
pub fn detect_mode(
    dir: &Path,
    entries: &[InstallEntry],
    local_app_data: Option<&Path>,
) -> InstallMode {
    for mode in [InstallMode::CurrentUser, InstallMode::AllUsers] {
        if entries
            .iter()
            .any(|e| e.mode == mode && same_dir(&e.location, dir))
        {
            return mode;
        }
    }
    let under_local = local_app_data.is_some_and(|base| {
        let (base, dir) = (normalized(base), normalized(dir));
        !base.is_empty() && dir.starts_with(&format!("{base}\\"))
    });
    if under_local {
        InstallMode::CurrentUser
    } else {
        InstallMode::AllUsers
    }
}

/// Entries that are not the install in `dir` (other copies of GitPurr on this machine).
pub fn other_installs<'a>(dir: &Path, entries: &'a [InstallEntry]) -> Vec<&'a InstallEntry> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for entry in entries {
        let key = normalized(&entry.location);
        if key.is_empty() || same_dir(&entry.location, dir) || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(entry);
    }
    out
}

/// Folder of the running executable.
pub fn current_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

/// All GitPurr Uninstall entries (HKCU, HKLM and its 32-bit view). Empty off Windows.
pub fn read_entries() -> Vec<InstallEntry> {
    #[cfg(windows)]
    {
        windows::read_entries()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
mod windows {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};

    use super::*;

    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GitPurr";
    const KEY_WOW: &str =
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\GitPurr";

    fn read(root: winreg::HKEY, path: &str, mode: InstallMode) -> Option<InstallEntry> {
        let key = RegKey::predef(root)
            .open_subkey_with_flags(path, KEY_READ)
            .ok()?;
        let uninstall_string: Option<String> = key.get_value("UninstallString").ok();
        let location: Option<String> = key.get_value("InstallLocation").ok();
        // Older entries may lack InstallLocation: the uninstaller sits in the install folder.
        let location = location
            .map(|l| PathBuf::from(strip_quotes(&l)))
            .filter(|l| !l.as_os_str().is_empty())
            .or_else(|| {
                uninstall_string
                    .as_deref()
                    .and_then(|u| Path::new(strip_quotes(u)).parent().map(Path::to_path_buf))
            })?;
        Some(InstallEntry {
            mode,
            location,
            version: key.get_value("DisplayVersion").ok(),
            uninstall_string,
        })
    }

    pub fn read_entries() -> Vec<InstallEntry> {
        [
            (HKEY_CURRENT_USER, KEY, InstallMode::CurrentUser),
            (HKEY_LOCAL_MACHINE, KEY, InstallMode::AllUsers),
            (HKEY_LOCAL_MACHINE, KEY_WOW, InstallMode::AllUsers),
        ]
        .into_iter()
        .filter_map(|(root, path, mode)| read(root, path, mode))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(mode: InstallMode, location: &str) -> InstallEntry {
        InstallEntry {
            mode,
            location: PathBuf::from(location),
            version: Some("0.1.0".into()),
            uninstall_string: None,
        }
    }

    #[test]
    fn per_user_args_with_spaces_end_with_unquoted_dir() {
        let args = installer_args(
            Path::new(r"D:\Program Files\GitPurr"),
            InstallMode::CurrentUser,
            false,
        );
        assert_eq!(
            args,
            [
                "/P",
                "/UPDATE",
                "/CURRENTUSER",
                "/R",
                "/ARGS",
                r"/D=D:\Program Files\GitPurr"
            ]
        );
    }

    #[test]
    fn per_machine_elevated_args() {
        let args = installer_args(
            Path::new(r"C:\Program Files\GitPurr\"),
            InstallMode::AllUsers,
            true,
        );
        assert_eq!(
            args,
            [
                "/P",
                "/UPDATE",
                "/ALLUSERS",
                "/ELEVATED",
                "/R",
                "/ARGS",
                r"/D=C:\Program Files\GitPurr"
            ]
        );
    }

    #[test]
    fn dir_is_always_last_and_never_quoted() {
        for mode in [InstallMode::CurrentUser, InstallMode::AllUsers] {
            for elevated in [false, true] {
                let args = installer_args(Path::new(r"E:\My Apps\Git Purr"), mode, elevated);
                let last = args.last().unwrap();
                assert!(last.starts_with("/D=") && !last.contains('"'));
                assert_eq!(args.iter().filter(|a| a.starts_with("/D=")).count(), 1);
            }
        }
    }

    #[test]
    fn mode_comes_from_the_matching_registry_entry() {
        let entries = [
            entry(InstallMode::AllUsers, r"C:\Program Files\GitPurr"),
            entry(InstallMode::CurrentUser, r"D:\Program Files\GitPurr"),
        ];
        let local = Path::new(r"C:\Users\ada\AppData\Local");
        assert_eq!(
            detect_mode(
                Path::new(r"d:/program files/gitpurr/"),
                &entries,
                Some(local)
            ),
            InstallMode::CurrentUser
        );
        assert_eq!(
            detect_mode(
                Path::new(r"C:\Program Files\GitPurr"),
                &entries,
                Some(local)
            ),
            InstallMode::AllUsers
        );
    }

    #[test]
    fn mode_falls_back_to_the_folder_location() {
        let local = Path::new(r"C:\Users\ada\AppData\Local");
        assert_eq!(
            detect_mode(
                Path::new(r"C:\Users\ada\AppData\Local\GitPurr"),
                &[],
                Some(local)
            ),
            InstallMode::CurrentUser
        );
        assert_eq!(
            detect_mode(Path::new(r"C:\Program Files\GitPurr"), &[], Some(local)),
            InstallMode::AllUsers
        );
        assert_eq!(
            detect_mode(Path::new(r"D:\GitPurr"), &[], None),
            InstallMode::AllUsers
        );
    }

    #[test]
    fn other_installs_skip_the_running_copy_and_duplicates() {
        let entries = [
            entry(InstallMode::CurrentUser, r"D:\Program Files\GitPurr"),
            entry(InstallMode::AllUsers, r"C:\Program Files\GitPurr"),
            entry(InstallMode::AllUsers, r"c:\program files\gitpurr\"),
        ];
        let others = other_installs(Path::new(r"D:\Program Files\GitPurr"), &entries);
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].mode, InstallMode::AllUsers);
        assert!(other_installs(Path::new(r"C:\Program Files\GitPurr"), &entries[..2]).len() == 1);
    }

    #[test]
    fn quotes_are_stripped_from_registry_paths() {
        assert_eq!(
            strip_quotes("\"D:\\Program Files\\GitPurr\""),
            r"D:\Program Files\GitPurr"
        );
        assert_eq!(strip_quotes(r"D:\GitPurr"), r"D:\GitPurr");
    }
}
