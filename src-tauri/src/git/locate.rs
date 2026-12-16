//! Finds the git executable and keeps the answer refreshable, so a git installed while the
//! app runs (or a path picked by the user) is used without restarting.
//!
//! Resolution order: user-configured path, process `PATH`, the current `PATH` read from the
//! Windows registry, well-known install locations.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Oldest git the app supports: `switch` and `restore` (2.23) are the newest commands it runs.
pub const MIN_GIT_VERSION: (u32, u32, u32) = (2, 23, 0);

const SETTINGS_FILE: &str = "git-settings.json";

static CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();
static CUSTOM: RwLock<Option<PathBuf>> = RwLock::new(None);
static RESOLVED: RwLock<Option<PathBuf>> = RwLock::new(None);

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    git_path: Option<String>,
}

pub fn min_version_string() -> String {
    let (a, b, c) = MIN_GIT_VERSION;
    format!("{a}.{b}.{c}")
}

/// Parses `git version 2.45.1.windows.1` (or just `2.45.1`) into `(2, 45, 1)`.
pub fn parse_version_tuple(text: &str) -> Option<(u32, u32, u32)> {
    let t = text.trim();
    let t = t.strip_prefix("git version ").unwrap_or(t);
    // Only the leading dotted numeric run counts ("2.45.1.windows.1" -> 2.45.1).
    let run: String = t
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut nums = run.split('.').map(|p| p.parse::<u32>().ok());
    let major = nums.next()??;
    let minor = nums.next().flatten().unwrap_or(0);
    let patch = nums.next().flatten().unwrap_or(0);
    Some((major, minor, patch))
}

/// True when `version_text` is at least [`MIN_GIT_VERSION`]; unparsable versions pass.
pub fn meets_minimum(version_text: &str) -> bool {
    parse_version_tuple(version_text).is_none_or(|v| v >= MIN_GIT_VERSION)
}

type GitVersion = (u32, u32, u32);
static VERSION_CACHE: RwLock<Option<(PathBuf, Option<GitVersion>)>> = RwLock::new(None);

/// Version of the resolved git, probed once per executable path and then cached.
pub fn current_version() -> Option<(u32, u32, u32)> {
    let exe = current()?;
    if let Some((p, v)) = VERSION_CACHE.read().ok().and_then(|c| c.clone())
        && p == exe
    {
        return v;
    }
    let v = probe_version(&exe)
        .ok()
        .and_then(|t| parse_version_tuple(&t));
    if let Ok(mut c) = VERSION_CACHE.write() {
        *c = Some((exe, v));
    }
    v
}

fn exe_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["git.exe", "git.cmd"]
    } else {
        &["git"]
    }
}

/// Files named like git inside each directory of a `PATH`-style list.
pub fn candidates_in(paths: &OsString) -> Vec<PathBuf> {
    std::env::split_paths(paths)
        .flat_map(|dir| exe_names().iter().map(move |n| dir.join(n)))
        .collect()
}

/// Expands `%VAR%` references; unknown variables are left untouched.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn expand_env_vars(text: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => match lookup(&after[..end]) {
                Some(value) => {
                    out.push_str(&value);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push('%');
                    rest = after;
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Value of a `REG_SZ` / `REG_EXPAND_SZ` entry in `reg query` output.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_reg_value(output: &str, name: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let mut tokens = line.split_whitespace();
        if !tokens.next()?.eq_ignore_ascii_case(name) {
            return None;
        }
        let kind = tokens.next()?;
        if kind != "REG_SZ" && kind != "REG_EXPAND_SZ" {
            return None;
        }
        let idx = line.find(kind)? + kind.len();
        let value = line[idx..].trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

/// Joins the machine and user `PATH` values the way Windows builds a new process environment.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn merge_registry_paths(
    machine: Option<&str>,
    user: Option<&str>,
    lookup: impl Fn(&str) -> Option<String> + Copy,
) -> Option<OsString> {
    let parts: Vec<String> = [machine, user]
        .into_iter()
        .flatten()
        .map(|p| expand_env_vars(p, lookup))
        .collect();
    (!parts.is_empty()).then(|| OsString::from(parts.join(";")))
}

#[cfg(windows)]
pub(crate) fn registry_path() -> Option<OsString> {
    use std::os::windows::process::CommandExt;
    let query = |key: &str| -> Option<String> {
        let out = Command::new("reg")
            .args(["query", key, "/v", "Path"])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        parse_reg_value(&String::from_utf8_lossy(&out.stdout), "Path")
    };
    let machine = query(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment");
    let user = query(r"HKCU\Environment");
    merge_registry_paths(machine.as_deref(), user.as_deref(), |v| {
        std::env::var(v).ok()
    })
}

#[cfg(not(windows))]
pub(crate) fn registry_path() -> Option<OsString> {
    None
}

/// Well-known install locations for the current platform.
fn known_locations() -> Vec<PathBuf> {
    if cfg!(windows) {
        let under = |var: &str, rest: &[&str]| {
            std::env::var_os(var).map(|d| rest.iter().fold(PathBuf::from(d), |p, s| p.join(s)))
        };
        [
            under("ProgramFiles", &["Git", "cmd", "git.exe"]),
            under("ProgramFiles(x86)", &["Git", "cmd", "git.exe"]),
            under("LOCALAPPDATA", &["Programs", "Git", "cmd", "git.exe"]),
        ]
        .into_iter()
        .flatten()
        .collect()
    } else {
        vec![
            PathBuf::from("/usr/bin/git"),
            PathBuf::from("/usr/local/bin/git"),
        ]
    }
}

/// Picks the first usable candidate in resolution order. Pure: every source is a parameter.
pub fn resolve_order(
    custom: Option<&Path>,
    process_path: Option<OsString>,
    registry_path: impl FnOnce() -> Option<OsString>,
    known: Vec<PathBuf>,
    usable: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(c) = custom.filter(|c| usable(c)) {
        return Some(c.to_path_buf());
    }
    let from_process = process_path.map(|p| candidates_in(&p)).unwrap_or_default();
    if let Some(found) = from_process.into_iter().find(|c| usable(c)) {
        return Some(found);
    }
    if let Some(found) = registry_path()
        .map(|p| candidates_in(&p))
        .unwrap_or_default()
        .into_iter()
        .find(|c| usable(c))
    {
        return Some(found);
    }
    known.into_iter().find(|c| usable(c))
}

fn resolve_now() -> Option<PathBuf> {
    let custom = custom_path();
    resolve_order(
        custom.as_deref(),
        std::env::var_os("PATH"),
        registry_path,
        known_locations(),
        |p| p.is_file(),
    )
}

/// Re-resolves the executable now and stores the answer.
pub fn refresh() -> Option<PathBuf> {
    let found = resolve_now();
    if let Ok(mut slot) = RESOLVED.write() {
        slot.clone_from(&found);
    }
    found
}

/// The cached git path, resolving it on first use or when the cached file disappeared.
pub fn current() -> Option<PathBuf> {
    let cached = RESOLVED.read().ok().and_then(|r| r.clone());
    match cached {
        Some(p) if p.is_file() => Some(p),
        _ => refresh(),
    }
}

/// The user-configured path, if any.
pub fn custom_path() -> Option<PathBuf> {
    CUSTOM.read().ok().and_then(|c| c.clone())
}

/// Runs `<exe> --version` and returns the trimmed output.
pub fn probe_version(exe: &Path) -> AppResult<String> {
    let mut cmd = Command::new(exe);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| AppError::Other(format!("cannot run {}: {e}", exe.display())))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && text.starts_with("git version") {
        Ok(text)
    } else {
        Err(AppError::Other(format!(
            "{} is not a git executable",
            exe.display()
        )))
    }
}

/// Loads the saved custom path from the config directory; called once at startup.
pub fn init(config_dir: PathBuf) {
    let saved = std::fs::read_to_string(config_dir.join(SETTINGS_FILE))
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .and_then(|s| s.git_path)
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from);
    if let Ok(mut c) = CUSTOM.write() {
        *c = saved;
    }
    let _ = CONFIG_DIR.set(config_dir);
}

fn persist(path: Option<&Path>) -> AppResult<()> {
    let Some(dir) = CONFIG_DIR.get() else {
        return Ok(());
    };
    std::fs::create_dir_all(dir)?;
    let settings = Settings {
        git_path: path.map(|p| p.to_string_lossy().into_owned()),
    };
    let json =
        serde_json::to_string_pretty(&settings).map_err(|e| AppError::Other(e.to_string()))?;
    std::fs::write(dir.join(SETTINGS_FILE), json)?;
    Ok(())
}

/// Sets (after checking it runs) or clears the custom git path, then re-resolves.
pub fn set_custom(path: Option<&str>) -> AppResult<()> {
    let new = match path.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => {
            let p = PathBuf::from(p);
            probe_version(&p)?;
            Some(p)
        }
        None => None,
    };
    persist(new.as_deref())?;
    if let Ok(mut c) = CUSTOM.write() {
        *c = new;
    }
    refresh();
    Ok(())
}

/// Package-manager install command (program first) for Linux, given a way to test for tools.
pub fn linux_install_command(has: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    let args: &[&str] = if has("apt-get") {
        &["apt-get", "install", "-y", "git"]
    } else if has("dnf") {
        &["dnf", "install", "-y", "git"]
    } else if has("pacman") {
        &["pacman", "-S", "--noconfirm", "git"]
    } else if has("zypper") {
        &["zypper", "--non-interactive", "install", "git"]
    } else {
        return None;
    };
    Some(args.iter().map(|a| a.to_string()).collect())
}

/// True when `program` is an executable file in the process `PATH`.
pub fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|d| {
            d.join(program).is_file()
                || (cfg!(windows) && d.join(format!("{program}.exe")).is_file())
        })
    })
}

/// File names a program can have on this platform (`claude` -> `claude.exe`, `claude.cmd`, ...).
fn program_file_names(program: &str) -> Vec<String> {
    if cfg!(windows) {
        ["exe", "cmd", "bat"]
            .iter()
            .map(|ext| format!("{program}.{ext}"))
            .collect()
    } else {
        vec![program.to_string()]
    }
}

/// Directories where command line tools are commonly installed but that a desktop-launched app
/// may not have on its `PATH` (npm globals, `~/.local/bin`, Homebrew, ...).
fn tool_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = home.map(PathBuf::from) {
        for rel in [
            ".local/bin",
            ".claude/local",
            ".npm-global/bin",
            ".cargo/bin",
            ".bun/bin",
            ".volta/bin",
        ] {
            dirs.push(home.join(rel));
        }
    }
    if cfg!(windows) {
        for (var, rest) in [
            ("APPDATA", "npm"),
            ("LOCALAPPDATA", r"Microsoft\WinGet\Links"),
            ("LOCALAPPDATA", r"Programs\Ollama"),
        ] {
            if let Some(base) = std::env::var_os(var) {
                dirs.push(PathBuf::from(base).join(rest));
            }
        }
    } else {
        for d in ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"] {
            dirs.push(PathBuf::from(d));
        }
    }
    dirs
}

/// Finds `program` in the given `PATH`-style lists, then in `extra` directories. Pure: every
/// source is a parameter (see [`find_program`]).
pub fn find_program_in(
    program: &str,
    process_path: Option<OsString>,
    registry_path: impl FnOnce() -> Option<OsString>,
    extra: &[PathBuf],
) -> Option<PathBuf> {
    let names = program_file_names(program);
    let in_dir = |dir: &Path| names.iter().map(|n| dir.join(n)).find(|c| c.is_file());
    let search = |paths: &OsString| std::env::split_paths(paths).find_map(|d| in_dir(&d));
    let found = process_path
        .as_ref()
        .and_then(search)
        .or_else(|| registry_path().as_ref().and_then(search))
        .or_else(|| extra.iter().find_map(|d| in_dir(d)))?;
    Some(prefer_native(found, program, extra))
}

/// True for a Windows batch script (`.cmd` / `.bat`).
fn is_batch_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

/// A batch shim (npm, bun) that won the `PATH` search loses to a native `<program>.exe` in a
/// well-known install directory: the shim goes through a JavaScript runtime that may be
/// missing or misconfigured, the native binary does not.
fn prefer_native(found: PathBuf, program: &str, extra: &[PathBuf]) -> PathBuf {
    if !is_batch_file(&found) {
        return found;
    }
    let exe = format!("{program}.exe");
    extra
        .iter()
        .map(|d| d.join(&exe))
        .find(|c| c.is_file())
        .unwrap_or(found)
}

/// Finds an installed command line tool: process `PATH`, the Windows registry `PATH`, then
/// well-known install directories.
pub fn find_program(program: &str) -> Option<PathBuf> {
    find_program_in(
        program,
        std::env::var_os("PATH"),
        registry_path,
        &tool_dirs(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_exe_beats_a_batch_shim() {
        let shim_dir = tempfile::tempdir().unwrap();
        let native_dir = tempfile::tempdir().unwrap();
        let shim = shim_dir.path().join("tool.cmd");
        std::fs::write(&shim, "").unwrap();
        let extra = vec![native_dir.path().to_path_buf()];
        // No native binary: the shim stays.
        assert_eq!(prefer_native(shim.clone(), "tool", &extra), shim);
        let native = native_dir.path().join("tool.exe");
        std::fs::write(&native, "").unwrap();
        assert_eq!(prefer_native(shim, "tool", &extra), native);
        // A non-batch result is never replaced.
        let plain = shim_dir.path().join("tool");
        assert_eq!(prefer_native(plain.clone(), "tool", &extra), plain);
    }

    #[test]
    fn finds_programs_in_path_then_extra_dirs() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let name = program_file_names("faketool")[0].clone();
        let none = || None;
        let path_a = std::env::join_paths([a.path()]).ok();
        let extra = [b.path().to_path_buf()];
        assert_eq!(
            find_program_in("faketool", path_a.clone(), none, &extra),
            None
        );
        std::fs::write(b.path().join(&name), "x").unwrap();
        assert_eq!(
            find_program_in("faketool", path_a.clone(), none, &extra),
            Some(b.path().join(&name))
        );
        std::fs::write(a.path().join(&name), "x").unwrap();
        assert_eq!(
            find_program_in("faketool", path_a, none, &extra),
            Some(a.path().join(&name))
        );
    }

    #[test]
    fn finds_programs_in_the_registry_path() {
        let r = tempfile::tempdir().unwrap();
        let name = program_file_names("faketool2")[0].clone();
        std::fs::write(r.path().join(&name), "x").unwrap();
        let reg = std::env::join_paths([r.path()]).ok();
        assert_eq!(
            find_program_in("faketool2", None, || reg, &[]),
            Some(r.path().join(&name))
        );
    }

    #[test]
    fn parses_versions() {
        assert_eq!(
            parse_version_tuple("git version 2.45.1.windows.1\n"),
            Some((2, 45, 1))
        );
        assert_eq!(
            parse_version_tuple("git version 2.39.3 (Apple Git-145)"),
            Some((2, 39, 3))
        );
        assert_eq!(parse_version_tuple("git version 2.30"), Some((2, 30, 0)));
        assert_eq!(parse_version_tuple("2.9.5"), Some((2, 9, 5)));
        assert_eq!(parse_version_tuple("weird"), None);
    }

    #[test]
    fn compares_against_the_minimum() {
        assert!(meets_minimum("git version 2.23.0"));
        assert!(meets_minimum("git version 2.45.1.windows.1"));
        assert!(meets_minimum("git version 3.0.0"));
        assert!(!meets_minimum("git version 2.22.9"));
        assert!(!meets_minimum("git version 1.9.1"));
        assert!(meets_minimum("unparsable"));
    }

    #[test]
    fn expands_variables() {
        let lookup = |v: &str| (v == "SystemRoot").then(|| r"C:\Windows".to_string());
        assert_eq!(
            expand_env_vars(r"%SystemRoot%\system32;%NOPE%\x;100%", lookup),
            r"C:\Windows\system32;%NOPE%\x;100%"
        );
        assert_eq!(expand_env_vars("a%%b", lookup), "a%%b");
    }

    #[test]
    fn reads_registry_output() {
        let out = "\r\nHKEY_CURRENT_USER\\Environment\r\n    Path    REG_EXPAND_SZ    %USERPROFILE%\\bin;C:\\Tools\r\n\r\n";
        assert_eq!(
            parse_reg_value(out, "Path").as_deref(),
            Some(r"%USERPROFILE%\bin;C:\Tools")
        );
        assert_eq!(parse_reg_value(out, "Other"), None);
        assert_eq!(parse_reg_value("", "Path"), None);
    }

    #[test]
    fn merges_machine_and_user_paths() {
        let lookup = |v: &str| (v == "X").then(|| "expanded".to_string());
        let merged = merge_registry_paths(Some(r"%X%\a"), Some(r"C:\b"), lookup).unwrap();
        assert_eq!(merged, OsString::from(r"expanded\a;C:\b"));
        assert_eq!(merge_registry_paths(None, None, lookup), None);
    }

    #[test]
    fn resolves_custom_then_process_then_registry_then_known() {
        let name = exe_names()[0];
        let custom = PathBuf::from("custom_dir").join("mygit");
        let in_proc = PathBuf::from("proc_dir").join(name);
        let in_reg = PathBuf::from("reg_dir").join(name);
        let known = PathBuf::from("known_dir").join(name);
        let all = [
            custom.clone(),
            in_proc.clone(),
            in_reg.clone(),
            known.clone(),
        ];
        let run = |present: &[PathBuf], custom: Option<&Path>| {
            resolve_order(
                custom,
                Some(std::env::join_paths(["proc_dir"]).unwrap()),
                || Some(std::env::join_paths(["reg_dir"]).unwrap()),
                vec![known.clone()],
                |p| present.iter().any(|x| x.as_path() == p),
            )
        };
        assert_eq!(run(&all, Some(&custom)), Some(custom.clone()));
        assert_eq!(run(&all[1..], Some(&custom)), Some(in_proc.clone()));
        assert_eq!(run(&all[2..], None), Some(in_reg.clone()));
        assert_eq!(run(&all[3..], None), Some(known.clone()));
        assert_eq!(run(&[], Some(&custom)), None);
    }

    #[test]
    fn picks_a_package_manager() {
        let only = |name: &'static str| move |p: &str| p == name;
        assert_eq!(
            linux_install_command(only("dnf")).unwrap(),
            ["dnf", "install", "-y", "git"]
        );
        assert_eq!(linux_install_command(only("pacman")).unwrap()[0], "pacman");
        assert!(linux_install_command(|_| false).is_none());
    }

    #[test]
    fn rejects_a_non_git_executable() {
        let dir = tempfile::tempdir().unwrap();
        assert!(probe_version(&dir.path().join("nope")).is_err());
    }

    #[test]
    fn finds_the_installed_git() {
        let found = current().expect("git is installed");
        assert!(probe_version(&found).is_ok());
    }
}
