//! Commands for the accounts of Git hosting providers.

use super::blocking;
use crate::error::{AppError, AppResult};
use crate::integrations::store::{self, write_guard};
use crate::integrations::{
    self, Account, Namespace, NewRepo, ProviderKind, RepoPage, RepoScope, RepoSort, RepoSummary,
    Secret, normalize_host, token_page_url,
};

#[tauri::command]
pub fn list_accounts() -> AppResult<Vec<Account>> {
    Ok(store::global()?.list())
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
        let _guard = write_guard();
        store::global()?.add(provider, &host, &user, &secret)
    })
    .await
}

#[tauri::command]
pub fn remove_account(id: String) -> AppResult<()> {
    let _guard = write_guard();
    store::global()?.remove(&id)
}

#[tauri::command]
pub fn set_default_account(id: String) -> AppResult<()> {
    let _guard = write_guard();
    store::global()?.set_default(&id)
}

#[tauri::command]
pub fn set_use_for_git(id: String, value: bool) -> AppResult<()> {
    let _guard = write_guard();
    store::global()?.set_use_for_git(&id, value)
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
