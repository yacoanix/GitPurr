//! Accounts of Git hosting providers (GitHub, GitLab, Bitbucket Cloud).
//!
//! Metadata lives in a JSON file in the app config directory ([`store`]); secrets only in the OS
//! keychain. Provider API access is one [`Provider`] implementation per host kind, with pure
//! JSON parsing so it can be tested from fixtures. The accounts are also used to authenticate
//! network git commands ([`git_auth`]).

pub mod askpass;
pub mod bitbucket;
pub mod git_auth;
pub mod github;
pub mod gitlab;
pub mod hosting;
pub mod identity;
pub mod localrepos;
pub mod oauth;
pub mod oauth_authcode;
pub mod oauth_config;
pub mod pullrequest;
pub mod store;

#[cfg(test)]
mod anon_tests;
#[cfg(test)]
mod pr_tests;

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult};
use hosting::HostingInfo;
use pullrequest::{NewPullRequest, PrFilter, PullRequest};

/// Pages scanned when the provider cannot filter by name on the server.
const SCAN_PAGES: u32 = 5;
pub const PAGE_SIZE: u32 = 30;
const SCAN_PAGE_SIZE: u32 = 100;
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Github,
    Gitlab,
    Bitbucket,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::Github => "github",
            ProviderKind::Gitlab => "gitlab",
            ProviderKind::Bitbucket => "bitbucket",
        }
    }

    pub fn default_host(self) -> &'static str {
        match self {
            ProviderKind::Github => "github.com",
            ProviderKind::Gitlab => "gitlab.com",
            ProviderKind::Bitbucket => "bitbucket.org",
        }
    }

    pub fn implementation(self) -> &'static dyn Provider {
        match self {
            ProviderKind::Github => &github::GitHub,
            ProviderKind::Gitlab => &gitlab::GitLab,
            ProviderKind::Bitbucket => &bitbucket::Bitbucket,
        }
    }
}

/// How an account proves who it is: a pasted token, or tokens obtained through OAuth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Secret {
    #[serde(rename_all = "camelCase")]
    Token {
        token: String,
        /// Login used for HTTP Basic auth (Bitbucket: the Atlassian e-mail).
        auth_user: Option<String>,
    },
    #[serde(rename = "oauth", rename_all = "camelCase")]
    OAuth {
        access_token: String,
        refresh_token: Option<String>,
        /// Unix timestamp in seconds; `None` for tokens that never expire.
        expires_at: Option<u64>,
        scopes: Vec<String>,
    },
}

/// Seconds before the real expiry at which an OAuth token is already treated as expired.
const EXPIRY_MARGIN_SECS: u64 = 60;

impl Secret {
    /// The credential sent to the provider: the pasted token or the OAuth access token.
    pub fn token(&self) -> &str {
        match self {
            Secret::Token { token, .. } => token,
            Secret::OAuth { access_token, .. } => access_token,
        }
    }

    pub fn auth_user(&self) -> Option<&str> {
        match self {
            Secret::Token { auth_user, .. } => auth_user.as_deref(),
            Secret::OAuth { .. } => None,
        }
    }

    pub fn auth_kind(&self) -> AuthKind {
        match self {
            Secret::Token { .. } => AuthKind::Token,
            Secret::OAuth { .. } => AuthKind::Oauth,
        }
    }

    /// Whether an OAuth token is (about to be) expired at `now`.
    pub fn is_expired(&self, now: u64) -> bool {
        matches!(
            self,
            Secret::OAuth { expires_at: Some(at), .. }
                if now.saturating_add(EXPIRY_MARGIN_SECS) >= *at
        )
    }
}

/// How an account was connected; shown in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthKind {
    /// Personal access token pasted by the user.
    #[default]
    Token,
    /// Signed in through the provider (OAuth).
    Oauth,
}

/// A connected account. Never contains a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub provider: ProviderKind,
    pub host: String,
    pub username: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    /// Unix timestamp in seconds.
    pub created_at: u64,
    pub use_for_git: bool,
    /// Default account of its provider and host.
    pub is_default: bool,
    /// Accounts saved before OAuth existed have no value: they are token accounts.
    #[serde(default)]
    pub auth_kind: AuthKind,
    /// The OAuth session can no longer be refreshed: the user has to sign in again.
    #[serde(default)]
    pub needs_reauth: bool,
    /// Name and e-mail commits to this account's repositories should be signed with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_identity: Option<AccountIdentity>,
}

/// The `user.name` / `user.email` pair an account commits with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountIdentity {
    pub name: String,
    pub email: String,
}

/// What the "current user" endpoint tells about the token owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInfo {
    pub username: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSummary {
    pub name: String,
    pub full_name: String,
    pub owner: String,
    pub description: Option<String>,
    pub private: bool,
    pub clone_https: String,
    pub clone_ssh: Option<String>,
    pub default_branch: Option<String>,
    pub updated_at: Option<String>,
    pub web_url: String,
    pub fork: bool,
    pub archived: bool,
    pub language: Option<String>,
    pub stars: Option<u64>,
    pub topics: Vec<String>,
}

/// What kind of container a [`Namespace`] is on its provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NamespaceKind {
    Organization,
    Group,
    Workspace,
}

/// An organization, group or workspace the user belongs to (besides the user's own space).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Namespace {
    /// Provider id: numeric for GitLab groups, the slug elsewhere.
    pub id: String,
    /// Login, full path or workspace slug: what listings and URLs use.
    pub slug: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub kind: NamespaceKind,
}

/// Which repositories of an account a listing is about.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RepoScope {
    /// Everything the account can see.
    All,
    /// Repositories owned by the user.
    Mine,
    /// Repositories the user starred.
    Starred,
    /// Repositories of an organization, group or workspace.
    Namespace { slug: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RepoSort {
    #[default]
    Updated,
    Name,
}

/// A repository listing: scope, name filter and order.
pub struct Listing<'a> {
    pub scope: &'a RepoScope,
    pub query: &'a str,
    pub sort: RepoSort,
}

/// Where a new repository is created: the namespace the user picked.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamespaceRef {
    pub id: String,
    pub slug: String,
}

/// A repository to create on a provider.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRepo {
    pub name: String,
    pub description: Option<String>,
    pub private: bool,
    /// Create an initial commit with a README (not available on Bitbucket).
    pub init_readme: bool,
    /// `None` creates the repository in the user's own space.
    pub namespace: Option<NamespaceRef>,
    /// Bitbucket project key (optional).
    pub project_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoPage {
    pub repos: Vec<RepoSummary>,
    pub page: u32,
    pub has_more: bool,
}

/// A repository listing request: path below the API base plus query parameters.
pub struct ApiRequest {
    pub path: String,
    pub query: Vec<(String, String)>,
}

/// One hosting provider: where its API lives, how it authenticates, and how to read its JSON.
pub trait Provider: Sync {
    fn kind(&self) -> ProviderKind;
    /// Base URL of the REST API for `host`.
    fn api_base(&self, host: &str) -> String;
    /// Headers that authenticate a request.
    fn auth_headers(&self, secret: &Secret) -> Vec<(String, String)>;
    /// Path of the "current user" endpoint.
    fn user_path(&self) -> &'static str;
    fn parse_user(&self, json: &Value) -> AppResult<UserInfo>;
    /// Whether [`Provider::repos_request`] filters by `query` on the server.
    fn server_search(&self) -> bool;
    fn repos_request(
        &self,
        user: &UserInfo,
        listing: &Listing,
        page: u32,
        per_page: u32,
    ) -> ApiRequest;
    /// One repository object of an answer.
    fn parse_repo(&self, json: &Value) -> AppResult<RepoSummary>;
    /// The repository objects of a listing answer.
    fn repo_items<'a>(&self, json: &'a Value) -> AppResult<&'a [Value]> {
        json.as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| AppError::Network("unexpected answer: repositories".into()))
    }
    fn parse_repos(&self, json: &Value) -> AppResult<Vec<RepoSummary>> {
        self.repo_items(json)?
            .iter()
            .map(|r| self.parse_repo(r))
            .collect()
    }
    /// For providers without a cross-workspace listing: the `role` filter to use when the scope
    /// is answered by listing every workspace of the user. `None` lists directly.
    fn workspace_role(&self, _scope: &RepoScope) -> Option<&'static str> {
        None
    }
    /// Whether the provider has a "starred repositories" list.
    fn supports_starred(&self) -> bool {
        true
    }
    /// Listing of the organizations, groups or workspaces of the user.
    fn namespaces_request(&self, page: u32, per_page: u32) -> ApiRequest;
    fn parse_namespaces(&self, json: &Value) -> AppResult<Vec<Namespace>>;
    /// Path and JSON body that create a repository.
    fn create_request(&self, user: &UserInfo, new: &NewRepo) -> AppResult<(String, Value)>;
    /// Permission a token needs to create repositories, for the error shown to the user.
    fn create_scope(&self) -> &'static str;
    /// Inspects the response headers of the user call for missing permissions.
    fn check_scopes(&self, _headers: &reqwest::header::HeaderMap) -> AppResult<()> {
        Ok(())
    }
    /// Whether another page follows a listing of `returned` items.
    fn has_more(&self, _json: &Value, returned: usize, per_page: u32) -> bool {
        returned as u32 >= per_page
    }
    /// Git HTTPS user name to pair with the token.
    fn git_username(&self, account: &Account) -> String;
    /// Page where the user creates a token.
    fn token_url(&self, host: &str) -> String;
    /// Exchanges the refresh token of an expired OAuth secret for a new one. `None` means the
    /// provider has no expiring tokens (GitHub OAuth Apps) or cannot refresh: the secret is kept.
    fn refresh_oauth(&self, _account: &Account, _secret: &Secret) -> AppResult<Option<Secret>> {
        Ok(None)
    }

    // ---- pull requests

    /// Listing of the pull requests of `repo`.
    fn pr_list_request(
        &self,
        repo: &HostingInfo,
        filter: PrFilter,
        page: u32,
        per_page: u32,
    ) -> ApiRequest;
    /// The items of a listing answer.
    fn pr_items<'a>(&self, json: &'a Value) -> AppResult<&'a [Value]> {
        json.as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| AppError::Network("unexpected answer: pull requests".into()))
    }
    fn pr_detail_path(&self, repo: &HostingInfo, number: u64) -> String;
    /// Path and JSON body that create a pull request.
    fn pr_create_request(&self, repo: &HostingInfo, new: &NewPullRequest) -> (String, Value);
    fn parse_pr(&self, json: &Value) -> AppResult<PullRequest>;
    /// Path of the hosting repository itself.
    fn repo_path(&self, repo: &HostingInfo) -> String;
    fn parse_default_branch(&self, json: &Value) -> Option<String>;
    /// Message the provider put in an error answer.
    fn error_message(&self, json: &Value) -> Option<String> {
        str_field(json, "message")
    }
}

// ------------------------------------------------------------------- hosts

/// Lowercased `host[:port]` of what the user typed: scheme, credentials, path and trailing
/// dots are dropped. Empty input gives the provider default.
pub fn normalize_host(kind: ProviderKind, input: &str) -> AppResult<String> {
    let mut s = input.trim().to_ascii_lowercase();
    if s.is_empty() {
        return Ok(kind.default_host().to_string());
    }
    if let Some((_, rest)) = s.split_once("://") {
        s = rest.to_string();
    }
    let authority = s.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = host.trim_end_matches('.');
    let (name, port) = match host.rsplit_once(':') {
        Some((n, p)) => (n, Some(p)),
        None => (host, None),
    };
    let valid_name = !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    let valid_port = port.is_none_or(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    if !valid_name || !valid_port {
        return Err(AppError::Other(format!("invalid host: {}", input.trim())));
    }
    let host = host.to_string();
    if kind == ProviderKind::Bitbucket && host != kind.default_host() {
        return Err(AppError::Other(
            "only Bitbucket Cloud (bitbucket.org) is supported".into(),
        ));
    }
    Ok(host)
}

/// Where the user creates a token for `host`.
pub fn token_page_url(kind: ProviderKind, host: &str) -> String {
    kind.implementation().token_url(host)
}

/// Stable account id: `provider:host:username` in lowercase.
pub fn account_id(kind: ProviderKind, host: &str, username: &str) -> String {
    format!("{}:{}:{}", kind.as_str(), host, username).to_ascii_lowercase()
}

// -------------------------------------------------------------------- http

fn client() -> AppResult<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .user_agent(concat!("GitPurr/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| AppError::Network("could not start the HTTP client".into()))
}

/// The raw `reqwest` error may embed the URL (and with it user typed text); it is never echoed.
fn transport_error(host: &str, err: &reqwest::Error) -> AppError {
    if err.is_timeout() {
        AppError::HostUnreachable(format!("{host} did not answer in time"))
    } else if err.is_connect() {
        AppError::HostUnreachable(format!("cannot reach {host}"))
    } else {
        AppError::Network(format!("request to {host} failed"))
    }
}

struct ApiResponse {
    json: Value,
    headers: reqwest::header::HeaderMap,
}

fn get(
    provider: &dyn Provider,
    host: &str,
    secret: &Secret,
    path: &str,
    query: &[(String, String)],
    ctx: ErrorContext,
) -> AppResult<ApiResponse> {
    let url = format!("{}{}", provider.api_base(host), path);
    let req = client()?.get(&url).query(query);
    execute(provider, host, Some(secret), req, ctx)
}

/// GET without credentials, for public repositories of the cloud hosts.
fn get_anonymous(
    provider: &dyn Provider,
    host: &str,
    path: &str,
    query: &[(String, String)],
    ctx: ErrorContext,
) -> AppResult<ApiResponse> {
    let url = format!("{}{}", provider.api_base(host), path);
    let req = client()?.get(&url).query(query);
    execute(provider, host, None, req, ctx)
}

/// POST of a JSON body.
fn send_json(
    provider: &dyn Provider,
    host: &str,
    secret: &Secret,
    path: &str,
    body: &Value,
    ctx: ErrorContext,
) -> AppResult<ApiResponse> {
    let url = format!("{}{}", provider.api_base(host), path);
    let req = client()?.post(&url).json(body);
    execute(provider, host, Some(secret), req, ctx)
}

/// What an API call is about; decides how failures are explained.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorContext {
    /// Account and host checks: a 404 means the host is not what the user said.
    Host,
    /// A repository or pull request: a 404 means it does not exist or is not visible.
    Repo,
    /// Creating a repository: a 403 means the token cannot create repositories.
    Create,
}

fn execute(
    provider: &dyn Provider,
    host: &str,
    secret: Option<&Secret>,
    mut req: reqwest::blocking::RequestBuilder,
    ctx: ErrorContext,
) -> AppResult<ApiResponse> {
    if let Some(secret) = secret {
        for (k, v) in provider.auth_headers(secret) {
            req = req.header(k, v);
        }
    }
    let resp = req
        .header("Accept", "application/json")
        .send()
        .map_err(|e| transport_error(host, &e))?;
    let status = resp.status();
    let headers = resp.headers().clone();
    if status.is_success() {
        let json = resp
            .json::<Value>()
            .map_err(|_| AppError::Network(format!("{host} sent an unexpected answer")))?;
        return Ok(ApiResponse { json, headers });
    }
    let detail = resp
        .json::<Value>()
        .ok()
        .and_then(|j| provider.error_message(&j));
    Err(classify_failure(
        provider,
        host,
        status.as_u16(),
        &headers,
        ctx,
        detail,
    ))
}

/// Whether a failed answer means the request quota is used up: HTTP 429, or the 403 GitHub sends
/// with `x-ratelimit-remaining: 0`.
pub(crate) fn rate_limit_hit(code: u16, headers: &reqwest::header::HeaderMap) -> bool {
    code == 429
        || (code == 403
            && headers
                .get("x-ratelimit-remaining")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.trim() == "0"))
}

/// Error of a failed answer: a spent quota wins over the status-based mapping.
pub(crate) fn classify_failure(
    provider: &dyn Provider,
    host: &str,
    code: u16,
    headers: &reqwest::header::HeaderMap,
    ctx: ErrorContext,
    detail: Option<String>,
) -> AppError {
    if rate_limit_hit(code, headers) {
        return AppError::RateLimited(format!("{host} rate limit reached, try again later"));
    }
    map_status(provider, host, code, ctx, detail)
}

/// Friendly error of a failed API call.
fn map_status(
    provider: &dyn Provider,
    host: &str,
    code: u16,
    ctx: ErrorContext,
    detail: Option<String>,
) -> AppError {
    match (code, ctx) {
        (401, _) => AppError::InvalidToken("the provider rejected the token".into()),
        (403, ErrorContext::Repo) => AppError::InsufficientScopes(
            "the account has no permission for this repository (or the token lacks scopes)".into(),
        ),
        (403, ErrorContext::Create) => AppError::InsufficientScopes(format!(
            "the token cannot create repositories: it needs {}",
            provider.create_scope()
        )),
        (404, ErrorContext::Create) => AppError::NotFound(
            "the namespace was not found, or the account cannot create repositories in it".into(),
        ),
        (403, ErrorContext::Host) => AppError::InsufficientScopes(
            "the token is missing permissions or access was denied".into(),
        ),
        (404, ErrorContext::Repo) => AppError::NotFound(
            "the repository was not found, or the account cannot access it".into(),
        ),
        (404, ErrorContext::Host) => AppError::HostUnreachable(format!(
            "{host} does not look like a {} server",
            provider.kind().as_str()
        )),
        (429, _) => AppError::Network("rate limit reached, try again later".into()),
        (400 | 409 | 422, ErrorContext::Repo | ErrorContext::Create) => {
            AppError::Other(detail.unwrap_or_else(|| "the provider rejected the request".into()))
        }
        (code, _) => AppError::Network(format!("{host} answered with HTTP {code}")),
    }
}

/// Calls the "current user" endpoint; the account is only worth saving when this succeeds.
pub fn fetch_user(kind: ProviderKind, host: &str, secret: &Secret) -> AppResult<UserInfo> {
    let provider = kind.implementation();
    let resp = get(
        provider,
        host,
        secret,
        provider.user_path(),
        &[],
        ErrorContext::Host,
    )?;
    provider.check_scopes(&resp.headers)?;
    provider.parse_user(&resp.json)
}

/// One page of repositories the account can see. With a `query` and no server-side search the
/// first [`SCAN_PAGES`] pages are filtered locally and returned as a single page.
pub fn list_repos(
    account: &Account,
    secret: &Secret,
    scope: &RepoScope,
    sort: RepoSort,
    query: &str,
    page: u32,
) -> AppResult<RepoPage> {
    let provider = account.provider.implementation();
    let host = account.host.as_str();
    let user = user_of(account);
    let query = query.trim();
    let page = page.max(1);
    if *scope == RepoScope::Starred && !provider.supports_starred() {
        return Ok(RepoPage {
            repos: Vec::new(),
            page: 1,
            has_more: false,
        });
    }
    if let Some(role) = provider.workspace_role(scope) {
        return list_per_workspace(account, secret, role, sort, query, page);
    }
    let fetch = |p: u32, per_page: u32, q: &str| -> AppResult<(Vec<RepoSummary>, bool)> {
        let listing = Listing {
            scope,
            query: q,
            sort,
        };
        let req = provider.repos_request(&user, &listing, p, per_page);
        let resp = get(
            provider,
            host,
            secret,
            &req.path,
            &req.query,
            ErrorContext::Host,
        )?;
        let repos = provider.parse_repos(&resp.json)?;
        let more = provider.has_more(&resp.json, repos.len(), per_page);
        Ok((repos, more))
    };
    if query.is_empty() || provider.server_search() {
        let (repos, has_more) = fetch(page, PAGE_SIZE, query)?;
        return Ok(RepoPage {
            repos,
            page,
            has_more,
        });
    }
    let mut found = Vec::new();
    for p in 1..=SCAN_PAGES {
        let (repos, more) = fetch(p, SCAN_PAGE_SIZE, "")?;
        found.extend(repos.into_iter().filter(|r| matches_query(r, query)));
        if !more {
            break;
        }
    }
    Ok(RepoPage {
        repos: found,
        page: 1,
        has_more: false,
    })
}

/// Workspaces queried per listing when a provider has no cross-workspace endpoint.
const MAX_WORKSPACES: usize = 20;

/// Listing for providers without a cross-workspace endpoint (Bitbucket): reads page `page` of
/// every workspace of the user (at most [`MAX_WORKSPACES`]) with the given `role`, merges the
/// pages and sorts them as requested. More pages exist while any workspace has one; a workspace
/// that fails is skipped unless every workspace fails.
fn list_per_workspace(
    account: &Account,
    secret: &Secret,
    role: &'static str,
    sort: RepoSort,
    query: &str,
    page: u32,
) -> AppResult<RepoPage> {
    let provider = account.provider.implementation();
    let user = user_of(account);
    let workspaces = list_namespaces(account, secret)?;
    let mut repos: Vec<RepoSummary> = Vec::new();
    let mut has_more = false;
    let mut first_error = None;
    let mut failed = 0;
    let used = &workspaces[..workspaces.len().min(MAX_WORKSPACES)];
    for ws in used {
        let scope = RepoScope::Namespace {
            slug: ws.slug.clone(),
        };
        let listing = Listing {
            scope: &scope,
            query,
            sort,
        };
        let mut req = provider.repos_request(&user, &listing, page, PAGE_SIZE);
        req.query.push(("role".into(), role.into()));
        let result = get(
            provider,
            &account.host,
            secret,
            &req.path,
            &req.query,
            ErrorContext::Host,
        )
        .and_then(|resp| {
            let found = provider.parse_repos(&resp.json)?;
            let more = provider.has_more(&resp.json, found.len(), PAGE_SIZE);
            Ok((found, more))
        });
        match result {
            Ok((found, more)) => {
                has_more |= more;
                repos.extend(found);
            }
            Err(e) => {
                failed += 1;
                first_error.get_or_insert(e);
            }
        }
    }
    if let Some(e) = first_error
        && failed == used.len()
    {
        return Err(e);
    }
    sort_repos(&mut repos, sort);
    Ok(RepoPage {
        repos,
        page,
        has_more,
    })
}

/// Orders merged listings: most recently updated first (undated last), or by full name.
fn sort_repos(repos: &mut [RepoSummary], sort: RepoSort) {
    match sort {
        RepoSort::Updated => repos.sort_by(|a, b| b.updated_at.cmp(&a.updated_at)),
        RepoSort::Name => repos.sort_by_key(|r| r.full_name.to_lowercase()),
    }
}

fn user_of(account: &Account) -> UserInfo {
    UserInfo {
        username: account.username.clone(),
        display_name: account.display_name.clone(),
        avatar_url: None,
    }
}

/// Pages of namespaces read before giving up (100 each).
const NAMESPACE_PAGES: u32 = 5;

/// Organizations, groups or workspaces the account belongs to.
pub fn list_namespaces(account: &Account, secret: &Secret) -> AppResult<Vec<Namespace>> {
    let provider = account.provider.implementation();
    let mut all: Vec<Namespace> = Vec::new();
    for page in 1..=NAMESPACE_PAGES {
        let req = provider.namespaces_request(page, SCAN_PAGE_SIZE);
        let resp = get(
            provider,
            &account.host,
            secret,
            &req.path,
            &req.query,
            ErrorContext::Host,
        )?;
        let found = provider.parse_namespaces(&resp.json)?;
        let more = provider.has_more(&resp.json, found.len(), SCAN_PAGE_SIZE);
        for ns in found {
            if !all.iter().any(|n| n.slug == ns.slug) {
                all.push(ns);
            }
        }
        if !more {
            break;
        }
    }
    all.sort_by_key(|n| n.name.to_lowercase());
    Ok(all)
}

/// Creates a repository on the provider and returns it (with its clone URLs).
pub fn create_repo(account: &Account, secret: &Secret, new: &NewRepo) -> AppResult<RepoSummary> {
    let provider = account.provider.implementation();
    if new.name.trim().is_empty() || new.name.contains(['/', '\\']) {
        return Err(AppError::Other("the repository name is not valid".into()));
    }
    let (path, body) = provider.create_request(&user_of(account), new)?;
    let resp = send_json(
        provider,
        &account.host,
        secret,
        &path,
        &body,
        ErrorContext::Create,
    )?;
    provider.parse_repo(&resp.json)
}

pub fn matches_query(repo: &RepoSummary, query: &str) -> bool {
    let q = query.to_lowercase();
    repo.full_name.to_lowercase().contains(&q)
        || repo
            .description
            .as_deref()
            .is_some_and(|d| d.to_lowercase().contains(&q))
}

// ------------------------------------------------------------- json helpers

pub(crate) fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub(crate) fn bool_field(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Strings of an array field (topics); anything else is skipped.
pub(crate) fn string_list(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn require(v: &Value, key: &str) -> AppResult<String> {
    str_field(v, key)
        .ok_or_else(|| AppError::Network(format!("unexpected answer: missing field '{key}'")))
}

/// Removes `user@` credentials from an HTTP(S) URL.
pub(crate) fn strip_userinfo(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        let end = rest.find('/').unwrap_or(rest.len());
        if let Some(at) = rest[..end].rfind('@') {
            return format!("{scheme}://{}", &rest[at + 1..]);
        }
    }
    url.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_hosts() {
        let gh = ProviderKind::Github;
        assert_eq!(normalize_host(gh, "").unwrap(), "github.com");
        assert_eq!(normalize_host(gh, "  GitHub.com ").unwrap(), "github.com");
        assert_eq!(
            normalize_host(gh, "https://ghe.corp.example/api/v3/").unwrap(),
            "ghe.corp.example"
        );
        assert_eq!(
            normalize_host(ProviderKind::Gitlab, "http://user:pw@git.lab:8443/x").unwrap(),
            "git.lab:8443"
        );
        assert_eq!(normalize_host(gh, "ghe.example.").unwrap(), "ghe.example");
        for bad in [
            "bad host",
            "a b/c",
            "-x.com",
            ":80",
            "h:port",
            "ex_ample.com",
        ] {
            assert!(normalize_host(gh, bad).is_err(), "{bad}");
        }
        assert!(normalize_host(ProviderKind::Bitbucket, "bitbucket.example.com").is_err());
        assert_eq!(
            normalize_host(ProviderKind::Bitbucket, "https://bitbucket.org").unwrap(),
            "bitbucket.org"
        );
    }

    #[test]
    fn account_ids_are_lowercase() {
        assert_eq!(
            account_id(ProviderKind::Github, "github.com", "Octo"),
            "github:github.com:octo"
        );
    }

    #[test]
    fn strips_userinfo() {
        assert_eq!(
            strip_userinfo("https://bob@bitbucket.org/ws/repo.git"),
            "https://bitbucket.org/ws/repo.git"
        );
        assert_eq!(
            strip_userinfo("https://github.com/a/b.git"),
            "https://github.com/a/b.git"
        );
        assert_eq!(
            strip_userinfo("git@github.com:a/b.git"),
            "git@github.com:a/b.git"
        );
    }

    #[test]
    fn secret_serializes_with_a_type_tag() {
        let s = Secret::Token {
            token: "t".into(),
            auth_user: Some("me@x.io".into()),
        };
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("\"type\":\"token\""));
        assert_eq!(serde_json::from_str::<Secret>(&json).unwrap(), s);
    }

    fn summary(full: &str, updated: Option<&str>) -> RepoSummary {
        RepoSummary {
            name: full.rsplit('/').next().unwrap().into(),
            full_name: full.into(),
            owner: String::new(),
            description: None,
            private: false,
            clone_https: String::new(),
            clone_ssh: None,
            default_branch: None,
            updated_at: updated.map(str::to_string),
            web_url: String::new(),
            fork: false,
            archived: false,
            language: None,
            stars: None,
            topics: Vec::new(),
        }
    }

    #[test]
    fn merged_workspace_pages_are_sorted() {
        let mut repos = vec![
            summary("b/Zed", Some("2024-01-01T00:00:00+00:00")),
            summary("a/none", None),
            summary("c/alpha", Some("2024-03-01T00:00:00+00:00")),
        ];
        sort_repos(&mut repos, RepoSort::Updated);
        let order: Vec<_> = repos.iter().map(|r| r.full_name.as_str()).collect();
        assert_eq!(order, ["c/alpha", "b/Zed", "a/none"]);
        sort_repos(&mut repos, RepoSort::Name);
        let order: Vec<_> = repos.iter().map(|r| r.full_name.as_str()).collect();
        assert_eq!(order, ["a/none", "b/Zed", "c/alpha"]);
    }

    #[test]
    fn local_query_matches_name_or_description() {
        let repo = RepoSummary {
            name: "api".into(),
            full_name: "Acme/API".into(),
            owner: "Acme".into(),
            description: Some("Billing service".into()),
            private: false,
            clone_https: "https://h/a.git".into(),
            clone_ssh: None,
            default_branch: None,
            updated_at: None,
            web_url: "https://h/a".into(),
            fork: false,
            archived: false,
            language: None,
            stars: None,
            topics: Vec::new(),
        };
        assert!(matches_query(&repo, "acme"));
        assert!(matches_query(&repo, "billing"));
        assert!(!matches_query(&repo, "zzz"));
    }
}
