//! Commands for the pull requests of the hosting repository of an open repository.

use tauri::AppHandle;

use super::blocking;
use super::remote::emitter;
use crate::error::{AppError, AppResult};
use crate::git::pullrequest as git_pr;
use crate::integrations::hosting::{self, HostingInfo};
use crate::integrations::pullrequest::{
    self as pr, CheckoutPlan, NewPullRequest, PrFilter, PullRequest,
};
use crate::integrations::store;
use crate::integrations::{Account, Secret};

fn accounts() -> Vec<Account> {
    store::global().map(|s| s.list()).unwrap_or_default()
}

/// Hosting repository of the repository at `path`, `None` when no remote is recognised.
pub(crate) fn hosting_of(path: &str) -> AppResult<Option<HostingInfo>> {
    let set = hosting::read_remotes(path)?;
    Ok(hosting::resolve(
        &set.remotes,
        set.upstream.as_deref(),
        &accounts(),
        set.binding.as_deref(),
    ))
}

fn no_hosting() -> AppError {
    AppError::NotFound("this repository has no remote on GitHub, GitLab or Bitbucket".into())
}

fn no_account(info: &HostingInfo) -> AppError {
    AppError::NoAccount(format!("no account is connected for {}", info.host))
}

/// Everything a write needs: the hosting repository and the account that may use it.
fn context(path: &str) -> AppResult<(HostingInfo, Account, Secret)> {
    let info = hosting_of(path)?.ok_or_else(no_hosting)?;
    let Some(id) = info.account_id.clone() else {
        return Err(no_account(&info));
    };
    let store = store::global()?;
    let account = store.get(&id)?;
    let secret = store.secret(&id)?;
    Ok((info, account, secret))
}

/// Everything a read needs. Without an account, public repositories of the cloud hosts are read
/// anonymously (`None`); self-hosted instances still need an account.
fn read_context(path: &str) -> AppResult<(HostingInfo, Option<(Account, Secret)>)> {
    let info = hosting_of(path)?.ok_or_else(no_hosting)?;
    let Some(id) = info.account_id.clone() else {
        if hosting::anonymous_read_allowed(&info) {
            return Ok((info, None));
        }
        return Err(no_account(&info));
    };
    let store = store::global()?;
    let account = store.get(&id)?;
    let secret = store.secret(&id)?;
    Ok((info, Some((account, secret))))
}

fn auth_of(creds: &Option<(Account, Secret)>) -> pr::Auth<'_> {
    creds.as_ref().map(|(a, s)| (a, s))
}

#[tauri::command]
pub async fn repo_hosting_info(repo_path: String) -> AppResult<Option<HostingInfo>> {
    blocking(move || hosting_of(&repo_path)).await
}

#[tauri::command]
pub async fn list_pull_requests(
    repo_path: String,
    state: Option<PrFilter>,
) -> AppResult<Vec<PullRequest>> {
    blocking(move || {
        let (info, creds) = read_context(&repo_path)?;
        pr::list(auth_of(&creds), &info, state.unwrap_or_default())
    })
    .await
}

#[tauri::command]
pub async fn create_pull_request(
    repo_path: String,
    source: String,
    target: String,
    title: String,
    body: String,
    draft: bool,
) -> AppResult<PullRequest> {
    blocking(move || {
        let (info, account, secret) = context(&repo_path)?;
        let new = NewPullRequest {
            source,
            target,
            title,
            body,
            draft,
        };
        pr::create(&account, &secret, &info, &new)
    })
    .await
}

/// Default branch of the hosting repository (the usual target of a new pull request).
#[tauri::command]
pub async fn hosting_default_branch(repo_path: String) -> AppResult<Option<String>> {
    blocking(move || {
        let (info, creds) = read_context(&repo_path)?;
        pr::default_branch(auth_of(&creds), &info)
    })
    .await
}

/// Fetches the head of a pull request into the local branch `pr-<number>` and switches to it.
/// Returns the local branch name.
#[tauri::command]
pub async fn checkout_pull_request(
    app: AppHandle,
    repo_path: String,
    number: u64,
) -> AppResult<String> {
    blocking(move || {
        let (info, creds) = read_context(&repo_path)?;
        let found = pr::detail(auth_of(&creds), &info, number)?;
        let plan: CheckoutPlan = pr::checkout_plan(&info, &found)?;
        let mut sink = emitter(app, repo_path.clone(), "fetch");
        git_pr::checkout(&repo_path, &plan, &mut sink)
    })
    .await
}
