//! Credentials of connected accounts for one network git command.
//!
//! Mechanism: the command runs with `-c credential.helper=` (which resets every configured
//! helper for this single invocation, so the user's git config is never modified) and with
//! `GIT_ASKPASS` pointing at the GitPurr executable itself. When git needs a user name or a
//! password it spawns GitPurr in askpass mode ([`super::askpass`]), which answers from
//! environment variables. Why not a credential helper: a helper is a shell command line that
//! git re-parses (quoting differs between Git for Windows and Linux, paths with spaces), while
//! `GIT_ASKPASS` takes a bare executable path on both. The token travels only through the
//! environment of the git process: never on a command line, in git config or in a file, and
//! error messages are scrubbed with [`GitAuth::redact`].
//!
//! SSH remotes and hosts without a matching account are left to the system as before.

use super::store::{self, SecretBackend};
use super::{Account, ProviderKind, Secret};
use crate::error::{AppError, AppResult};
use crate::recent::now_secs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

pub const ENV_HOST: &str = "GITPURR_ASKPASS_HOST";
pub const ENV_USER: &str = "GITPURR_ASKPASS_USER";
pub const ENV_TOKEN: &str = "GITPURR_ASKPASS_TOKEN";

/// Extra arguments and environment for one git invocation.
#[derive(Debug, Clone)]
pub struct GitAuth {
    env: Vec<(String, String)>,
    token: String,
}

impl GitAuth {
    fn new(exe: &str, host: &str, user: &str, token: &str) -> Self {
        Self {
            env: vec![
                ("GIT_ASKPASS".into(), exe.into()),
                (ENV_HOST.into(), host.into()),
                (ENV_USER.into(), user.into()),
                (ENV_TOKEN.into(), token.into()),
            ],
            token: token.to_string(),
        }
    }

    /// Arguments placed before the git subcommand.
    pub fn config_args() -> [&'static str; 2] {
        ["-c", "credential.helper="]
    }

    pub fn env(&self) -> Vec<(&str, &str)> {
        self.env
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect()
    }

    /// Removes the token from an error before it can reach the UI.
    pub fn redact(&self, err: AppError) -> AppError {
        let clean = |m: String| {
            if self.token.is_empty() {
                m
            } else {
                m.replace(&self.token, "***")
            }
        };
        match err {
            AppError::Git(m) => AppError::Git(clean(m)),
            AppError::Auth(m) => AppError::Auth(clean(m)),
            AppError::Other(m) => AppError::Other(clean(m)),
            AppError::Timeout(m) => AppError::Timeout(clean(m)),
            AppError::PushRejected(m) => AppError::PushRejected(clean(m)),
            AppError::PullNeedsStrategy(m) => AppError::PullNeedsStrategy(clean(m)),
            other => other,
        }
    }
}

/// `(host[:port], user)` of an `http(s)://[user[:pw]@]host[:port]/...` URL.
pub fn parse_https_url(url: &str) -> Option<(String, Option<String>)> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let (userinfo, host) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, authority),
    };
    if host.is_empty() {
        return None;
    }
    let user = userinfo
        .map(|u| u.split(':').next().unwrap_or(""))
        .filter(|u| !u.is_empty())
        .map(str::to_string);
    Some((host.to_ascii_lowercase(), user))
}

/// The account that should authenticate `url`: it must be enabled for git and live on the same
/// host; the one named in the URL wins, then the default, then the first.
#[cfg(test)]
pub fn select_account<'a>(accounts: &'a [Account], url: &str) -> Option<&'a Account> {
    select_account_preferring(accounts, url, None)
}

/// [`select_account`] for a repository: the account it is bound to (`preferred`, an id) wins
/// over everything else, provided it is on the same host and enabled for git.
pub fn select_account_preferring<'a>(
    accounts: &'a [Account],
    url: &str,
    preferred: Option<&str>,
) -> Option<&'a Account> {
    let (host, user) = parse_https_url(url)?;
    let candidates: Vec<&Account> = accounts
        .iter()
        .filter(|a| a.use_for_git && a.host == host)
        .collect();
    preferred
        .and_then(|id| candidates.iter().find(|a| a.id == id))
        .or_else(|| {
            user.as_ref().and_then(|u| {
                candidates
                    .iter()
                    .find(|a| a.username.eq_ignore_ascii_case(u))
            })
        })
        .or_else(|| candidates.iter().find(|a| a.is_default))
        .or_else(|| candidates.first())
        .copied()
}

fn build<B: SecretBackend>(
    accounts: &[Account],
    backend: &B,
    url: &str,
    preferred: Option<&str>,
    exe: &str,
) -> AppResult<Option<GitAuth>> {
    let mark = |a: &Account| {
        if let Ok(s) = store::global() {
            let _ = s.set_needs_reauth(&a.id, true);
        }
    };
    build_with(
        accounts,
        backend,
        url,
        preferred,
        exe,
        now_secs(),
        &|a, s| a.provider.implementation().refresh_oauth(a, s),
        &mark,
    )
}

fn provider_name(account: &Account) -> &'static str {
    match account.provider {
        ProviderKind::Github => "GitHub",
        ProviderKind::Gitlab => "GitLab",
        ProviderKind::Bitbucket => "Bitbucket",
    }
}

/// [`build`] with the clock, the provider refresh and the "needs a new sign-in" marker injected.
/// A refresh the provider refuses (`OAuthReauth`) marks the account and fails with a message
/// naming it; any other failure yields no credentials, so git runs as it would without us.
#[allow(clippy::too_many_arguments)]
fn build_with<B: SecretBackend>(
    accounts: &[Account],
    backend: &B,
    url: &str,
    preferred: Option<&str>,
    exe: &str,
    now: u64,
    refresh: &dyn Fn(&Account, &Secret) -> AppResult<Option<Secret>>,
    mark_reauth: &dyn Fn(&Account),
) -> AppResult<Option<GitAuth>> {
    let Some(account) = select_account_preferring(accounts, url, preferred) else {
        return Ok(None);
    };
    let Some(secret) = backend.get(&account.id).ok().flatten() else {
        return Ok(None);
    };
    let secret = match store::refreshed_with(backend, account, secret, now, refresh) {
        Ok(secret) => secret,
        Err(AppError::OAuthReauth(_)) => {
            mark_reauth(account);
            return Err(AppError::OAuthReauth(format!(
                "Your {} sign-in for @{} expired, sign in again",
                provider_name(account),
                account.username
            )));
        }
        Err(_) => return Ok(None),
    };
    let user = account.provider.implementation().git_username(account);
    Ok(Some(GitAuth::new(
        exe,
        &account.host,
        &user,
        secret.token(),
    )))
}

/// Credentials for a clone/fetch/push of `url`, when an account applies. Failures (no config
/// dir, keychain locked, network down while refreshing) quietly yield `None`: git then behaves
/// exactly as before. The exception is an OAuth login that can no longer be refreshed, which
/// fails with `OAuthReauth` so the user is asked to sign in again.
pub fn for_url(url: &str) -> AppResult<Option<GitAuth>> {
    let url = url.to_string();
    bounded(
        LOOKUP_TIMEOUT,
        crate::git::remote::current_cancel().as_deref(),
        move || for_url_unbounded(&url, None),
    )
}

fn for_url_unbounded(url: &str, preferred: Option<&str>) -> AppResult<Option<GitAuth>> {
    if parse_https_url(url).is_none() {
        return Ok(None);
    }
    let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|e| e.to_str().map(str::to_string))
    else {
        return Ok(None);
    };
    // Hosts are stored normalized and `parse_https_url` lowercases the URL's, so they compare.
    let Ok(store) = store::global() else {
        return Ok(None);
    };
    build(&store.list(), &store::KeyringBackend, url, preferred, &exe)
}

/// Credentials for a network command run in the repository at `path`. Remotes named in `args`
/// are considered first; otherwise every remote is (`fetch --all`, a default `pull`).
pub fn for_repo(path: &str, args: &[&str]) -> AppResult<Option<GitAuth>> {
    let path = path.to_string();
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    bounded(
        LOOKUP_TIMEOUT,
        crate::git::remote::current_cancel().as_deref(),
        move || {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            for_repo_unbounded(&path, &refs)
        },
    )
}

/// How long a credential lookup (keychain read, OAuth refresh) may take before git runs
/// without injected credentials. A locked or unanswered Secret Service never returns.
pub const LOOKUP_TIMEOUT: Duration = Duration::from_secs(12);

/// Runs `f` on a worker thread and waits at most `timeout`. On timeout the worker is abandoned
/// and the result is `Ok(None)` (git then uses its own credential helpers); when `cancel` is
/// set meanwhile the result is `Cancelled`.
fn bounded<T: Send + 'static>(
    timeout: Duration,
    cancel: Option<&AtomicBool>,
    f: impl FnOnce() -> AppResult<Option<T>> + Send + 'static,
) -> AppResult<Option<T>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    let deadline = Instant::now() + timeout;
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            return Err(AppError::Cancelled("cancelled".into()));
        }
        if Instant::now() >= deadline {
            crate::diag::warn(
                "credential lookup timed out; running git without injected credentials",
            );
            return Ok(None);
        }
    }
}

fn for_repo_unbounded(path: &str, args: &[&str]) -> AppResult<Option<GitAuth>> {
    let Ok(repo) = git2::Repository::open(path) else {
        return Ok(None);
    };
    let Ok(names) = repo.remotes() else {
        return Ok(None);
    };
    // The account the user bound this repository to wins over the host default.
    let binding = super::hosting::read_binding(&repo);
    let names: Vec<&str> = names.iter().flatten().flatten().collect();
    let mentioned: Vec<&str> = names.iter().copied().filter(|n| args.contains(n)).collect();
    let chosen = if mentioned.is_empty() {
        names
    } else {
        mentioned
    };
    for name in chosen {
        let Some(url) = repo
            .find_remote(name)
            .ok()
            .and_then(|r| r.url().ok().map(str::to_string))
        else {
            continue;
        };
        if let Some(auth) = for_url_unbounded(&url, binding.as_deref())? {
            return Ok(Some(auth));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::super::store::tests::MemoryBackend;
    use super::super::{AuthKind, ProviderKind};
    use super::*;

    #[test]
    fn bounded_falls_back_when_the_lookup_hangs() {
        let started = Instant::now();
        let r = bounded::<u8>(Duration::from_millis(150), None, || {
            std::thread::sleep(Duration::from_secs(3));
            Ok(Some(1))
        });
        assert!(matches!(r, Ok(None)));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn bounded_returns_the_result_and_errors_of_a_fast_lookup() {
        assert_eq!(
            bounded(Duration::from_secs(5), None, || Ok(Some(7))).unwrap(),
            Some(7)
        );
        let r = bounded::<u8>(Duration::from_secs(5), None, || {
            Err(AppError::OAuthReauth("x".into()))
        });
        assert!(matches!(r, Err(AppError::OAuthReauth(_))));
    }

    #[test]
    fn bounded_honors_cancellation() {
        let flag = AtomicBool::new(true);
        let r = bounded::<u8>(Duration::from_secs(5), Some(&flag), || {
            std::thread::sleep(Duration::from_secs(3));
            Ok(None)
        });
        assert!(matches!(r, Err(AppError::Cancelled(_))));
    }

    fn acct(provider: ProviderKind, host: &str, user: &str, default: bool, git: bool) -> Account {
        Account {
            id: format!("{}:{host}:{user}", provider.as_str()),
            provider,
            host: host.into(),
            username: user.into(),
            display_name: user.into(),
            avatar_url: None,
            created_at: 0,
            use_for_git: git,
            is_default: default,
            auth_kind: AuthKind::Token,
            needs_reauth: false,
            commit_identity: None,
        }
    }

    #[test]
    fn parses_https_urls_only() {
        assert_eq!(
            parse_https_url("https://Bob@GitHub.com/a/b.git"),
            Some(("github.com".into(), Some("Bob".into())))
        );
        assert_eq!(
            parse_https_url("https://git.corp:8443/x"),
            Some(("git.corp:8443".into(), None))
        );
        assert_eq!(
            parse_https_url("https://u:pw@h/x"),
            Some(("h".into(), Some("u".into())))
        );
        for no in [
            "git@github.com:a/b.git",
            "ssh://git@github.com/a/b",
            "/srv/repo",
            "https:///x",
        ] {
            assert_eq!(parse_https_url(no), None, "{no}");
        }
    }

    #[test]
    fn selects_by_url_user_then_default_then_first() {
        let list = vec![
            acct(ProviderKind::Github, "github.com", "alice", false, true),
            acct(ProviderKind::Github, "github.com", "bob", true, true),
            acct(ProviderKind::Github, "github.com", "carol", false, false),
            acct(ProviderKind::Gitlab, "gitlab.com", "dave", false, true),
        ];
        let pick = |url: &str| select_account(&list, url).map(|a| a.username.as_str());
        assert_eq!(pick("https://github.com/o/r.git"), Some("bob"));
        assert_eq!(pick("https://Alice@github.com/o/r.git"), Some("alice"));
        // carol has git disabled, so the URL user is ignored and the default applies.
        assert_eq!(pick("https://carol@github.com/o/r.git"), Some("bob"));
        assert_eq!(pick("https://gitlab.com/o/r.git"), Some("dave"));
        assert_eq!(pick("https://bitbucket.org/o/r.git"), None);
        assert_eq!(pick("git@github.com:o/r.git"), None);
    }

    #[test]
    fn a_bound_account_beats_the_url_user_and_the_default() {
        let list = vec![
            acct(ProviderKind::Github, "github.com", "alice", false, true),
            acct(ProviderKind::Github, "github.com", "bob", true, true),
            acct(ProviderKind::Github, "github.com", "carol", false, true),
            acct(ProviderKind::Github, "github.com", "dave", false, false),
            acct(ProviderKind::Gitlab, "gitlab.com", "erin", true, true),
        ];
        let pick = |url: &str, bound: Option<&str>| {
            select_account_preferring(&list, url, bound).map(|a| a.username.as_str())
        };
        let carol = Some("github:github.com:carol");
        assert_eq!(pick("https://github.com/o/r", carol), Some("carol"));
        assert_eq!(pick("https://alice@github.com/o/r", carol), Some("carol"));
        // Not usable for this URL (other host, git disabled, unknown): the old order applies.
        let erin = Some("gitlab:gitlab.com:erin");
        assert_eq!(pick("https://github.com/o/r", erin), Some("bob"));
        let dave = Some("github:github.com:dave");
        assert_eq!(pick("https://alice@github.com/o/r", dave), Some("alice"));
        assert_eq!(pick("https://github.com/o/r", Some("nope")), Some("bob"));
        assert_eq!(pick("https://github.com/o/r", None), Some("bob"));
    }

    #[test]
    fn disabled_accounts_are_never_used() {
        let list = vec![acct(ProviderKind::Github, "github.com", "a", true, false)];
        assert!(select_account(&list, "https://github.com/o/r").is_none());
    }

    #[test]
    fn expired_gitlab_oauth_token_is_refreshed_and_used_with_oauth2() {
        let mut account = acct(ProviderKind::Gitlab, "gitlab.com", "bob", true, true);
        account.auth_kind = AuthKind::Oauth;
        let list = vec![account];
        let backend = MemoryBackend::default();
        let old = Secret::OAuth {
            access_token: "stale".into(),
            refresh_token: Some("r1".into()),
            expires_at: Some(10_000),
            scopes: vec![],
        };
        backend.set(&list[0].id, &old).unwrap();
        let fresh = Secret::OAuth {
            access_token: "fresh".into(),
            refresh_token: Some("r2".into()),
            expires_at: Some(99_999),
            scopes: vec![],
        };
        let refresh = |_: &Account, _: &Secret| Ok(Some(fresh.clone()));
        let url = "https://gitlab.com/o/r.git";
        // Inside the margin: the new token is used and saved.
        let none = |_: &Account| {};
        let auth = build_with(
            &list, &backend, url, None, "/bin/gp", 9_950, &refresh, &none,
        )
        .unwrap()
        .unwrap();
        let env: std::collections::HashMap<_, _> = auth.env().into_iter().collect();
        assert_eq!(env[ENV_USER], "oauth2");
        assert_eq!(env[ENV_TOKEN], "fresh");
        assert_eq!(backend.get(&list[0].id).unwrap(), Some(fresh.clone()));
        // Far from expiry the stored token is used untouched, even if refreshing would fail.
        backend.set(&list[0].id, &old).unwrap();
        let refuse = |_: &Account, _: &Secret| Err(AppError::OAuthReauth("x".into()));
        let auth = build_with(&list, &backend, url, None, "/bin/gp", 1, &refuse, &none)
            .unwrap()
            .unwrap();
        let env: std::collections::HashMap<_, _> = auth.env().into_iter().collect();
        assert_eq!(env[ENV_TOKEN], "stale");
    }

    #[test]
    fn refused_refresh_marks_the_account_and_fails_naming_it() {
        let mut account = acct(ProviderKind::Gitlab, "gitlab.com", "bob", true, true);
        account.auth_kind = AuthKind::Oauth;
        let list = vec![account];
        let backend = MemoryBackend::default();
        let old = Secret::OAuth {
            access_token: "stale".into(),
            refresh_token: Some("r1".into()),
            expires_at: Some(10_000),
            scopes: vec![],
        };
        backend.set(&list[0].id, &old).unwrap();
        let refuse = |_: &Account, _: &Secret| Err(AppError::OAuthReauth("x".into()));
        let marked = std::cell::RefCell::new(Vec::new());
        let mark = |a: &Account| marked.borrow_mut().push(a.id.clone());
        let url = "https://gitlab.com/o/r.git";
        let Err(AppError::OAuthReauth(message)) =
            build_with(&list, &backend, url, None, "/bin/gp", 9_950, &refuse, &mark)
        else {
            panic!("expected a re-sign-in error")
        };
        assert_eq!(
            message,
            "Your GitLab sign-in for @bob expired, sign in again"
        );
        assert_eq!(*marked.borrow(), vec![list[0].id.clone()]);
    }

    #[test]
    fn transient_refresh_failures_fall_back_to_running_git_without_credentials() {
        let mut account = acct(ProviderKind::Gitlab, "gitlab.com", "bob", true, true);
        account.auth_kind = AuthKind::Oauth;
        let list = vec![account];
        let backend = MemoryBackend::default();
        backend
            .set(
                &list[0].id,
                &Secret::OAuth {
                    access_token: "stale".into(),
                    refresh_token: Some("r1".into()),
                    expires_at: Some(10_000),
                    scopes: vec![],
                },
            )
            .unwrap();
        let down = |_: &Account, _: &Secret| Err(AppError::Network("down".into()));
        let marked = std::cell::Cell::new(false);
        let mark = |_: &Account| marked.set(true);
        let url = "https://gitlab.com/o/r.git";
        let result = build_with(&list, &backend, url, None, "/bin/gp", 9_950, &down, &mark);
        assert!(matches!(result, Ok(None)));
        assert!(!marked.get());
    }

    #[test]
    fn builds_env_without_putting_the_token_in_arguments() {
        let list = vec![acct(
            ProviderKind::Github,
            "github.com",
            "alice",
            true,
            true,
        )];
        let backend = MemoryBackend::default();
        backend
            .set(
                &list[0].id,
                &Secret::Token {
                    token: "s3cret".into(),
                    auth_user: None,
                },
            )
            .unwrap();
        let auth = build(
            &list,
            &backend,
            "https://github.com/o/r.git",
            None,
            "/bin/gitpurr",
        )
        .unwrap()
        .unwrap();
        let env: std::collections::HashMap<_, _> = auth.env().into_iter().collect();
        assert_eq!(env["GIT_ASKPASS"], "/bin/gitpurr");
        assert_eq!(env[ENV_USER], "alice");
        assert_eq!(env[ENV_TOKEN], "s3cret");
        assert_eq!(env[ENV_HOST], "github.com");
        assert!(!GitAuth::config_args().iter().any(|a| a.contains("s3cret")));
        // No stored secret: behave as if no account matched.
        assert!(
            build(
                &list,
                &MemoryBackend::default(),
                "https://github.com/o/r",
                None,
                "x"
            )
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn bitbucket_uses_the_fixed_git_user() {
        let list = vec![acct(
            ProviderKind::Bitbucket,
            "bitbucket.org",
            "bob",
            true,
            true,
        )];
        let backend = MemoryBackend::default();
        backend
            .set(
                &list[0].id,
                &Secret::Token {
                    token: "t".into(),
                    auth_user: Some("bob@x.io".into()),
                },
            )
            .unwrap();
        let auth = build(&list, &backend, "https://bitbucket.org/w/r.git", None, "x")
            .unwrap()
            .unwrap();
        let env: std::collections::HashMap<_, _> = auth.env().into_iter().collect();
        assert_eq!(env[ENV_USER], "x-bitbucket-api-token-auth");
    }

    #[test]
    fn redacts_the_token_from_errors() {
        let auth = GitAuth::new("x", "h", "u", "tok-123");
        let AppError::Git(m) = auth.redact(AppError::Git("fatal: bad tok-123 here".into())) else {
            panic!("kind changed");
        };
        assert_eq!(m, "fatal: bad *** here");
        let AppError::Auth(m) = auth.redact(AppError::Auth("tok-123".into())) else {
            panic!("kind changed");
        };
        assert_eq!(m, "***");
    }
}
