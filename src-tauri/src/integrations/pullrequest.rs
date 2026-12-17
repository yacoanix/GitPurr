//! Pull requests (GitHub, Bitbucket) and merge requests (GitLab) through the provider APIs.

use serde::{Deserialize, Serialize};

use super::hosting::HostingInfo;
use super::{Account, ApiRequest, ApiResponse, Secret, get, get_anonymous, send_json};
use crate::error::{AppError, AppResult};

/// Items per page and pages read when listing: at most [`PAGE_SIZE`] x [`MAX_PAGES`] results.
pub const PAGE_SIZE: u32 = 50;
pub const MAX_PAGES: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrState {
    Open,
    Closed,
    Merged,
}

/// Which pull requests to list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrFilter {
    #[default]
    Open,
    Closed,
    Merged,
    All,
}

impl PrFilter {
    pub fn accepts(self, state: PrState) -> bool {
        match self {
            PrFilter::All => true,
            PrFilter::Open => state == PrState::Open,
            PrFilter::Closed => state == PrState::Closed,
            PrFilter::Merged => state == PrState::Merged,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrUser {
    pub username: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    /// Description as the provider returns it (Markdown), shown as plain text.
    pub body: Option<String>,
    pub state: PrState,
    pub draft: bool,
    pub author: Option<PrUser>,
    pub source_branch: String,
    pub target_branch: String,
    /// `owner/repo` of the source branch; `None` when its repository was deleted.
    pub source_repo: Option<String>,
    /// The source branch lives in the target repository (not a fork).
    pub same_repo: bool,
    /// HTTPS clone URL of the source repository when the provider tells it.
    pub source_clone_url: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub web_url: String,
}

/// Parameters of a new pull request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPullRequest {
    pub source: String,
    pub target: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
}

/// Percent-encodes a path segment (GitLab project ids are the URL-encoded `group/repo`).
pub fn encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Credentials of a read: a connected account, or none for a public repository of a cloud host.
pub type Auth<'a> = Option<(&'a Account, &'a Secret)>;

/// A failed anonymous read of a repository most likely means it is private (or gone): the user
/// has to connect an account. A spent quota keeps its own error.
pub fn anonymous_error(err: AppError) -> AppError {
    match err {
        AppError::InvalidToken(_) | AppError::InsufficientScopes(_) | AppError::NotFound(_) => {
            AppError::NoAccount(
                "this repository is private or not visible without an account".into(),
            )
        }
        other => other,
    }
}

/// GET against the API of the hosting repository, with the account or anonymously.
fn read(
    auth: Auth,
    repo: &HostingInfo,
    path: &str,
    query: &[(String, String)],
) -> AppResult<ApiResponse> {
    let provider = repo.provider.implementation();
    match auth {
        Some((account, secret)) => get(
            provider,
            &account.host,
            secret,
            path,
            query,
            super::ErrorContext::Repo,
        ),
        None => get_anonymous(provider, &repo.host, path, query, super::ErrorContext::Repo)
            .map_err(anonymous_error),
    }
}

/// Lists pull requests, following pages up to the cap. Newest first as the provider orders them.
pub fn list(auth: Auth, repo: &HostingInfo, filter: PrFilter) -> AppResult<Vec<PullRequest>> {
    let provider = repo.provider.implementation();
    let mut out: Vec<PullRequest> = Vec::new();
    for page in 1..=MAX_PAGES {
        let req = provider.pr_list_request(repo, filter, page, PAGE_SIZE);
        let resp = read(auth, repo, &req.path, &req.query)?;
        let items = provider.pr_items(&resp.json)?;
        let count = items.len();
        for item in items {
            let pr = provider.parse_pr(item)?;
            if filter.accepts(pr.state) {
                out.push(pr);
            }
        }
        if !provider.has_more(&resp.json, count, PAGE_SIZE) {
            break;
        }
    }
    Ok(out)
}

/// One pull request by number.
pub fn detail(auth: Auth, repo: &HostingInfo, number: u64) -> AppResult<PullRequest> {
    let provider = repo.provider.implementation();
    let resp = read(auth, repo, &provider.pr_detail_path(repo, number), &[])?;
    provider.parse_pr(&resp.json)
}

/// Creates a pull request from a branch of the repository itself.
pub fn create(
    account: &Account,
    secret: &Secret,
    repo: &HostingInfo,
    new: &NewPullRequest,
) -> AppResult<PullRequest> {
    if new.title.trim().is_empty() {
        return Err(AppError::Other("the title is empty".into()));
    }
    if new.source.trim().is_empty() || new.target.trim().is_empty() {
        return Err(AppError::Other(
            "choose the source and target branch".into(),
        ));
    }
    if new.source == new.target {
        return Err(AppError::Other(
            "the source and target branch are the same".into(),
        ));
    }
    let provider = account.provider.implementation();
    let (path, body) = provider.pr_create_request(repo, new);
    let resp = send_json(
        provider,
        &account.host,
        secret,
        &path,
        &body,
        super::ErrorContext::Repo,
    )?;
    provider.parse_pr(&resp.json)
}

/// Default branch of the hosting repository, `None` when it cannot be read.
pub fn default_branch(auth: Auth, repo: &HostingInfo) -> AppResult<Option<String>> {
    let provider = repo.provider.implementation();
    let resp = read(auth, repo, &provider.repo_path(repo), &[])?;
    Ok(provider.parse_default_branch(&resp.json))
}

/// What to fetch to get the head of a pull request, and the local branch it lands in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutPlan {
    /// Remote name, or an HTTPS URL for a fork that has no remote.
    pub source: String,
    /// Ref on `source`, e.g. `refs/pull/7/head`.
    pub src_ref: String,
    /// Fallback local branch (`pr-N`, no upstream).
    pub local_branch: String,
    /// Same-repository pull request: the branch of the hosting remote to check out as a local
    /// branch of the same name tracking it, preferred over the fallback.
    pub track: Option<TrackedBranch>,
}

/// A branch of a remote that a local branch of the same name can track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedBranch {
    pub remote: String,
    pub branch: String,
}

/// Local branch used for a pull request head.
pub fn local_branch_name(number: u64) -> String {
    format!("pr-{number}")
}

/// Where the head of `pr` can be fetched from. GitHub and GitLab expose it as a ref of the
/// target repository (also for forks); Bitbucket has no such ref, so the source branch is
/// fetched from the source repository.
pub fn checkout_plan(repo: &HostingInfo, pr: &PullRequest) -> AppResult<CheckoutPlan> {
    let local_branch = local_branch_name(pr.number);
    let n = pr.number;
    let (source, src_ref) = match repo.provider {
        super::ProviderKind::Github => (repo.remote.clone(), format!("refs/pull/{n}/head")),
        super::ProviderKind::Gitlab => {
            (repo.remote.clone(), format!("refs/merge-requests/{n}/head"))
        }
        super::ProviderKind::Bitbucket => {
            let branch = format!("refs/heads/{}", pr.source_branch);
            if pr.same_repo {
                (repo.remote.clone(), branch)
            } else {
                let url = pr.source_clone_url.clone().ok_or_else(|| {
                    AppError::NotFound("the source repository of this pull request is gone".into())
                })?;
                if !url.starts_with("https://") {
                    return Err(AppError::Other("unsupported source repository URL".into()));
                }
                (url, branch)
            }
        }
    };
    let track = pr.same_repo.then(|| TrackedBranch {
        remote: repo.remote.clone(),
        branch: pr.source_branch.clone(),
    });
    Ok(CheckoutPlan {
        source,
        src_ref,
        local_branch,
        track,
    })
}

/// Only parsing helpers shared by the providers.
pub(crate) fn pr_state_from_flags(merged: bool, closed: bool) -> PrState {
    if merged {
        PrState::Merged
    } else if closed {
        PrState::Closed
    } else {
        PrState::Open
    }
}

/// Request of a listing; kept here so providers share the `ApiRequest` shape.
pub(crate) fn request(path: String, query: Vec<(&str, String)>) -> ApiRequest {
    ApiRequest {
        path,
        query: query.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrations::{AuthKind, ProviderKind};

    fn info(provider: ProviderKind) -> HostingInfo {
        HostingInfo {
            provider,
            host: provider.default_host().into(),
            path: "o/r".into(),
            owner: "o".into(),
            name: "r".into(),
            web_url: "https://h/o/r".into(),
            remote: "origin".into(),
            account_id: None,
            ambiguous: false,
        }
    }

    fn pr(same_repo: bool, url: Option<&str>) -> PullRequest {
        PullRequest {
            number: 7,
            title: "t".into(),
            body: None,
            state: PrState::Open,
            draft: false,
            author: None,
            source_branch: "feat/x".into(),
            target_branch: "main".into(),
            source_repo: Some("f/r".into()),
            same_repo,
            source_clone_url: url.map(str::to_string),
            created_at: None,
            updated_at: None,
            web_url: "https://h/o/r/pull/7".into(),
        }
    }

    #[test]
    fn encodes_gitlab_project_paths() {
        assert_eq!(encode_segment("grp/sub/app"), "grp%2Fsub%2Fapp");
        assert_eq!(encode_segment("a-b_c.d"), "a-b_c.d");
    }

    #[test]
    fn filters_by_state() {
        assert!(PrFilter::Open.accepts(PrState::Open));
        assert!(!PrFilter::Open.accepts(PrState::Merged));
        assert!(PrFilter::All.accepts(PrState::Closed));
        assert!(!PrFilter::Closed.accepts(PrState::Merged));
        assert_eq!(PrFilter::default(), PrFilter::Open);
    }

    #[test]
    fn plans_github_and_gitlab_checkouts_through_pull_refs() {
        let p = checkout_plan(&info(ProviderKind::Github), &pr(false, None)).unwrap();
        assert_eq!(p.source, "origin");
        assert_eq!(p.src_ref, "refs/pull/7/head");
        assert_eq!(p.local_branch, "pr-7");
        let p = checkout_plan(&info(ProviderKind::Gitlab), &pr(false, None)).unwrap();
        assert_eq!(p.src_ref, "refs/merge-requests/7/head");
        assert_eq!(p.track, None);
    }

    #[test]
    fn same_repo_pull_requests_track_their_source_branch() {
        for kind in [
            ProviderKind::Github,
            ProviderKind::Gitlab,
            ProviderKind::Bitbucket,
        ] {
            let p = checkout_plan(&info(kind), &pr(true, None)).unwrap();
            assert_eq!(
                p.track,
                Some(TrackedBranch {
                    remote: "origin".into(),
                    branch: "feat/x".into()
                })
            );
            assert_eq!(p.local_branch, "pr-7");
        }
    }

    #[test]
    fn plans_bitbucket_checkouts_from_the_source_repo() {
        let same = checkout_plan(&info(ProviderKind::Bitbucket), &pr(true, None)).unwrap();
        assert_eq!(same.source, "origin");
        assert_eq!(same.src_ref, "refs/heads/feat/x");
        let fork = checkout_plan(
            &info(ProviderKind::Bitbucket),
            &pr(false, Some("https://bitbucket.org/f/r.git")),
        )
        .unwrap();
        assert_eq!(fork.source, "https://bitbucket.org/f/r.git");
        assert!(checkout_plan(&info(ProviderKind::Bitbucket), &pr(false, None)).is_err());
        assert!(
            checkout_plan(
                &info(ProviderKind::Bitbucket),
                &pr(false, Some("ssh://x/y.git"))
            )
            .is_err()
        );
    }

    #[test]
    fn create_validates_input_before_any_request() {
        let account = Account {
            id: "github:github.com:u".into(),
            provider: ProviderKind::Github,
            host: "github.com".into(),
            username: "u".into(),
            display_name: "u".into(),
            avatar_url: None,
            created_at: 0,
            use_for_git: false,
            is_default: true,
            auth_kind: AuthKind::Token,
            needs_reauth: false,
            commit_identity: None,
        };
        let secret = Secret::Token {
            token: "t".into(),
            auth_user: None,
        };
        let mut new = NewPullRequest {
            source: "a".into(),
            target: "a".into(),
            title: "x".into(),
            body: String::new(),
            draft: false,
        };
        let repo = info(ProviderKind::Github);
        assert!(create(&account, &secret, &repo, &new).is_err());
        new.target = "b".into();
        new.title = "  ".into();
        assert!(create(&account, &secret, &repo, &new).is_err());
    }
}
