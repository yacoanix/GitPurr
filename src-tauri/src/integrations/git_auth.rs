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
//!
//! When an account applies but the keychain fails or never answers, git still runs without
//! injected credentials (the user's own helper may work). [`Credentials::conclude`] only blames
//! the keychain when git then fails for lack of credentials.

use super::store::{self, SecretBackend};
use super::{Account, ProviderKind, Secret};
use crate::error::{AppError, AppResult};
use crate::recent::now_secs;
use std::sync::Arc;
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

/// Replaces git's "no credentials" error when the keychain is the reason there were none.
const KEYCHAIN_UNAVAILABLE: &str = if cfg!(target_os = "linux") {
    "the system keychain is locked or not responding, so the stored sign-in could not be read"
} else {
    "the system keychain did not respond, so the stored sign-in could not be read"
};

/// What the credential lookup for one network git command produced.
#[derive(Debug, Default)]
pub struct Credentials {
    /// Credentials to inject, when a connected account applies and its secret was read.
    pub auth: Option<GitAuth>,
    /// An account applies but the keychain errored or did not answer while reading its secret.
    keychain_unavailable: bool,
}

impl Credentials {
    fn from_auth(auth: GitAuth) -> Self {
        Self {
            auth: Some(auth),
            keychain_unavailable: false,
        }
    }

    fn unavailable(keychain_unavailable: bool) -> Self {
        Self {
            auth: None,
            keychain_unavailable,
        }
    }

    /// Final word on the result of the git command run with these credentials: scrubs the
    /// token, and reports the keychain when git failed for lack of the secret it holds.
    pub fn conclude(&self, result: AppResult<String>) -> AppResult<String> {
        result.map_err(|e| {
            let e = match &self.auth {
                Some(auth) => auth.redact(e),
                None => e,
            };
            match e {
                AppError::Git(m)
                    if self.keychain_unavailable
                        && crate::git::remote::is_http_auth_failure(&m) =>
                {
                    crate::diag::warn(&format!("git failed without the stored sign-in: {m}"));
                    AppError::SecretStorage(KEYCHAIN_UNAVAILABLE.into())
                }
                other => other,
            }
        })
    }
}

/// A backend that records whether a keychain call is in progress, so a lookup that times out
/// can tell a silent keychain from a slow OAuth refresh.
struct Watched<B> {
    inner: B,
    in_keychain: Arc<AtomicBool>,
}

impl<B> Watched<B> {
    fn watch<T>(&self, call: impl FnOnce(&B) -> T) -> T {
        self.in_keychain.store(true, Ordering::SeqCst);
        let result = call(&self.inner);
        self.in_keychain.store(false, Ordering::SeqCst);
        result
    }
}

impl<B: SecretBackend> SecretBackend for Watched<B> {
    fn get(&self, id: &str) -> AppResult<Option<Secret>> {
        self.watch(|b| b.get(id))
    }

    fn set(&self, id: &str, secret: &Secret) -> AppResult<()> {
        self.watch(|b| b.set(id, secret))
    }

    fn delete(&self, id: &str) -> AppResult<()> {
        self.watch(|b| b.delete(id))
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
) -> AppResult<Credentials> {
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
/// naming it; any other failure yields no credentials, so git runs as it would without us (and
/// a keychain failure is remembered).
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
) -> AppResult<Credentials> {
    let Some(account) = select_account_preferring(accounts, url, preferred) else {
        return Ok(Credentials::default());
    };
    let secret = match backend.get(&account.id) {
        Ok(Some(secret)) => secret,
        Ok(None) => return Ok(Credentials::default()),
        Err(e) => return Ok(Credentials::unavailable(store::is_keychain_failure(&e))),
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
        // Saving the refreshed token is a keychain call too.
        Err(e) => return Ok(Credentials::unavailable(store::is_keychain_failure(&e))),
    };
    let user = account.provider.implementation().git_username(account);
    Ok(Credentials::from_auth(GitAuth::new(
        exe,
        &account.host,
        &user,
        secret.token(),
    )))
}

/// Credentials for a clone/fetch/push of `url`, when an account applies. Failures (no config
/// dir, keychain locked, network down while refreshing) quietly yield no credentials: git then
/// behaves exactly as before. The exception is an OAuth login that can no longer be refreshed,
/// which fails with `OAuthReauth` so the user is asked to sign in again.
pub fn for_url(url: &str) -> AppResult<Credentials> {
    let url = url.to_string();
    lookup(
        LOOKUP_TIMEOUT,
        crate::git::remote::current_cancel().as_deref(),
        store::KeyringBackend,
        move |backend| for_url_unbounded(backend, &url, None),
    )
}

fn for_url_unbounded<B: SecretBackend>(
    backend: &B,
    url: &str,
    preferred: Option<&str>,
) -> AppResult<Credentials> {
    if parse_https_url(url).is_none() {
        return Ok(Credentials::default());
    }
    let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|e| e.to_str().map(str::to_string))
    else {
        return Ok(Credentials::default());
    };
    // Hosts are stored normalized and `parse_https_url` lowercases the URL's, so they compare.
    let Ok(accounts) = store::global() else {
        return Ok(Credentials::default());
    };
    build(&accounts.list(), backend, url, preferred, &exe)
}

/// Credentials for a network command run in the repository at `path`. Remotes named in `args`
/// are considered first; otherwise every remote is (`fetch --all`, a default `pull`).
pub fn for_repo(path: &str, args: &[&str]) -> AppResult<Credentials> {
    let path = path.to_string();
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    lookup(
        LOOKUP_TIMEOUT,
        crate::git::remote::current_cancel().as_deref(),
        store::KeyringBackend,
        move |backend| {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            for_repo_unbounded(backend, &path, &refs)
        },
    )
}

/// How long a credential lookup (keychain read, OAuth refresh) may take before git runs
/// without injected credentials. A locked or unanswered Secret Service never returns.
pub const LOOKUP_TIMEOUT: Duration = Duration::from_secs(12);

/// [`bounded`] credential lookup. A timeout counts as a keychain failure only when it happened
/// inside a keychain call.
fn lookup<B: SecretBackend + Send + 'static>(
    timeout: Duration,
    cancel: Option<&AtomicBool>,
    backend: B,
    f: impl FnOnce(&Watched<B>) -> AppResult<Credentials> + Send + 'static,
) -> AppResult<Credentials> {
    let in_keychain = Arc::new(AtomicBool::new(false));
    let watched = Watched {
        inner: backend,
        in_keychain: in_keychain.clone(),
    };
    bounded(
        timeout,
        cancel,
        move || Credentials::unavailable(in_keychain.load(Ordering::SeqCst)),
        move || f(&watched),
    )
}

/// Runs `f` on a worker thread and waits at most `timeout`. On timeout the worker is abandoned
/// and the result is `on_timeout()` (git then uses its own credential helpers); when `cancel`
/// is set meanwhile the result is `Cancelled`.
fn bounded<T: Default + Send + 'static>(
    timeout: Duration,
    cancel: Option<&AtomicBool>,
    on_timeout: impl FnOnce() -> T,
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    let deadline = Instant::now() + timeout;
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => return Ok(T::default()),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            return Err(AppError::Cancelled("cancelled".into()));
        }
        if Instant::now() >= deadline {
            crate::diag::warn(
                "credential lookup timed out; running git without injected credentials",
            );
            return Ok(on_timeout());
        }
    }
}

fn for_repo_unbounded<B: SecretBackend>(
    backend: &B,
    path: &str,
    args: &[&str],
) -> AppResult<Credentials> {
    let mut found = Credentials::default();
    let Ok(repo) = git2::Repository::open(path) else {
        return Ok(found);
    };
    let Ok(names) = repo.remotes() else {
        return Ok(found);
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
        let credentials = for_url_unbounded(backend, &url, binding.as_deref())?;
        found.keychain_unavailable |= credentials.keychain_unavailable;
        if credentials.auth.is_some() {
            found.auth = credentials.auth;
            break;
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::super::store::tests::MemoryBackend;
    use super::super::{AuthKind, ProviderKind};
    use super::*;

    #[test]
    fn bounded_falls_back_when_the_lookup_hangs() {
        let started = Instant::now();
        let r = bounded(
            Duration::from_millis(150),
            None,
            || 2,
            || {
                std::thread::sleep(Duration::from_secs(3));
                Ok(1u8)
            },
        );
        assert!(matches!(r, Ok(2)));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn bounded_returns_the_result_and_errors_of_a_fast_lookup() {
        assert_eq!(
            bounded(Duration::from_secs(5), None, || 0, || Ok(7u8)).unwrap(),
            7
        );
        let r = bounded::<u8>(
            Duration::from_secs(5),
            None,
            || 0,
            || Err(AppError::OAuthReauth("x".into())),
        );
        assert!(matches!(r, Err(AppError::OAuthReauth(_))));
    }

    #[test]
    fn bounded_honors_cancellation() {
        let flag = AtomicBool::new(true);
        let r = bounded(
            Duration::from_secs(5),
            Some(&flag),
            || 0,
            || {
                std::thread::sleep(Duration::from_secs(3));
                Ok(0u8)
            },
        );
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
        .auth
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
            .auth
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
        let credentials = result.unwrap();
        assert!(credentials.auth.is_none());
        // A network problem is not the keychain's fault.
        assert!(!credentials.keychain_unavailable);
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
        .auth
        .unwrap();
        let env: std::collections::HashMap<_, _> = auth.env().into_iter().collect();
        assert_eq!(env["GIT_ASKPASS"], "/bin/gitpurr");
        assert_eq!(env[ENV_USER], "alice");
        assert_eq!(env[ENV_TOKEN], "s3cret");
        assert_eq!(env[ENV_HOST], "github.com");
        assert!(!GitAuth::config_args().iter().any(|a| a.contains("s3cret")));
        // No stored secret: behave as if no account matched.
        let missing = build(
            &list,
            &MemoryBackend::default(),
            "https://github.com/o/r",
            None,
            "x",
        )
        .unwrap();
        assert!(missing.auth.is_none());
        assert!(!missing.keychain_unavailable);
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
            .auth
            .unwrap();
        let env: std::collections::HashMap<_, _> = auth.env().into_iter().collect();
        assert_eq!(env[ENV_USER], "x-bitbucket-api-token-auth");
    }

    const NO_PASSWORD: &str = "fatal: could not read Password for \
        'https://bob@bitbucket.org': terminal prompts disabled";

    /// A keychain whose reads fail with `error`, or hang when there is none.
    struct DeadKeychain(Option<&'static str>);

    impl SecretBackend for DeadKeychain {
        fn get(&self, _: &str) -> AppResult<Option<Secret>> {
            match self.0 {
                Some(message) => Err(AppError::SecretStorage(message.into())),
                None => {
                    std::thread::sleep(Duration::from_secs(3));
                    Ok(None)
                }
            }
        }
        fn set(&self, _: &str, _: &Secret) -> AppResult<()> {
            Ok(())
        }
        fn delete(&self, _: &str) -> AppResult<()> {
            Ok(())
        }
    }

    fn bitbucket() -> Vec<Account> {
        vec![acct(
            ProviderKind::Bitbucket,
            "bitbucket.org",
            "bob",
            true,
            true,
        )]
    }

    fn conclude(credentials: &Credentials, stderr: &str) -> AppError {
        credentials
            .conclude(Err(AppError::Git(stderr.into())))
            .unwrap_err()
    }

    #[test]
    fn a_keychain_error_is_reported_only_when_git_lacks_credentials() {
        let url = "https://bitbucket.org/w/r.git";
        let backend = DeadKeychain(Some("boom"));
        let credentials = build(&bitbucket(), &backend, url, None, "x").unwrap();
        assert!(credentials.auth.is_none());
        let err = conclude(&credentials, NO_PASSWORD);
        assert!(
            matches!(&err, AppError::SecretStorage(m) if m == KEYCHAIN_UNAVAILABLE),
            "{err:?}"
        );
        let other = conclude(&credentials, "fatal: couldn't find remote ref nope");
        assert!(matches!(other, AppError::Git(m) if m.ends_with("ref nope")));
        assert_eq!(credentials.conclude(Ok("done".into())).unwrap(), "done");
        let cancelled = credentials.conclude(Err(AppError::Cancelled("c".into())));
        assert!(matches!(cancelled, Err(AppError::Cancelled(_))));
        // No account for the host: the keychain is never involved.
        let url = "https://github.com/o/r";
        let unrelated = build(&bitbucket(), &backend, url, None, "x").unwrap();
        assert!(matches!(
            conclude(&unrelated, NO_PASSWORD),
            AppError::Git(_)
        ));
    }

    #[test]
    fn a_missing_or_unreadable_secret_is_not_a_locked_keychain() {
        let url = "https://bitbucket.org/w/r.git";
        let missing = build(&bitbucket(), &MemoryBackend::default(), url, None, "x").unwrap();
        assert!(matches!(conclude(&missing, NO_PASSWORD), AppError::Git(_)));
        let backend = DeadKeychain(Some(store::UNREADABLE_SECRET));
        let corrupt = build(&bitbucket(), &backend, url, None, "x").unwrap();
        assert!(matches!(conclude(&corrupt, NO_PASSWORD), AppError::Git(_)));
    }

    /// A lookup against `backend` whose refresh takes `refresh_time`, abandoned after 200 ms.
    fn timed_lookup<B: SecretBackend + Send + 'static>(
        backend: B,
        refresh_time: Duration,
    ) -> Credentials {
        let refresh = move |_: &Account, _: &Secret| {
            std::thread::sleep(refresh_time);
            Ok(None)
        };
        lookup(Duration::from_millis(200), None, backend, move |backend| {
            let url = "https://bitbucket.org/w/r.git";
            let list = bitbucket();
            build_with(&list, backend, url, None, "x", 9_999, &refresh, &|_| {})
        })
        .unwrap()
    }

    #[test]
    fn a_timeout_in_the_keychain_blames_the_keychain() {
        let credentials = timed_lookup(DeadKeychain(None), Duration::ZERO);
        assert!(matches!(
            conclude(&credentials, NO_PASSWORD),
            AppError::SecretStorage(_)
        ));
    }

    #[test]
    fn a_timeout_in_the_oauth_refresh_does_not_blame_the_keychain() {
        struct Expired;
        impl SecretBackend for Expired {
            fn get(&self, _: &str) -> AppResult<Option<Secret>> {
                Ok(Some(Secret::OAuth {
                    access_token: "stale".into(),
                    refresh_token: Some("r".into()),
                    expires_at: Some(10_000),
                    scopes: vec![],
                }))
            }
            fn set(&self, _: &str, _: &Secret) -> AppResult<()> {
                Ok(())
            }
            fn delete(&self, _: &str) -> AppResult<()> {
                Ok(())
            }
        }
        let credentials = timed_lookup(Expired, Duration::from_secs(3));
        assert!(credentials.auth.is_none());
        assert!(matches!(
            conclude(&credentials, NO_PASSWORD),
            AppError::Git(_)
        ));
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
