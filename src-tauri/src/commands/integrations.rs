//! Commands for the accounts of Git hosting providers.

use tauri::State;

use super::blocking;
use crate::error::{AppError, AppResult};
use crate::integrations::identity;
use crate::integrations::oauth::{self, DeviceCodeInfo, OAuthSessions, SessionFlow};
use crate::integrations::oauth_authcode;
use crate::integrations::oauth_config::{self, OAuthFlow};
use crate::integrations::store::{self, write_guard};
use crate::integrations::{
    self, Account, Namespace, NewRepo, ProviderKind, RepoPage, RepoScope, RepoSort, RepoSummary,
    Secret, normalize_host, token_page_url,
};
use crate::recent::now_secs;

/// Gives a new account its starting commit identity (display name and best verified e-mail).
/// Best effort: any failure just leaves the account without one.
fn with_default_identity(account: Account, secret: &Secret) -> Account {
    if account.commit_identity.is_some() {
        return account;
    }
    let Ok(emails) = identity::fetch_account_emails(&account, secret) else {
        return account;
    };
    let Some(found) = identity::default_identity(&account.display_name, &account.username, &emails)
    else {
        return account;
    };
    let _guard = write_guard();
    match store::global().and_then(|s| s.set_commit_identity(&account.id, Some(found.clone()))) {
        Ok(()) => Account {
            commit_identity: Some(found),
            ..account
        },
        Err(_) => account,
    }
}

#[tauri::command]
pub async fn list_accounts() -> AppResult<Vec<Account>> {
    blocking(|| Ok(store::global()?.list())).await
}

/// Validates the token against the provider and saves the account. For Bitbucket `username` is
/// the Atlassian e-mail used for Basic auth.
#[tauri::command]
pub async fn add_account(
    provider: ProviderKind,
    host: Option<String>,
    username: Option<String>,
    token: String,
) -> AppResult<Account> {
    blocking(move || {
        let host = normalize_host(provider, host.as_deref().unwrap_or(""))?;
        let token = token.trim().to_string();
        if token.is_empty() {
            return Err(AppError::InvalidToken("the token is empty".into()));
        }
        let auth_user = username
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        if provider == ProviderKind::Bitbucket && auth_user.is_none() {
            return Err(AppError::Other(
                "Bitbucket needs the e-mail of your Atlassian account".into(),
            ));
        }
        let secret = Secret::Token {
            token,
            auth_user: if provider == ProviderKind::Bitbucket {
                auth_user
            } else {
                None
            },
        };
        let user = integrations::fetch_user(provider, &host, &secret)?;
        let account = {
            let _guard = write_guard();
            store::global()?.add(provider, &host, &user, &secret)?
        };
        Ok(with_default_identity(account, &secret))
    })
    .await
}

#[tauri::command]
pub async fn remove_account(id: String) -> AppResult<()> {
    blocking(move || {
        let _guard = write_guard();
        store::global()?.remove(&id)
    })
    .await
}

#[tauri::command]
pub async fn set_default_account(id: String) -> AppResult<()> {
    blocking(move || {
        let _guard = write_guard();
        store::global()?.set_default(&id)
    })
    .await
}

#[tauri::command]
pub async fn set_use_for_git(id: String, value: bool) -> AppResult<()> {
    blocking(move || {
        let _guard = write_guard();
        store::global()?.set_use_for_git(&id, value)
    })
    .await
}

/// Repositories of an account; `scope` defaults to everything visible, `query` filters by name,
/// `page` starts at 1.
#[tauri::command]
pub async fn list_account_repos(
    account_id: String,
    query: Option<String>,
    page: Option<u32>,
    scope: Option<RepoScope>,
    sort: Option<RepoSort>,
) -> AppResult<RepoPage> {
    blocking(move || {
        let store = store::global()?;
        let account = store.get(&account_id)?;
        let secret = store.secret(&account_id)?;
        integrations::list_repos(
            &account,
            &secret,
            &scope.unwrap_or(RepoScope::All),
            sort.unwrap_or_default(),
            query.as_deref().unwrap_or(""),
            page.unwrap_or(1),
        )
    })
    .await
}

/// Organizations, groups or workspaces of an account.
#[tauri::command]
pub async fn list_account_namespaces(account_id: String) -> AppResult<Vec<Namespace>> {
    blocking(move || {
        let store = store::global()?;
        let account = store.get(&account_id)?;
        let secret = store.secret(&account_id)?;
        integrations::list_namespaces(&account, &secret)
    })
    .await
}

/// Creates a repository on the provider of an account.
#[tauri::command]
pub async fn create_account_repo(account_id: String, new: NewRepo) -> AppResult<RepoSummary> {
    blocking(move || {
        let store = store::global()?;
        let account = store.get(&account_id)?;
        let secret = store.secret(&account_id)?;
        integrations::create_repo(&account, &secret, &new)
    })
    .await
}

/// Page of the provider where a token can be created, with recommended scopes prefilled.
#[tauri::command]
pub fn account_token_url(provider: ProviderKind, host: Option<String>) -> AppResult<String> {
    let host = normalize_host(provider, host.as_deref().unwrap_or(""))?;
    Ok(token_page_url(provider, &host))
}

// ------------------------------------------------------------------ OAuth sign-in

/// Whether "Sign in with <provider>" works for `host` (a client id is configured and the host
/// supports the device flow).
#[tauri::command]
pub fn oauth_available(provider: ProviderKind, host: Option<String>) -> bool {
    normalize_host(provider, host.as_deref().unwrap_or(""))
        .ok()
        .and_then(|h| oauth_config::config_for(provider, &h))
        .is_some()
}

/// Starts a sign-in. Device flow: returns the code the user types on the provider page.
/// Browser flow: opens the loopback listener and returns the page to open.
#[tauri::command]
pub async fn oauth_start(
    sessions: State<'_, OAuthSessions>,
    provider: ProviderKind,
    host: Option<String>,
) -> AppResult<DeviceCodeInfo> {
    let sessions = sessions.inner().clone();
    blocking(move || {
        let host = normalize_host(provider, host.as_deref().unwrap_or(""))?;
        let cfg = oauth_config::config_for(provider, &host).ok_or_else(|| {
            AppError::OAuthUnavailable("signing in is not available for this host".into())
        })?;
        match cfg.flow {
            OAuthFlow::Device => {
                let code = oauth::request_device_code(&oauth::ReqwestPost, &cfg)?;
                Ok(sessions.start(provider, &host, cfg, code).1)
            }
            OAuthFlow::AuthCode => {
                let auth = oauth_authcode::begin(&cfg, oauth_config::LOOPBACK_PORT)?;
                Ok(sessions.start_auth_code(provider, &host, cfg, auth).1)
            }
        }
    })
    .await
}

/// Waits (polling the provider, or listening for the browser redirect) until the user authorizes
/// `session_id`, then saves the account. Fails with `cancelled`, `oauthExpired` or
/// `oauthDenied` otherwise.
#[tauri::command]
pub async fn oauth_complete(
    sessions: State<'_, OAuthSessions>,
    session_id: String,
) -> AppResult<Account> {
    let sessions = sessions.inner().clone();
    let id = session_id.clone();
    let worker = sessions.clone();
    let result = blocking(move || {
        let session = worker
            .get(&id)
            .ok_or_else(|| AppError::Cancelled("sign-in cancelled".into()))?;
        let cancel = session.cancel.clone();
        let tokens = match &session.flow {
            SessionFlow::Device(code) => oauth::poll_for_token(
                &oauth::ReqwestPost,
                &session.config,
                code,
                &session.cancel,
                &mut |d| oauth::cancellable_sleep(&cancel, d),
                &now_secs,
            )?,
            SessionFlow::AuthCode(auth) => oauth_authcode::complete(
                &oauth_authcode::ReqwestForm,
                &session.config,
                auth,
                &session.cancel,
                now_secs(),
            )?,
        };
        let secret = tokens.into_secret();
        let user = integrations::fetch_user(session.provider, &session.host, &secret)?;
        let account = {
            let _guard = write_guard();
            store::global()?.add(session.provider, &session.host, &user, &secret)?
        };
        Ok(with_default_identity(account, &secret))
    })
    .await;
    sessions.finish(&session_id);
    result
}

/// Stops a sign-in; false when it is not running.
#[tauri::command]
pub fn oauth_cancel(sessions: State<'_, OAuthSessions>, session_id: String) -> bool {
    sessions.cancel(&session_id)
}
