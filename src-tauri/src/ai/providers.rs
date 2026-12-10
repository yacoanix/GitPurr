//! The AI tools GitPurr can ask for a commit message, how each one is invoked and how it is
//! detected. Only tools the user already has installed and signed in to (run headless, with no
//! tools enabled) and local model servers are supported: GitPurr never holds an API key.
//!
//! Invocations were checked against each tool's own documentation or `--help`:
//! - Claude Code: `claude --help` (`-p/--print`, `--tools ""` = no tools, `--no-session-persistence`,
//!   `--disable-slash-commands`, `--output-format text`); the prompt is read from stdin.
//! - Codex CLI: `codex exec` (source `codex-rs/exec/src/cli.rs` and `utils/cli/src/shared_options.rs`:
//!   `--sandbox read-only`, `--skip-git-repo-check`, `--ephemeral`, `--color never`, `-` = prompt
//!   from stdin). The final message is the only thing printed on stdout.
//! - Gemini CLI (experimental): docs `cli/cli-reference.md`, `cli/headless.md`,
//!   `cli/trusted-folders.md`, `cli/plan-mode.md` (`-p` is appended to stdin, `--approval-mode plan`
//!   is read-only, `GEMINI_CLI_TRUST_WORKSPACE=true` skips the trust prompt of the empty folder).
//! - GitHub Copilot CLI (experimental): changelog (`-p`, `--silent`, empty `--available-tools` = no
//!   tools). No stdin input is documented, so the prompt is an argument and the diff is capped.
//! - Cursor CLI (experimental): `cursor-agent -p --output-format text`; its current documentation
//!   could not be confirmed, so it is a best effort. Without `--force` it does not edit files.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::local::{self, LMSTUDIO_DEFAULT_URL, OLLAMA_DEFAULT_URL, Server};
use super::process::{self, RunSpec};
use crate::git::locate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    Claude,
    Codex,
    Gemini,
    Copilot,
    Cursor,
    Ollama,
    Lmstudio,
    Custom,
}

pub const ALL_PROVIDERS: [ProviderId; 8] = [
    ProviderId::Claude,
    ProviderId::Codex,
    ProviderId::Gemini,
    ProviderId::Copilot,
    ProviderId::Cursor,
    ProviderId::Ollama,
    ProviderId::Lmstudio,
    ProviderId::Custom,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Cli,
    Local,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderState {
    Available,
    NotFound,
    /// A local model server that is installed (or configured) but does not answer.
    NotRunning,
}

/// How the prompt reaches the tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptVia {
    Stdin,
    Arg,
}

/// The command line of a CLI provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub via: PromptVia,
}

/// Diff size cap (bytes) for prompts that travel on stdin or over HTTP to a cloud tool.
pub const DIFF_BUDGET_STDIN: usize = 60_000;
/// Prompts given as one argument stay far below the Windows command line limit (32 767).
pub const DIFF_BUDGET_ARG: usize = 16_000;
/// Small local models have small context windows.
pub const DIFF_BUDGET_LOCAL: usize = 24_000;

impl ProviderId {
    pub fn kind(self) -> ProviderKind {
        match self {
            ProviderId::Ollama | ProviderId::Lmstudio => ProviderKind::Local,
            ProviderId::Custom => ProviderKind::Custom,
            _ => ProviderKind::Cli,
        }
    }

    /// The command that runs the tool (also used to tell whether Ollama is installed).
    pub fn executable(self) -> Option<&'static str> {
        match self {
            ProviderId::Claude => Some("claude"),
            ProviderId::Codex => Some("codex"),
            ProviderId::Gemini => Some("gemini"),
            ProviderId::Copilot => Some("copilot"),
            ProviderId::Cursor => Some("cursor-agent"),
            ProviderId::Ollama => Some("ollama"),
            ProviderId::Lmstudio | ProviderId::Custom => None,
        }
    }

    /// Headless mode could not be fully confirmed: the UI says so.
    pub fn experimental(self) -> bool {
        matches!(
            self,
            ProviderId::Gemini | ProviderId::Copilot | ProviderId::Cursor
        )
    }

    pub fn diff_budget(self) -> usize {
        match self {
            ProviderId::Copilot | ProviderId::Cursor => DIFF_BUDGET_ARG,
            ProviderId::Ollama | ProviderId::Lmstudio => DIFF_BUDGET_LOCAL,
            _ => DIFF_BUDGET_STDIN,
        }
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// The non-agentic, one-shot command line of a CLI provider. `prompt` is only embedded for the
/// providers that take it as an argument. `None` for providers that are not CLIs.
pub fn invocation(id: ProviderId, prompt: &str) -> Option<Invocation> {
    let no_color = ("NO_COLOR".to_string(), "1".to_string());
    Some(match id {
        ProviderId::Claude => Invocation {
            // `--tools ""` removes every tool: the model can only answer with text.
            args: strings(&[
                "-p",
                "--output-format",
                "text",
                "--no-session-persistence",
                "--disable-slash-commands",
                "--tools",
                "",
            ]),
            env: vec![no_color],
            via: PromptVia::Stdin,
        },
        ProviderId::Codex => Invocation {
            args: strings(&[
                "exec",
                "--sandbox",
                "read-only",
                "--skip-git-repo-check",
                "--ephemeral",
                "--color",
                "never",
                "-",
            ]),
            env: vec![no_color],
            via: PromptVia::Stdin,
        },
        ProviderId::Gemini => Invocation {
            // The diff arrives on stdin; `-p` is appended to it and forces headless mode.
            args: strings(&[
                "--approval-mode",
                "plan",
                "-p",
                "Follow the instructions in the input above and answer with the commit message only.",
            ]),
            env: vec![
                no_color,
                ("GEMINI_CLI_TRUST_WORKSPACE".into(), "true".into()),
            ],
            via: PromptVia::Stdin,
        },
        ProviderId::Copilot => {
            let mut args = strings(&["-p"]);
            args.push(prompt.to_string());
            args.extend(strings(&["--silent", "--available-tools="]));
            Invocation {
                args,
                env: vec![no_color],
                via: PromptVia::Arg,
            }
        }
        ProviderId::Cursor => {
            let mut args = strings(&["-p", "--output-format", "text"]);
            args.push(prompt.to_string());
            Invocation {
                args,
                env: vec![no_color],
                via: PromptVia::Arg,
            }
        }
        ProviderId::Ollama | ProviderId::Lmstudio | ProviderId::Custom => return None,
    })
}

/// True when the program is a Windows batch script (npm shims), which cannot take
/// multi-line arguments.
pub fn is_batch_script(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

/// Detection result of one provider.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: ProviderId,
    pub kind: ProviderKind,
    pub state: ProviderState,
    pub experimental: bool,
    pub path: Option<String>,
    /// Models of a running local server.
    pub models: Vec<String>,
}

/// Does `<exe> --version` run and succeed? Filters out shims of tools that are not really there.
fn runs(exe: &Path) -> bool {
    let cancel = AtomicBool::new(false);
    process::run(&RunSpec {
        program: exe,
        args: &["--version".to_string()],
        env: &[],
        cwd: &std::env::temp_dir(),
        stdin: None,
        timeout: Duration::from_secs(15),
        cancel: &cancel,
    })
    .is_ok_and(|o| o.success)
}

fn detect_one(
    id: ProviderId,
    ollama_url: &str,
    lmstudio_url: &str,
    find: &dyn Fn(&str) -> Option<PathBuf>,
) -> ProviderStatus {
    let mut status = ProviderStatus {
        id,
        kind: id.kind(),
        state: ProviderState::NotFound,
        experimental: id.experimental(),
        path: None,
        models: Vec::new(),
    };
    match id {
        ProviderId::Custom => status.state = ProviderState::Available,
        ProviderId::Ollama | ProviderId::Lmstudio => {
            let (server, base) = if id == ProviderId::Ollama {
                (Server::Ollama, ollama_url)
            } else {
                (Server::LmStudio, lmstudio_url)
            };
            match local::list_models(server, base, Duration::from_millis(1500)) {
                Ok(models) => {
                    status.state = ProviderState::Available;
                    status.models = models;
                }
                Err(_) => {
                    // Ollama installed but its server is stopped is worth telling apart.
                    let installed = id.executable().and_then(find).is_some();
                    status.state = if installed {
                        ProviderState::NotRunning
                    } else {
                        ProviderState::NotFound
                    };
                }
            }
        }
        _ => {
            let found: Option<PathBuf> = id.executable().and_then(find);
            if let Some(exe) = found.filter(|e| runs(e)) {
                status.state = ProviderState::Available;
                status.path = Some(exe.to_string_lossy().into_owned());
            }
        }
    }
    status
}

/// Detects every provider, in parallel (starting a Node based CLI takes a moment).
pub fn detect_all(ollama_url: Option<&str>, lmstudio_url: Option<&str>) -> Vec<ProviderStatus> {
    let ollama = local::normalize_base(ollama_url, OLLAMA_DEFAULT_URL);
    let lmstudio = local::normalize_base(lmstudio_url, LMSTUDIO_DEFAULT_URL);
    let handles: Vec<_> = ALL_PROVIDERS
        .into_iter()
        .map(|id| {
            let (o, l) = (ollama.clone(), lmstudio.clone());
            std::thread::spawn(move || detect_one(id, &o, &l, &locate::find_program))
        })
        .collect();
    handles
        .into_iter()
        .zip(ALL_PROVIDERS)
        .map(|(h, id)| {
            h.join().unwrap_or(ProviderStatus {
                id,
                kind: id.kind(),
                state: ProviderState::NotFound,
                experimental: id.experimental(),
                path: None,
                models: Vec::new(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inv(id: ProviderId) -> Invocation {
        invocation(id, "PROMPT").unwrap()
    }

    fn has_pair(args: &[String], a: &str, b: &str) -> bool {
        args.windows(2).any(|w| w[0] == a && w[1] == b)
    }

    #[test]
    fn claude_runs_headless_without_tools() {
        let i = inv(ProviderId::Claude);
        assert_eq!(i.via, PromptVia::Stdin);
        assert!(i.args.contains(&"-p".to_string()));
        assert!(has_pair(&i.args, "--tools", ""));
        assert!(i.args.contains(&"--no-session-persistence".to_string()));
        assert!(has_pair(&i.args, "--output-format", "text"));
        assert!(
            !i.args
                .iter()
                .any(|a| a.contains("dangerously") || a.contains("PROMPT"))
        );
    }

    #[test]
    fn codex_runs_read_only_from_stdin() {
        let i = inv(ProviderId::Codex);
        assert_eq!(i.args[0], "exec");
        assert!(has_pair(&i.args, "--sandbox", "read-only"));
        assert!(i.args.contains(&"--skip-git-repo-check".to_string()));
        assert_eq!(i.args.last().map(String::as_str), Some("-"));
        assert!(
            !i.args
                .iter()
                .any(|a| a.contains("bypass") || a.contains("full-access"))
        );
    }

    #[test]
    fn gemini_uses_plan_mode_and_stdin() {
        let i = inv(ProviderId::Gemini);
        assert_eq!(i.via, PromptVia::Stdin);
        assert!(has_pair(&i.args, "--approval-mode", "plan"));
        assert!(i.args.contains(&"-p".to_string()));
        assert!(
            i.env
                .iter()
                .any(|(k, v)| k == "GEMINI_CLI_TRUST_WORKSPACE" && v == "true")
        );
        assert!(!i.args.iter().any(|a| a.contains("yolo")));
    }

    #[test]
    fn copilot_and_cursor_take_the_prompt_as_an_argument() {
        let c = inv(ProviderId::Copilot);
        assert_eq!(c.via, PromptVia::Arg);
        assert!(has_pair(&c.args, "-p", "PROMPT"));
        assert!(c.args.contains(&"--silent".to_string()));
        assert!(c.args.contains(&"--available-tools=".to_string()));
        assert!(
            !c.args
                .iter()
                .any(|a| a.contains("allow-all") || a.contains("yolo"))
        );
        let u = inv(ProviderId::Cursor);
        assert_eq!(u.via, PromptVia::Arg);
        assert!(u.args.contains(&"PROMPT".to_string()));
        assert!(!u.args.contains(&"--force".to_string()));
    }

    #[test]
    fn no_cli_invocation_for_local_or_custom() {
        for id in [ProviderId::Ollama, ProviderId::Lmstudio, ProviderId::Custom] {
            assert!(invocation(id, "p").is_none());
        }
    }

    #[test]
    fn unconfirmed_tools_are_experimental_and_get_small_prompts() {
        assert!(!ProviderId::Claude.experimental());
        assert!(!ProviderId::Codex.experimental());
        for id in [ProviderId::Gemini, ProviderId::Copilot, ProviderId::Cursor] {
            assert!(id.experimental());
        }
        assert!(ProviderId::Copilot.diff_budget() < ProviderId::Claude.diff_budget());
        assert!(ProviderId::Ollama.diff_budget() < ProviderId::Claude.diff_budget());
    }

    #[test]
    fn provider_ids_serialize_in_lowercase() {
        assert_eq!(
            serde_json::to_string(&ProviderId::Lmstudio).unwrap(),
            "\"lmstudio\""
        );
        let back: ProviderId = serde_json::from_str("\"cursor\"").unwrap();
        assert_eq!(back, ProviderId::Cursor);
    }

    #[test]
    fn batch_scripts_are_recognized() {
        assert!(is_batch_script(Path::new(r"C:\x\gemini.CMD")));
        assert!(is_batch_script(Path::new("a.bat")));
        assert!(!is_batch_script(Path::new("claude.exe")));
        assert!(!is_batch_script(Path::new("claude")));
    }

    /// Writes a fake tool that exits with `code` into `dir` and returns its path.
    fn fake_tool(dir: &Path, name: &str, code: i32) -> PathBuf {
        let (file, body) = if cfg!(windows) {
            (
                format!("{name}.cmd"),
                format!("@echo off\r\necho 1.0.0\r\nexit /b {code}\r\n"),
            )
        } else {
            (
                name.to_string(),
                format!("#!/bin/sh\necho 1.0.0\nexit {code}\n"),
            )
        };
        let path = dir.join(file);
        std::fs::write(&path, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }

    #[test]
    fn detects_working_cli_tools_on_a_fake_path() {
        let dir = tempfile::tempdir().unwrap();
        fake_tool(dir.path(), "claude", 0);
        fake_tool(dir.path(), "codex", 1);
        let search = std::env::join_paths([dir.path()]).ok();
        let find = |name: &str| locate::find_program_in(name, search.clone(), || None, &[]);
        let claude = detect_one(ProviderId::Claude, "", "", &find);
        assert_eq!(claude.state, ProviderState::Available);
        assert!(claude.path.is_some());
        // Present but failing `--version`: treated as not installed.
        let codex = detect_one(ProviderId::Codex, "", "", &find);
        assert_eq!(codex.state, ProviderState::NotFound);
        let gemini = detect_one(ProviderId::Gemini, "", "", &find);
        assert_eq!(gemini.state, ProviderState::NotFound);
        assert!(gemini.experimental);
    }

    #[test]
    fn a_stopped_ollama_is_told_apart_from_a_missing_one() {
        let dir = tempfile::tempdir().unwrap();
        fake_tool(dir.path(), "ollama", 0);
        let search = std::env::join_paths([dir.path()]).ok();
        let present = |name: &str| locate::find_program_in(name, search.clone(), || None, &[]);
        let absent = |_: &str| None;
        let url = "http://127.0.0.1:1";
        assert_eq!(
            detect_one(ProviderId::Ollama, url, url, &present).state,
            ProviderState::NotRunning
        );
        assert_eq!(
            detect_one(ProviderId::Ollama, url, url, &absent).state,
            ProviderState::NotFound
        );
    }

    #[test]
    fn local_servers_that_do_not_answer_are_not_available() {
        // Nothing listens on port 1.
        let all = detect_all(Some("http://127.0.0.1:1"), Some("http://127.0.0.1:1/v1"));
        assert_eq!(all.len(), ALL_PROVIDERS.len());
        let ollama = all.iter().find(|s| s.id == ProviderId::Ollama).unwrap();
        assert_ne!(ollama.state, ProviderState::Available);
        let custom = all.iter().find(|s| s.id == ProviderId::Custom).unwrap();
        assert_eq!(custom.state, ProviderState::Available);
    }
}
