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
fn hosting_of(path: &str) -> AppResult<Option<HostingInfo>> {
    let set = hosting::read_remotes(path)?;
    Ok(hosting::resolve(
        &set.remotes,
        set.upstream.as_deref(),
        &accounts(),
    ))
}

/// Everything an API call needs: the hosting repository and the account that may use it.
fn context(path: &str) -> AppResult<(HostingInfo, Account, Secret)> {
    let info = hosting_of(path)?.ok_or_else(|| {
        AppError::NotFound("this repository has no remote on GitHub, GitLab or Bitbucket".into())
    })?;
    let Some(id) = info.account_id.clone() else {
        return Err(AppError::NoAccount(format!(
            "no account is connected for {}",
            info.host
        )));
    };
    let store = store::global()?;
    let account = store.get(&id)?;
    let secret = store.secret(&id)?;
    Ok((info, account, secret))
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
        let (info, account, secret) = context(&repo_path)?;
        pr::list(&account, &secret, &info, state.unwrap_or_default())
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
        let (info, account, secret) = context(&repo_path)?;
        pr::default_branch(&account, &secret, &info)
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
        let (info, account, secret) = context(&repo_path)?;
        let found = pr::detail(&account, &secret, &info, number)?;
        let plan: CheckoutPlan = pr::checkout_plan(&info, &found)?;
        let mut sink = emitter(app, repo_path.clone(), "fetch");
        git_pr::checkout(&repo_path, &plan, &mut sink)?;
        Ok(plan.local_branch)
    })
    .await
}
