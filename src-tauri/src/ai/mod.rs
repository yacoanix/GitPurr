//! Optional commit message generation from the staged changes.
//!
//! The diff only ever goes to a tool the user already has installed and signed in to (run
//! headless, in an empty temporary folder, with no tools enabled), to a local model server, or
//! to a command line the user wrote. GitPurr never stores or asks for an API key.

pub mod local;
pub mod process;
pub mod prompt;
pub mod providers;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::git::locate;
use local::{LMSTUDIO_DEFAULT_URL, OLLAMA_DEFAULT_URL, Server};
use process::{RunSpec, ScratchDir};
use prompt::Language;
use providers::{PromptVia, ProviderId};

/// Longest a provider may take before it is stopped.
pub const GENERATE_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateRequest {
    pub provider: ProviderId,
    pub model: Option<String>,
    pub base_url: Option<String>,
    pub custom_command: Option<String>,
    pub language: Language,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedMessage {
    pub summary: String,
    pub body: String,
    /// The diff was too large and part of it was only summarized for the model.
    pub summarized: bool,
}

/// Turns a failed tool run into the most useful error: an authentication problem when the
/// output says so, otherwise the tail of what it printed.
pub fn classify_failure(stdout: &str, stderr: &str) -> AppError {
    let detail = if stderr.trim().is_empty() {
        stdout.trim()
    } else {
        stderr.trim()
    };
    let tail: String = {
        let chars: Vec<char> = detail.chars().collect();
        let start = chars.len().saturating_sub(600);
        chars[start..].iter().collect()
    };
    let lower = format!("{stderr}\n{stdout}").to_ascii_lowercase();
    const AUTH_HINTS: [&str; 10] = [
        "not logged in",
        "not authenticated",
        "please log in",
        "please login",
        "run /login",
        "sign in",
        "unauthorized",
        "401",
        "invalid api key",
        "authentication",
    ];
    if AUTH_HINTS.iter().any(|h| lower.contains(h)) {
        return AppError::Auth(tail);
    }
    if tail.is_empty() {
        AppError::Other("the tool exited with an error".into())
    } else {
        AppError::Other(tail)
    }
}

/// True when the output is a Bun/Node runtime evaluating our arguments as JavaScript: the
/// resolved program was the bare runtime, not the tool.
pub fn is_bare_runtime_failure(stdout: &str, stderr: &str) -> bool {
    let all = format!("{stderr}\n{stdout}");
    all.contains("[eval]")
        && (all.contains("ReferenceError") || all.contains("SyntaxError"))
        && (all.contains("Bun v") || all.contains("Node.js v"))
}

/// Resolves the program of a custom command line.
fn custom_program(first: &str) -> PathBuf {
    let has_dir = first.contains('/') || first.contains('\\');
    if has_dir {
        PathBuf::from(first)
    } else {
        locate::find_program(first).unwrap_or_else(|| PathBuf::from(first))
    }
}

fn run_cli(
    program: PathBuf,
    args: Vec<String>,
    env: Vec<(String, String)>,
    stdin: Option<&[u8]>,
    cancel: &AtomicBool,
) -> AppResult<String> {
    let scratch = ScratchDir::new()?;
    let out = process::run(&RunSpec {
        program: &program,
        args: &args,
        env: &env,
        cwd: scratch.path(),
        stdin,
        timeout: GENERATE_TIMEOUT,
        cancel,
    })?;
    if !out.success {
        let real = process::real_path(&program);
        let err = if is_bare_runtime_failure(&out.stdout, &out.stderr) {
            AppError::AiBrokenTool(format!(
                "{} ran as a bare JavaScript runtime instead of the tool",
                real.display()
            ))
        } else {
            classify_failure(&out.stdout, &out.stderr)
        };
        crate::diag::warn(&format!("AI tool failed: {}: {err}", real.display()));
        return Err(err);
    }
    Ok(out.stdout)
}

fn local_model(server: Server, base: &str, chosen: Option<&str>) -> AppResult<String> {
    if let Some(m) = chosen.map(str::trim).filter(|m| !m.is_empty()) {
        return Ok(m.to_string());
    }
    local::list_models(server, base, Duration::from_secs(5))?
        .into_iter()
        .next()
        .ok_or_else(|| {
            AppError::AiUnavailable("the server has no model loaded or installed".into())
        })
}

/// Asks the chosen provider for a commit message for what is staged in `repo`.
pub fn generate(
    repo: &str,
    req: &GenerateRequest,
    cancel: &AtomicBool,
) -> AppResult<GeneratedMessage> {
    let ctx = prompt::collect(repo)?;
    if ctx.diff.trim().is_empty() {
        return Err(AppError::Other("there are no staged changes".into()));
    }
    let built = prompt::build_prompt(&ctx, req.language, req.provider.diff_budget());

    let raw = match req.provider {
        ProviderId::Ollama | ProviderId::Lmstudio => {
            let (server, default) = if req.provider == ProviderId::Ollama {
                (Server::Ollama, OLLAMA_DEFAULT_URL)
            } else {
                (Server::LmStudio, LMSTUDIO_DEFAULT_URL)
            };
            let base = local::normalize_base(req.base_url.as_deref(), default);
            let model = local_model(server, &base, req.model.as_deref())?;
            local::chat(server, &base, &model, &built.text, GENERATE_TIMEOUT, cancel)?
        }
        ProviderId::Custom => {
            let line = req.custom_command.as_deref().unwrap_or("");
            let mut parts = process::split_command_line(line)
                .map_err(|e| AppError::Other(format!("the custom command is not valid: {e}")))?;
            if parts.is_empty() {
                return Err(AppError::Other("the custom command is empty".into()));
            }
            let program = custom_program(&parts.remove(0));
            run_cli(
                program,
                parts,
                Vec::new(),
                Some(built.text.as_bytes()),
                cancel,
            )?
        }
        id => {
            let exe = id
                .executable()
                .and_then(locate::find_program)
                .ok_or_else(|| {
                    AppError::AiUnavailable(format!(
                        "{} was not found on this computer",
                        id.executable().unwrap_or("the tool")
                    ))
                })?;
            let inv = providers::invocation(id, &built.text)
                .ok_or_else(|| AppError::Other("unsupported provider".into()))?;
            if inv.via == PromptVia::Arg && providers::is_batch_script(&exe) {
                return Err(AppError::Other(format!(
                    "{} is installed as a batch script, which cannot receive a multi-line prompt",
                    exe.display()
                )));
            }
            let stdin = (inv.via == PromptVia::Stdin).then_some(built.text.as_bytes());
            run_cli(exe, inv.args, inv.env, stdin, cancel)?
        }
    };

    let cleaned = prompt::sanitize_output(&raw);
    if cleaned.is_empty() {
        return Err(AppError::AiEmpty("the provider returned no message".into()));
    }
    let (summary, body) = prompt::split_message(&cleaned);
    Ok(GeneratedMessage {
        summary,
        body,
        summarized: built.summarized,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::cli::run_git;
    use crate::git::test_utils::Fixture;

    #[test]
    fn auth_problems_are_recognized() {
        assert!(matches!(
            classify_failure("", "Error: Not logged in. Run /login"),
            AppError::Auth(_)
        ));
        assert!(matches!(
            classify_failure("401 Unauthorized", ""),
            AppError::Auth(_)
        ));
        assert!(matches!(
            classify_failure("", "model overloaded"),
            AppError::Other(m) if m == "model overloaded"
        ));
        assert!(matches!(
            classify_failure("", ""),
            AppError::Other(m) if m.contains("exited")
        ));
    }

    #[test]
    fn bare_runtime_signature_is_detected() {
        let bun = "1 | --output-format\n      ^\nReferenceError: output is not defined\n    at C:\\Temp\\x\\[eval]:1:3\n\nBun v1.4.0 (Windows x64 baseline)";
        assert!(is_bare_runtime_failure("", bun));
        assert!(!is_bare_runtime_failure("", "ReferenceError in my script"));
        assert!(!is_bare_runtime_failure("", "model overloaded"));
    }

    #[test]
    fn failure_details_keep_only_the_tail() {
        let long = "x".repeat(5_000);
        let AppError::Other(m) = classify_failure("", &long) else {
            panic!("expected Other");
        };
        assert_eq!(m.chars().count(), 600);
    }

    fn staged_fixture() -> Fixture {
        let fx = Fixture::new();
        fx.commit("a.txt", "one\n", "feat: first");
        std::fs::write(fx.dir.path().join("a.txt"), "one\ntwo\n").unwrap();
        run_git(fx.path_str(), &["add", "a.txt"], None).unwrap();
        fx
    }

    fn custom(command: &str) -> GenerateRequest {
        GenerateRequest {
            provider: ProviderId::Custom,
            model: None,
            base_url: None,
            custom_command: Some(command.to_string()),
            language: Language::Auto,
        }
    }

    /// A custom command that ignores its stdin and prints a message.
    fn printing_command(text: &str) -> String {
        if cfg!(windows) {
            format!("cmd /c echo {text}")
        } else {
            format!("sh -c 'cat >/dev/null; echo {text}'")
        }
    }

    #[test]
    fn a_custom_command_gets_the_prompt_and_its_answer_is_cleaned() {
        let fx = staged_fixture();
        let cancel = AtomicBool::new(false);
        let req = custom(&printing_command("fix: handle two lines"));
        let msg = generate(fx.path_str(), &req, &cancel).unwrap();
        assert_eq!(msg.summary, "fix: handle two lines");
        assert_eq!(msg.body, "");
        assert!(!msg.summarized);
    }

    #[test]
    fn a_custom_command_receives_the_staged_diff_on_stdin() {
        let fx = staged_fixture();
        let cancel = AtomicBool::new(false);
        // Echo the prompt back: the "message" is then the first line of the prompt.
        let command = if cfg!(windows) { "findstr ^" } else { "cat" };
        let msg = generate(fx.path_str(), &custom(command), &cancel).unwrap();
        assert!(msg.summary.starts_with("You write Git commit messages"));
        // The echoed diff is cut off by the sanitizer.
        assert!(!msg.body.contains("+two"));
        assert!(msg.body.contains("- feat: first"));
    }

    /// Real run against a local Ollama: `cargo test ollama_end_to_end -- --ignored --nocapture`.
    /// Set `GITPURR_E2E_MODEL` to pick the model (default: the first installed one).
    #[test]
    #[ignore = "needs a running Ollama with a model"]
    fn ollama_end_to_end() {
        let fx = staged_fixture();
        let cancel = AtomicBool::new(false);
        let req = GenerateRequest {
            provider: ProviderId::Ollama,
            model: std::env::var("GITPURR_E2E_MODEL").ok(),
            base_url: None,
            custom_command: None,
            language: Language::Auto,
        };
        let msg = generate(fx.path_str(), &req, &cancel).unwrap();
        println!("SUBJECT: {}\nBODY: {}", msg.summary, msg.body);
        assert!(!msg.summary.is_empty());
    }

    #[test]
    fn nothing_staged_is_an_error() {
        let fx = Fixture::new();
        fx.commit("a.txt", "one\n", "first");
        let cancel = AtomicBool::new(false);
        let err = generate(fx.path_str(), &custom("anything"), &cancel).unwrap_err();
        assert!(matches!(err, AppError::Other(m) if m.contains("no staged")));
    }

    #[test]
    fn empty_output_is_reported() {
        let fx = staged_fixture();
        let cancel = AtomicBool::new(false);
        let command = if cfg!(windows) {
            "cmd /c rem"
        } else {
            "sh -c 'cat >/dev/null'"
        };
        let err = generate(fx.path_str(), &custom(command), &cancel).unwrap_err();
        assert!(matches!(err, AppError::AiEmpty(_)), "{err:?}");
    }

    #[test]
    fn a_failing_command_surfaces_its_error() {
        let fx = staged_fixture();
        let cancel = AtomicBool::new(false);
        let command = if cfg!(windows) {
            "cmd /c exit 3"
        } else {
            "sh -c 'cat >/dev/null; echo boom >&2; exit 3'"
        };
        let err = generate(fx.path_str(), &custom(command), &cancel).unwrap_err();
        assert!(matches!(err, AppError::Other(_)), "{err:?}");
    }

    #[test]
    fn an_invalid_custom_command_is_rejected() {
        let fx = staged_fixture();
        let cancel = AtomicBool::new(false);
        assert!(generate(fx.path_str(), &custom("  "), &cancel).is_err());
        assert!(generate(fx.path_str(), &custom("echo \"open"), &cancel).is_err());
    }
}
