//! Askpass mode of the GitPurr executable (see [`super::git_auth`] for why it exists).
//!
//! Git runs `$GIT_ASKPASS "<prompt>"` and reads the answer from stdout. The prompts look like
//! `Username for 'https://github.com': ` and `Password for 'https://user@github.com': `.

use super::git_auth::{ENV_HOST, ENV_TOKEN, ENV_USER};

/// Answer to a git prompt, or `None` when it is not for `host` (a submodule or redirect on
/// another server must not receive this account's token) or not a credential prompt.
pub fn answer(prompt: &str, host: &str, user: &str, token: &str) -> Option<String> {
    let lower = prompt.to_ascii_lowercase();
    if host.is_empty()
        || !lower.contains(&format!("//{}'", host.to_ascii_lowercase()))
            && !lower.contains(&format!("@{}'", host.to_ascii_lowercase()))
    {
        return None;
    }
    if lower.starts_with("username") {
        Some(user.to_string())
    } else if lower.starts_with("password") {
        Some(token.to_string())
    } else {
        None
    }
}

/// When the process was started by git as an askpass helper, answers and returns `true` (the
/// caller must then exit). A normal launch has no token in its environment.
pub fn run_if_requested() -> bool {
    let Some(token) = std::env::var_os(ENV_TOKEN) else {
        return false;
    };
    let Some(prompt) = std::env::args().nth(1) else {
        return false;
    };
    let host = std::env::var(ENV_HOST).unwrap_or_default();
    let user = std::env::var(ENV_USER).unwrap_or_default();
    let token = token.to_string_lossy();
    match answer(&prompt, &host, &user, &token) {
        Some(reply) => {
            println!("{reply}");
        }
        // An empty answer makes git fail with an authentication error instead of hanging.
        None => println!(),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_user_and_password_prompts_for_the_host() {
        let u = "Username for 'https://github.com': ";
        let p = "Password for 'https://alice@github.com': ";
        assert_eq!(
            answer(u, "github.com", "alice", "tok").as_deref(),
            Some("alice")
        );
        assert_eq!(
            answer(p, "github.com", "alice", "tok").as_deref(),
            Some("tok")
        );
        assert_eq!(
            answer(p, "GitHub.com", "alice", "tok").as_deref(),
            Some("tok")
        );
    }

    #[test]
    fn refuses_other_hosts_and_other_prompts() {
        let p = "Password for 'https://evil.example': ";
        assert_eq!(answer(p, "github.com", "alice", "tok"), None);
        assert_eq!(
            answer("Enter passphrase for key", "github.com", "a", "t"),
            None
        );
        assert_eq!(
            answer("Password for 'https://github.com': ", "", "a", "t"),
            None
        );
    }
}
